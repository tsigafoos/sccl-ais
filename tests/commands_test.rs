// main.rt and ais.rt need the device (vault, network), so this reads their source: the commands
// the dispatch really runs must all be in SCHEMA, ais::SUBCOMMANDS and the help text.
use std::collections::BTreeSet;

const MAIN: &str = include_str!("../src/main.rt");
const AIS: &str = include_str!("../src/ais.rt");

/// The text from the line starting with `start` up to the next line starting with `end`.
fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let i = src.find(start).unwrap_or_else(|| panic!("{start} not found"));
    let j = i + src[i..].find(end).unwrap_or_else(|| panic!("{end} not found"));
    &src[i..j]
}

/// Each "quoted" string in `s`.
fn quoted(s: &str) -> Vec<&str> {
    s.split('"').skip(1).step_by(2).collect()
}

/// Match-arm names: quoted words on lines that begin with `"` or `| "`, before `=>` or ` if `.
fn arms(body: &str) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    for l in body.lines().map(|l| l.trim_start()) {
        if !(l.starts_with('"') || l.starts_with("| \"")) { continue; }
        let head = l.split("=>").next().unwrap().split(" if ").next().unwrap();
        out.extend(quoted(head));
    }
    out
}

fn words(text: &str) -> BTreeSet<&str> {
    text.split(|c: char| !(c.is_ascii_lowercase() || c == '-')).filter(|w| !w.is_empty()).collect()
}

fn subcommands() -> BTreeSet<&'static str> {
    quoted(between(AIS, "pub const SUBCOMMANDS", "];")).into_iter().collect()
}

fn schema() -> Vec<Vec<&'static str>> {
    let body = between(MAIN, "const SCHEMA", "];");
    // One entry per "(" at line start: name, usage, output, effects.
    body.split("\n    (").skip(1).map(quoted).collect()
}

fn run_body() -> &'static str { between(MAIN, "fn run(", "\nfn main(") }

#[test]
fn ais_subcommands_match_dispatch() {
    let mut dispatched = arms(between(AIS, "pub fn command(", "\n}\n"));
    // main.rt runs `ais act` and `ais ask` itself, before ais::command.
    for l in run_body().lines().filter(|l| l.contains("\"ais\" if args.first() == Some(&\"")) {
        dispatched.insert(l.split("Some(&\"").nth(1).unwrap().split('"').next().unwrap());
    }
    assert_eq!(subcommands(), dispatched);
}

#[test]
fn schema_covers_every_builtin() {
    let names: BTreeSet<&str> = schema().iter().map(|e| e[0]).collect();
    let subs = subcommands();
    for a in arms(run_body()) {
        assert!(names.contains(a) || subs.contains(a), "builtin {a} is not in SCHEMA");
    }
    let ais = schema().into_iter().find(|e| e[0] == "ais").unwrap();
    let usage = words(ais[1]);
    for s in &subs { assert!(usage.contains(s), "ais {s} is not in SCHEMA's ais usage"); }
    let net = between(AIS, "fn net_cmd(", "\n}\n");
    for n in ["status", "up", "time", "resolve", "get", "scan", "join", "forget", "tailscale"] {
        assert!(net.contains(&format!("Some(\"{n}\")")) && usage.contains(n), "ais net {n}");
    }
}

#[test]
fn help_lists_every_command() {
    let help = between(run_body(), "\"help\" => {", "Ok(())");
    let shown = words(help);
    for e in schema() {
        if e[0].starts_with('(') { continue; }
        assert!(shown.contains(e[0]), "help is missing {}", e[0]);
    }
    for s in subcommands() { assert!(shown.contains(s), "help is missing ais {s}"); }
    assert!(help.contains("get URL"));
}

#[test]
fn agent_cannot_edit() {
    // The Agent can't type: both of its ways to act refuse `edit` before running anything.
    for f in ["fn act(", "fn agent_act("] {
        let body = between(MAIN, f, "\n}\n");
        let refuse = body.find("if interactive(words)").unwrap_or_else(|| panic!("{f} does not refuse edit"));
        assert!(refuse < body.find("run(sh, words)").unwrap(), "{f} refuses edit too late");
    }
    let list = between(MAIN, "fn interactive(", "\n}\n");
    assert!(list.contains("Some(&\"edit\")") && list.contains("Some(&\"station\")"));
}

#[test]
fn agent_can_fetch() {
    assert!(between(MAIN, "const AGENT_COMMANDS", "\";").contains("ais net get URL"));
}
