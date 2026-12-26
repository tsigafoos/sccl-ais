#[path = "../src/zones.rt"]
mod zones;
#[path = "../src/provider.rt"]
mod provider;
#[path = "../src/setup.rt"]
mod setup;
#[path = "../src/wizard.rt"]
mod wizard;
use std::io::Cursor;

fn no_echo(_: bool) {}

fn run(script: &str) -> (Option<std::collections::BTreeMap<String, String>>, String) {
    let mut input = Cursor::new(script.as_bytes().to_vec());
    let mut out = Vec::new();
    let r = {
        let mut io = wizard::Io { input: &mut input, out: &mut out, echo: no_echo, type_ms: 0, seed: 3, skip: &[], key_file: false };
        wizard::run(&mut io, 1_766_239_200) // 2025-12-20 14:00 UTC
    };
    (r, String::from_utf8(out).unwrap())
}

// 01, 02 enter; 03 name; 04 code x2; 04b vault (Enter = seal-all); 05 sphere, region 1 (Americas), zone 1 (Pacific); 06 agent; 07 enter;
// 08 provider 2 (Ollama), model 1, endpoint default; 09 three choices; 10, 11 enter; 12 choice + enter.
const HAPPY: &str = "\n\nSmith\nhunter2hunter2\nhunter2hunter2\n\nGliff\n1\n1\nNightjar\n\n2\n1\n\n2\n2\n1\n\n\n\n\n";

#[test]
fn happy_path_collects_everything() {
    let (r, out) = run(HAPPY);
    let a = r.expect("wizard finished");
    assert_eq!(a["controller"], "Smith");
    assert_eq!(a["code"], "hunter2hunter2");
    assert_eq!(a["sphere"], "Gliff");
    assert_eq!(a["timezone"], "pacific");
    assert!(!a.contains_key("utc_offset"));
    assert_eq!(a["agent"], "Nightjar");
    assert_eq!(a["provider"], "ollama");
    assert_eq!(a["model"], "llama3.1:8b");
    assert_eq!(a["endpoint"], ""); // Ollama: address later (ais link setup)
    assert_eq!(a["hq"], "terminal");
    assert!(out.contains("Agent: Good morning, Control.")); // 14:00 UTC, PST (-8) = 06:00
    assert!(out.contains("Welcome to Agent in Shell."));
}

#[test]
fn short_or_mismatched_code_is_asked_again() {
    let script = HAPPY.replacen("hunter2hunter2\nhunter2hunter2\n", "short\nshort\nhunter2hunter2\nnope0000\nhunter2hunter2\nhunter2hunter2\n", 1);
    let (r, out) = run(&script);
    assert!(out.contains("at least 8 characters"));
    assert!(out.contains("do not match"));
    assert_eq!(r.unwrap()["code"], "hunter2hunter2");
}

#[test]
fn locked_layout_is_refused() {
    let script = HAPPY.replacen("\n\n\n\n\n", "\n\n2\n\n\n", 1); // 10, 11 enter; 12: pick 2, then skip
    let script = script; // keeps the replacement readable
    let (r, out) = run(&script);
    assert!(out.contains("future deployment"));
    assert_eq!(r.unwrap()["hq"], "terminal");
}

#[test]
fn back_returns_to_previous_screen() {
    let script = HAPPY.replacen("Smith\n", "Smith\nback\n", 1); // back from 04 to 03
    let script = script.replacen("Smith\nback\n", "Smith\nback\nJones\n", 1);
    let (r, _) = run(&script);
    assert_eq!(r.unwrap()["controller"], "Jones");
}

#[test]
fn agent_can_choose() {
    let (r, _) = run(&HAPPY.replacen("Nightjar", "?", 1));
    assert_eq!(r.unwrap()["agent"], wizard::CODENAMES[3]);
}

#[test]
fn eof_gives_none() {
    assert!(run("\n\nSmith\n").0.is_none());
}

#[test]
fn orders_reflect_choices() {
    let a = run(HAPPY).0.unwrap();
    let md = wizard::orders_md(&a);
    assert!(md.contains("Act, then report what you did."));
    assert!(md.contains("## Standard Operating Procedures"));
    assert!(md.contains("Agent Nightjar"));
}

#[test]
fn hours() {
    assert_eq!(wizard::local_hour(0, "-8"), 16);
    assert_eq!(wizard::part_of_day(16), "afternoon");
    assert_eq!(wizard::part_of_day(20), "evening");
    assert_eq!(wizard::local_hour(3600 * 5, "bad"), 5);
}

#[test]
fn wrap_keeps_width() {
    for l in wizard::wrap(wizard::SCREENS[1].body[0], 76) { assert!(l.chars().count() <= 76); }
}

#[test]
fn other_zone_takes_typed_offset() {
    let (r, out) = run(&HAPPY.replacen("Gliff\n1\n1\n", "Gliff\n4\n2\n+20\n-8\n", 1));
    let a = r.unwrap();
    assert_eq!(a["timezone"], "other");
    assert_eq!(a["utc_offset"], "-8");
    assert!(out.contains("whole number"));
}

#[test]
fn picks_by_number_and_random() {
    let (r, _) = run(&HAPPY.replacen("Gliff\n", "2\n", 1).replacen("Nightjar", "?", 1));
    let a = r.unwrap();
    assert_eq!(a["sphere"], "Whitehall");
    assert_eq!(a["agent"], wizard::CODENAMES[3]);
}

#[test]
fn none_provider_skips_model_and_endpoint() {
    let (r, _) = run(&HAPPY.replacen("\n2\n1\n\n2\n2\n1\n", "\n7\n2\n2\n1\n", 1));
    let a = r.unwrap();
    assert_eq!(a["provider"], "none");
    assert_eq!(a["model"], "");
    assert_eq!(a["endpoint"], "");
}

