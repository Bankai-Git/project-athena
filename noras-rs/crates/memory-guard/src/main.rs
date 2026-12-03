//! Hermes pre_tool_call hook: stdin JSON in, block JSON (or nothing) out.
//! Diagnostics: `memory-guard --evidence <url> [focus]` and `memory-guard --link <url>`.
use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--evidence") && args.len() >= 3 {
        let focus = args.get(3).cloned().unwrap_or_default();
        match memory_guard::evidence_for(&args[2], memory_guard::EVIDENCE_CHARS, &focus) {
            Ok(text) => print!("{text}"),
            Err(e) => eprintln!("{e:?}"),
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--link") && args.len() >= 3 {
        match memory_guard::link_status(&args[2]) {
            Ok((ok, why)) => println!("{ok}\t{why}"),
            Err(e) => eprintln!("{e:?}"),
        }
        return;
    }
    let mut input = String::new();
    let out = match std::io::stdin().read_to_string(&mut input) {
        Ok(_) => memory_guard::run(&input),
        Err(_) => memory_guard::answer(memory_guard::Stop::Fail("OSError".into())),
    };
    if !out.is_empty() {
        println!("{out}");
    }
}
