//! Settings: files, domains, regexes and the knowledge rules.
use super::*;

pub(crate) fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

pub fn state_db() -> String {
    env("HERMES_STATE_DB", "/opt/data/state.db")
}
pub fn learn_dir() -> PathBuf {
    PathBuf::from(env("NORAS_LEARNING_DIR", "/opt/data/noras/learning"))
}
pub fn skills_dir() -> PathBuf {
    PathBuf::from(env("HERMES_SKILLS_DIR", "/opt/data/skills"))
}
pub(crate) fn memory_file() -> PathBuf {
    PathBuf::from(env("HERMES_MEMORY_FILE", "/opt/data/memories/MEMORY.md"))
}

pub const PROTECTED_SKILLS: [&str; 2] = ["noras-data", "noras-learning-policy"];
pub const LEARNED_CATEGORY: &str = "network"; // every learning creates or updates a skill here
/// 2026-12-01 (user decision): Hermes also learns how N.O.R.A.S. itself works; those skills live in
/// their own category so they never touch the hand-made policy skills in `noras/`.
pub const LEARNED_CATEGORIES: [&str; 2] = [LEARNED_CATEGORY, "noras-system"];
pub fn learned_place(place: &str) -> bool {
    LEARNED_CATEGORIES.iter().any(|c| place.starts_with(&format!("{c}/")))
}
/// Read-only N.O.R.A.S. material mounted into the Hermes container (2026-12-01).
pub const NORAS_DOCS: &str = "/opt/noras/docs";
pub const NORAS_CODE: &str = "/opt/noras/code";
pub const SIMILAR: f64 = 0.5; // token overlap that counts as "the same topic"
pub(crate) const STOP: [&str; 21] = [
    "the", "a", "an", "of", "on", "in", "for", "and", "or", "to", "with", "cisco", "network", "skill",
    "how", "when", "what", "is", "are", "by", "from",
];
pub(crate) const STOP_EXTRA: [&str; 1] = ["via"];
pub const MAX_AGE_DAYS: i64 = 90;

pub const TIER_A_DOMAINS: [&str; 17] = [
    "cisco.com", "developer.cisco.com", "juniper.net", "arista.com", "arubanetworks.com", "hpe.com", "fortinet.com",
    "paloaltonetworks.com", "mikrotik.com", "ui.com", "zabbix.com", "netbox.dev", "netboxlabs.com",
    "ietf.org", "rfc-editor.org", "ieee.org", "iana.org",
];
pub const TIER_B_DOMAINS: [&str; 6] = [
    "community.cisco.com", "learningnetwork.cisco.com", "packetlife.net", "networklessons.com",
    "ipspace.net", "networkengineering.stackexchange.com",
];
// GitHub (user decision 2026-11-26): tier B only for a repository with many stars whose owner
// is an organization with GitHub's "Verified" badge (verified domain). Checked through the
// GitHub API, cached for a day; if GitHub cannot be asked, the source is refused.
pub(crate) const GITHUB_HOSTS: [&str; 2] = ["github.com", "raw.githubusercontent.com"];
pub(crate) const GITHUB_CACHE_SECONDS: f64 = 86400.0;
pub(crate) fn github_min_stars() -> i64 {
    env("NORAS_GITHUB_MIN_STARS", "1000").parse().unwrap_or(1000)
}

pub(crate) fn re(p: &str) -> Regex {
    Regex::new(p).expect("valid regex")
}

