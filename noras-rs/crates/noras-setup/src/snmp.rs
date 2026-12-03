//! Minimal SNMPv3 GET (USM authPriv: HMAC-SHA-96 + AES-128-CFB, RFC 3414/3826), enough to check
//! the switch's passphrases before they are saved in Zabbix. Nothing is stored.
use aes::cipher::{AsyncStreamCipher, KeyIvInit};
use anyhow::{anyhow, bail, Result};
use hmac::{Hmac, Mac};
use sha1::{Digest, Sha1};
use std::net::UdpSocket;
use std::time::Duration;

type Aes128CfbEnc = cfb_mode::Encryptor<aes::Aes128>;
type Aes128CfbDec = cfb_mode::Decryptor<aes::Aes128>;

// ---------------------------------------------------------------- BER
fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let n = body.len();
    if n < 128 {
        out.push(n as u8);
    } else {
        let bytes: Vec<u8> = n.to_be_bytes().iter().skip_while(|b| **b == 0).cloned().collect();
        out.push(0x80 | bytes.len() as u8);
        out.extend(bytes);
    }
    out.extend_from_slice(body);
    out
}
fn int(v: i64) -> Vec<u8> {
    let mut b = v.to_be_bytes().to_vec();
    while b.len() > 1 && ((b[0] == 0 && b[1] & 0x80 == 0) || (b[0] == 0xff && b[1] & 0x80 != 0)) {
        b.remove(0);
    }
    tlv(0x02, &b)
}
fn octets(b: &[u8]) -> Vec<u8> {
    tlv(0x04, b)
}
fn seq(parts: &[Vec<u8>]) -> Vec<u8> {
    tlv(0x30, &parts.concat())
}
fn oid(text: &str) -> Vec<u8> {
    let n: Vec<u64> = text.split('.').filter(|s| !s.is_empty()).map(|s| s.parse().unwrap_or(0)).collect();
    let mut out = vec![(n[0] * 40 + n[1]) as u8];
    for v in &n[2..] {
        let mut stack = vec![(v & 0x7f) as u8];
        let mut x = v >> 7;
        while x > 0 {
            stack.push(0x80 | (x & 0x7f) as u8);
            x >>= 7;
        }
        stack.reverse();
        out.extend(stack);
    }
    tlv(0x06, &out)
}

/// One decoded TLV: (tag, body, rest).
fn next(buf: &[u8]) -> Result<(u8, &[u8], &[u8])> {
    if buf.len() < 2 {
        bail!("short BER");
    }
    let tag = buf[0];
    let (len, hdr) = if buf[1] & 0x80 == 0 {
        (buf[1] as usize, 2)
    } else {
        let k = (buf[1] & 0x7f) as usize;
        if buf.len() < 2 + k {
            bail!("short BER length");
        }
        (buf[2..2 + k].iter().fold(0usize, |a, b| (a << 8) | *b as usize), 2 + k)
    };
    if buf.len() < hdr + len {
        bail!("short BER body");
    }
    Ok((tag, &buf[hdr..hdr + len], &buf[hdr + len..]))
}
fn as_int(b: &[u8]) -> i64 {
    b.iter().fold(if b.first().map(|x| x & 0x80 != 0).unwrap_or(false) { -1i64 } else { 0 }, |a, x| (a << 8) | *x as i64)
}
fn oid_text(b: &[u8]) -> String {
    if b.is_empty() {
        return String::new();
    }
    let mut out = vec![(b[0] / 40) as u64, (b[0] % 40) as u64];
    let mut v = 0u64;
    for x in &b[1..] {
        v = (v << 7) | (*x & 0x7f) as u64;
        if x & 0x80 == 0 {
            out.push(v);
            v = 0;
        }
    }
    out.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".")
}

// ---------------------------------------------------------------- USM
/// RFC 3414 A.2.2: password -> localized SHA-1 key.
pub fn localize(password: &str, engine_id: &[u8]) -> Vec<u8> {
    let pw = password.as_bytes();
    let mut h = Sha1::new();
    let mut count = 0;
    let mut buf = [0u8; 64];
    while count < 1_048_576 {
        for (i, b) in buf.iter_mut().enumerate() {
            *b = pw[(count + i) % pw.len()];
        }
        h.update(buf);
        count += 64;
    }
    let ku = h.finalize();
    let mut h = Sha1::new();
    h.update(ku);
    h.update(engine_id);
    h.update(ku);
    h.finalize().to_vec()
}

