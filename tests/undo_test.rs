#[path = "../src/json.rt"] mod json;
#[path = "../src/undo.rt"] mod undo;

use std::fs;
use undo::{Change, Journal, KEEP};

fn sample() -> Vec<Change> {
    vec![
        Change::MadeDir("/a/new dir".into()),
        Change::MadeFile("/a/\"quoted\"\n\tname".into()),
        Change::Replaced { path: "/a/b".into(), backup: "/vault/.undo/7".into() },
        Change::Moved { from: "/a/x".into(), to: "/a/y\\z".into() },
    ]
}

#[test]
fn journal_line_round_trips() {
    let line = undo::encode("cp a \"b\"", &sample());
    assert!(!line.contains('\n'), "one line per entry: {line}");
    assert_eq!(undo::decode(&line), Some(("cp a \"b\"".to_string(), sample())));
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
    let (entries, bad) = undo::parse(&text);
    assert_eq!(entries.len(), 2);
    assert_eq!(bad, 6);
    assert_eq!(undo::parse(""), (vec![], 0));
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

/// The journal on disk: survives reopening, undo restores and deletes backups, the 50 cap deletes old backups.
#[test]
fn journal_survives_reopen() {
    let dir = std::env::temp_dir().join(format!("undo_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let store = dir.join("store").display().to_string();
    let file = dir.join("f.txt").display().to_string();
    fs::write(&file, "old\n").unwrap();

    let mut j = Journal::open(&store);
    let change = j.save_file(&file, "new\n").unwrap();
    j.push(format!("write {file} (4 bytes)"), vec![change]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");

    // A torn last line and a restart: one skipped, the write still undoable, numbering continues.
    let mut f = fs::OpenOptions::new().append(true).open(format!("{store}/journal.jsonl")).unwrap();
    std::io::Write::write_all(&mut f, b"{\"command\":\"tor").unwrap();
    drop(f);
    let mut j = Journal::open(&store);
    assert_eq!(j.entries.len(), 1);
    let (cmd, _) = j.undo().unwrap();
    assert_eq!(cmd, format!("write {file} (4 bytes)"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "old\n");
    assert!(!std::path::Path::new(&format!("{store}/1")).exists(), "backup deleted after undo");
    assert_eq!(fs::read_to_string(format!("{store}/journal.jsonl")).unwrap(), "");
    assert!(Journal::open(&store).undo().is_err());

    // 52 overwrites: only 50 entries and 50 backups remain, numbered on from the highest.
    fs::write(format!("{store}/9"), "stray").unwrap();
    let mut j = Journal::open(&store);
    for i in 0..52 {
        let c = j.save_file(&file, &format!("v{i}\n")).unwrap();
        j.push(format!("write {i}"), vec![c]);
    }
    let j = Journal::open(&store);
    assert_eq!(j.entries.len(), 50);
    assert_eq!(j.entries[0].0, "write 2");
    assert_eq!(j.entries[0].1, vec![Change::Replaced { path: file.clone(), backup: format!("{store}/12") }]);
    let backups = fs::read_dir(&store).unwrap().filter(|e| e.as_ref().unwrap().file_name() != "journal.jsonl").count();
    assert_eq!(backups, 51); // 50 kept + the stray 9
    fs::remove_dir_all(&dir).unwrap();
}
