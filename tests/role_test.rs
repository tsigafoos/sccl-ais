#[path = "../src/verdict.rt"]
mod verdict;
#[path = "../src/policy.rt"]
mod policy;
#[path = "../src/role.rt"]
mod role;
use policy::{Class, Disposition};
use role::*;

const RULING: &str = "name: accountant
version: 1
title: Accountant
purpose: Books, invoices and reconciliations for the business
skills: bookkeeping, csv-cleanup
procedure: Always run ais diff before replacing a ledger file.
procedure: Never send mail outside @2gooddogs.com without asking.
max: reversible
paths: /vault/books, /vault/data
mail-to: @2gooddogs.com
exit: the reconciliation for the month is saved
";

const CLASSES: [Class; 6] = [Class::Observe, Class::Reversible, Class::Overwrite, Class::Irreversible, Class::Unissued, Class::Unknown];
const DECISIONS: [Disposition; 6] = [
    Disposition::Proceed, Disposition::Investigate, Disposition::Reconsider,
    Disposition::Requisition, Disposition::Escalate, Disposition::StandDown,
];

fn rank(d: Disposition) -> u8 {
    match d {
        Disposition::Proceed => 0,
        Disposition::Escalate => 1,
        Disposition::Investigate => 2,
        Disposition::Reconsider => 3,
        Disposition::Requisition => 4,
        Disposition::StandDown => 5,
    }
}

fn err(text: &str) -> String {
    parse(text).unwrap_err()
}

fn ruling() -> Role {
    parse(RULING).unwrap()
}

#[test]
fn parses_the_ruling_example() {
    let r = ruling();
    assert_eq!(r.name, "accountant");
    assert_eq!(r.title, "Accountant");
    assert_eq!(r.purpose, "Books, invoices and reconciliations for the business");
    assert_eq!(r.skills, vec!["bookkeeping", "csv-cleanup"]);
    assert_eq!(r.procedures.len(), 2);
    assert_eq!(r.procedures[1], "Never send mail outside @2gooddogs.com without asking.");
    assert_eq!(r.max, Class::Reversible);
    assert_eq!(r.paths, vec!["/vault/books", "/vault/data"]);
    assert_eq!(r.mail_to, vec!["@2gooddogs.com"]);
    assert_eq!(r.exit, "the reconciliation for the month is saved");
}

#[test]
fn defaults() {
    let r = parse("name: a\nversion: 1\ntitle: A\npurpose: p\n").unwrap();
    assert_eq!(r.max, Class::Observe);
    assert!(r.skills.is_empty() && r.paths.is_empty() && r.mail_to.is_empty() && r.procedures.is_empty());
    assert_eq!(r.exit, "");
    // `#` lines and blank lines are skipped; a trailing slash on a path is dropped.
    let r = parse("# mine\n\nname: a\nversion: 1\ntitle: A\npurpose: p\npaths: /vault/x/\nmax: overwrite\n").unwrap();
    assert_eq!(r.paths, vec!["/vault/x"]);
    assert_eq!(r.max, Class::Overwrite);
}

