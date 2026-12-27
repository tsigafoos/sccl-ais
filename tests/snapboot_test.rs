#[path = "../src/snapboot.rt"]
mod snapboot;
use snapboot::*;

const INFO: &str = r#"<?xml version="1.0"?>
<snapshot>
  <type>pre</type>
  <num>4</num>
  <date>2026-12-27 10:11:12</date>
  <description>pacman -S tree</description>
  <cleanup>number</cleanup>
</snapshot>
"#;

fn snap(num: u32, kind: &str, desc: &str) -> Snap {
    Snap { num, kind: kind.to_string(), date: "2026-12-27 10:11:12".to_string(), desc: desc.to_string() }
}

#[test]
fn reads_snappers_info_xml() {
    assert_eq!(info(INFO), Some(snap(4, "pre", "pacman -S tree")));
    assert_eq!(info("<snapshot><type>single</type><num>1</num><date>d</date></snapshot>"),
        Some(Snap { num: 1, kind: "single".to_string(), date: "d".to_string(), desc: String::new() }));
    assert_eq!(info("<snapshot><type>pre</type></snapshot>"), None);
    assert_eq!(info("<snapshot><type>pre</type><num>x</num><date>d</date></snapshot>"), None);
    assert_eq!(info(""), None);
    // Snapper escapes XML; the menu shows it plain.
    assert_eq!(info("<snapshot><type>pre</type><num>2</num><date>d</date><description>a &amp; b &lt;c&gt;</description></snapshot>").map(|s| s.desc),
        Some("a & b <c>".to_string()));
}

#[test]
fn blob_names_come_from_the_hash() {
    let hex = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    assert_eq!(blob("k-", hex), Some("k-0001020304050607".to_string()));
    assert_eq!(blob("i-", &format!("{hex}  /boot/initramfs-linux.img\n")), Some("i-0001020304050607".to_string()));
    assert_eq!(blob("k-", "abc"), None);
    assert_eq!(blob("k-", "000102030405060G08090a0b0c0d0e0f"), None);
    assert_eq!(blob("k-", ""), None);
}

#[test]
fn records_round_trip() {
    let r = record("k-01", "i-02");
    assert_eq!(parse_record(&r), Some(("k-01".to_string(), "i-02".to_string())));
    assert_eq!(parse_record("kernel=k-01\n"), None);
    assert_eq!(parse_record("kernel=../x\ninitrd=i-02\n"), None);
    assert_eq!(parse_record("kernel=k-01\ninitrd=i 02\n"), None);
}

#[test]
fn a_snapshot_boots_its_own_subvolume_with_an_overlay() {
    let base = "root=/dev/mapper/root rootflags=subvol=@,compress=zstd,noatime rw console=ttyS0,115200";
    assert_eq!(snap_cmdline(base, 7),
        "root=/dev/mapper/root rootflags=subvol=@snapshots/7/snapshot rw console=ttyS0,115200 systemd.volatile=overlay");
    assert_eq!(snap_cmdline("root=/dev/mapper/root rw", 2),
        "root=/dev/mapper/root rw rootflags=subvol=@snapshots/2/snapshot systemd.volatile=overlay");
}

#[test]
fn the_menu_has_the_system_then_snapshots_newest_first() {
    let base = "root=/dev/mapper/root rootflags=subvol=@ rw";
    let c = conf(base, &[
        (snap(1, "single", "install"), "k-aa".to_string(), "i-bb".to_string()),
        (snap(4, "pre", "pacman -S tree"), "k-aa".to_string(), "i-cc".to_string()),
    ]);
    let want = "\
# Written by `ais snapboot` (package ais). Changes are lost at the next pacman run.
timeout: 5

/AIS
    protocol: linux
    path: boot():/vmlinuz-linux
    module_path: boot():/initramfs-linux.img
    cmdline: root=/dev/mapper/root rootflags=subvol=@ rw

/+Snapshots
//4 2026-12-27 10:11:12 pre pacman -S tree
    protocol: linux
    path: boot():/ais/k-aa
    module_path: boot():/ais/i-cc
    cmdline: root=/dev/mapper/root rootflags=subvol=@snapshots/4/snapshot rw systemd.volatile=overlay

//1 2026-12-27 10:11:12 single install
    protocol: linux
    path: boot():/ais/k-aa
    module_path: boot():/ais/i-bb
    cmdline: root=/dev/mapper/root rootflags=subvol=@snapshots/1/snapshot rw systemd.volatile=overlay
";
    assert_eq!(c, want);
    // No snapshots: no Snapshots directory (a directory needs a sub-entry).
    assert!(!conf(base, &[]).contains("/Snapshots"));
}

#[test]
fn menu_text_cannot_break_the_config() {
    let c = conf("rw", &[(snap(3, "pre", "x\n/evil\n    path: boot():/x"), "k-aa".to_string(), "i-bb".to_string())]);
    assert!(!c.contains("\n/evil"), "{c}");
    assert_eq!(c.matches("    path:").count(), 2);
}