struct Engine {
    id: Vec<u8>,
    boots: i64,
    time: i64,
}

fn pdu_get(request_id: i64, oid_text: &str, tag: u8) -> Vec<u8> {
    tlv(tag, &[int(request_id), int(0), int(0), seq(&[seq(&[oid(oid_text), vec![0x05, 0x00]])])].concat())
}

fn message(msg_id: i64, flags: u8, usm: Vec<u8>, data: Vec<u8>) -> Vec<u8> {
    seq(&[int(3), seq(&[int(msg_id), int(65507), octets(&[flags]), int(3)]), octets(&usm), data])
}

/// (security parameters, message data) of an SNMPv3 message.
fn split(msg: &[u8]) -> Result<(Vec<u8>, Vec<u8>, u8)> {
    let (_, body, _) = next(msg)?;
    let (_, _, rest) = next(body)?; // version
    let (_, global, rest) = next(rest)?;
    let (_, _, g) = next(global)?; // msgID
    let (_, _, g) = next(g)?; // max size
    let (_, flags, _) = next(g)?;
    let (_, sec, rest) = next(rest)?;
    let (tag, data, _) = next(rest)?;
    let mut full = vec![tag];
    full.extend(tlv(tag, data)[1..].iter());
    Ok((sec.to_vec(), full, flags.first().copied().unwrap_or(0)))
}

fn usm_fields(sec: &[u8]) -> Result<(Vec<u8>, i64, i64, Vec<u8>)> {
    let (_, s, _) = next(sec)?;
    let (_, id, s) = next(s)?;
    let (_, boots, s) = next(s)?;
    let (_, time, s) = next(s)?;
    let (_, _user, s) = next(s)?;
    let (_, _auth, s) = next(s)?;
    let (_, privp, _) = next(s)?;
    Ok((id.to_vec(), as_int(boots), as_int(time), privp.to_vec()))
}

/// The varbind value of a GetResponse PDU, or the reported OID of a Report.
fn read_pdu(scoped: &[u8]) -> Result<Result<String, String>> {
    let (_, s, _) = next(scoped)?;
    let (_, _, s) = next(s)?; // contextEngineID
    let (_, _, s) = next(s)?; // contextName
    let (tag, pdu, _) = next(s)?;
    let (_, _, p) = next(pdu)?; // request id
    let (_, status, p) = next(p)?;
    let (_, _, p) = next(p)?;
    let (_, vbs, _) = next(p)?;
    let (_, vb, _) = next(vbs)?;
    let (_, name, v) = next(vb)?;
    let (vtag, value, _) = next(v)?;
    if tag == 0xA8 {
        return Ok(Err(oid_text(name)));
    }
    if as_int(status) != 0 {
        return Ok(Err(format!("error-status {}", as_int(status))));
    }
    Ok(Ok(match vtag {
        0x04 => String::from_utf8_lossy(value).into_owned(),
        0x02 => as_int(value).to_string(),
        _ => format!("{value:02x?}"),
    }))
}

fn report_reason(oid: &str) -> String {
    match oid.trim_end_matches(".0").rsplit('.').next() {
        Some("1") => "unsupported security level".into(),
        Some("2") => "not in time window".into(),
        Some("3") => "unknown user name".into(),
        Some("4") => "unknown engine ID".into(),
        Some("5") => "wrong digest (auth passphrase)".into(),
        Some("6") => "decryption error (priv passphrase)".into(),
        _ => format!("report {oid}"),
    }
}

