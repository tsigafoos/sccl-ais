mod sys {
    pub fn mount(_: &str, _: &str, _: &str) -> i32 { -1 }
    pub fn umount(_: &str) -> i32 { -1 }
    pub fn reread_partitions(_: &str) -> i32 { -1 }
    pub fn run(_: &[u8], _: &[u8], _: &[u8], _: bool) -> i32 { -1 }
    pub fn run_quiet(_: &[u8]) -> i32 { -1 }
}
#[path = "../src/conf.rt"] mod conf;
#[path = "../src/files.rt"] mod files;
#[path = "../src/vault.rt"] mod vault;
#[path = "../src/notes.rt"] mod notes;

use std::fs;

fn scratch(name: &str) -> String {
    let d = format!("{}/notes-{}-{name}", std::env::temp_dir().display(), std::process::id());
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_remember_keeps_the_other_shells_notes() {
    let d = scratch("keep");
    let (p, tmp) = (format!("{d}/memory.conf"), format!("{d}/tmp.conf"));
    fs::write(&p, "old=from before\n").unwrap();
    // Many shells at once, none of which loaded the notes first.
    let all: Vec<_> = (0..8).map(|i| {
        let (p, tmp) = (p.clone(), tmp.clone());
        std::thread::spawn(move || notes::set(&p, &tmp, &format!("k{i}"), Some("v")).unwrap())
    }).collect();
    for t in all { t.join().unwrap(); }
    let n = notes::load(&p, &tmp).unwrap();
    assert_eq!(n.len(), 9);
    assert_eq!(n["old"], "from before");
    assert!(notes::set(&p, &tmp, "k3", None).unwrap());
    assert!(!notes::set(&p, &tmp, "k3", None).unwrap());
    assert_eq!(notes::load(&p, &tmp).unwrap().len(), 8);
}

#[test]
fn unreadable_notes_are_never_written_over() {
    let d = scratch("bad");
    let (p, tmp) = (format!("{d}/memory.conf"), format!("{d}/tmp.conf"));
    fs::write(&p, b"a=\xff\xfe\n").unwrap();
    assert!(notes::set(&p, &tmp, "k", Some("v")).is_err());
    assert!(notes::load(&p, &tmp).is_err());
    assert_eq!(fs::read(&p).unwrap(), b"a=\xff\xfe\n");
}

#[test]
fn notes_from_before_setup_are_carried_over() {
    let d = scratch("carry");
    let (p, tmp) = (format!("{d}/memory.conf"), format!("{d}/tmp.conf"));
    notes::set(&tmp, &tmp, "a", Some("1")).unwrap();
    notes::set(&p, &tmp, "b", Some("2")).unwrap();
    assert_eq!(notes::load(&p, &tmp).unwrap().len(), 2);
}

/// ais.conf: what another shell set meanwhile (a standdown) stays.
#[test]
fn a_standdown_survives_other_changes() {
    let p = format!("{}/ais.conf", scratch("conf"));
    fs::write(&p, "standdown=0\nlink_verified=x\n").unwrap();
    let all: Vec<_> = (0..8).map(|i| {
        let p = p.clone();
        std::thread::spawn(move || {
            if i == 3 { vault::update_conf_at(&p, &[("standdown", Some("1"))]).unwrap() }
            else { vault::update_conf_at(&p, &[(&format!("k{i}"), Some("v")), ("link_verified", None)]).unwrap() }
        })
    }).collect();
    for t in all { t.join().unwrap(); }
    let c = conf::parse(&fs::read_to_string(&p).unwrap());
    assert_eq!(c["standdown"], "1");
    assert_eq!(c.len(), 8);
    assert!(vault::update_conf_at(&format!("{p}.none"), &[("a", Some("b"))]).is_err());
}
