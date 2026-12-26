#[path = "../src/browser.rt"]
mod browser;
use browser::*;

const SUM: &str = "5f1c3a0b9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d9c8b7a6f5e4d3c2b";

fn lock_text() -> String {
    format!("name=browser-m1\nversion=m1\nsnapshot=2026-12-26\nsize=123456\nsha256={SUM}\n")
}

#[test]
fn a_lock_parses() {
    let l = parse_lock(&lock_text()).unwrap();
    assert_eq!(l.name, "browser-m1");
    assert_eq!(l.version, "m1");
    assert_eq!(l.snapshot, "2026-12-26");
    assert_eq!(l.size, 123456);
    assert_eq!(l.sha256, SUM);
    assert_eq!(l.file(), "/vault/apps/browser-m1.sqfs");
    // Comments, blank lines and unknown keys are skipped; the order does not matter.
    let t = format!("# AIS\n\nsha256={SUM}\nsize=1\nextra=x\nname=b\nversion=1.2-3\nsnapshot=2026-01-02\n");
    assert_eq!(parse_lock(&t).unwrap().name, "b");
}

#[test]
fn a_bad_lock_is_refused() {
    let good = lock_text();
    for (from, to) in [
        ("name=browser-m1", "name="),
        ("name=browser-m1", "name=../x"),
        ("name=browser-m1", "name=.hidden"),
        ("name=browser-m1", "name=a/b"),
        ("name=browser-m1", "name=A B"),
        ("size=123456", "size=0"),
        ("size=123456", "size=-1"),
        ("size=123456", "size=12x"),
        ("size=123456", "size=99999999999999999999999"),
        (SUM, "abc"),
        (SUM, &SUM.to_uppercase()),
        ("snapshot=2026-12-26", "snapshot=yesterday"),
        ("version=m1", "version=m 1"),
    ] {
        let t = good.replace(from, to);
        assert!(parse_lock(&t).is_err(), "{t}");
    }
    for key in ["name", "version", "snapshot", "size", "sha256"] {
        let t: String = good.lines().filter(|l| !l.starts_with(key)).map(|l| format!("{l}\n")).collect();
        assert!(parse_lock(&t).is_err(), "missing {key}");
    }
    let long = format!("name={}\n", "a".repeat(65));
    assert!(parse_lock(&good.replace("name=browser-m1\n", &long)).is_err());
}

#[test]
fn the_commands() {
    assert_eq!(parse(&[]), Ok(Cmd::Status));
    assert_eq!(parse(&["status"]), Ok(Cmd::Status));
    assert_eq!(parse(&["show"]), Ok(Cmd::Show));
    assert_eq!(parse(&["hide"]), Ok(Cmd::Hide));
    assert_eq!(parse(&["install", "/media/b.sqfs"]), Ok(Cmd::Install(Some("/media/b.sqfs".to_string()))));
    assert_eq!(parse(&["install"]), Ok(Cmd::Install(None)));
    for w in [&["install", "a", "b"][..], &["show", "x"], &["open", "x"], &["Show"], &["status", "x"]] {
        assert!(parse(w).is_err(), "{w:?}");
    }
}

#[test]
fn full_falls_to_software_after_two_quick_failures() {
    let mut s = Sup::new();
    assert_eq!(s.level, Level::Full);
    assert_eq!(s.exited(1_000), Next::Restart);
    assert_eq!(s.level, Level::Full);
    // The second failure within 10 s: software, with a fresh count.
    assert_eq!(s.exited(9_000), Next::Restart);
    assert_eq!(s.level, Level::Software);
    // Far apart, failures never change the level.
    let mut s = Sup::new();
    assert_eq!(s.exited(0), Next::Restart);
    assert_eq!(s.exited(31_000), Next::Restart);
    assert_eq!(s.exited(62_000), Next::Restart);
    assert_eq!(s.level, Level::Full);
}

#[test]
fn three_crashes_in_a_minute_stop_it_until_show() {
    let mut s = Sup::new();
    s.level = Level::Software;
    assert_eq!(s.exited(0), Next::Restart);
    assert_eq!(s.exited(20_000), Next::Restart);
    assert_eq!(s.exited(59_000), Next::Stop);
    assert!(s.stopped);
    assert_eq!(s.exited(59_500), Next::Stop); // stays stopped
    s.show();
    assert!(!s.stopped);
    assert_eq!(s.exited(70_000), Next::Restart);
    // Spread over more than a minute: never stops.
    let mut s = Sup::new();
    s.level = Level::Software;
    for t in 0..10u64 {
        assert_eq!(s.exited(t * 31_000), Next::Restart);
    }
    // The clock going backwards (or the same instant) cannot panic or underflow.
    let mut s = Sup::new();
    assert_eq!(s.exited(u64::MAX), Next::Restart);
    let _ = s.exited(0);
    let _ = s.exited(0);
    let _ = s.exited(0);
}

#[test]
fn software_after_full_still_has_the_crash_rule() {
    let mut s = Sup::new();
    s.exited(0);
    s.exited(1_000); // -> software
    assert_eq!(s.level, Level::Software);
    assert_eq!(s.exited(2_000), Next::Restart);
    assert_eq!(s.exited(3_000), Next::Restart);
    assert_eq!(s.exited(4_000), Next::Stop);
}