fn exchange(sock: &UdpSocket, msg: &[u8]) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; 65535];
    for _ in 0..2 {
        sock.send(msg)?;
        match sock.recv(&mut buf) {
            Ok(n) => return Ok(buf[..n].to_vec()),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("no answer (timeout)")
}

fn discover(sock: &UdpSocket) -> Result<Engine> {
    let usm = seq(&[octets(b""), int(0), int(0), octets(b""), octets(b""), octets(b"")]);
    let scoped = seq(&[octets(b""), octets(b""), tlv(0xA0, &[int(1), int(0), int(0), seq(&[])].concat())]);
    let answer = exchange(sock, &message(1, 0x04, usm, scoped))?;
    let (sec, _, _) = split(&answer)?;
    let (id, boots, time, _) = usm_fields(&sec)?;
    if id.is_empty() {
        bail!("the agent gave no engine ID");
    }
    Ok(Engine { id, boots, time })
}

/// GET one OID with authPriv SHA/AES128. Ok(value) or Err(reason).
pub fn get(host: &str, user: &str, auth: &str, privacy: &str, oid_text_: &str) -> Result<String> {
    let sock = UdpSocket::bind("0.0.0.0:0")?;
    sock.connect((host, 161))?;
    sock.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut engine = discover(&sock)?;
    let auth_key = localize(auth, &engine.id);
    let priv_key = localize(privacy, &engine.id);
    for attempt in 0..2 {
        let salt: [u8; 8] = rand::random();
        let scoped = seq(&[octets(&engine.id), octets(b""), pdu_get(2 + attempt, oid_text_, 0xA0)]);
        let mut iv = Vec::with_capacity(16);
        iv.extend_from_slice(&(engine.boots as u32).to_be_bytes());
        iv.extend_from_slice(&(engine.time as u32).to_be_bytes());
        iv.extend_from_slice(&salt);
        let mut enc = scoped.clone();
        Aes128CfbEnc::new_from_slices(&priv_key[..16], &iv).map_err(|e| anyhow!("{e}"))?.encrypt(&mut enc);
        let usm = seq(&[octets(&engine.id), int(engine.boots), int(engine.time), octets(user.as_bytes()), octets(&[0u8; 12]), octets(&salt)]);
        let mut msg = message(2 + attempt, 0x07, usm, octets(&enc));
        let marker = [&[0x04u8, 0x0c][..], &[0u8; 12]].concat();
        let pos = msg.windows(14).position(|w| w == marker.as_slice()).ok_or_else(|| anyhow!("auth placeholder not found"))? + 2;
        let mut mac = Hmac::<Sha1>::new_from_slice(&auth_key).map_err(|e| anyhow!("{e}"))?;
        mac.update(&msg);
        msg[pos..pos + 12].copy_from_slice(&mac.finalize().into_bytes()[..12]);
        let answer = exchange(&sock, &msg)?;
        let (sec, data, flags) = split(&answer)?;
        let (_, boots, time, privp) = usm_fields(&sec)?;
        let scoped_answer = if flags & 0x02 != 0 {
            let (_, encrypted, _) = next(&data)?;
            let mut iv = Vec::with_capacity(16);
            iv.extend_from_slice(&(boots as u32).to_be_bytes());
            iv.extend_from_slice(&(time as u32).to_be_bytes());
            iv.extend_from_slice(&privp);
            let mut plain = encrypted.to_vec();
            Aes128CfbDec::new_from_slices(&priv_key[..16], &iv).map_err(|e| anyhow!("{e}"))?.decrypt(&mut plain);
            plain
        } else {
            data
        };
        match read_pdu(&scoped_answer)? {
            Ok(v) => return Ok(v),
            Err(oid) if report_reason(&oid) == "not in time window" && attempt == 0 => {
                engine.boots = boots;
                engine.time = time;
            }
            Err(oid) => bail!("{}", if oid.starts_with("error") { oid } else { report_reason(&oid) }),
        }
    }
    bail!("not in time window")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rfc3414_sha_key_localization() {
        // RFC 3414 A.3.2: "maplesyrup", engine 000000000000000000000002
        let k = localize("maplesyrup", &hex::decode("000000000000000000000002").unwrap());
        assert_eq!(hex::encode(k), "6695febc9288e36282235fc7151f128497b38f3f");
    }
    #[test]
    fn ber_round_trip() {
        assert_eq!(oid("1.3.6.1.2.1.1.5.0"), vec![0x06, 0x08, 0x2b, 6, 1, 2, 1, 1, 5, 0]);
        assert_eq!(int(128), vec![0x02, 0x02, 0x00, 0x80]);
        assert_eq!(int(-1), vec![0x02, 0x01, 0xff]);
        assert_eq!(oid_text(&oid("1.3.6.1.6.3.15.1.1.5.0")[2..]), "1.3.6.1.6.3.15.1.1.5.0");
        assert_eq!(report_reason("1.3.6.1.6.3.15.1.1.5.0"), "wrong digest (auth passphrase)");
    }
}