#[test]
fn local_hour_uses_named_zone() {
    let mut a = std::collections::BTreeMap::new();
    a.insert("timezone".to_string(), "pacific".to_string());
    // 2026-07-01 13:00 UTC is 06:00 PDT.
    let t = (zones::days_from_civil(2026, 7, 1) * 86400 + 13 * 3600) as u64;
    assert_eq!(wizard::local_hour_for(t, &a), 6);
}

#[test]
fn vault_screen_defaults_to_seal_all_and_can_be_skipped() {
    let (a, out) = run(HAPPY);
    let a = a.unwrap();
    assert_eq!(a["vault"], "seal-all");
    assert!(out.contains("04b / Secure the Vault"));
    let mut input = Cursor::new(HAPPY.replacen("hunter2hunter2\n\nGliff", "hunter2hunter2\nGliff", 1).into_bytes());
    let mut out = Vec::new();
    let r = {
        let mut io = wizard::Io { input: &mut input, out: &mut out, echo: no_echo, type_ms: 0, seed: 3, skip: &["04b"], key_file: false };
        wizard::run(&mut io, 1_766_239_200)
    };
    let r = r.unwrap();
    assert!(!r.contains_key("vault"));
    assert_eq!(r["sphere"], "Gliff");
}

// 08: provider 1 (Anthropic), model 2, a key, endpoint default.
fn anthropic(key_lines: &str) -> String {
    HAPPY.replacen("\n2\n1\n\n2\n2\n1\n", &format!("\n1\n2\n{key_lines}\n2\n2\n1\n"), 1)
}

#[test]
fn anthropic_takes_a_hidden_key() {
    let (r, out) = run(&anthropic("not-a-key\nsk-ant-api03-abcdefghijklmnop\n"));
    let a = r.unwrap();
    assert_eq!(a["provider"], "anthropic");
    assert_eq!(a["model"], "claude-sonnet-5-5");
    assert_eq!(a["api_key"], "sk-ant-api03-abcdefghijklmnop");
    assert_eq!(a["endpoint"], "https://api.anthropic.com");
    assert!(out.contains("does not look like a key for Anthropic (Claude)"));
    assert!(!out.contains("sk-ant-api03-abcdefghijklmnop")); // never echoed
}

#[test]
fn anthropic_key_can_wait() {
    let (r, _) = run(&anthropic("\n"));
    let a = r.unwrap();
    assert_eq!(a["provider"], "anthropic");
    assert!(!a.contains_key("api_key"));
}

#[test]
fn key_file_skips_the_key_prompt() {
    let script = anthropic(""); // no key line: provider, model, endpoint
    let mut input = Cursor::new(script.as_bytes().to_vec());
    let mut out = Vec::new();
    let r = {
        let mut io = wizard::Io { input: &mut input, out: &mut out, echo: no_echo, type_ms: 0, seed: 3, skip: &[], key_file: true };
        wizard::run(&mut io, 1_766_239_200)
    };
    let a = r.unwrap();
    assert_eq!(a["provider"], "anthropic");
    assert!(!a.contains_key("api_key"));
    assert!(String::from_utf8(out).unwrap().contains("found ais-key.txt"));
}

#[test]
fn standing_orders_reruns_screen_09() {
    let mut input = Cursor::new(b"3\n3\n2\n".to_vec());
    let mut out = Vec::new();
    let a = {
        let mut io = wizard::Io { input: &mut input, out: &mut out, echo: no_echo, type_ms: 0, seed: 3, skip: &[], key_file: false };
        wizard::standing_orders(&mut io).expect("answers")
    };
    assert_eq!(a["autonomy"], "discretion");
    assert_eq!(a["tone"], "terse");
    assert_eq!(a["escalation"], "irreversible");
    assert_eq!(a.len(), 3);
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("09 / Standing Orders"));
    assert!(out.contains("Full discretion"));
    // Input ending early gives nothing.
    let mut input = Cursor::new(b"1\n".to_vec());
    let mut out = Vec::new();
    let mut io = wizard::Io { input: &mut input, out: &mut out, echo: no_echo, type_ms: 0, seed: 3, skip: &[], key_file: false };
    assert!(wizard::standing_orders(&mut io).is_none());
}

#[test]
fn orders_summary_names_the_choices() {
    let mut c = std::collections::BTreeMap::new();
    c.insert("autonomy".to_string(), "report".to_string());
    c.insert("tone".to_string(), "wit".to_string());
    let s = wizard::orders_summary(&c);
    assert!(s.contains("Autonomy: Act and report (report)"));
    assert!(s.contains("Communication style: Dry wit (wit)"));
    assert!(s.contains("Escalation: (not set)"));
}

#[test]
fn theme_is_asked_first_and_enter_keeps_teal() {
    let (r, out) = run(HAPPY);
    assert_eq!(r.unwrap()["theme"], "teal");
    let theme = out.find("Theme (Enter = 1)").expect("theme asked");
    assert!(theme < out.find("02 / The Controller").unwrap());
    let ids: Vec<&str> = wizard::SCREENS[0].fields.iter().filter_map(|f| match f {
        wizard::Field::Choice { key: "theme", options, .. } => Some(options.iter().map(|o| o.0).collect::<Vec<_>>()),
        _ => None,
    }).next().unwrap();
    assert_eq!(ids, ["teal", "amber", "mono"]);
}

#[test]
fn theme_can_be_chosen() {
    let (r, _) = run(&format!("2{HAPPY}"));
    assert_eq!(r.unwrap()["theme"], "amber");
    let (r, out) = run(&format!("7\n3{HAPPY}"));
    assert!(out.contains("Choose 1 to 3."));
    assert_eq!(r.unwrap()["theme"], "mono");
}