#[test]
fn refuses_what_is_not_strict() {
    let base = "name: a\nversion: 1\ntitle: A\npurpose: p\n";
    assert!(err(&"x".repeat(16 * 1024 + 1)).contains("16 KiB"));
    assert!(err("name: A\nversion: 1\ntitle: A\npurpose: p\n").contains("line 1"));
    assert!(err(&format!("name: {}\nversion: 1\ntitle: A\npurpose: p\n", "a".repeat(33))).contains("line 1"));
    assert!(err("name: a\nversion: 2\ntitle: A\npurpose: p\n").contains("version"));
    assert!(err(&format!("{base}colour: red\n")).contains("line 5: unknown key `colour`"));
    assert!(err(&format!("{base}just words\n")).contains("line 5"));
    assert!(err(&format!("{base}name: b\n")).contains("twice"));
    assert!(err(&format!("{base}max: irreversible\n")).contains("irreversible is never"));
    assert!(err(&format!("{base}max: anything\n")).contains("line 5"));
    assert!(err(&format!("{base}max: observe\nmax: observe\n")).contains("twice"));
    assert!(err(&format!("{base}paths: vault/books\n")).contains("line 5"));
    assert!(err(&format!("{base}paths: /vault/../etc\n")).contains("line 5"));
    assert!(err(&format!("{base}paths: /vault//x\n")).contains("line 5"));
    assert!(err(&format!("{base}paths: /vault/./x\n")).contains("line 5"));
    assert!(err(&format!("{base}paths: /a,,/b\n")).contains("line 5"));
    assert!(err(&format!("{base}skills: Bad Name\n")).contains("line 5"));
    assert!(err(&format!("{base}mail-to: nobody\n")).contains("line 5"));
    assert!(err(&format!("{base}mail-to: @\n")).contains("line 5"));
    assert!(err(&format!("{base}mail-to: a@b@c\n")).contains("line 5"));
    assert!(err(&format!("{base}procedure: {}\n", "x".repeat(501))).contains("500"));
    assert!(parse(&format!("{base}procedure: {}\n", "x".repeat(500))).is_ok());
    assert!(err(&format!("{base}title: B\n")).contains("twice"));
    assert!(err(&format!("{base}purpose: {}\n", "x".repeat(201))).contains("twice"));
    assert!(err(&format!("name: a\nversion: 1\ntitle: A\npurpose: {}\n", "x".repeat(201))).contains("200"));
    assert!(err(&format!("name: a\nversion: 1\ntitle: {}\npurpose: p\n", "x".repeat(65))).contains("64"));
    assert!(err(&format!("{base}exit: {}\n", "x".repeat(201))).contains("200"));
    // Hidden characters: control, Cf and bidi, on any line, comments too.
    assert!(err(&format!("{base}# \u{202E}gnp\n")).contains("line 5"));
    assert!(err(&format!("{base}procedure: a\u{200B}b\n")).contains("line 5"));
    assert!(err(&format!("{base}procedure: a\u{00AD}b\n")).contains("line 5"));
    assert!(err(&format!("{base}procedure: a\u{2063}b\n")).contains("line 5"));
    assert!(err(&format!("{base}procedure: a\u{1b}[2Jb\n")).contains("line 5"));
    // At most 32 skills and 64 paths.
    let skills: Vec<String> = (0..33).map(|i| format!("s{i}")).collect();
    assert!(err(&format!("{base}skills: {}\n", skills.join(", "))).contains("32"));
    assert!(parse(&format!("{base}skills: {}\n", skills[..32].join(", "))).is_ok());
    let paths: Vec<String> = (0..65).map(|i| format!("/p{i}")).collect();
    assert!(err(&format!("{base}paths: {}\n", paths.join(", "))).contains("64"));
    assert!(parse(&format!("{base}paths: {}\n", paths[..64].join(", "))).is_ok());
    // Required lines.
    assert_eq!(err("version: 1\ntitle: A\npurpose: p\n"), "no `name:` line");
    assert_eq!(err("name: a\ntitle: A\npurpose: p\n"), "no `version:` line");
    assert_eq!(err("name: a\nversion: 1\npurpose: p\n"), "no `title:` line");
    assert_eq!(err("name: a\nversion: 1\ntitle: A\n"), "no `purpose:` line");
}

#[test]
fn builtins_parse_and_are_conservative() {
    let names: Vec<&str> = BUILTIN.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, vec!["developer", "author", "accountant", "it-support"]);
    for (name, text) in BUILTIN {
        let r = parse(text).unwrap();
        assert_eq!(r.name, *name);
        assert!(matches!(r.max, Class::Observe | Class::Reversible), "{name}");
        assert!(!r.skills.is_empty() && !r.procedures.is_empty(), "{name}");
    }
}

#[test]
fn narrow_never_widens() {
    // Every class and decision, under no limits, a max of each level, paths, and mail-to.
    let mut roles = vec![parse("name: a\nversion: 1\ntitle: A\npurpose: p\n").unwrap(), ruling()];
    for m in ["observe", "reversible", "overwrite"] {
        roles.push(parse(&format!("name: a\nversion: 1\ntitle: A\npurpose: p\nmax: {m}\n")).unwrap());
    }
    for (_, t) in BUILTIN {
        roles.push(parse(t).unwrap());
    }
    let words: [&[&str]; 5] = [&["ls"], &["cp", "/vault/books/a", "/vault/books/b"], &["mkdir", "/etc/x"],
        &["ais", "mail", "send", "x@evil.com"], &["ais", "mail", "send", "a@2gooddogs.com"]];
    for r in roles.iter() {
        for c in CLASSES {
            for d in DECISIONS {
                for w in words {
                    let n = narrow(d, c, w, r);
                    assert!(rank(n) >= rank(d), "{d:?} {c:?} {w:?} {} gave {n:?}", r.name);
                    // Only to ESCALATE or INVESTIGATE, or as it was.
                    assert!(n == d || n == Disposition::Escalate || n == Disposition::Investigate);
                }
            }
        }
    }
}

