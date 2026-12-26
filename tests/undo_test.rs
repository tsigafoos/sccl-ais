mod sys {
    unsafe extern "C" { fn renameat2(a: i32, from: *const i8, b: i32, to: *const i8, flags: u32) -> i32; }
    /// As c/rsh_sys.c does it: RENAME_NOREPLACE.
    pub fn rename_new(from: &str, to: &str) -> i32 {
        let c = |s: &str| std::ffi::CString::new(s).unwrap();
        let (f, t) = (c(from), c(to));
        if unsafe { renameat2(-100, f.as_ptr(), -100, t.as_ptr(), 1) } == 0 { 0 } else { -std::io::Error::last_os_error().raw_os_error().unwrap() }
    }
}
#[path = "../src/json.rt"] mod json;
#[path = "../src/undo.rt"] mod undo;
#[path = "../src/files.rt"] mod files;
#[path = "../src/conf.rt"] mod conf;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use undo::{Act, Change, Entry, Journal, KEEP};

const DIR: &str = "/vault/.undo";

fn entry(command: &str, changes: &[Change]) -> Entry {
    Entry { command: command.to_string(), changes: changes.to_vec(), id: "7-1".to_string() }
}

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

/// Takes the newest entry out again, for a test to push its change among others.
fn unjournal(j: &mut Journal, store: &str) {
    j.entries.pop();
    let text: String = j.entries.iter().map(|e| undo::encode(e) + "\n").collect();
    fs::write(format!("{store}/journal.jsonl"), text).unwrap();
}

fn journal(store: &str) -> String {
    fs::read_to_string(format!("{store}/journal.jsonl")).unwrap_or_default()
}

#[test]
fn journal_line_round_trips() {
    let line = undo::encode(&entry("cp a \"b\"", &sample()));
    assert!(!line.contains('\n'), "one line per entry: {line}");
    assert_eq!(undo::decode(&line, DIR), Some(entry("cp a \"b\"", &sample())));
    assert_eq!(line.split("\"kind\"").count(), 5);
    assert!(line.starts_with("{\"command\":\"cp a \\\"b\\\"\",\"changes\":[{\"kind\":\"made_dir\",\"path\":\"/a/new dir\"}"), "{line}");
}

#[test]
fn corrupt_lines_are_skipped() {
    let good = undo::encode(&entry("mkdir d", &[Change::MadeDir("/d".into())]));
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
        .map(|i| entry(&format!("cp {i}"), &[Change::Replaced { path: format!("/f{i}"), backup: format!("/u/{i}") }, Change::MadeDir(format!("/d{i}"))]))
        .collect();
    let gone = undo::trim(&mut entries, KEEP);
    assert_eq!(KEEP, 50);
    assert_eq!(gone, vec!["/u/1", "/u/2", "/u/3"]);
    assert_eq!(entries.len(), 50);
    assert_eq!(entries[0].command, "cp 4");
    assert!(undo::trim(&mut entries, KEEP).is_empty());
}

