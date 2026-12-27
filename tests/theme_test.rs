#[path = "../src/theme.rt"]
mod theme;
use theme::*;

const FULL: &str = "bg=#0f1a1c\npanel=#142326\ntitle=#2c4a45\ntitle_text=#cfe9e1\ntext=#d6e2df\ndim=#6f8783\naccent=#7fd1b9\nwarn=#e0a458\napprove=#e06c6c\n";

#[test]
fn teal_is_the_rulings_colours() {
    let t = builtin("teal").unwrap();
    assert_eq!((t.bg, t.panel, t.title, t.title_text, t.text), (0x0f1a1c, 0x142326, 0x2c4a45, 0xcfe9e1, 0xd6e2df));
    assert_eq!((t.dim, t.accent, t.warn, t.approve), (0x6f8783, 0x7fd1b9, 0xe0a458, 0xe06c6c));
    assert_eq!(NAMES[0], "teal");
}

#[test]
fn every_name_is_built_in() {
    for n in NAMES { assert!(builtin(n).is_some(), "{n}"); }
    assert!(builtin("pink").is_none());
}

#[test]
fn a_full_file_parses_to_teal() {
    assert_eq!(parse(FULL).unwrap(), builtin("teal").unwrap());
    let spaced = format!("# mine\n\n{}", FULL.replace('=', " = ").replace("#7fd1b9", "#7FD1B9"));
    assert_eq!(parse(&spaced).unwrap(), builtin("teal").unwrap());
}

#[test]
fn refusals_name_the_line_or_key() {
    let e = parse(&format!("{FULL}glow=#ffffff\n")).unwrap_err();
    assert!(e.contains("line 10") && e.contains("unknown key glow"), "{e}");
    let e = parse(&FULL.replace("#e0a458", "#e0a45")).unwrap_err();
    assert!(e.contains("line 8") && e.contains("warn"), "{e}");
    let e = parse(&FULL.replace("#e0a458", "e0a4588")).unwrap_err();
    assert!(e.contains("line 8"), "{e}");
    let e = parse(&FULL.replace("#e0a458", "#e0a45g")).unwrap_err();
    assert!(e.contains("line 8"), "{e}");
    let e = parse(&format!("{FULL}bg=#000000\n")).unwrap_err();
    assert!(e.contains("line 10") && e.contains("twice"), "{e}");
    let e = parse(&FULL.replace("approve=#e06c6c\n", "")).unwrap_err();
    assert!(e.contains("approve is missing"), "{e}");
    let e = parse(&FULL.replace("dim=#6f8783", "dim #6f8783")).unwrap_err();
    assert!(e.contains("line 6"), "{e}");
    let big = format!("{FULL}{}", "#".repeat(MAX_BYTES));
    assert!(parse(&big).unwrap_err().contains("4096"));
    assert!(parse("").is_err());
}

#[test]
fn colours() {
    assert_eq!(color("#000000"), Some(0));
    assert_eq!(color("#FfFfFf"), Some(0xffffff));
    assert_eq!(color("#12345"), None);
    assert_eq!(color("123456"), None);
    assert_eq!(color("#12345é"), None);
}

#[test]
fn every_built_in_is_readable_and_mono_approve_stands_out() {
    for n in NAMES {
        let t = builtin(n).unwrap();
        assert_eq!(unreadable(&t), None, "{n}");
    }
    let m = builtin("mono").unwrap();
    assert!(luma(m.approve) >= luma(m.text) + 48, "mono approve must stand out from text");
}

#[test]
fn a_theme_that_hides_text_is_refused() {
    assert_eq!(luma(0xffffff), 255);
    assert_eq!(luma(0), 0);
    // Text the colour of the panel: hidden.
    let e = parse(&FULL.replace("text=#d6e2df", "text=#142326")).unwrap_err();
    assert!(e.contains("text on") && e.contains("hard to read"), "{e}");
    // Approve? close to bg.
    let e = parse(&FULL.replace("approve=#e06c6c", "approve=#1a1a1a")).unwrap_err();
    assert!(e.contains("approve on bg"), "{e}");
    // A title bar the colour of its text.
    let e = parse(&FULL.replace("title=#2c4a45", "title=#cfe9e0")).unwrap_err();
    assert!(e.contains("on title"), "{e}");
    // The focused title, bg on accent.
    let e = parse(&FULL.replace("accent=#7fd1b9", "accent=#1f2a2c")).unwrap_err();
    assert!(e.contains("bg on accent"), "{e}");
}

#[test]
fn boot_file_names_a_built_in_or_teal() {
    assert_eq!(BOOT_FILE, "ais-theme.txt");
    assert_eq!(boot_name("amber\n"), "amber");
    assert_eq!(boot_name("  mono "), "mono");
    assert_eq!(boot_name("teal"), "teal");
    for bad in ["", "Amber", "amber mono", "red", "\u{0}", "amberamber"] {
        assert_eq!(boot_name(bad), "teal", "{bad:?}");
    }
    for n in NAMES {
        assert!(builtin(boot_name(n)).is_some());
    }
}
