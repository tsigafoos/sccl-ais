#[path = "../src/json.rt"] mod json;
#[path = "../src/agent.rt"] mod agent;
#[path = "../src/link.rt"] mod link;
// Stand-ins: link.rt's key-file search needs no system calls.
mod sys {
    pub fn run_to(_: &[u8], _: &str) -> i32 { -1 }
    pub fn mount(_: &str, _: &str, _: &str) -> i32 { -1 }
    pub fn umount(_: &str) -> i32 { 0 }
}
mod net {
    pub fn clock_unset() -> bool { false }
    pub fn sync_clock() -> Result<(String, i64), String> { Err("stand-in".into()) }
}
mod vault {
    pub const ROOT: &str = "/nonexistent-vault";
    pub enum Found { Plain(String), Sealed(String), Missing }
    pub fn find() -> Found { Found::Missing }
    pub fn partitions() -> Vec<String> { Vec::new() }
}
use std::fs;

fn dir(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("ais-link-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().to_string()
}

#[test]
fn finds_a_key_in_any_small_txt_file() {
    let d = dir("any");
    fs::write(format!("{d}/notes.txt"), "nothing here").unwrap();
    fs::write(format!("{d}/My Key.TXT"), "my key:\r\n  sk-ant-api03-abcdefghijklmnop  \r\n").unwrap();
    fs::write(format!("{d}/key.md"), "sk-ant-api03-zzzzzzzzzzzzzzzz").unwrap(); // not .txt
    let (path, key) = link::find_key_in(&d).unwrap();
    assert!(path.ends_with("My Key.TXT"));
    assert_eq!(key, "sk-ant-api03-abcdefghijklmnop");
}

#[test]
fn ais_key_txt_comes_first_and_big_files_are_skipped() {
    let d = dir("first");
    fs::write(format!("{d}/a.txt"), "sk-ant-api03-aaaaaaaaaaaaaaaa").unwrap();
    fs::write(format!("{d}/AIS-KEY.txt"), "sk-ant-api03-bbbbbbbbbbbbbbbb\n").unwrap();
    assert_eq!(link::find_key_in(&d).unwrap().1, "sk-ant-api03-bbbbbbbbbbbbbbbb");
    let e = dir("big");
    fs::write(format!("{e}/big.txt"), format!("{}sk-ant-api03-cccccccccccccccc", "x ".repeat(3000))).unwrap();
    assert!(link::find_key_in(&e).is_none());
}

#[test]
fn disk_prefix_by_name() {
    assert_eq!(link::disk_prefix("/dev/sda2"), "/dev/sda");
    assert_eq!(link::disk_prefix("/dev/nvme0n1p2"), "/dev/nvme0n1p");
    assert_eq!(link::disk_prefix("/dev/mmcblk0p12"), "/dev/mmcblk0p");
}
