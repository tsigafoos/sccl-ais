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
    assert_eq!((mode("ais.conf"), mode("private"), mode("new")), (0o600, 0o600, 0o600)); // new files: private by default
    for n in ["ais.conf.7.tmp", "ais.conf.7.rsh-tmp", "ais.conf.bak", "notes.7.tmp"] { std::fs::write(p(n), "").unwrap(); }
    vault::clean_temps(d.to_str().unwrap());
    let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    left.sort();
    assert_eq!(left, ["ais.conf", "ais.conf.bak", "new", "notes.7.tmp", "private"]);
}

#[test]
fn ais_conf_is_group_readable_only_in_a_setgid_vault() {
    use std::os::unix::fs::PermissionsExt;
    for (dmode, want) in [(0o2750, 0o640), (0o750, 0o600)] {
        let d = std::env::temp_dir().join(format!("ais-sgid-{}-{dmode:o}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(dmode)).unwrap();
        for n in ["ais.conf", "orders.md"] {
            let p = d.join(n);
            vault::write_atomic(p.to_str().unwrap(), "a=1\n").unwrap();
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, want, "{n} in dir {dmode:o}");
        }
        // a copy keeps nothing of the source's mode: no setuid, no exec bits
        let src = d.join("src-file");
        std::fs::write(&src, "x").unwrap();
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o4755)).unwrap();
        let to = d.join("copy");
        vault::copy_shared(src.to_str().unwrap(), to.to_str().unwrap()).unwrap();
        assert_eq!(std::fs::metadata(&to).unwrap().permissions().mode() & 0o7777, want, "copy in dir {dmode:o}");
        // any other new file (station.conf, memory.conf, history) is the controller's alone, even here
        let other = d.join("station.conf");
        vault::write_atomic(other.to_str().unwrap(), "a=1\n").unwrap();
        assert_eq!(std::fs::metadata(&other).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[test]
fn only_the_vaults_own_skills_folder_is_shared() {
    for (p, want) in [("/vault/skills/x/SKILL.md", true), ("/vault/skills/README.md", true), ("/vault/ais.conf", true),
                      ("/vault/orders.md", true), ("/vault/work/skills/a.md", false), ("/home/u/skills/z", false),
                      ("/vault/skillset/a", false), ("/vault/station.conf", false)] {
        assert_eq!(vault::shared(p, "/vault"), want, "{p}");
    }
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

#[test]
fn a_key_change_clears_the_mark_first() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("ais-unverify-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let conf = d.join("ais.conf").to_str().unwrap().to_string();
    let ran = std::cell::Cell::new(0);
    let then = || { ran.set(ran.get() + 1); Ok(()) };
    vault::unverified_then(&conf, "ollama", &then).unwrap(); // not set up yet
    let text = "link_verified=x\nprovider=ollama\nstanddown=1\n";
    std::fs::write(&conf, text).unwrap();
    vault::unverified_then(&conf, "openai", &then).unwrap();
    assert_eq!((ran.get(), std::fs::read_to_string(&conf).unwrap().as_str()), (2, text));
    // The folder can't be written: the mark stays, so the key must not change.
    std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
    let r = vault::unverified_then(&conf, "ollama", &then);
    std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(r.is_err());
    assert_eq!(ran.get(), 2);
    vault::unverified_then(&conf, "ollama", &then).unwrap();
    let now = std::fs::read_to_string(&conf).unwrap();
    assert!(ran.get() == 3 && !now.contains("link_verified") && now.contains("standdown=1"), "{now}");
}
