#[path = "../src/verdict.rt"]
mod verdict;
#[path = "../src/policy.rt"]
mod policy;
#[path = "../src/instrument.rt"]
mod instrument;
#[path = "../src/mime.rt"]
mod mime;
use instrument::*;
use policy::{auto_ok, Class};

const INBOX: &str = "name: inbox\nversion: 1\ntitle: Mail\nabout: Newest mail in INBOX\nrun: ais mail\nrefresh: 60\nkey r: ais mail\nkey o: ais mail read {line:1}\n";

fn err(text: &str) -> String {
    parse(text).expect_err(text)
}

#[test]
fn parses_the_ruling_example() {
    let m = parse(INBOX).unwrap();
    assert_eq!(m.name, "inbox");
    assert_eq!(m.version, 1);
    assert_eq!(m.title, "Mail");
    assert_eq!(m.about, "Newest mail in INBOX");
    assert_eq!(m.run, vec!["ais mail".to_string()]);
    assert_eq!(m.refresh, 60);
    assert_eq!(m.keys, vec![('r', "ais mail".to_string()), ('o', "ais mail read {line:1}".to_string())]);
}

#[test]
fn defaults_comments_and_several_runs() {
    let m = parse("# a comment\n\nname: a-1\nversion: 1\ntitle: A\nrun: mem\nrun: uptime\n").unwrap();
    assert_eq!(m.refresh, 30); // the default
    assert_eq!(m.about, "");
    assert_eq!(m.run, vec!["mem".to_string(), "uptime".to_string()]);
    assert!(m.keys.is_empty());
    assert_eq!(parse("name: a\nversion: 1\ntitle: A\nrun: mem\nrefresh: 0\n").unwrap().refresh, 0);
    assert_eq!(parse("name: a\nversion: 1\ntitle: A\nrun: mem\nrefresh: 2\n").unwrap().refresh, 2);
}

#[test]
fn refuses_what_is_not_strict() {
    let base = "version: 1\ntitle: A\nrun: mem\n";
    // Size, control characters.
    let big = format!("name: a\n{base}about: {}\n", "x".repeat(MAX_TEXT));
    assert!(err(&big).contains("16 KiB"));
    assert!(err(&format!("name: a\n{base}about: a\tb\n")).contains("line 5"));
    assert!(err(&format!("name: a\r\n{base}")).contains("line 1"));
    assert!(err(&format!("name: a\n{base}about: \x1b[2J\n")).contains("control"));
    // Names.
    for bad in ["", "A", "a_b", "a b", "ä", &"a".repeat(33)] {
        assert!(err(&format!("name: {bad}\n{base}")).contains("line 1"), "{bad}");
    }
    assert!(parse(&format!("name: {}\n{base}", "a".repeat(32))).is_ok());
    // Unknown keys and lines name the line.
    assert_eq!(err(&format!("name: a\n{base}colour: red\n")), "line 5: unknown key `colour`");
    assert!(err(&format!("name: a\n{base}just words\n")).starts_with("line 5:"));
    assert!(err(&format!("name: a\n{base}key: mem\n")).starts_with("line 5:"));
    assert!(err(&format!("name: a\n{base}key ab: mem\n")).starts_with("line 5:"));
    assert!(err(&format!("name: a\n{base}key  : mem\n")).starts_with("line 5:"));
    // Twice, missing, bad numbers.
    assert!(err(&format!("name: a\nname: b\n{base}")).starts_with("line 2:"));
    assert!(err(&format!("name: a\n{base}key o: mem\nkey o: mem\n")).starts_with("line 6:"));
    assert!(err("version: 1\ntitle: A\nrun: mem\n").contains("name"));
    assert!(err("name: a\ntitle: A\nrun: mem\n").contains("version"));
    assert!(err("name: a\nversion: 1\nrun: mem\n").contains("title"));
    assert!(err("name: a\nversion: 1\ntitle: A\n").contains("run"));
    assert!(err("name: a\nversion: 2\ntitle: A\nrun: mem\n").starts_with("line 2:"));
    assert!(err(&format!("name: a\n{base}refresh: 1\n")).starts_with("line 5:"));
    assert!(err(&format!("name: a\n{base}refresh: soon\n")).starts_with("line 5:"));
    assert!(err(&format!("name: a\n{base}refresh: 86401\n")).starts_with("line 5:"));
    // Commands: at most 8; no shell syntax; {line:N} only in keys.
    let mut nine = format!("name: a\n{base}");
    for c in "abcdefgh".chars() { nine.push_str(&format!("key {c}: mem\n")); }
    assert!(err(&nine).contains("8 commands"));
    for bad in ["mem; reboot", "mem | x", "mem & x", "echo $HOME", "echo `id`", "", "echo {lines:1}", "echo {line:0}", "echo {line:x}", "echo {line:1"] {
        assert!(err(&format!("name: a\n{base}key o: {bad}\n")).starts_with("line 5:"), "{bad}");
    }
    assert!(err(&format!("name: a\n{base}run: echo {{line:1}}\n")).starts_with("line 5:"));
}