#[test]
fn narrow_over_every_class_and_autonomy() {
    // The stricter of (ais.conf) and (role): against policy::decide for every context and role.
    let mut roles = vec![ruling()];
    for (_, t) in BUILTIN {
        roles.push(parse(t).unwrap());
    }
    for r in roles.iter() {
        for a in [policy::Autonomy::Ask, policy::Autonomy::Report, policy::Autonomy::Discretion] {
            for e in [policy::Escalation::Destructive, policy::Escalation::Irreversible] {
                for s in [false, true] {
                    let ctx = policy::Context { autonomy: a, escalation: e, standdown: s };
                    for c in CLASSES {
                        let d = policy::decide(c, ctx);
                        let n = narrow(d, c, &["touch", "/vault/books/x"], r);
                        assert!(rank(n) >= rank(d));
                        if s {
                            assert_eq!(n, Disposition::StandDown);
                        }
                        if c == Class::Overwrite && !s {
                            assert_ne!(n, Disposition::Proceed);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn max_escalates_above_it() {
    let r = ruling(); // max: reversible
    let w: &[&str] = &["cp", "/vault/books/a", "/vault/books/b"];
    assert_eq!(narrow(Disposition::Proceed, Class::Observe, w, &r), Disposition::Proceed);
    assert_eq!(narrow(Disposition::Proceed, Class::Reversible, w, &r), Disposition::Proceed);
    assert_eq!(narrow(Disposition::Proceed, Class::Overwrite, w, &r), Disposition::Escalate);
    assert_eq!(narrow(Disposition::Escalate, Class::Overwrite, w, &r), Disposition::Escalate);
    assert_eq!(narrow(Disposition::Investigate, Class::Unknown, w, &r), Disposition::Investigate);
    assert_eq!(narrow(Disposition::StandDown, Class::Observe, w, &r), Disposition::StandDown);
}

#[test]
fn paths_are_prefixes_of_whole_parts() {
    let r = ruling();
    assert!(within("/vault/books", &r.paths));
    assert!(within("/vault/books/2026/jan.csv", &r.paths));
    assert!(within("/vault/data/x", &r.paths));
    assert!(!within("/vault/booksX", &r.paths));
    assert!(!within("/vault/booksX/a", &r.paths));
    assert!(!within("/vault/book", &r.paths));
    assert!(!within("/vault", &r.paths));
    assert!(!within("/etc/passwd", &r.paths));
    assert!(within("/anything", &["/".to_string()]));
    assert_eq!(narrow(Disposition::Proceed, Class::Reversible, &["mkdir", "/vault/booksX"], &r), Disposition::Escalate);
    assert_eq!(narrow(Disposition::Proceed, Class::Reversible, &["mkdir", "/vault/books/x"], &r), Disposition::Proceed);
    assert_eq!(narrow(Disposition::Proceed, Class::Observe, &["cat", "/etc/hosts"], &r), Disposition::Escalate);
    // Words that are not paths (the caller makes path arguments absolute) are not checked.
    assert_eq!(narrow(Disposition::Proceed, Class::Observe, &["echo", "hello"], &r), Disposition::Proceed);
    // No paths line: no path limit.
    let free = parse("name: a\nversion: 1\ntitle: A\npurpose: p\nmax: reversible\n").unwrap();
    assert_eq!(narrow(Disposition::Proceed, Class::Reversible, &["mkdir", "/etc/x"], &free), Disposition::Proceed);
}

#[test]
fn mail_to_matching() {
    let r = ruling();
    assert!(mail_ok("tim@2gooddogs.com", &r.mail_to));
    assert!(mail_ok("Tim@2GoodDogs.COM", &r.mail_to));
    assert!(!mail_ok("tim@evil2gooddogs.com", &r.mail_to));
    assert!(!mail_ok("tim@2gooddogs.com.evil", &r.mail_to));
    assert!(!mail_ok("", &r.mail_to));
    let exact = vec!["bob@x.org".to_string()];
    assert!(mail_ok("bob@x.org", &exact));
    assert!(mail_ok("BOB@X.ORG", &exact));
    assert!(!mail_ok("bobby@x.org", &exact));
    assert!(!mail_ok("a.bob@x.org", &exact));
    let send = |to: &'static str| -> Vec<&'static str> { vec!["ais", "mail", "send", to, "--body", "hi"] };
    // Mail send is Irreversible: ESCALATE from the policy; outside mail-to, refused.
    assert_eq!(narrow(Disposition::Escalate, Class::Irreversible, &send("x@evil.com"), &r), Disposition::Investigate);
    assert_eq!(narrow(Disposition::Escalate, Class::Irreversible, &send("a@2gooddogs.com"), &r), Disposition::Escalate);
    assert_eq!(narrow(Disposition::Escalate, Class::Irreversible, &["ais", "mail", "send"], &r), Disposition::Investigate);
    // No mail-to line: no recipient limit.
    let free = parse("name: a\nversion: 1\ntitle: A\npurpose: p\n").unwrap();
    assert_eq!(narrow(Disposition::Escalate, Class::Irreversible, &send("x@evil.com"), &free), Disposition::Escalate);
}

#[test]
fn protected_is_vault_roles() {
    assert!(protected(&["write", "/vault/roles/a.ais-role", "x"]));
    assert!(protected(&["mkdir", "/vault/roles"]));
    assert!(!protected(&["mkdir", "/vault/rolesX"]));
    assert!(!protected(&["roles", "/vault/work"]));
}

#[test]
fn skills_and_orders_for_the_briefing() {
    let all = vec![("bookkeeping".to_string(), "Books.".to_string()), ("filing".to_string(), "Files.".to_string())];
    assert_eq!(skills_for(None, &all), all);
    let r = ruling();
    assert_eq!(skills_for(Some(&r), &all), vec![("bookkeeping".to_string(), "Books.".to_string())]);
    let o = orders(&r);
    assert!(o.contains("Agent role: Accountant (accountant)"));
    assert!(o.contains("Books, invoices and reconciliations for the business"));
    assert!(o.contains("- Always run ais diff before replacing a ledger file."));
    assert!(o.contains("the reconciliation for the month is saved"));
    let l = limits(&r);
    assert!(l.contains("reversible"));
    assert!(l.contains("/vault/books, /vault/data"));
    assert!(l.contains("@2gooddogs.com"));
    let free = parse("name: a\nversion: 1\ntitle: A\npurpose: p\n").unwrap();
    assert!(limits(&free).contains("anywhere"));
}

#[test]
fn a_pipe_is_narrowed_by_its_widest_stage() {
    let r = ruling(); // max: reversible, paths /vault/books, /vault/data, mail-to @2gooddogs.com
    assert_eq!(higher(Class::Observe, Class::Overwrite), Class::Overwrite);
    assert_eq!(higher(Class::Irreversible, Class::Reversible), Class::Irreversible);
    assert_eq!(higher(Class::Unknown, Class::Observe), Class::Unknown);
    // ais query X | ais transform --stdin --out /vault/roles/x.ais-role: the write counts.
    let pipe: &[&str] = &["ais", "query", "/vault/books/a.csv", "|", "ais", "transform", "--stdin", "--out", "/vault/roles/x.ais-role"];
    assert!(protected(pipe));
    let top = higher(Class::Observe, Class::Reversible);
    assert_eq!(narrow(Disposition::Proceed, top, pipe, &r), Disposition::Escalate);
    let pipe: &[&str] = &["ais", "query", "/vault/books/a.csv", "|", "ais", "transform", "--stdin", "--out", "/vault/books/b.csv"];
    assert!(!protected(pipe));
    assert_eq!(narrow(Disposition::Proceed, top, pipe, &r), Disposition::Proceed);
    // A widest stage above max escalates however mild the first stage is.
    assert_eq!(narrow(Disposition::Proceed, higher(Class::Observe, Class::Overwrite), pipe, &r), Disposition::Escalate);
    // Mail-to is checked in every stage, not only the first.
    let send: &[&str] = &["ls", "|", "ais", "mail", "send", "x@evil.com", "--body", "hi"];
    assert_eq!(narrow(Disposition::Escalate, Class::Irreversible, send, &r), Disposition::Investigate);
    let send: &[&str] = &["ls", "|", "ais", "mail", "send", "a@2gooddogs.com", "--body", "hi"];
    assert_eq!(narrow(Disposition::Escalate, Class::Irreversible, send, &r), Disposition::Escalate);
    // Words that only look like a send (an argument) are not a stage.
    let echo: &[&str] = &["echo", "ais", "mail", "send", "x@evil.com"];
    assert_eq!(narrow(Disposition::Proceed, Class::Observe, echo, &r), Disposition::Proceed);
}

#[test]
fn path_arguments_and_fixed_targets() {
    let save: &[&str] = &["ais", "mail", "save", "3", "1", "out.pdf"];
    assert!(!path_arg(save, 4)); // K, the attachment number
    assert!(path_arg(save, 5)); // PATH
    assert!(!path_arg(save, 3));
    assert_eq!(fixed_target(save), "");
    assert_eq!(fixed_target(&["ais", "mail", "save", "3", "1"]), "."); // into the working folder
    assert_eq!(fixed_target(&["ais", "mail", "save", "3", "1", "--replace"]), ".");
    assert!(path_arg(&["write", "notes.txt", "a/b"], 1));
    assert!(path_arg(&["write", "notes.txt", "a/b"], 2)); // has a slash: treated as a path (stricter)
    assert!(!path_arg(&["write", "notes.txt", "hello"], 2));
    assert!(path_arg(&["mkdir", "x"], 1));
    assert!(path_arg(&["ais", "transform", "a.csv", "--out", "b.csv"], 4));
    assert!(!path_arg(&["ais", "transform", "a.csv", "--out", "b.csv"], 1));
    assert!(!path_arg(&["mkdir", "-p"], 1));
    assert!(!path_arg(&["mkdir"], 0));
    assert_eq!(fixed_target(&["ais", "sources", "add", "ledger", "/vault/books/l.csv"]), "/vault/sources/ledger");
    assert_eq!(fixed_target(&["ais", "mission", "new", "x"]), "/vault/missions");
    assert_eq!(fixed_target(&["ais", "debrief", "--outcome", "ok"]), "/vault/missions");
    assert_eq!(fixed_target(&["remember", "k", "v"]), "/vault/memory.conf");
    assert_eq!(fixed_target(&["ais", "remember", "k", "v"]), "/vault/memory.conf");
    assert_eq!(fixed_target(&["ls"]), "");
}

#[test]
fn a_write_with_no_path_is_outside_paths() {
    let r = ruling();
    // A write whose target can't be told (undo, say) is outside a role's paths.
    assert_eq!(narrow(Disposition::Proceed, Class::Reversible, &["undo"], &r), Disposition::Escalate);
    assert_eq!(narrow(Disposition::Proceed, Class::Reversible, &["ais", "sources", "add", "x", "/vault/sources/x"], &r), Disposition::Escalate);
    // Reading with no path is not a write.
    assert_eq!(narrow(Disposition::Proceed, Class::Observe, &["uptime"], &r), Disposition::Proceed);
    // No paths line: no path limit.
    let free = parse("name: a\nversion: 1\ntitle: A\npurpose: p\nmax: reversible\n").unwrap();
    assert_eq!(narrow(Disposition::Proceed, Class::Reversible, &["undo"], &free), Disposition::Proceed);
}

#[test]
fn missions_are_protected_and_guarded() {
    assert!(protected(&["write", "/vault/missions/20261225-01/mission.conf", "role=x"]));
    assert!(protected(&["mv", "/vault/work/m", "/vault/missions/20261225-01"]));
    assert!(!protected(&["write", "/vault/missionsX/a", "x"]));
    let paths = ruling().paths;
    assert!(guarded("/vault/roles/a.ais-role", &[]));
    assert!(guarded("/vault/missions/1/mission.conf", &[]));
    assert!(!guarded("/vault/work/a", &[]));
    assert!(guarded("/vault/work/a", &paths));
    assert!(!guarded("/vault/books/a", &paths));
    assert!(guarded("/vault/roles/a", &paths));
}