#[test]
fn secret_paths_however_spelt() {
    for p in ["/vault/./.undo/x", "/vault//.undo", "/vault/.undo", "/vault/x/../.undo/journal.jsonl",
              "/nonexistent/../vault/.undo/3", "/tmp/.rsh-undo/1", "/vault/secrets/k", "/vault/ais.conf",
              "/vault/ais.conf.12.tmp", "/vault/ais.conf.12.rsh-tmp", "/vault/ais.conf.bak", "a.key",
              "a.key.12.rsh-tmp", "a.key.kept", "a.key.kept-2.7.rsh-tmp", "/vault/net/wifi.conf.7.rsh-tmp", "/vault/net/wifi.conf.7.tmp", "/vault/net/wifi.conf.kept",
              "/vault/net.kept/wifi.conf", "/vault/net.kept-2/wifi.conf.kept", "/vault/oldnet/wifi.conf", "/vault/a/b/wifi.conf", "/vault/secrets.kept/k",
              "/vault/intel.kept-3/x", "/vault/.undo.kept/1",
              // The stick's boot partition while the browser on it is checked: a key file may wait there.
              "/run/ais/boot", "/run/ais/boot/ais-key.txt", "/run/ais/boot/./x/../ais-key.txt", "/run/ais/boot.check/ais-key.txt",
              // The browser's profile: a cookie database is a login (browser spec section 5).
              "/vault/browser", "/vault/browser/profile/Default/Cookies", "/vault//browser/", "/vault/x/../browser/profile",
              "/vault/browser.kept/profile/Default/Cookies"] {
        assert!(undo::secret_path(p), "{p}");
    }
    for p in ["/vault/.undone", "/vault/notes", "/tmp/x", "/run/ais/browser.log", "/run/ais/browser/usr/bin/cage",
              "/vault/downloads/a.pdf", "/vault/browsers-notes.txt"] {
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
    j.save(&format!("write {file} (4 bytes)"), &file, "new\n".as_bytes()).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");

    // A torn last line and a restart: one skipped, the write still undoable.
    let mut f = fs::OpenOptions::new().append(true).open(format!("{store}/journal.jsonl")).unwrap();
    std::io::Write::write_all(&mut f, b"{\"command\":\"tor").unwrap();
    drop(f);
    let mut j = Journal::open(&store);
    assert_eq!(j.entries.len(), 1);
    let cmd = j.undo().unwrap().command;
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
        j.save(&format!("write {i}"), &file, format!("v{i}\n").as_bytes()).unwrap();
    }
    let j = Journal::open(&store);
    assert_eq!(j.entries.len(), 50);
    assert_eq!(j.entries[0].command, "write 2");
    assert_eq!(j.entries[0].changes, vec![Change::Replaced { path: file.clone(), backup: format!("{store}/3") }]);
    let backups = fs::read_dir(&store).unwrap().filter(|e| e.as_ref().unwrap().file_name() != "journal.jsonl").count();
    assert_eq!(backups, 50);
    // Numbering goes on past the highest backup the journal names.
    let mut j = Journal::open(&store);
    let c = j.save("write", &file, "next\n".as_bytes()).unwrap();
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
    let act = Act::Write { path: &f, bytes: b"f new\n" };
    let mut w = a.begin(std::slice::from_ref(&act)).unwrap();
    a.prepare(&mut w, &act).unwrap();
    assert!(b.lock().err().unwrap().contains("another shell is using it"));
    drop(Journal::open(&store));
    a.record(&w, "write f", vec![]);
    Journal::apply(&w, 0, &act).unwrap();
    a.finish();
    drop(held);

    let held = b.lock().unwrap();
    assert_eq!(b.entries.len(), 1, "B sees what A did");
    b.save("write g", &g, "g new\n".as_bytes()).unwrap();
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
    assert_eq!(a.undo().unwrap().command, "write g");
    drop(held);
    let held = b.lock().unwrap();
    assert_eq!(b.undo().unwrap().command, "write f");
    drop(held);
    assert_eq!(fs::read_to_string(&f).unwrap(), "f old\n");
    assert_eq!(fs::read_to_string(&g).unwrap(), "g old\n");

    // Without the lock too, a backup never lands on another's.
    let (x, y) = (a.save("write", &f, "1\n".as_bytes()).unwrap(), b.save("write", &g, "2\n".as_bytes()).unwrap());
    let (Change::Replaced { backup: x, .. }, Change::Replaced { backup: y, .. }) = (x, y) else { panic!() };
    assert_ne!(x, y);

    // The same words are not the same entry: the Agent's `write f`, undone, then the Controller's.
    a.agent = true;
    a.push("touch x".into(), vec![Change::MadeFile(format!("{dir}/x"))]);
    a.undo().unwrap();
    a.agent = false;
    a.push("touch x".into(), vec![Change::MadeFile(format!("{dir}/x"))]);
    a.agent = true;
    assert!(a.undo().unwrap_err().contains("not one the Agent made"));

    // What the Agent made it may undo.
    a.agent = true;
    let held = a.lock().unwrap();
    a.save("write f", &f, "agent\n".as_bytes()).unwrap();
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
    assert_eq!(j.entries.iter().map(|e| e.command.as_str()).collect::<Vec<_>>(), vec!["mkdir a", "mkdir b"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn failed_rewrite_reverts_nothing() {
    let dir = scratch("rewrite");
    let store = format!("{dir}/store");
    let file = format!("{dir}/f.txt");
    fs::write(&file, "old\n").unwrap();
    let mut j = Journal::open(&store);
    j.save("write f", &file, "new\n".as_bytes()).unwrap();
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
    let c = j.save("write", &file, "new\n".as_bytes()).unwrap();
    unjournal(&mut j, &store);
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
    assert_eq!(j.entries.len(), 1);
    assert_eq!(j.entries[0].changes, vec![Change::MadeDir(a.clone())]);
    assert_eq!(Journal::open(&store).entries, j.entries);
    assert!(j.undo().is_ok());
    assert!(!std::path::Path::new(&a).exists());
    assert!(j.entries.is_empty());

    // Failing on the oldest change drops the whole entry, so older undos aren't blocked.
    j.push("mkdir a".into(), vec![Change::MadeDir(a.clone())]);
    let c = j.save("write", &file, "newer\n".as_bytes()).unwrap();
    unjournal(&mut j, &store);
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
    let good = undo::encode(&entry("mkdir d", &[Change::MadeDir("/d".into())]));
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
    j.save("write f", &file, "new\n".as_bytes()).unwrap();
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
    // The station's layout and a mission's: the Agent writes neither.
    for p in ["/vault/station.conf", "/vault/./station.conf", "/vault/missions/20261225-01/station.conf", "/vault/missions/../missions/20261225-01//station.conf"] {
        assert!(undo::control_only(p) && !undo::secret_path(p), "{p}");
    }
    assert!(!undo::control_only("/vault/work/station.conf") && !undo::control_only("/vault/missions/20261225-01/notes.md"));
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
    j.run("ais theme amber", vec![], &[Act::Conf { path: &path, keys: &[("theme", "amber")] }]).unwrap();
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
    j.run("ais orders edit", vec![], &[Act::Conf { path: &path, keys: &[("tone", "brief")] }]).unwrap();
    j.undo().unwrap();
    assert!(!conf::parse(&fs::read_to_string(&path).unwrap()).contains_key("tone"));
    // Only CONF_KEYS can be journaled, and a journal line naming another key is unreadable.
    assert!(j.run("x", vec![], &[Act::Conf { path: &path, keys: &[("standdown", "0")] }]).is_err());
    let ok = undo::encode(&entry("t", &[Change::ConfKeys { path: "/vault/ais.conf".into(), old: vec![("theme".into(), None), ("tone".into(), Some("x".into()))] }]));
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

fn read(p: &str) -> Option<String> { fs::read_to_string(p).ok() }

fn names(dir: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    v.sort();
    v
}

/// A replace stopped (its shell killed, the power cut) between any two steps, then a boot: the target
/// is whole, undo knows exactly what happened, and no temp file or backup is left over.
#[test]
fn stopped_anywhere_nothing_is_lost() {
    let shm = format!("/dev/shm/undo_stop_{}", std::process::id());
    let xdev = fs::create_dir_all(&shm).is_ok();
    // What, whether the source is on another file system, whether the target exists.
    for (kind, other, old) in [("cp", false, true), ("cp", false, false), ("write", false, true), ("mv", false, true),
        ("mv", false, false), ("mv", true, true), ("mv", true, false), ("cp", true, true)] {
        if other && !xdev { continue; }
        // 0: begun, 1: backup and part of the temp file, 2: prepared, 3: journaled, 4: applied,
        // 5: moved across, the source not yet removed, 6: finished.
        for stop in 0..=6 {
            let what = format!("{kind} other={other} old={old} stop={stop}");
            let dir = scratch("stop");
            let store = format!("{dir}/store");
            let from = if other { format!("{shm}/from") } else { format!("{dir}/from") };
            let to = format!("{dir}/to");
            fs::write(&from, "new\n").unwrap();
            if old {
                fs::write(&to, "old\n").unwrap();
                fs::set_permissions(&to, fs::Permissions::from_mode(0o640)).unwrap();
            }
            let act = match kind {
                "cp" => Act::Copy { from: &from, to: &to },
                "write" => Act::Write { path: &to, bytes: b"new\n" },
                _ => Act::Move { from: &from, to: &to },
            };
            let mut j = Journal::open(&store);
            j.push("mkdir earlier".into(), vec![Change::MadeDir(format!("{dir}/earlier"))]);
            let mut w = j.begin(std::slice::from_ref(&act)).unwrap();
            if stop >= 1 { j.prepare(&mut w, &act).unwrap(); }
            let temp = format!("{to}.{}.rsh-tmp", std::process::id());
            if stop == 1 && read(&temp).is_some() { fs::write(&temp, "ne").unwrap(); }
            if stop >= 3 { j.record(&w, kind, vec![]); }
            if stop < 4 { assert_eq!(read(&to), old.then(|| "old\n".to_string()), "{what}: in place until the rename"); }
            if stop >= 4 { Journal::apply(&w, 0, &act).unwrap(); }
            if stop == 5 && kind == "mv" && other { fs::write(&from, "new\n").unwrap(); }
            if stop == 6 { j.finish(); }
            drop(j);

            let mut j = Journal::open(&store);
            j.clean();
            let applied = stop >= 4;
            assert_eq!(read(&to), if applied { Some("new\n".into()) } else { old.then(|| "old\n".to_string()) }, "{what}");
            assert_eq!(j.entries.len(), if applied { 2 } else { 1 }, "{what}");
            assert!(!names(&dir).iter().any(|n| n.ends_with("tmp")), "{what}: {:?}", names(&dir));
            let kept = if applied && old { vec!["1", "journal.jsonl"] } else { vec!["journal.jsonl"] };
            assert_eq!(names(&store), kept, "{what}");
            if old && kind != "mv" { assert_eq!(fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o640, "{what}"); }
            if applied {
                assert_eq!(j.undo().unwrap().command, kind, "{what}");
                assert_eq!(read(&to), old.then(|| "old\n".to_string()), "{what}: undone");
                if old { assert_eq!(fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o640, "{what}"); }
                assert_eq!(names(&store), vec!["journal.jsonl"], "{what}");
            }
            assert_eq!(read(&from).as_deref(), Some("new\n"), "{what}");
            assert_eq!(j.entries[0].command, "mkdir earlier");
            fs::remove_dir_all(&dir).unwrap();
        }
    }
    let _ = fs::remove_dir_all(&shm);
}

/// An `undo` stopped part way goes on where it was: the old content is never only in a lost backup.
#[test]
fn a_stopped_undo_is_not_lost() {
    for reverts in 0..=2 {
        let dir = scratch("stopundo");
        let store = format!("{dir}/store");
        let (from, to) = (format!("{dir}/from"), format!("{dir}/to"));
        fs::write(&from, "new\n").unwrap();
        fs::write(&to, "old\n").unwrap();
        let mut j = Journal::open(&store);
        j.run("mv", vec![], &[Act::Move { from: &from, to: &to }]).unwrap();
        let line = undo::encode(&j.entries[0]);
        // As undo leaves it when stopped after `reverts` of its two changes.
        fs::write(format!("{store}/pending.json"), json::obj(vec![("undo", json::s(&line))]).text()).unwrap();
        fs::write(format!("{store}/journal.jsonl"), "").unwrap();
        if reverts >= 1 { fs::rename(&to, &from).unwrap(); }
        if reverts == 2 { fs::rename(format!("{store}/1"), &to).unwrap(); }
        let mut j = Journal::open(&store);
        j.clean();
        assert_eq!(j.entries.len(), if reverts == 2 { 0 } else { 1 });
        if reverts < 2 { j.undo().unwrap(); }
        assert_eq!((read(&from).as_deref(), read(&to).as_deref()), (Some("new\n"), Some("old\n")), "{reverts}");
        assert_eq!(names(&store), vec!["journal.jsonl"]);
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// The entry's folder was removed by hand before the undo stopped: the newer change still counts.
#[test]
fn a_stopped_undo_keeps_what_it_had_not_reverted() {
    let dir = scratch("stopundo2");
    let store = format!("{dir}/store");
    let f = format!("{dir}/f");
    fs::write(&f, "old\n").unwrap();
    let mut j = Journal::open(&store);
    j.run("add", vec![Change::MadeDir(format!("{dir}/gone"))], &[Act::Write { path: &f, bytes: b"new\n" }]).unwrap();
    let line = undo::encode(&j.entries[0]);
    fs::write(format!("{store}/pending.json"), json::obj(vec![("undo", json::s(&line))]).text()).unwrap();
    fs::write(format!("{store}/journal.jsonl"), "").unwrap();
    let mut j = Journal::open(&store);
    j.clean();
    j.undo().unwrap();
    assert_eq!(read(&f).as_deref(), Some("old\n"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failed_replace_leaves_no_trace() {
    let dir = scratch("failed");
    let store = format!("{dir}/store");
    let (from, to) = (format!("{dir}/from"), format!("{dir}/to"));
    fs::write(&from, "new\n").unwrap();
    fs::write(&to, "old\n").unwrap();
    let mut j = Journal::open(&store);
    assert!(j.run("cp", vec![], &[Act::Copy { from: "/dev/null", to: &to }]).is_err());
    assert!(j.run("mv", vec![], &[Act::Move { from: &to, to: &to }]).unwrap_err().contains("same file"));
    // The second act fails: the first one's target is untouched too.
    assert!(j.run("two", vec![], &[Act::Copy { from: &from, to: &to }, Act::Write { path: &format!("{dir}/none/x"), bytes: b"x" }]).is_err());
    assert_eq!(read(&to).as_deref(), Some("old\n"));
    assert!(j.entries.is_empty());
    // The rename fails once journaled (the target became a folder): the entry goes again.
    let act = Act::Copy { from: &from, to: &to };
    let mut w = j.begin(std::slice::from_ref(&act)).unwrap();
    j.prepare(&mut w, &act).unwrap();
    j.record(&w, "cp", vec![]);
    fs::remove_file(&to).unwrap();
    fs::create_dir(&to).unwrap();
    assert!(Journal::apply(&w, 0, &act).is_err());
    drop(j.lock().unwrap());
    assert!(j.entries.is_empty());
    assert_eq!(names(&dir), vec!["from", "store", "to"]);
    assert_eq!(names(&store), vec!["journal.jsonl"]);
    fs::remove_dir_all(&dir).unwrap();
}

/// The old name of a moved file is in use again (a log starts afresh): undo keeps both and goes on.
#[test]
fn undo_of_a_move_keeps_the_newer_file() {
    let dir = scratch("kept");
    let (s, a, log, old) = (format!("{dir}/s"), format!("{dir}/a"), format!("{dir}/log"), format!("{dir}/old"));
    let mut j = Journal::open(&format!("{dir}/store"));
    fs::write(&s, "s").unwrap();
    for (i, n) in [(1, "log.kept"), (2, "log.kept-2")] {
        fs::write(&log, "first").unwrap();
        j.run("cp", vec![], &[Act::Copy { from: &s, to: &a }]).unwrap();
        j.run("mv", vec![], &[Act::Move { from: &log, to: &old }]).unwrap();
        fs::write(&log, format!("newer {i}")).unwrap();
        j.undo().unwrap();
        assert_eq!(j.kept, vec![(log.clone(), format!("{dir}/{n}"))]);
        assert_eq!((read(&log).as_deref(), read(&old)), (Some("first"), None));
        assert_eq!(read(&format!("{dir}/{n}")), Some(format!("newer {i}")));
        assert_eq!(j.undo().unwrap().command, "cp", "the older entry can be undone");
        assert!(j.kept.is_empty() && read(&a).is_none());
    }
    // What was moved is gone: undo says so, skips it, and leaves the newer file's name alone.
    j.run("mv", vec![], &[Act::Move { from: &log, to: &old }]).unwrap();
    fs::remove_file(&old).unwrap();
    fs::write(&log, "newer 3").unwrap();
    assert!(j.undo().unwrap_err().contains("skipped"));
    assert_eq!(read(&log).as_deref(), Some("newer 3"));
    assert!(j.kept.is_empty() && j.entries.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

/// Undo of a `mv` over a file, with the old name in use again, stopped at each step: a new shell's
/// undo gets both files back, keeps the newer one, and leaves no temp file.
#[test]
fn a_stopped_undo_of_a_move_loses_nothing() {
    let shm = format!("/dev/shm/undo_kept_{}", std::process::id());
    let xdev = fs::create_dir_all(&shm).is_ok();
    for other in [false, true] {
        if other && !xdev { continue; }
        // 0: noted; 1: the newer file kept; 2: part of the copy in a temp file; 3: copied back, the
        // second copy still there; 4: moved back; 5: that noted; 6: the replaced file copied back, its
        // backup still there; 7: all done but `pending`.
        for stop in 0..=7 {
            if !other && (stop == 2 || stop == 3) { continue; }
            let what = format!("other={other} stop={stop}");
            let dir = scratch("stopkept");
            let store = format!("{dir}/store");
            let (from, to) = (if other { format!("{shm}/f") } else { format!("{dir}/f") }, format!("{dir}/to"));
            let kept = format!("{from}.kept");
            fs::write(&from, "moved").unwrap();
            fs::write(&to, "replaced").unwrap();
            let mut j = Journal::open(&store);
            j.run("mv", vec![], &[Act::Move { from: &from, to: &to }]).unwrap();
            fs::write(&from, "newer").unwrap();
            let note = |e: &Entry| fs::write(format!("{store}/pending.json"),
                json::obj(vec![("undo", json::s(&undo::encode(e))), ("pid", json::s("4242"))]).text()).unwrap();
            let e = j.entries[0].clone();
            note(&e);
            fs::write(format!("{store}/journal.jsonl"), "").unwrap();
            if stop >= 1 { fs::rename(&from, &kept).unwrap(); }
            if stop == 2 { fs::write(format!("{from}.4242.rsh-tmp"), "mo").unwrap(); }
            if stop >= 3 { fs::write(&from, "moved").unwrap(); }
            if stop >= 4 { fs::remove_file(&to).unwrap(); }
            if stop >= 5 { note(&Entry { changes: e.changes[..1].to_vec(), ..e.clone() }); }
            if stop >= 6 { fs::write(&to, "replaced").unwrap(); }
            if stop == 7 { fs::remove_file(format!("{store}/1")).unwrap(); }
            drop(j);

            let mut j = Journal::open(&store);
            j.clean();
            assert_eq!(j.entries.len(), if stop == 7 { 0 } else { 1 }, "{what}");
            if stop < 7 { j.undo().unwrap(); }
            assert_eq!((read(&from).as_deref(), read(&to).as_deref(), read(&kept).as_deref()),
                (Some("moved"), Some("replaced"), Some("newer")), "{what}");
            let mut all = names(&dir);
            if other { all.extend(names(&shm)); }
            assert_eq!(all.len(), 4, "{what}: {all:?}");
            assert_eq!(names(&store), vec!["journal.jsonl"], "{what}");
            fs::remove_dir_all(&dir).unwrap();
            let _ = fs::remove_file(&kept);
        }
    }
    let _ = fs::remove_dir_all(&shm);
}

/// Both names in use with different contents after a stop: neither is deleted.
#[test]
fn recovery_deletes_no_file_that_differs() {
    let dir = scratch("differs");
    let store = format!("{dir}/store");
    let (from, to) = (format!("{dir}/f"), format!("{dir}/to"));
    fs::write(&from, "aaaa").unwrap();
    let mut j = Journal::open(&store);
    j.run("mv", vec![], &[Act::Move { from: &from, to: &to }]).unwrap();
    fs::write(&from, "aaab").unwrap(); // as long, but not the same
    let line = undo::encode(&j.entries[0]);
    fs::write(format!("{store}/pending.json"), json::obj(vec![("undo", json::s(&line))]).text()).unwrap();
    fs::write(format!("{store}/journal.jsonl"), "").unwrap();
    for n in ["pending.json.9.rsh-tmp", "journal.jsonl.9.rsh-tmp"] { fs::write(format!("{store}/{n}"), "x").unwrap(); }
    let mut j = Journal::open(&store);
    j.clean();
    assert_eq!((read(&from).as_deref(), read(&to).as_deref()), (Some("aaab"), Some("aaaa")));
    assert_eq!(names(&store), vec!["journal.jsonl"], "clean removes the store's own temp files");
    j.undo().unwrap();
    assert_eq!((read(&from).as_deref(), read(&format!("{from}.kept")).as_deref()), (Some("aaaa"), Some("aaab")));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_act_naming_a_secret_is_refused() {
    assert_eq!(undo::secret_word(&["ls", "/vault/browser/profile"]), Some("/vault/browser/profile"));
    assert_eq!(undo::secret_word(&["ls", "-1", "/vault/secrets"]), Some("/vault/secrets"));
    assert_eq!(undo::secret_word(&["cp", "/vault/x/../browser/profile/Default/Cookies", "/tmp/c"]),
               Some("/vault/x/../browser/profile/Default/Cookies"));
    assert_eq!(undo::secret_word(&["ls", "/vault/downloads"]), None);
    assert_eq!(undo::secret_word(&["ls"]), None);
    // The command word itself is not checked: it is a program name, not a path.
    assert_eq!(undo::secret_word(&["/vault/browser"]), None);
}