#[test]
fn fill_puts_in_a_word_and_refuses_injection() {
    assert_eq!(fill("ais mail read {line:1}", "  12  Dec 24  Tim  Hello").as_deref(), Some("ais mail read 12"));
    assert_eq!(fill("echo {line:2} {line:1}", "a b").as_deref(), Some("echo b a"));
    assert_eq!(fill("ais mail", "anything").as_deref(), Some("ais mail"));
    assert_eq!(fill("ais mail read {line:3}", "1 2"), None);
    assert_eq!(fill("ais mail read {line:1}", ""), None);
    for bad in ["a;b", "a|b", "a&b", "$x", "`id`"] {
        assert_eq!(fill("echo {line:1}", bad), None, "{bad}");
    }
    assert_eq!(fill("echo {line:1", "a"), None);
}

#[test]
fn auto_refresh_is_for_observe_only() {
    assert!(auto_ok(Class::Observe));
    for c in [Class::Reversible, Class::Overwrite, Class::Irreversible, Class::Unissued, Class::Unknown] {
        assert!(!auto_ok(c));
    }
}

#[test]
fn every_builtin_parses_and_refreshes_only_what_reads() {
    let no = |_: &str| false;
    let names: Vec<&str> = BUILTIN.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, ["system", "explorer", "data", "mail", "events", "assignments"]);
    for (name, text) in BUILTIN {
        let m = parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(&m.name, name);
        // What refreshes on its own, and every key action, runs without asking: Observe and quiet.
        for r in m.run.iter().filter(|_| m.refresh > 0) {
            let w: Vec<&str> = r.split_whitespace().collect();
            assert!(auto_ok(policy::classify(&w, no, no)) && quiet(&w), "{name}: {r}");
        }
        for (_, k) in &m.keys {
            let f = fill(k, "1 x").unwrap();
            let w: Vec<&str> = f.split_whitespace().collect();
            assert!(auto_ok(policy::classify(&w, no, no)) && quiet(&w), "{name}: {k}");
        }
    }
    // assignments lists missions, which policy classes Reversible: it asks on r, never refreshes alone.
    let a = parse(BUILTIN.iter().find(|(n, _)| *n == "assignments").unwrap().1).unwrap();
    assert_eq!((a.refresh, policy::classify(&["ais", "mission", "list"], no, no)), (0, Class::Reversible));
    let r = |n: &str| parse(BUILTIN.iter().find(|(m, _)| *m == n).unwrap().1).unwrap().refresh;
    assert_eq!((r("system"), r("explorer"), r("data"), r("mail"), r("events"), r("assignments")), (5, 0, 0, 0, 10, 0));
}

#[test]
fn quiet_is_a_short_list_of_commands_that_change_nothing() {
    for w in [&["mem"][..], &["ls", "-1", "/vault"], &["ais", "net", "status"], &["ais", "mail", "read", "3"], &["ais", "sources", "show", "x"]] {
        assert!(quiet(w), "{w:?}");
    }
    for w in [&["cd", "/"][..], &["touch", "a"], &["echo", "x"], &["ais", "net"], &["ais", "net", "up"], &["ais"], &[], &["memo"], &["ais", "mailx"]] {
        assert!(!quiet(w), "{w:?}");
    }
}

#[test]
fn titles_are_short_and_nothing_hidden_is_let_in() {
    let base = "name: a\nversion: 1\nrun: mem\n";
    assert!(parse(&format!("{base}title: {}\n", "t".repeat(64))).is_ok());
    assert!(err(&format!("{base}title: {}\n", "t".repeat(65))).starts_with("line 4:"));
    assert!(parse(&format!("{base}title: T\nabout: {}\n", "ä".repeat(200))).is_ok());
    assert!(err(&format!("{base}title: T\nabout: {}\n", "a".repeat(201))).starts_with("line 5:"));
    // Exactly the characters mime::shown hides are refused.
    for c in (0u32..0x11_0000).filter_map(char::from_u32) {
        if c == '\n' || c == '?' { continue; }
        let hides = mime::shown(&c.to_string()) == "?";
        assert_eq!(parse(&format!("{base}title: x{c}y\n")).is_err(), hides, "U+{:04X}", c as u32);
    }
}
