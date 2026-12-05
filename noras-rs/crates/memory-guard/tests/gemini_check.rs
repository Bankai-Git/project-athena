//! 2026-12-05 (user decisions Q1-Q5): when the word count says "off the topic", the guard asks Core
//! (which asks Gemini). Only `applied: true` lets it through; anything else is still a block.
use memory_guard::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

/// A one-shot fake Core: answers `reply` and sends back what it received (headers + body).
fn fake_core(reply: &'static str) -> (String, mpsc::Receiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (s, _) = l.accept().unwrap();
        let mut r = BufReader::new(s.try_clone().unwrap());
        let (mut head, mut len) = (String::new(), 0usize);
        loop {
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            if line.to_lowercase().starts_with("content-length:") {
                len = line[15..].trim().parse().unwrap();
            }
            head.push_str(&line);
            if line == "\r\n" { break; }
        }
        let mut body = vec![0; len];
        r.read_exact(&mut body).unwrap();
        let mut s = s;
        write!(s, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{}", reply.len(), reply).unwrap();
        tx.send(format!("{head}{}", String::from_utf8_lossy(&body))).unwrap();
    });
    (url, rx)
}

fn token_file(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("mg-token-{}-{name}", std::process::id()));
    std::fs::write(&p, "test-token\n").unwrap();
    p
}

#[test]
fn gemini_lets_it_through_only_when_core_says_applied() {
    let tf = token_file("a");
    let (url, got) = fake_core(r#"{"on_topic": true, "applied": true, "shadow": false, "reason": "explains VTP"}"#);
    let c = CoreCheck { url: url.clone(), token_file: tf.clone(), timeout_secs: 5 };
    assert!(c.lets_through("page", "run_x", "Configure VTP mode as transparent", "https://www.cisco.com/a.html", "Configuring VTP", "VTP text"));
    let req = got.recv().unwrap();
    assert!(req.starts_with("POST /internal/guard/topic-check"), "{req}");
    assert!(req.to_lowercase().contains("authorization: bearer test-token"), "the token, trimmed");
    assert!(req.contains(r#""kind":"page""#) && req.contains(r#""subject":"https://www.cisco.com/a.html""#) && req.contains(r#""session_id":"run_x""#));

    // shadow: Gemini says yes, but Core did not apply it -> still blocked
    let (url, _got) = fake_core(r#"{"on_topic": true, "applied": false, "shadow": true, "reason": "x"}"#);
    let c = CoreCheck { url, token_file: tf.clone(), timeout_secs: 5 };
    assert!(!c.lets_through("search", "run_x", "t", "vlan configuration catalyst 2960", "", ""));
    std::fs::remove_file(tf).ok();
}

#[test]
fn no_core_or_no_token_is_a_block() {
    let tf = token_file("b");
    // nothing listens on this port
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let c = CoreCheck { url: format!("http://127.0.0.1:{port}"), token_file: tf.clone(), timeout_secs: 2 };
    assert!(!c.lets_through("page", "s", "t", "u", "", ""));
    let c = CoreCheck { url: "http://127.0.0.1:9".into(), token_file: "/nonexistent/token".into(), timeout_secs: 2 };
    assert!(!c.lets_through("page", "s", "t", "u", "", ""), "no token file: no call, blocked");
    std::fs::remove_file(tf).ok();
}

#[test]
fn the_page_excerpt_is_the_text_after_url_and_title() {
    let read = pages_read(&[("web_extract".into(), r#"{"results":[{"url":"https://a.org/x","title":"Configuring VTP","content":"VTP body text"}]}"#.into())]);
    let page = read_page_text(&read, "https://a.org/x");
    assert_eq!(page_title_and_text(&page), ("Configuring VTP".to_string(), "VTP body text".to_string()));
}
