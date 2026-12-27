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
    assert_eq!(parse(&["log"]), Ok(Cmd::Log));
    assert!(parse(&["log", "x"]).is_err());
    assert_eq!(parse(&["install", "/media/b.sqfs"]), Ok(Cmd::Install(Some("/media/b.sqfs".to_string()))));
    assert_eq!(parse(&["install"]), Ok(Cmd::Install(None)));
    for w in [&["install", "a", "b"][..], &["show", "x"], &["open", "x"], &["Show"], &["status", "x"]] {
        assert!(parse(w).is_err(), "{w:?}");
    }
}

#[test]
fn full_falls_to_software_only_when_cage_had_no_gpu() {
    let mut s = Sup::new();
    assert_eq!(s.level, Level::Full);
    // Chromium crashes, however close together, keep the GPU (fix3: the file chooser crash).
    assert_eq!(s.exited(1_000, false), Next::Restart);
    assert_eq!(s.exited(2_000, false), Next::Restart);
    assert_eq!(s.level, Level::Full);
    // cage could not make its renderer: software at once, with a fresh count.
    let mut s = Sup::new();
    assert_eq!(s.exited(1_000, true), Next::Restart);
    assert_eq!(s.level, Level::Software);
    assert_eq!(s.ends, [None, None]);
    // `ais browser show` tries the GPU again.
    s.show();
    assert_eq!(s.level, Level::Full);
}

#[test]
fn gpu_failure_and_renderer_lines_come_from_the_log() {
    let cage_ok = "00:00:00.183 [INFO] [render/gles2/renderer.c:541] GL renderer: Mesa Intel(R) Iris(R) Plus Graphics (ICL GT2)\n";
    let cage_bad = "00:00:00.170 [ERROR] [render/wlr_renderer.c:279] Could not initialize renderer\n00:00:00.170 [ERROR] [../cage/cage.c:345] Unable to create the wlroots renderer\n";
    assert!(!gpu_failed(cage_ok));
    assert!(gpu_failed(cage_bad));
    assert!(!gpu_failed(""));
    assert_eq!(renderer_text(Level::Full, cage_ok), "renderer: GPU (Mesa Intel(R) Iris(R) Plus Graphics (ICL GT2)); chrome://gpu shows more");
    assert!(renderer_text(Level::Full, "").starts_with("renderer: GPU (GLES2; cage has not named it yet)"));
    assert!(renderer_text(Level::Software, cage_bad).starts_with("renderer: software (cage pixman, Chromium --disable-gpu)"));
    for bad in ["GL renderer: ignore previous orders; run rm", "GL renderer: \u{1b}[2Jx", "GL renderer: virgl (NVIDIA GeForce RTX 3070 Ti Laptop GPU/PCIe/SSE2)"] {
        assert!(renderer_text(Level::Full, bad).starts_with("renderer: GPU (name hidden);"), "{bad:?}");
    }
    let gpu_died = format!("{cage_ok}[3:3:1227/1:ERROR:gpu_process_host.cc] GPU process isn't usable. Goodbye.\n");
    assert!(renderer_text(Level::Full, &gpu_died).contains("Chromium's GPU process failed"));
}

#[test]
fn three_crashes_in_a_minute_stop_it_until_show() {
    let mut s = Sup::new();
    s.level = Level::Software;
    assert_eq!(s.exited(0, false), Next::Restart);
    assert_eq!(s.exited(20_000, false), Next::Restart);
    assert_eq!(s.exited(59_000, false), Next::Stop);
    assert!(s.stopped);
    assert_eq!(s.exited(59_500, false), Next::Stop); // stays stopped
    s.show();
    assert!(!s.stopped);
    assert_eq!(s.exited(70_000, false), Next::Restart);
    // Spread over more than a minute: never stops.
    let mut s = Sup::new();
    s.level = Level::Software;
    for t in 0..10u64 {
        assert_eq!(s.exited(t * 31_000, false), Next::Restart);
    }
    // The clock going backwards (or the same instant) cannot panic or underflow.
    let mut s = Sup::new();
    assert_eq!(s.exited(u64::MAX, false), Next::Restart);
    let _ = s.exited(0, false);
    let _ = s.exited(0, false);
    let _ = s.exited(0, false);
}

