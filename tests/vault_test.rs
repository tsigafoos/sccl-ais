// Host test for ext4_label against a real mkfs.ext4 image (needs e2fsprogs).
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
use std::process::Command;

#[test]
fn reads_label_from_ext4_image() {
    let img = std::env::temp_dir().join(format!("ais-vault-{}.img", std::process::id()));
    let ok = Command::new("mkfs.ext4").args(["-q", "-F", "-L", "AIS-VAULT"]).arg(&img).arg("4M")
        .status().expect("mkfs.ext4 runs").success();
    assert!(ok);
    assert_eq!(vault::ext4_label(img.to_str().unwrap()).as_deref(), Some("AIS-VAULT"));
    let _ = std::fs::remove_file(&img);
}

#[test]
fn non_ext4_has_no_label() {
    let p = std::env::temp_dir().join(format!("ais-zero-{}.img", std::process::id()));
    std::fs::write(&p, vec![0u8; 4096]).unwrap();
    assert_eq!(vault::ext4_label(p.to_str().unwrap()), None);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn ais_conf_is_private_and_others_keep_their_mode() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("ais-modes-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = |n: &str| d.join(n).to_str().unwrap().to_string();
    let mode = |n: &str| std::fs::metadata(p(n)).unwrap().permissions().mode() & 0o777;
    std::fs::write(p("ais.conf"), "a=1\n").unwrap(); // 0644, as older versions left it
    std::fs::write(p("private"), "x").unwrap();
    std::fs::set_permissions(p("private"), std::fs::Permissions::from_mode(0o600)).unwrap();
    for n in ["ais.conf", "private", "new"] { vault::write_atomic(&p(n), "a=2\n").unwrap(); }
    assert_eq!((mode("ais.conf"), mode("private"), mode("new")), (0o600, 0o600, 0o644));
    for n in ["ais.conf.7.tmp", "ais.conf.7.rsh-tmp", "ais.conf.bak", "notes.7.tmp"] { std::fs::write(p(n), "").unwrap(); }
    vault::clean_temps(d.to_str().unwrap());
    let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    left.sort();
    assert_eq!(left, ["ais.conf", "ais.conf.bak", "new", "notes.7.tmp", "private"]);
}

#[test]
fn atomic_write_replaces() {
    let p = std::env::temp_dir().join(format!("ais-conf-{}", std::process::id()));
    let ps = p.to_str().unwrap();
    vault::write_atomic(ps, "a=1\n").unwrap();
    vault::write_atomic(ps, "a=2\n").unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "a=2\n");
    assert!(std::fs::metadata(format!("{ps}.{}.tmp", std::process::id())).is_err());
    let _ = std::fs::remove_file(&p);
}

#[test]
fn luks2_label_from_header_bytes() {
    let mut h = vec![0u8; 72];
    h[..6].copy_from_slice(b"LUKS\xba\xbe");
    h[7] = 2;
    h[24..33].copy_from_slice(b"AIS-VAULT");
    assert_eq!(vault::luks_label_of(&h).as_deref(), Some("AIS-VAULT"));
    h[7] = 1; // LUKS1 has no label field
    assert_eq!(vault::luks_label_of(&h), None);
    assert_eq!(vault::luks_label_of(&[0u8; 72]), None);
}

#[test]
fn luks2_label_from_cryptsetup_if_present() {
    // Real header check where cryptsetup exists (skipped quietly otherwise).
    if Command::new("cryptsetup").arg("--version").output().is_err() { return; }
    let img = std::env::temp_dir().join(format!("ais-luks-{}.img", std::process::id()));
    std::fs::write(&img, vec![0u8; 32 << 20]).unwrap();
    let key = std::env::temp_dir().join(format!("ais-key-{}", std::process::id()));
    std::fs::write(&key, "hunter2hunter2").unwrap();
    let ok = Command::new("cryptsetup").args(["luksFormat", "--type", "luks2", "--batch-mode", "--label", "AIS-VAULT",
        "--pbkdf", "pbkdf2", "--pbkdf-force-iterations", "1000", "--key-file"]).arg(&key).arg(&img)
        .status().map(|s| s.success()).unwrap_or(false);
    if ok { assert_eq!(vault::luks_label(img.to_str().unwrap()).as_deref(), Some("AIS-VAULT")); }
    let _ = std::fs::remove_file(&img);
    let _ = std::fs::remove_file(&key);
}