#[test]
fn level_names() {
    assert_eq!(Level::Full.name(), "full (GLES2)");
    assert_eq!(Level::Software.name(), "software (pixman)");
    assert_eq!(Level::Full.renderer(), "gles2");
    assert_eq!(Level::Software.renderer(), "pixman");
}

#[test]
fn caps_bits_read_like_sysfs() {
    // sysfs prints longs in hex, most significant first, separated by spaces.
    assert!(has_bit("120013", 0));
    assert!(has_bit("120013", 1));
    assert!(!has_bit("120013", 2));
    assert!(has_bit("120013", 4));
    assert!(has_bit("120013", 17));
    assert!(has_bit("120013", 20));
    assert!(!has_bit("120013", 64));
    assert!(has_bit("1 0", 64));
    assert!(!has_bit("1 0", 0));
    assert!(has_bit("8000000000000000 0", 127));
    assert!(!has_bit("", 0));
    assert!(!has_bit("zz", 0));
    assert!(!has_bit("1", 100_000));
    assert!(has_bit("1\n", 0));
}

fn key_bits(bits: &[usize]) -> String {
    // 768 key bits = 12 longs, most significant first.
    let mut w = [0u64; 12];
    for &b in bits {
        w[11 - b / 64] |= 1 << (b % 64);
    }
    w.iter().map(|x| format!("{x:x}")).collect::<Vec<_>>().join(" ")
}

#[test]
fn udev_entries_tag_what_libinput_needs() {
    // AT keyboard: EV_SYN EV_KEY EV_MSC EV_LED EV_REP; keys 1..=31 and more.
    let kb = udev_entry("120013", &key_bits(&(1..120).collect::<Vec<_>>()), "0", "0").unwrap();
    assert!(kb.contains("E:ID_INPUT=1\n") && kb.contains("E:ID_INPUT_KEY=1\n") && kb.contains("E:ID_INPUT_KEYBOARD=1\n"));
    assert!(!kb.contains("MOUSE"));
    // PS/2 mouse: EV_KEY + EV_REL, REL_X REL_Y, BTN_LEFT.
    let m = udev_entry("7", &key_bits(&[0x110, 0x111, 0x112]), "3", "0").unwrap();
    assert!(m.contains("E:ID_INPUT_MOUSE=1\n") && !m.contains("KEYBOARD"));
    // QEMU's usb-tablet: absolute X/Y with BTN_LEFT, no pen: a mouse to libinput.
    let t = udev_entry("1b", &key_bits(&[0x110, 0x111]), "0", "3").unwrap();
    assert!(t.contains("E:ID_INPUT_MOUSE=1\n"));
    // A touchscreen: ABS + BTN_TOUCH.
    let ts = udev_entry("b", &key_bits(&[0x14a]), "0", "3").unwrap();
    assert!(ts.contains("E:ID_INPUT_TOUCHSCREEN=1\n"));
    // A touchpad: BTN_TOOL_FINGER, no pen.
    let tp = udev_entry("b", &key_bits(&[0x145, 0x14a, 0x110]), "0", "3").unwrap();
    assert!(tp.contains("E:ID_INPUT_TOUCHPAD=1\n") && !tp.contains("TOUCHSCREEN"));
    // A pen: tablet.
    let pen = udev_entry("b", &key_bits(&[0x140, 0x14a]), "0", "3").unwrap();
    assert!(pen.contains("E:ID_INPUT_TABLET=1\n"));
    // Power button: keys, but not a keyboard. Still a key device (Ctrl+Alt+Fn need only keyboards).
    let pb = udev_entry("3", &key_bits(&[116]), "0", "0").unwrap();
    assert!(pb.contains("E:ID_INPUT_KEY=1\n") && !pb.contains("KEYBOARD"));
    // Nothing libinput would use: none.
    assert_eq!(udev_entry("0", "0", "0", "0"), None);
    assert_eq!(udev_entry("", "", "", ""), None);
}

#[test]
fn status_text_says_what_is_true() {
    let l = parse_lock(&lock_text()).unwrap();
    let s = Sup::new();
    let t = status_text(Some(&l), true, false, true, &s);
    assert!(t.contains("not running") && t.contains("browser-m1") && t.contains("full (GLES2)"), "{t}");
    let t = status_text(Some(&l), true, true, true, &s);
    assert!(t.contains("running on tty3"), "{t}");
    let t = status_text(Some(&l), false, false, true, &s);
    assert!(t.contains("not installed") && t.contains("ais browser install"), "{t}");
    let t = status_text(None, false, false, true, &s);
    assert!(t.contains("no browser lock"), "{t}");
    let t = status_text(Some(&l), true, false, false, &s);
    assert!(t.contains(NO_KMS), "{t}");
    let mut st = Sup::new();
    st.stopped = true;
    let t = status_text(Some(&l), true, false, true, &st);
    assert!(t.contains("stopped after 3 crashes"), "{t}");
}