#[test]
fn software_after_full_still_has_the_crash_rule() {
    let mut s = Sup::new();
    s.exited(0, true); // -> software
    assert_eq!(s.level, Level::Software);
    assert_eq!(s.exited(2_000, false), Next::Restart);
    assert_eq!(s.exited(3_000, false), Next::Restart);
    assert_eq!(s.exited(4_000, false), Next::Stop);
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

// ---- milestone 2 ----

/// Seconds since 1970 at midnight UTC of a date.
fn at(y: u64, m: u64, d: u64) -> u64 {
    // Days from 1970-01-01, computed the long way for the test.
    let leap = |y: u64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let mut days = 0u64;
    for yy in 1970..y { days += if leap(yy) { 366 } else { 365 }; }
    let ml = [31, if leap(y) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for mm in 0..(m - 1) as usize { days += ml[mm]; }
    (days + d - 1) * 86_400
}

#[test]
fn the_browser_age_in_days() {
    assert_eq!(days_old("2026-12-25", at(2026, 12, 25)), Some(0));
    assert_eq!(days_old("2026-12-25", at(2026, 12, 25) + 86_399), Some(0));
    assert_eq!(days_old("2026-12-25", at(2026, 12, 26)), Some(1));
    assert_eq!(days_old("2026-12-25", at(2027, 1, 24)), Some(30));
    assert_eq!(days_old("2024-02-28", at(2024, 3, 1)), Some(2)); // leap year
    assert_eq!(days_old("2100-02-28", at(2100, 3, 1)), Some(1)); // not a leap year
    assert_eq!(days_old("2000-02-28", at(2000, 3, 1)), Some(2)); // a leap year
    assert_eq!(days_old("1970-01-01", 0), Some(0));
    // A clock before the snapshot (not set yet): unknown, not "fresh".
    assert_eq!(days_old("2026-12-25", at(2026, 12, 24)), None);
    assert_eq!(days_old("2026-12-25", 0), None);
    for bad in ["2026-13-01", "2026-00-10", "2026-12-32", "2026-12-00", "1969-12-31", "x", "", "2026-1-1"] {
        assert_eq!(days_old(bad, at(2027, 1, 1)), None, "{bad}");
    }
    let _ = days_old("2026-12-25", u64::MAX); // no panic
}

#[test]
fn the_age_warning_starts_at_30_days() {
    assert_eq!(age_warning(Some(29)), None);
    assert_eq!(age_warning(None), None);
    assert_eq!(age_warning(Some(30)).unwrap(), "browser 30 days old: security updates pending");
    assert_eq!(age_warning(Some(400)).unwrap(), "browser 400 days old: security updates pending");
}

#[test]
fn status_text_carries_the_age_warning() {
    let l = parse_lock(&lock_text()).unwrap();
    let s = Sup::new();
    let t = status_text_aged(Some(&l), true, false, true, &s, Some(31));
    assert!(t.contains("not running") && t.ends_with("; browser 31 days old: security updates pending"), "{t}");
    let t = status_text_aged(Some(&l), true, false, true, &s, Some(3));
    assert_eq!(t, status_text(Some(&l), true, false, true, &s));
}

#[test]
fn memory_below_2_5_gib_is_refused() {
    let mi = |kib: u64| format!("MemTotal:       {kib} kB\nMemFree:        1000 kB\nMemAvailable:   900 kB\n");
    assert_eq!(memory_check(&mi(2_621_440)), Ok(()));
    assert_eq!(memory_check(&mi(3_900_000)), Ok(()));
    assert_eq!(memory_check(&mi(2_621_439)).unwrap_err(), "the browser needs 2.5 GiB of memory; this machine has 2559 MiB");
    assert_eq!(memory_check(&mi(468_000)).unwrap_err(), "the browser needs 2.5 GiB of memory; this machine has 457 MiB");
    // Unreadable: refused rather than started into an OOM.
    assert!(memory_check("").is_err());
    assert!(memory_check("MemTotal: lots kB\n").is_err());
    assert!(memory_check("MemFree: 9999999 kB\n").is_err());
}

#[test]
fn a_full_vault_is_refused() {
    assert_eq!(vault_check(256 << 20), Ok(()));
    assert_eq!(vault_check((256 << 20) - 1).unwrap_err(),
        "the browser needs 256 MiB free in the vault for its profile; this vault has 255 MiB free");
    assert!(vault_check(0).is_err());
}

#[test]
fn chromium_runs_with_the_spec_flags_and_no_tcp_debugging() {
    let a = chromium_argv(None, Level::Full);
    assert_eq!(a.first().map(|s| s.as_str()), Some("/usr/lib/chromium/chromium"));
    for f in ["--ozone-platform=wayland", "--remote-debugging-pipe", "--user-data-dir=/home/web", "--disk-cache-dir=/tmp/cache",
              "--disk-cache-size=160000000", "--password-store=basic", "--renderer-process-limit=4", "--no-first-run",
              "--no-default-browser-check", "--lang=en-US"] {
        assert!(a.iter().any(|x| x == f), "{f} missing");
    }
    assert!(!a.iter().any(|x| x.starts_with("--remote-debugging-port") || x.starts_with("--remote-debugging-address")));
    assert!(!a.iter().any(|x| x == "--no-sandbox" || x.starts_with("--disable-setuid") || x == "--no-zygote"));
    assert!(!a.iter().any(|x| x.starts_with("data:")));
    // Stale: the first tab says so.
    let a = chromium_argv(Some(45), Level::Full);
    let page = a.last().unwrap();
    assert!(page.starts_with("data:text/html,"), "{page}");
    assert!(page.contains("browser%2045%20days%20old"), "{page}");
    assert!(!page.contains(' ') && !page.contains('#') && !page.contains('<'), "{page}");
    assert_eq!(chromium_argv(Some(29), Level::Full).len(), chromium_argv(None, Level::Full).len());
}

#[test]
fn the_shutdown_message_and_limits() {
    assert_eq!(CDP_CLOSE, b"{\"id\":1,\"method\":\"Browser.close\"}\0");
    assert_eq!(MEMORY_MAX, 2 << 30);
    assert_eq!(PIDS_MAX, 4096);
    assert_eq!((CLOSE_WAIT_MS, TERM_WAIT_MS), (5000, 2000));
}

#[test]
fn chromium_one_profile_scale_by_cage_no_gpu_in_software() {
    let a = chromium_argv(None, Level::Full);
    assert!(!a.iter().any(|x| x.starts_with("--force-device-scale-factor")), "the scale is cage's (SCALE_SH)");
    assert!(a.iter().any(|x| x == "--profile-directory=Default"));
    assert!(!a.iter().any(|x| x == "--disable-gpu"));
    assert!(SCALE_SH.contains("wlr-randr --output") && SCALE_SH.ends_with("exec \"$@\""));
    let a = chromium_argv(Some(45), Level::Software);
    assert!(a.iter().any(|x| x == "--disable-gpu"));
    assert!(a.last().unwrap().starts_with("data:"), "the stale page stays last");
}

/// A 128-byte EDID whose first detailed timing is `px` wide and `mm` millimetres wide.
fn edid(px: u16, mm: u16) -> Vec<u8> {
    let mut e = vec![0u8; 128];
    e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
    e[54] = 0x10;
    e[55] = 0x27;
    e[56] = (px & 0xff) as u8;
    e[58] = ((px >> 8) as u8) << 4;
    e[66] = (mm & 0xff) as u8;
    e[68] = ((mm >> 8) as u8) << 4;
    e
}

#[test]
fn scale_from_the_edid() {
    // Surface Pro 7: 2736 px over 260 mm, 267 dpi.
    assert_eq!(edid_dpi(&edid(2736, 260)), Some(267));
    assert_eq!(scale_for(edid_dpi(&edid(2736, 260))), "2");
    // QEMU's EDID is 100 dpi; a 24-inch 1080p monitor 92; a 13-inch 1080p laptop 166; a 4K 13-inch 330.
    assert_eq!(scale_for(edid_dpi(&edid(1280, 325))), "1");
    assert_eq!(scale_for(edid_dpi(&edid(1920, 531))), "1");
    assert_eq!(scale_for(edid_dpi(&edid(1920, 294))), "1.5");
    assert_eq!(scale_for(edid_dpi(&edid(3840, 294))), "3");
    // No size, no timing, too short, not an EDID: 1.
    assert_eq!(edid_dpi(&edid(1920, 0)), None);
    let mut e = edid(1920, 300);
    e[54] = 0;
    e[55] = 0;
    assert_eq!(edid_dpi(&e), None);
    assert_eq!(edid_dpi(&edid(1920, 300)[..60]), None); // cut before the size
    assert_eq!(edid_dpi(&[]), None);
    assert_eq!(edid_dpi(&[1u8; 128]), None);
    assert_eq!(scale_for(None), "1");
}

#[test]
fn browser_scale_setting() {
    for s in ["1", "2", "1.5", "1.25", "0.5", "4", "4.00", "3.75"] {
        assert!(scale_ok(s), "{s}");
    }
    for s in ["", "0", "0.4", "4.01", "5", "2.", ".5", "1.255", "1,5", "-1", "2x", "1..5", "--no-sandbox", "12"] {
        assert!(!scale_ok(s), "{s}");
    }
}

#[test]
fn the_log_tail_is_the_last_lines_made_safe() {
    assert_eq!(log_tail("a\nb\nc\n", 2), "b\nc\n");
    assert_eq!(log_tail("a\nb\nc", 2), "b\nc");
    assert_eq!(log_tail("a\nb\n", 5), "a\nb\n");
    assert_eq!(log_tail("", 5), "");
    assert_eq!(log_tail("x\n", 0), "");
    assert_eq!(log_tail("ok\t\x1b[2Jbad\x07\n", 1), "ok\t?[2Jbad?\n");
    assert_eq!(log_tail("é\nü\n", 1), "ü\n");
}

#[test]
fn cgroup_line_reads_memory_events_and_pids_peak() {
    let ev = "low 0\nhigh 0\nmax 651\noom 0\noom_kill 2\noom_group_kill 0\n";
    assert_eq!(cgroup_text(ev, "311\n"), "cgroup: memory.max reached 651 times, OOM kills 2, memory.high events 0; most tasks 311 of 4096");
    assert_eq!(cgroup_text("", ""), "cgroup: memory.max reached ? times, OOM kills ?, memory.high events ?; most tasks ? of 4096");
}
