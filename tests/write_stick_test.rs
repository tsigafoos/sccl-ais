//! boot/write-stick.sh --keep-vault's size check, run on image files only (--check-keep-vault never
//! touches a device). Needs sgdisk.
use std::process::Command;

fn repo() -> String {
    std::env::var("AIS_REPO").expect("tests/run.sh sets AIS_REPO")
}

/// A sparse image file with an RSH partition of `rsh` sectors and a 32 MiB vault, as make-usb-image.sh lays out.
fn image(name: &str, rsh: u64) -> String {
    let path = format!("{}/{name}", std::env::temp_dir().display());
    let f = std::fs::File::create(&path).unwrap();
    f.set_len((2048 + rsh) * 512 + 33 * 1048576).unwrap();
    let ok = Command::new("sgdisk").args(["--clear", "-n", &format!("1:2048:{}", 2048 + rsh - 1), "-t", "1:ef00", "-c", "1:RSH", "-n", "2:0:0", "-c", "2:AIS-VAULT", &path])
        .output().unwrap().status.success();
    assert!(ok, "sgdisk");
    path
}

fn check(stick: &str, img: &str) -> (bool, String) {
    let o = Command::new("bash").args([&format!("{}/boot/write-stick.sh", repo()), "--check-keep-vault", stick, img]).output().unwrap();
    (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

#[test]
fn old_67mib_stick_is_refused_for_a_1gib_image() {
    let old = image("old.img", 137216);
    let new = image("new.img", 2097152);
    let (ok, text) = check(&old, &new);
    assert!(!ok, "{text}");
    assert!(text.contains("refusing --keep-vault"), "{text}");
    assert!(text.contains("67 MiB") && text.contains("1024 MiB"), "{text}");
    assert!(text.contains("ERASES"), "{text}");
}

#[test]
fn same_size_stick_passes() {
    let a = image("a.img", 2097152);
    let b = image("b.img", 2097152);
    let (ok, text) = check(&a, &b);
    assert!(ok, "{text}");
    assert!(text.contains("match"), "{text}");
}
