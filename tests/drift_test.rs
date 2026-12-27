#[path = "../src/drift.rt"]
mod drift;
use drift::*;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn a_declared_list_is_names_without_comments() {
    let t = "# base\nbase\n  linux   # the kernel\n\n# AIS\nais\n";
    assert_eq!(list(t), s(&["base", "linux", "ais"]));
    assert_eq!(list(""), Vec::<String>::new());
}

#[test]
fn extra_and_missing_packages() {
    let (extra, missing) = sets(&s(&["base", "linux", "ais"]), &s(&["base", "tree", "ais"]));
    assert_eq!(extra, s(&["tree"]));
    assert_eq!(missing, s(&["linux"]));
}

#[test]
fn versions_away_from_the_pinned_date() {
    let sl = "core bash 5.3.3-2 [installed]\ncore glibc 2.42-1 [installed: 2.43-1]\nextra tree 2.2.1-1\nextra vim 9.1-1 [installed: 9.0-1]\n";
    assert_eq!(versions(sl), s(&["glibc 2.43-1 installed, 2.42-1 pinned", "vim 9.0-1 installed, 9.1-1 pinned"]));
    assert_eq!(versions("core bash 5.3.3-2 [installed]\n"), Vec::<String>::new());
}

#[test]
fn changed_files_from_pacman_qkk() {
    let out = "ais: 40 total files, 0 altered files\n";
    assert_eq!(changed(out), Vec::<String>::new());
    let out = "warning: ais: /etc/snapper/configs/root (Modification time mismatch)\nwarning: ais: /etc/snapper/configs/root (Size mismatch)\nbackup file: ais: /etc/snap-pac.ini (SHA256 checksum mismatch)\nais: 40 total files, 2 altered files\n";
    assert_eq!(changed(out), s(&[
        "ais: /etc/snapper/configs/root (Modification time mismatch)",
        "ais: /etc/snapper/configs/root (Size mismatch)",
        "ais: /etc/snap-pac.ini (SHA256 checksum mismatch)",
    ]));
}

#[test]
fn enabled_units_from_systemctl() {
    let out = "getty@.service                  enabled enabled\niwd.service                     enabled disabled\nsnapper-cleanup.timer           enabled disabled\n";
    assert_eq!(units(out), s(&["getty@.service", "iwd.service", "snapper-cleanup.timer"]));
}

#[test]
fn the_report_is_empty_when_clean() {
    let r = report(&Seen {
        declared: s(&["base", "ais"]),
        explicit: s(&["ais", "base"]),
        sl: "core base 3-2 [installed]\n".to_string(),
        qkk: "ais: 4 total files, 0 altered files\n".to_string(),
        units_declared: s(&["iwd.service"]),
        units_enabled: s(&["iwd.service"]),
    });
    assert!(r.is_empty(), "{r:?}");
}

#[test]
fn the_report_names_each_kind_of_drift() {
    let r = report(&Seen {
        declared: s(&["base", "ais"]),
        explicit: s(&["base", "tree"]),
        sl: "extra vim 9.1-1 [installed: 9.0-1]\n".to_string(),
        qkk: "warning: ais: /usr/bin/rsh (Size mismatch)\n".to_string(),
        units_declared: s(&["iwd.service"]),
        units_enabled: s(&["sshd.service"]),
    });
    assert_eq!(r, s(&[
        "extra package: tree",
        "missing package: ais",
        "version: vim 9.0-1 installed, 9.1-1 pinned",
        "changed file: ais: /usr/bin/rsh (Size mismatch)",
        "extra unit: sshd.service",
        "missing unit: iwd.service",
    ]));
}
