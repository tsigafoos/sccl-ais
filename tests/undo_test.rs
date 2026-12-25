#[path = "../src/json.rt"] mod json;
#[path = "../src/undo.rt"] mod undo;
#[path = "../src/files.rt"] mod files;
#[path = "../src/conf.rt"] mod conf;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use undo::{Change, Journal, KEEP};

const DIR: &str = "/vault/.undo";

fn sample() -> Vec<Change> {
    vec![
        Change::MadeDir("/a/new dir".into()),
        Change::MadeFile("/a/\"quoted\"\n\tname".into()),
        Change::Replaced { path: "/a/b".into(), backup: "/vault/.undo/7".into() },
        Change::Moved { from: "/a/x".into(), to: "/a/y\\z".into() },
    ]
}

/// A fresh scratch folder for one test.
fn scratch(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("undo_test_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.display().to_string()
}

fn journal(store: &str) -> String {
    fs::read_to_string(format!("{store}/journal.jsonl")).unwrap_or_default()
}

#[test]
fn journal_line_round_trips() {
    let line = undo::encode("cp a \"b\"", &sample());
    assert!(!line.contains('\n'), "one line per entry: {line}");
    assert_eq!(undo::decode(&line, DIR), Some(("cp a \"b\"".to_string(), sample())));
    assert_eq!(line.split("\"kind\"").count(), 5);
    assert!(line.starts_with("{\"command\":\"cp a \\\"b\\\"\",\"changes\":[{\"kind\":\"made_dir\",\"path\":\"/a/new dir\"}"), "{line}");
}

#[test]
fn corrupt_lines_are_skipped() {
    let good = undo::encode("mkdir d", &[Change::MadeDir("/d".into())]);
    let text = [
        good.as_str(),
        &good[..good.len() / 2],                                     // torn by a power cut
        "not json",
        "{\"command\":\"x\",\"changes\":[]}",                        // no changes
        "{\"command\":\"x\",\"changes\":[{\"kind\":\"wiped\",\"path\":\"/\"}]}",
        "{\"command\":\"x\",\"changes\":[{\"kind\":\"replaced\",\"path\":\"/f\"}]}", // no backup
        "{\"command\":1,\"changes\":[{\"kind\":\"made_dir\",\"path\":\"/d\"}]}",
        "",
        good.as_str(),
    ].join("\n");
    let (entries, bad) = undo::parse(text.as_bytes(), DIR);
    assert_eq!(entries.len(), 2);
    assert_eq!(bad, 6);
    assert_eq!(undo::parse(b"", DIR), (vec![], 0));
    // A line that isn't UTF-8 is skipped, not read lossily.
    let mut bytes = good.clone().into_bytes();
    bytes.extend_from_slice(b"\n{\"command\":\"\xff\",\"changes\":[{\"kind\":\"made_dir\",\"path\":\"/d\"}]}\n");
    assert_eq!(undo::parse(&bytes, DIR).1, 1);
}

#[test]
fn unsafe_paths_are_refused() {
    let line = |c: &str| format!("{{\"command\":\"x\",\"changes\":[{c}]}}");
    for c in [
        "{\"kind\":\"made_file\",\"path\":\"/tmp/../vault/ais.conf\"}",
        "{\"kind\":\"made_file\",\"path\":\"relative/x\"}",
        "{\"kind\":\"made_dir\",\"path\":\"\"}",
        "{\"kind\":\"moved\",\"from\":\"/a\",\"to\":\"/b/..\"}",
        "{\"kind\":\"replaced\",\"path\":\"/a\",\"backup\":\"/etc/passwd\"}",
        "{\"kind\":\"replaced\",\"path\":\"/a\",\"backup\":\"/vault/.undo/../ais.conf\"}",
        "{\"kind\":\"replaced\",\"path\":\"/a\",\"backup\":\"/vault/.undo/1a\"}",
        "{\"kind\":\"replaced\",\"path\":\"/a\",\"backup\":\"/vault/.undo/+1\"}",
        "{\"kind\":\"replaced\",\"path\":\"/a\",\"backup\":\"/vault/.undo\"}",
        "{\"kind\":\"replaced\",\"path\":\"/a\",\"backup\":\"/vault/.undo2/1\"}",
    ] {
        assert_eq!(undo::decode(&line(c), DIR), None, "{c}");
    }
    assert!(undo::decode(&line("{\"kind\":\"replaced\",\"path\":\"/a\",\"backup\":\"/vault/.undo/12\"}"), DIR).is_some());
}

#[test]
fn trim_keeps_the_newest_and_names_dropped_backups() {
    let mut entries: Vec<undo::Entry> = (1..=53)
        .map(|i| (format!("cp {i}"), vec![Change::Replaced { path: format!("/f{i}"), backup: format!("/u/{i}") }, Change::MadeDir(format!("/d{i}"))]))
        .collect();
    let gone = undo::trim(&mut entries, KEEP);
    assert_eq!(KEEP, 50);
    assert_eq!(gone, vec!["/u/1", "/u/2", "/u/3"]);
    assert_eq!(entries.len(), 50);
    assert_eq!(entries[0].0, "cp 4");
    assert!(undo::trim(&mut entries, KEEP).is_empty());
}

#[test]
fn secret_paths_however_spelt() {
    for p in ["/vault/./.undo/x", "/vault//.undo", "/vault/.undo", "/vault/x/../.undo/journal.jsonl",
              "/nonexistent/../vault/.undo/3", "/tmp/.rsh-undo/1", "/vault/secrets/k", "/vault/ais.conf", "a.key"] {
        assert!(undo::secret_path(p), "{p}");
    }
    for p in ["/vault/.undone", "/vault/notes", "/tmp/x"] {
        assert!(!undo::secret_path(p), "{p}");
    }
    // Relative, and through a dangling symlink (the target doesn't exist yet).
    let dir = scratch("secret");
    std::env::set_current_dir("/tmp").unwrap();
    assert!(undo::secret_path(".rsh-undo/x"));
    assert!(undo::secret_path("./.rsh-undo"));
    std::os::unix::fs::symlink("/vault/.undo/new", format!("{dir}/link")).unwrap();
    std::os::unix::fs::symlink("/tmp", format!("{dir}/t")).unwrap();
    assert!(undo::secret_path(&format!("{dir}/link")));
    assert!(undo::secret_path(&format!("{dir}/t/.rsh-undo/9")));
    assert!(!undo::secret_path(&format!("{dir}/t/other")));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn agent_undo_of_a_secret_is_flagged() {
    assert!(undo::names_secret(&[Change::Moved { from: "/tmp/k".into(), to: "/vault/secrets/apikey".into() }]));
    assert!(undo::names_secret(&[Change::Replaced { path: "/vault/ais.conf".into(), backup: "/vault/.undo/1".into() }]));
    assert!(undo::names_secret(&[Change::MadeDir("/a".into()), Change::MadeFile("/vault/intel/x".into())]));
    // The backup itself always lies in the store: only where it goes back to counts.
    assert!(!undo::names_secret(&[Change::Replaced { path: "/vault/notes.md".into(), backup: "/vault/.undo/1".into() }]));
    // main.rt's agent_act checks it before running `undo` for the Agent.
    let main = include_str!("../src/main.rt");
    let act = &main[main.find("fn agent_act(").unwrap()..];
    let act = &act[..act.find("\n}\n").unwrap()];
    assert!(act.contains("words.first() == Some(&\"undo\")") && act.contains("undo::names_secret"));
    // And a change to a role, a mission or outside the Agent role's paths (role::guarded).
    assert!(act.contains("role::guarded"));
}

#[test]
fn names_finds_any_path_a_change_touches() {
    let roles = |p: &str| p.starts_with("/vault/roles");
    assert!(undo::names(&[Change::Replaced { path: "/vault/roles/a.ais-role".into(), backup: "/vault/.undo/1".into() }], roles));
    assert!(undo::names(&[Change::Moved { from: "/vault/roles/a".into(), to: "/tmp/a".into() }], roles));
    assert!(undo::names(&[Change::MadeFile("/vault/roles/b".into())], roles));
    assert!(!undo::names(&[Change::MadeDir("/vault/work".into())], roles));
}

/// The journal on disk: survives reopening, undo restores and deletes backups, the 50 cap deletes old
/// backups, orphans are pruned.
#[test]
fn journal_survives_reopen() {
    let dir = scratch("reopen");
    let store = format!("{dir}/store");
    let file = format!("{dir}/f.txt");
    fs::write(&file, "old\n").unwrap();

    let mut j = Journal::open(&store);
    let change = j.save_file(&file, "new\n").unwrap();
    j.push(format!("write {file} (4 bytes)"), vec![change]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");

    // A torn last line and a restart: one skipped, the write still undoable.
    let mut f = fs::OpenOptions::new().append(true).open(format!("{store}/journal.jsonl")).unwrap();
    std::io::Write::write_all(&mut f, b"{\"command\":\"tor").unwrap();
    drop(f);
    let mut j = Journal::open(&store);
    assert_eq!(j.entries.len(), 1);
    let (cmd, _) = j.undo().unwrap();
    assert_eq!(cmd, format!("write {file} (4 bytes)"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "old\n");
    assert!(!std::path::Path::new(&format!("{store}/1")).exists(), "backup deleted after undo");
    assert_eq!(journal(&store), "");
    assert!(Journal::open(&store).undo().is_err());

    // 52 overwrites: only 50 entries and 50 backups remain. A stray backup is an orphan, pruned by clean (PID 1 at boot), never at open.
    fs::write(format!("{store}/9"), "stray").unwrap();
    let mut j = Journal::open(&store);
    assert!(std::path::Path::new(&format!("{store}/9")).exists());
    j.clean();
    assert!(!std::path::Path::new(&format!("{store}/9")).exists());
    let mut j = Journal::open(&store);
    for i in 0..52 {
        let c = j.save_file(&file, &format!("v{i}\n")).unwrap();
        j.push(format!("write {i}"), vec![c]);
    }
    let j = Journal::open(&store);
    assert_eq!(j.entries.len(), 50);
    assert_eq!(j.entries[0].0, "write 2");
    assert_eq!(j.entries[0].1, vec![Change::Replaced { path: file.clone(), backup: format!("{store}/3") }]);
    let backups = fs::read_dir(&store).unwrap().filter(|e| e.as_ref().unwrap().file_name() != "journal.jsonl").count();
    assert_eq!(backups, 50);
    // Numbering goes on past the highest backup the journal names.
    let mut j = Journal::open(&store);
    let c = j.save_file(&file, "next\n").unwrap();
    assert_eq!(c, Change::Replaced { path: file.clone(), backup: format!("{store}/53") });
    fs::remove_dir_all(&dir).unwrap();
}

/// Two shells on one folder (PID 1, a Terminal window): neither loses the other's entry or backup.
#[test]
fn two_journals_share_a_folder() {
    let dir = scratch("two");
    let store = format!("{dir}/store");
    let (f, g) = (format!("{dir}/f"), format!("{dir}/g"));
    fs::write(&f, "f old\n").unwrap();
    fs::write(&g, "g old\n").unwrap();
    let mut a = Journal::open(&store);
    let mut b = Journal::open(&store);

    // A has backed up f but not pushed yet: B can't get in, and a shell that starts now deletes nothing.
    let held = a.lock().unwrap();
    let ca = a.save_file(&f, "f new\n").unwrap();
    assert!(b.lock().err().unwrap().contains("another shell is using it"));
    drop(Journal::open(&store));
    a.push("write f".into(), vec![ca]);
    drop(held);

    let held = b.lock().unwrap();
    assert_eq!(b.entries.len(), 1, "B sees what A did");
    let cb = b.save_file(&g, "g new\n").unwrap();
    b.push("write g".into(), vec![cb]);
    drop(held);

    // The Agent in A may not undo what B's Controller did.
    a.agent = true;
    let held = a.lock().unwrap();
    assert_eq!(a.entries.len(), 2);
    assert!(a.undo().unwrap_err().contains("not one the Agent made"));
    drop(held);
    a.agent = false;
    assert_eq!(fs::read_to_string(&g).unwrap(), "g new\n");

    // Undo in A takes the newest, B's; then B's takes A's.
    let held = a.lock().unwrap();
    assert_eq!(a.undo().unwrap().0, "write g");
    drop(held);
    let held = b.lock().unwrap();
    assert_eq!(b.undo().unwrap().0, "write f");
    drop(held);
    assert_eq!(fs::read_to_string(&f).unwrap(), "f old\n");
    assert_eq!(fs::read_to_string(&g).unwrap(), "g old\n");

    // Without the lock too, a backup never lands on another's.
    let (x, y) = (a.save_file(&f, "1\n").unwrap(), b.save_file(&g, "2\n").unwrap());
    let (Change::Replaced { backup: x, .. }, Change::Replaced { backup: y, .. }) = (x, y) else { panic!() };
    assert_ne!(x, y);

    // What the Agent made it may undo.
    a.agent = true;
    let held = a.lock().unwrap();
    let c = a.save_file(&f, "agent\n").unwrap();
    a.push("write f".into(), vec![c]);
    assert!(a.undo().is_ok());
    drop(held);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn push_after_a_tear_keeps_both() {
    let dir = scratch("tear");
    let store = format!("{dir}/store");
    let mut j = Journal::open(&store);
    j.push("mkdir a".into(), vec![Change::MadeDir(format!("{dir}/a"))]);
    let mut f = fs::OpenOptions::new().append(true).open(format!("{store}/journal.jsonl")).unwrap();
    std::io::Write::write_all(&mut f, b"{\"command\":\"tor").unwrap();
    drop(f);
    let mut j = Journal::open(&store); // rewrites at once, without the torn tail
    assert!(journal(&store).ends_with('\n'));
    j.push("mkdir b".into(), vec![Change::MadeDir(format!("{dir}/b"))]);
    let j = Journal::open(&store);
    assert_eq!(j.entries.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), vec!["mkdir a", "mkdir b"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn failed_rewrite_reverts_nothing() {
    let dir = scratch("rewrite");
    let store = format!("{dir}/store");
    let file = format!("{dir}/f.txt");
    fs::write(&file, "old\n").unwrap();
    let mut j = Journal::open(&store);
    let c = j.save_file(&file, "new\n").unwrap();
    j.push("write f".into(), vec![c]);
    let before = journal(&store);
    fs::set_permissions(&store, fs::Permissions::from_mode(0o500)).unwrap();
    if fs::write(format!("{store}/probe"), "").is_ok() {
        // Root ignores the mode, so the rewrite can't be made to fail this way.
        fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        return;
    }
    let r = j.undo();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(r.unwrap_err().starts_with("nothing undone"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");
    assert_eq!(j.entries.len(), 1);
    assert_eq!(journal(&store), before);
    assert!(j.undo().is_ok());
    assert_eq!(fs::read_to_string(&file).unwrap(), "old\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn missing_backup_is_skipped_and_the_rest_stays() {
    let dir = scratch("missing");
    let store = format!("{dir}/store");
    let file = format!("{dir}/f.txt");
    fs::write(&file, "old\n").unwrap();
    let mut j = Journal::open(&store);
    let c = j.save_file(&file, "new\n").unwrap();
    let Change::Replaced { backup, .. } = &c else { panic!() };
    fs::remove_file(backup).unwrap();
    let (a, b) = (format!("{dir}/a"), format!("{dir}/b"));
    j.push("mkdir a; write f; mkdir b".into(), vec![Change::MadeDir(a.clone()), c.clone(), Change::MadeDir(b.clone())]);
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let e = j.undo().unwrap_err();
    assert!(e.contains("skipped it") && e.contains("is next for undo"), "{e}");
    assert_eq!(fs::read_to_string(&file).unwrap(), "new\n", "the current file is not deleted");
    assert!(!std::path::Path::new(&b).exists(), "the newer change was reverted");
    // The failing change is dropped; the older one is next, in memory and on disk.
    assert_eq!(j.entries, vec![("mkdir a; write f; mkdir b".to_string(), vec![Change::MadeDir(a.clone())])]);
    assert_eq!(Journal::open(&store).entries, j.entries);
    assert!(j.undo().is_ok());
    assert!(!std::path::Path::new(&a).exists());
    assert!(j.entries.is_empty());

    // Failing on the oldest change drops the whole entry, so older undos aren't blocked.
    j.push("mkdir a".into(), vec![Change::MadeDir(a.clone())]);
    let c = j.save_file(&file, "newer\n").unwrap();
    let Change::Replaced { backup, .. } = &c else { panic!() };
    fs::remove_file(backup).unwrap();
    j.push("write f".into(), vec![c]);
    fs::create_dir(&a).unwrap();
    assert!(j.undo().unwrap_err().contains("skipped it"));
    assert_eq!(j.entries.len(), 1);
    assert!(j.undo().is_ok());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn already_gone_counts_as_undone() {
    let dir = scratch("gone");
    let mut j = Journal::open(&format!("{dir}/store"));
    // Like a `touch /tmp/x` before a reboot, undone after it: /tmp/x is gone.
    j.push("touch x; mkdir d".into(), vec![Change::MadeFile(format!("{dir}/x")), Change::MadeDir(format!("{dir}/d"))]);
    assert!(j.undo().is_ok());
    assert!(j.entries.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn oversized_or_binary_journal_loads_what_it_can() {
    let dir = scratch("big");
    let store = format!("{dir}/store");
    fs::create_dir_all(&store).unwrap();
    let good = undo::encode("mkdir d", &[Change::MadeDir("/d".into())]);
    let mut bytes = format!("{good}\n{good}\n").into_bytes();
    bytes.extend_from_slice(b"\xff\xfe garbage\n");
    bytes.extend(std::iter::repeat(b'x').take(5 << 20)); // one huge line past the cap
    fs::write(format!("{store}/journal.jsonl"), &bytes).unwrap();
    let j = Journal::open(&store);
    assert_eq!(j.entries.len(), 2);
    assert_eq!(journal(&store), format!("{good}\n{good}\n"), "rewritten without the junk");
    fs::remove_dir_all(&dir).unwrap();
}

/// A backup on another file system comes back by a streamed copy (rename can't cross devices).
#[test]
fn cross_device_revert_copies() {
    let shm = format!("/dev/shm/undo_test_{}", std::process::id());
    if fs::create_dir_all(&shm).is_err() { return; }
    let dir = scratch("xdev");
    let file = format!("{shm}/f.txt");
    fs::write(&file, "old\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    let mut j = Journal::open(&format!("{dir}/store"));
    let c = j.save_file(&file, "new\n").unwrap();
    j.push("write f".into(), vec![c]);
    assert!(j.undo().is_ok());
    assert_eq!(fs::read_to_string(&file).unwrap(), "old\n");
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o640);
    assert!(!std::path::Path::new(&format!("{file}.{}.rsh-tmp", std::process::id())).exists());
    assert_eq!(fs::read_dir(format!("{dir}/store")).unwrap().count(), 1, "backup deleted, journal left");
    fs::remove_dir_all(&shm).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn theme_conf_is_control_only_but_not_a_secret() {
    for p in ["/vault/theme.conf", "/vault/../vault/theme.conf", "/vault//theme.conf", "/vault/ais.conf", "a.key"] {
        assert!(undo::control_only(p), "{p}");
    }
    // Control still opens it with edit and cat (secret_path refuses everyone).
    assert!(!undo::secret_path("/vault/theme.conf"));
    assert!(!undo::control_only("/vault/theme.confX"));
    let c = vec![undo::Change::MadeFile("/vault/theme.conf".to_string())];
    assert!(undo::names(&c, undo::control_only));
    assert!(!undo::names_secret(&c));
}

/// `ais theme NAME` then a standdown (and a role, a model) set later: undo puts back only the theme.
#[test]
fn conf_undo_puts_back_only_its_own_keys() {
    let dir = scratch("conf_keys");
    let store = format!("{dir}/store");
    let path = format!("{dir}/ais.conf");
    fs::write(&path, "theme=teal\nstanddown=0\nrole=a\nmodel=m1\nautonomy=ask\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let mut j = Journal::open(&store);
    let c = j.set_conf(&path, &[("theme", "amber")]).unwrap();
    j.push("ais theme amber".into(), vec![c]);
    let now = conf::parse(&fs::read_to_string(&path).unwrap());
    assert_eq!(now.get("theme").map(|s| s.as_str()), Some("amber"));
    // Later: stood down, another role and model, a new key.
    fs::write(&path, "theme=amber\nstanddown=1\nrole=b\nmodel=m2\nautonomy=ask\nlink_verified=x\n").unwrap();
    let mut j = Journal::open(&store);
    j.undo().unwrap();
    let after = conf::parse(&fs::read_to_string(&path).unwrap());
    let get = |k: &str| after.get(k).map(|s| s.as_str());
    assert_eq!(get("theme"), Some("teal"));
    assert_eq!(get("standdown"), Some("1"), "undo must not lift a standdown");
    assert_eq!((get("role"), get("model"), get("link_verified")), (Some("b"), Some("m2"), Some("x")));
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    // A key that was not set before is removed again.
    let mut j = Journal::open(&store);
    let c = j.set_conf(&path, &[("tone", "brief")]).unwrap();
    j.push("ais orders edit".into(), vec![c]);
    j.undo().unwrap();
    assert!(!conf::parse(&fs::read_to_string(&path).unwrap()).contains_key("tone"));
    // Only CONF_KEYS can be journaled, and a journal line naming another key is unreadable.
    assert!(j.set_conf(&path, &[("standdown", "0")]).is_err());
    let ok = undo::encode("t", &[Change::ConfKeys { path: "/vault/ais.conf".into(), old: vec![("theme".into(), None), ("tone".into(), Some("x".into()))] }]);
    assert!(undo::decode(&ok, DIR).is_some(), "{ok}");
    let bad = ok.replace("\"theme\"", "\"standdown\"");
    assert!(undo::decode(&bad, DIR).is_none(), "{bad}");
}

/// A cp or mv into a folder names its target only by the folder: the landing path is found.
#[test]
fn cp_and_mv_into_a_folder_land_on_the_source_name() {
    let dir = |p: &str| p == "/vault" || p == "/vault/";
    for (line, hit) in [
        ("cp /tmp/w/theme.conf /vault", true),
        ("mv /tmp/w/theme.conf /vault/", true),
        ("mv /tmp/w/theme.conf /vault", true),
        ("cp /tmp/theme.conf /etc/", false),
        ("ls | cp /tmp/x/theme.conf /vault/", true),
        ("cp /tmp/w/theme.conf /tmp/other", false),
    ] {
        let w: Vec<&str> = line.split(' ').collect();
        let t = undo::implied_targets(&w, dir);
        assert_eq!(t.iter().any(|p| undo::control_only(p)), hit, "{line}: {t:?}");
    }
    assert_eq!(undo::implied_targets(&["cp", "a/b", "/vault/"], dir), vec!["/vault/b".to_string()]);
}
