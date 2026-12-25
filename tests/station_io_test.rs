// The station's layout saved in a scratch vault directory.
mod sys {
    pub fn mount(_: &str, _: &str, _: &str) -> i32 { -1 }
    pub fn umount(_: &str) -> i32 { -1 }
    pub fn reread_partitions(_: &str) -> i32 { -1 }
    pub fn run(_: &[u8], _: &[u8], _: &[u8], _: bool) -> i32 { -1 }
    pub fn run_quiet(_: &[u8]) -> i32 { -1 }
}
#[path = "../src/files.rt"] mod files;
#[path = "../src/conf.rt"] mod conf;
#[path = "../src/vault.rt"] mod vault;
#[path = "../src/editor.rt"] mod editor;
#[path = "../src/instrument.rt"] mod instrument;
#[path = "../src/tile.rt"] mod tile;
#[path = "../src/station.rt"] mod station;
#[path = "../src/station_io.rt"] mod station_io;
use station::{Layout, Slot};

fn scratch(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("ais-station-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_str().unwrap().to_string()
}

#[test]
fn missing_conf_is_the_first_run() {
    let v = scratch("missing");
    assert_eq!(station_io::load(&v), Layout::first_run());
    let _ = std::fs::remove_dir_all(&v);
}

#[test]
fn save_then_load() {
    let v = scratch("save");
    let mut l = Layout::first_run();
    l.open(Slot::Nano, tile::Dir::Up, 100, 31).unwrap();
    l.open_term(tile::Dir::Left, 100, 31).unwrap();
    l.max = Some(Slot::Nano);
    l.file = "/vault/todo.txt".into();
    assert_eq!(station_io::save(&v, &l), Ok(true));
    let text = std::fs::read_to_string(format!("{v}/station.conf")).unwrap();
    assert!(text.contains("max=nano\nfile=/vault/todo.txt\n"), "{text}");
    assert!(!std::path::Path::new(&format!("{v}/station.conf.{}.tmp", std::process::id())).exists());
    let back = station_io::load(&v);
    l.focus = Slot::Nano;
    assert_eq!(back, l);
    let _ = std::fs::remove_dir_all(&v);
}

#[test]
fn no_vault_no_save() {
    let v = scratch("none");
    let gone = format!("{v}/not-mounted");
    assert_eq!(station_io::save(&gone, &Layout::first_run()), Ok(false));
    assert!(!std::path::Path::new(&gone).exists());
    let _ = std::fs::remove_dir_all(&v);
}

#[test]
fn oversized_conf_is_ignored() {
    let v = scratch("big");
    let mut text = "open=nano\n".to_string();
    text.push_str(&"#".repeat(station_io::MAX_CONF as usize));
    std::fs::write(format!("{v}/station.conf"), &text).unwrap();
    assert_eq!(station_io::load(&v), Layout::first_run());
    std::fs::write(format!("{v}/station.conf"), "open=nano\n").unwrap();
    assert!(station_io::load(&v).is_open(Slot::Nano));
    let _ = std::fs::remove_dir_all(&v);
}

#[test]
fn bad_conf_loads_defaults() {
    let v = scratch("bad");
    std::fs::write(format!("{v}/station.conf"), "split_x=x\nopen=terminal\n\u{1b}junk\n").unwrap();
    let l = station_io::load(&v);
    assert_eq!(l, Layout::from_conf("open=terminal"));
    std::fs::write(format!("{v}/station.conf"), "layout=0r:1 junk\nopen=terminal\n").unwrap();
    assert_eq!(station_io::load(&v), Layout::first_run());
    let _ = std::fs::remove_dir_all(&v);
}

/// A mission's layout is the same file in its folder; the word wrap is kept without touching the layout.
#[test]
fn a_mission_has_its_own_and_wrap_is_remembered() {
    let v = scratch("mission");
    let dir = format!("{v}/missions/20261225-01");
    std::fs::create_dir_all(&dir).unwrap();
    let mut l = Layout::first_run();
    l.open(Slot::Nano, tile::Dir::Down, 100, 31).unwrap();
    station_io::save(&dir, &l).unwrap();
    assert!(station_io::saved(&dir) && !station_io::saved(&v));
    assert_eq!(station_io::save_wrap(&v, true), Ok(true));
    let mut plain = Layout::first_run();
    plain.wrap = true;
    assert_eq!(station_io::load(&v), plain);
    assert!(station_io::load(&dir).is_open(Slot::Nano) && !station_io::load(&dir).wrap);
    assert_eq!(station_io::save_wrap(&dir, true), Ok(true));
    assert!(station_io::load(&dir).is_open(Slot::Nano) && station_io::load(&dir).wrap);
    let _ = std::fs::remove_dir_all(&v);
}