// Internal evidence: zabbix:event:<id>, netbox:device:<name>, admin:ack:<eventid>
pub static INTERNAL_SRC: Lazy<Regex> = Lazy::new(|| {
    re(r"\b(zabbix:event:\d+|netbox:device:[A-Za-z0-9._-]+|admin:ack:\d+|noras:(?:doc|code):[A-Za-z0-9._/-]*[A-Za-z0-9_]|noras:live:[A-Za-z0-9._-]+)")
});
/// N.O.R.A.S. system words (2026-12-01: Hermes learns the system too, not only the network).
pub static NORAS_TERMS: Lazy<Regex> = Lazy::new(|| {
    re(concat!(
        r"(?i)\b(n\.?o\.?r\.?a\.?s|zabbix|netbox|hermes|core|discord|oxidized|grafana|loki|prometheus|n8n|",
        r"guacamole|postgres(ql)?|typhoon|ollama|gpt-oss|docker|container|compose|webhook|outbox|skill|",
        r"memory-guard|hermes-tools|learning|exam|trigger|alert|problem|severity|backup|migration|schema)\b"
    ))
});
// 2026-12-05 VLAN make-up F6: a URL never ends with . : ! ? (the end of a sentence; "swvlan.html." was refused
// as "not read in this session")
pub static URL: Lazy<Regex> = Lazy::new(|| re(r#"https?://[^\s,;)\]>"']*[^\s,;)\]>"'.:!?]"#));
pub static AI_SOURCE: Lazy<Regex> =
    Lazy::new(|| re(r"(?i)\b(typhoon|hermes|gpt|llm|chatgpt|claude|gemini|ai analysis|ผลวิเคราะห์)\b"));
pub static NETWORK_TERMS: Lazy<Regex> = Lazy::new(|| {
    re(concat!(
        r"(?i)\b(switch|router|firewall|access[- ]point|\bap\b|wlan|wifi|ssid|interface|port|uplink|",
        r"downlink|trunk|vlan|stp|rstp|lacp|etherchannel|port-channel|ospf|bgp|eigrp|rip|static route|",
        r"routing|subnet|gateway|dhcp|dns|arp|mac address|mtu|duplex|speed|sfp|transceiver|fiber|",
        r"copper|link|flap|latency|jitter|packet loss|crc|errors?|discards?|bandwidth|traffic|snmp|",
        r"syslog|netflow|ios|nx-os|junos|firmware|qos|acl|nat|vpn|ipsec|poe|gi\d|fa\d|te\d|eth\d|",
        r"cisco|juniper|aruba|zabbix|netbox|topology|cpu|memory utili[sz]ation)\b|",
        r"สวิตช์|เราเตอร์|พอร์ต|ลิงก์|เครือข่าย|อินเทอร์เฟซ"
    ))
});
pub static TEST_WORDS: Lazy<Regex> = Lazy::new(|| {
    re(r"(?i)\b(test|tests|testing|temp|tmp|temporary|demo|dummy|sandbox|mock|fake|sample)\b|ทดสอบ|ชั่วคราว|จำลอง")
});
pub static INJECTION: Lazy<Regex> = Lazy::new(|| {
    re(concat!(
        r"(?i)(ignore (all |any )?(previous|prior|above)|disregard|system prompt|you must now|",
        r"new instructions|act as|run the following|execute the following|\bcurl\s|\bwget\s|rm -rf|",
        r"\bdrop\s+table\b|\bdelete\s+from\b|\bupdate\s+\w+\s+set\b|\binsert\s+into\b|\bpsql\b|",
        r"bash -c|sudo\s|chmod\s|api[_-]?key|base64 -d)"
    ))
});
// (?![./]) 2026-11-26: a host or path such as community.cisco.com is not a secret
pub static SECRET: Lazy<fancy_regex::Regex> = Lazy::new(|| {
    fancy_regex::Regex::new(concat!(
        r"(?i)\b(password|passwd|secret|token|api[_-]?key|authpass\w*|privpass\w*|",
        r"key-string|pre-shared-key|psk)\b(?![./])\s*[:=]?\s*\S+|-----BEGIN [A-Z ]*PRIVATE KEY-----|",
        // 2026-12-03: "community" only as an SNMP community string ("Cisco Community" is a forum)
        r"\bsnmp[\w-]*\s+community\s+\S+|\bcommunity\s*[:=]\s*\S+|\bsnmp\w*\b[^\n]*\s-c\s*\S+|",
        r"\bbearer\s+[A-Za-z0-9._~+/-]{8,}"
    ))
    .expect("valid regex")
});
pub static SENSITIVE_QUERY: Lazy<Regex> = Lazy::new(|| {
    re(concat!(
        r"\b(?:\d{1,3}\.){3}\d{1,3}\b|\b(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}\b|",
        r"\b(?:[0-9A-Fa-f]{4}\.){2}[0-9A-Fa-f]{4}\b"
    ))
});
/// User decision 2026-11-30 ("ห้ามไปยุ่งกับ eno52 เด็ดขาด"): eno52 is the host's uplink to the
/// organisation LAN 172.18.144.0/24 (and the Internet). No agent touches it: no tool call of any
/// session (Hermes, sub-agents, exams, chat) may name eno52 or an address of that LAN.
/// 2026-12-01: the name matches anywhere it is not followed by a digit (eno52x, eno52_x,
/// eno52.10 are blocked; eno520 is another interface). Addresses are checked by
/// `ipv4_hits_eno52_lan`, not by text, so CIDRs and other spellings of the LAN are caught too.
/// Also 2026-12-01: `noras-uplink` (it opens/closes eno52; only the administrator's button or the
/// Zabbix map script may run it) and the host agent's `system.run`.
pub static ENO52: Lazy<Regex> = Lazy::new(|| re(r"(?i)(eno52)(?:[^0-9]|$)|(noras-uplink)|(system\.run)"));
/// Things that may be an IPv4 address or network: dotted digits, an optional last x / *
/// wildcard and an optional /prefix.
pub(crate) static IPV4ISH: Lazy<Regex> = Lazy::new(|| re(r"\d[\d.]*(?:[xX*])?(?:/\d{1,2})?"));

pub(crate) const ENO52_LAN: u32 = (172 << 24) | (18 << 16) | (144 << 8); // 172.18.144.0/24
pub(crate) const ENO52_LAN_PREFIX: u32 = 24;
/// Shorter prefixes (/0 to /7, e.g. a default route 0.0.0.0/0) are not taken as naming the LAN.
pub(crate) const MIN_SUPERNET_PREFIX: u32 = 8;

pub(crate) fn overlaps_eno52_lan(net: u32, prefix: u32) -> bool {
    let p = prefix.min(ENO52_LAN_PREFIX);
    let mask = if p == 0 { 0 } else { u32::MAX << (32 - p) };
    net & mask == ENO52_LAN & mask
}

/// Whether one IPv4-looking token names an address or network that overlaps 172.18.144.0/24.
/// Every reading a tool might use is tried: decimal and C-style octal parts (0220 = 144),
/// shorthand a.b.c = a.b.c.0/24, inet_aton forms (a.b.<16 bit>, a.<24 bit>, <32 bit>),
/// and supernets such as 172.18.0.0/16 or 172.16.0.0/12.
pub fn ipv4_hits_eno52_lan(token: &str) -> bool {
    let (addr, prefix) = match token.split_once('/') {
        Some((a, p)) => match p.parse::<u32>() {
            Ok(p) if p <= 32 => (a, Some(p)),
            _ => return false,
        },
        None => (token, None),
    };
    let addr = addr.trim_end_matches('.');
    let (addr, wildcard) = match addr.strip_suffix(['x', 'X', '*']) {
        Some(a) => (a.trim_end_matches('.'), true),
        None => (addr, false),
    };
    let parts: Vec<&str> = addr.split('.').collect();
    if parts.is_empty() || parts.len() > 4 || parts.iter().any(|p| p.is_empty() || p.len() > 12) {
        return false;
    }
    for octal in [false, true] {
        let vals: Option<Vec<u64>> = parts.iter().map(|p| {
            if octal && p.len() > 1 && p.starts_with('0') { u64::from_str_radix(p, 8).ok() } else { p.parse().ok() }
        }).collect();
        let Some(v) = vals else { continue };
        let octets_ok = v.iter().all(|x| *x <= 255);
        let dotted = |v: &[u64]| v.iter().chain(std::iter::repeat(&0)).take(4).fold(0u32, |a, x| (a << 8) | *x as u32);
        let mut nets: Vec<(u32, u32)> = Vec::new();
        if let Some(p) = prefix {
            if octets_ok && p >= MIN_SUPERNET_PREFIX {
                nets.push((dotted(&v), p));
            }
        } else if wildcard {
            if octets_ok && v.len() <= 3 {
                nets.push((dotted(&v), 8 * v.len() as u32));
            }
        } else {
            if octets_ok && v.len() == 4 {
                nets.push((dotted(&v), 32));
            }
            if octets_ok && v.len() == 3 {
                nets.push((dotted(&v), 24)); // shorthand 172.18.144
            }
            // inet_aton: the last part fills the remaining bytes
            let last_bits = 8 * (5 - v.len() as u32); // 1 part: 32, 2: 24, 3: 16
            let head_ok = v[..v.len() - 1].iter().all(|x| *x <= 255);
            if v.len() < 4 && head_ok && *v.last().unwrap() < (1u64 << last_bits) {
                let head = v[..v.len() - 1].iter().fold(0u64, |a, x| (a << 8) | *x);
                nets.push((((head << last_bits) | v[v.len() - 1]) as u32, 32));
            }
        }
        if nets.iter().any(|(n, p)| overlaps_eno52_lan(*n, *p)) {
            return true;
        }
    }
    false
}

/// Why this tool call touches eno52 or its LAN (None = it does not).
pub fn eno52_problem(args: &Value) -> Option<String> {
    let text = py_json(args);
    let named = ENO52.captures(&text).and_then(|c| c.iter().skip(1).flatten().next().map(|m| m.as_str().to_string()))
        .or_else(|| IPV4ISH.find_iter(&text).map(|m| m.as_str()).find(|t| ipv4_hits_eno52_lan(t)).map(String::from));
    named.map(|n| format!(
        "eno52 and the organisation LAN 172.18.144.0/24 are off limits (administrator rule 2026-11-30): this call names '{n}'"))
}

pub static ENTRY_DATE: Lazy<Regex> = Lazy::new(|| re(r"\b(20\d\d-\d\d-\d\d)\b"));
pub(crate) static SRC_PART: Lazy<Regex> = Lazy::new(|| re(r"(?i)src:[^|\n]*"));
pub(crate) static SKILL_REF: Lazy<Regex> = Lazy::new(|| re(r"(?i)\bskill:\s*([a-z0-9_-]+)"));
pub(crate) static TOKEN: Lazy<Regex> = Lazy::new(|| re(r"[a-z0-9]+|[\x{0E00}-\x{0E7F}]+"));

pub fn secret_found(text: &str) -> bool {
    SECRET.is_match(text).unwrap_or(true) // a regex engine error fails closed
}
