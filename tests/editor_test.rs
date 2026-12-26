#[path = "../src/editor.rt"]
mod editor;
use editor::*;

fn ed(t: &str) -> Editor { Editor::new(t, 10, 40) }
fn typ(e: &mut Editor, s: &str) {
    for c in s.chars() {
        e.key(if c == '\n' { Key::Enter } else { Key::Char(c) });
    }
}
fn keys(e: &mut Editor, k: &[fn() -> Key]) { for f in k { e.key(f()); } }

#[test]
fn round_trip() {
    for t in ["", "a", "a\n", "a\nb", "é漢\n", "\n", "a\n\n", "x\r\ny\r\n", "\t\n"] {
        assert_eq!(ed(t).text(), t, "{t:?}");
    }
}

#[test]
fn insert_and_backspace_join() {
    let mut e = ed("ab\ncd");
    e.key(Key::Down);
    typ(&mut e, "X");
    assert_eq!(e.text(), "ab\nXcd");
    assert!(e.dirty());
    e.key(Key::Backspace);
    e.key(Key::Backspace); // joins with the line above
    assert_eq!(e.text(), "abcd");
    assert_eq!(e.cursor(), (3, 1));
    e.key(Key::End);
    e.key(Key::Delete); // nothing to join
    assert_eq!(e.text(), "abcd");
    let mut f = ed("ab\ncd\n");
    f.key(Key::End);
    f.key(Key::Delete);
    assert_eq!(f.text(), "abcd\n");
}

#[test]
fn unicode_columns() {
    let mut e = ed("é漢x");
    e.key(Key::Right);
    e.key(Key::Right);
    e.key(Key::Backspace);
    assert_eq!(e.text(), "éx");
    typ(&mut e, "ü");
    assert_eq!(e.text(), "éüx");
}

#[test]
fn enter_splits() {
    let mut e = ed("hello");
    e.key(Key::Right);
    e.key(Key::Right);
    e.key(Key::Enter);
    assert_eq!(e.text(), "he\nllo");
    assert_eq!(e.cursor(), (1, 2));
    e.key(Key::End);
    e.key(Key::Enter);
    assert_eq!(e.text(), "he\nllo\n");
}

#[test]
fn up_down_remember_column() {
    let mut e = ed("abcdef\nab\nabcdef");
    e.key(Key::End);
    e.key(Key::Down);
    assert_eq!(e.cursor(), (3, 2));
    e.key(Key::Down);
    assert_eq!(e.cursor(), (7, 3));
    e.key(Key::Up);
    e.key(Key::Up);
    assert_eq!(e.cursor(), (7, 1));
    e.key(Key::Up); // top line: stays
    assert_eq!(e.cursor(), (7, 1));
}

#[test]
fn home_end() {
    let mut e = ed("abc");
    e.key(Key::End);
    assert_eq!(e.cursor(), (4, 1));
    e.key(Key::Home);
    assert_eq!(e.cursor(), (1, 1));
    e.key(Key::Left); // start of file: stays
    assert_eq!(e.cursor(), (1, 1));
}

#[test]
fn page_keys_clamp() {
    let text: String = (0..25).map(|i| format!("{i}\n")).collect();
    let mut e = Editor::new(&text, 5, 20);
    e.key(Key::PgDn);
    assert!(e.status("f").contains("Ln 5,"));
    for _ in 0..10 { e.key(Key::PgDn); }
    assert!(e.status("f").contains("Ln 25,"));
    assert_eq!(e.cursor().1, 5);
    for _ in 0..10 { e.key(Key::PgUp); }
    assert!(e.status("f").contains("Ln 1,"));
    assert_eq!(e.cursor(), (1, 1));
}

#[test]
fn scroll_keeps_cursor_in_view() {
    let text: String = (0..20).map(|i| format!("line{i}\n")).collect();
    let mut e = Editor::new(&text, 4, 20);
    for _ in 0..6 { e.key(Key::Down); }
    assert_eq!(e.cursor(), (1, 4));
    let v = e.view();
    assert_eq!(v.len(), 4);
    assert_eq!(v[3], "line6");
    assert_eq!(v[0], "line3");
    for _ in 0..5 { e.key(Key::Up); }
    assert_eq!(e.cursor(), (1, 1));
    assert_eq!(e.view()[0], "line1");
    // horizontal: a long line scrolls to the cursor
    let mut h = Editor::new("0123456789abcdef", 2, 5);
    h.key(Key::End);
    assert_eq!(h.view()[0], "cdef");
    assert_eq!(h.cursor(), (5, 1));
    assert_eq!(h.view()[1], "");
}

#[test]
fn tabs_expand_in_view_only() {
    let mut e = ed("a\tb");
    assert_eq!(e.view()[0], "a   b");
    e.key(Key::End);
    assert_eq!(e.cursor(), (6, 1));
    e.key(Key::Home);
    e.key(Key::Tab);
    assert_eq!(e.text(), "\ta\tb");
    assert_eq!(e.view()[0], "    a   b");
    assert_eq!(e.cursor(), (5, 1));
    // control chars never reach the terminal raw
    assert_eq!(ed("x\x1b[2Jy\r").view()[0], "x?[2Jy?");
}

#[test]
fn click_on_status_row_stays_in_view() {
    let t: String = (0..30).map(|i| format!("l{i}\n")).collect();
    let mut e = ed(&t); // 10 text rows; row 11 is the status line
    e.click(1, 11);
    assert!(e.status("f").contains("Ln 10,"), "{}", e.status("f"));
    e.click(1, u16::MAX);
    assert!(e.status("f").contains("Ln 10,"));
}

#[test]
fn click_clamps() {
    let mut e = ed("abc\nde\n");
    e.click(30, 2);
    assert_eq!(e.cursor(), (3, 2));
    e.click(2, 1);
    assert_eq!(e.cursor(), (2, 1));
    e.click(1, 50); // past the last line
    assert!(e.status("f").contains("Ln 2,"));
    typ(&mut e, "Z");
    assert_eq!(e.text(), "abc\nZde\n");
}

#[test]
fn select_then_type_clears() {
    let mut e = ed("abc\ndef");
    e.select(1, 1, 3, 2);
    assert_eq!(e.selection(), Some(((0, 0), (2, 1))));
    typ(&mut e, "x");
    assert_eq!(e.selection(), None);
    assert_eq!(e.text(), "xabc\ndef");
}

#[test]
fn find_wraps_once() {
    let mut e = ed("foo\nbar foo\nbaz");
    assert!(e.find_next("foo"));
    assert_eq!(e.cursor(), (5, 2));
    assert!(e.find_next("foo")); // wraps to the top
    assert_eq!(e.cursor(), (1, 1));
    assert!(e.find_next("foo"));
    assert_eq!(e.cursor(), (5, 2));
    assert!(!e.find_next("nope"));
    assert_eq!(e.cursor(), (5, 2));
    assert!(!e.find_next(""));
    let mut one = ed("only");
    assert!(one.find_next("only")); // the match under the cursor, after wrapping
    assert_eq!(one.cursor(), (1, 1));
    let mut u = ed("é漢 x漢");
    assert!(u.find_next("漢"));
    assert_eq!(u.cursor(), (2, 1));
    assert!(u.find_next("漢"));
    assert_eq!(u.cursor(), (5, 1));
}

#[test]
fn quit_and_save_effects() {
    let mut e = ed("a");
    assert!(matches!(e.key(Key::Quit), Effect::Quit));
    typ(&mut e, "b");
    assert!(matches!(e.key(Key::Quit), Effect::AskSave));
    assert!(matches!(e.key(Key::Save), Effect::Save));
    assert!(matches!(e.key(Key::Find), Effect::FindPrompt));
    assert!(matches!(e.key(Key::Paste), Effect::None));
    e.mark_saved();
    assert!(!e.dirty());
    assert!(matches!(e.key(Key::Quit), Effect::Quit));
}

#[test]
fn status_line() {
    let mut e = Editor::new("ab\ncdefgh\n", 5, 80);
    e.key(Key::Down);
    keys(&mut e, &[|| Key::Right, || Key::Right]);
    assert_eq!(e.status("notes.txt"), "notes.txt  Ln 2, Col 3  ^S save  ^Q quit  ^F find  Alt+W wrap");
    typ(&mut e, "x");
    assert_eq!(e.status("notes.txt"), "notes.txt  Ln 2, Col 4  [modified]  ^S save  ^Q quit  ^F find  Alt+W wrap");
    assert_eq!(Editor::new("", 1, 4).status("notes.txt"), "note");
}

#[test]
fn tiny_area_extremes() {
    let mut e = Editor::new("é\t漢\nab", 1, 1);
    for k in [Key::End, Key::Down, Key::PgDn, Key::PgUp, Key::Right, Key::Right, Key::Right, Key::Backspace, Key::Delete, Key::Enter, Key::Tab] {
        e.key(k);
        assert_eq!(e.view().len(), 1);
        let (x, y) = e.cursor();
        assert!(x >= 1 && y >= 1);
    }
    e.click(u16::MAX, u16::MAX);
    e.click(0, 0);
    e.select(0, 0, u16::MAX, u16::MAX);
    let _ = e.view();
    let _ = e.status("");
    let mut z = Editor::new("", 0, 0);
    for k in [Key::Backspace, Key::Delete, Key::Left, Key::Right, Key::Up, Key::Down, Key::PgUp, Key::PgDn] {
        z.key(k);
    }
    assert_eq!(z.text(), "");
    assert_eq!(z.cursor(), (1, 1));
    assert!(!z.find_next("x"));
}

fn dec(b: &[u8]) -> Option<(String, usize)> {
    decode(b).map(|(k, n)| {
        let s = match k {
            Key::Char(c) => format!("Char({c})"),
            Key::Enter => "Enter".into(), Key::Backspace => "Backspace".into(), Key::Delete => "Delete".into(),
            Key::Left => "Left".into(), Key::Right => "Right".into(), Key::Up => "Up".into(), Key::Down => "Down".into(),
            Key::Home => "Home".into(), Key::End => "End".into(), Key::PgUp => "PgUp".into(), Key::PgDn => "PgDn".into(),
            Key::Tab => "Tab".into(), Key::Save => "Save".into(), Key::Quit => "Quit".into(), Key::Find => "Find".into(),
            Key::Paste => "Paste".into(), Key::Esc => "Esc".into(), Key::Ignore => "Ignore".into(),
            Key::Alt(c) => format!("Alt({c})"), Key::AltShift(c) => format!("AltShift({c})"),
            Key::Ctrl(c) => format!("Ctrl({c})"), Key::BackTab => "BackTab".into(),
        };
        (s, n)
    })
}

#[test]
fn decode_keys() {
    let one = |b: &[u8], s: &str| assert_eq!(dec(b), Some((s.to_string(), b.len())), "{b:?}");
    one(b"a", "Char(a)");
    one(&[0x13], "Save");
    one(&[0x11], "Quit");
    one(&[0x06], "Find");
    one(&[0x7f], "Backspace");
    one(&[0x08], "Backspace");
    one(b"\r", "Enter");
    one(b"\n", "Enter");
    one(b"\t", "Tab");
    one(b"\x1b[A", "Up");
    one(b"\x1b[B", "Down");
    one(b"\x1b[C", "Right");
    one(b"\x1bOD", "Left");
    one(b"\x1b[H", "Home");
    one(b"\x1b[F", "End");
    one(b"\x1b[1~", "Home");
    one(b"\x1b[7~", "Home");
    one(b"\x1b[4~", "End");
    one(b"\x1b[8~", "End");
    one(b"\x1b[3~", "Delete");
    one(b"\x1b[5~", "PgUp");
    one(b"\x1b[6~", "PgDn");
    one(b"\x1b[27;6;118~", "Paste");
    one(b"\x1b[27;6;99~", "Ignore"); // copy: selecting has already copied
    // the station's keys with Shift too: the same key as without
    for (shift, plain) in [("\x1b[27;6;113~", "\x11"), ("\x1b[27;6;111~", "\x0f"), ("\x1b[27;6;119~", "\x17"), ("\x1b[27;6;112~", "\x10"),
        ("\x1b[27;6;120~", "\x18"), ("\x1b[27;6;98~", "\x02"), ("\x1b[1;6A", "\x1b[1;5A"), ("\x1b[1;6B", "\x1b[1;5B"), ("\x1b[1;6C", "\x1b[1;5C"), ("\x1b[1;6D", "\x1b[1;5D")] {
        let key = dec(plain.as_bytes()).unwrap().0;
        assert_ne!(key, "Ignore");
        one(shift.as_bytes(), &key);
    }
    one("é".as_bytes(), "Char(é)");
    one("漢".as_bytes(), "Char(漢)");
    one("😀".as_bytes(), "Char(😀)");
    // only the first key is used
    assert_eq!(dec(b"\x1b[Axyz"), Some(("Up".into(), 3)));
    assert_eq!(dec(b"ab"), Some(("Char(a)".into(), 1)));
    assert_eq!(dec(b"\x1bx"), Some(("Esc".into(), 1)));
    one(b"\x1bw", "Alt(w)");
    one(b"\x1b[1;3A", "Alt(↑)");
    one(b"\x1b[1;4D", "AltShift(←)");
    assert_eq!(dec(b"\r\nx"), Some(("Enter".into(), 2)));
    assert_eq!(dec(b"\r"), Some(("Enter".into(), 1)));
    // unknown sequences are ignored, consumed whole
    one(b"\x1b[<0;10;5M", "Ignore");
    one(b"\x1b[?1;2c", "Ignore");
    one(b"\x1b[1;5Z", "Ignore");
    one(b"\x1b[ q", "Ignore");
    assert_eq!(dec(b"\x1b[?1;2cA"), Some(("Ignore".into(), 7)));
    assert_eq!(dec(b"\x1b[12\x01"), Some(("Ignore".into(), 4))); // broken: the control byte stays
    // a runaway sequence is cut at 32 bytes, so None never lasts
    let mut long = b"\x1b[".to_vec();
    long.extend(std::iter::repeat(b'1').take(40));
    assert_eq!(dec(&long), Some(("Ignore".into(), 32)));
    assert_eq!(dec(&long[..31]), None);
    // incomplete: wait for more (a lone ESC too: the caller flushes it after a timeout)
    assert_eq!(dec(b"\x1b"), None);
    assert_eq!(dec(b""), None);
    assert_eq!(dec(b"\x1b["), None);
    assert_eq!(dec(b"\x1b[27;6"), None);
    assert_eq!(dec(&"漢".as_bytes()[..2]), None);
    // invalid UTF-8 is dropped a byte at a time
    assert_eq!(dec(&[0xff, b'a']), Some(("Ignore".into(), 1)));
    assert_eq!(dec(&[0x80]), Some(("Ignore".into(), 1)));
    assert_eq!(dec(&[0xe6, b'a', b'b']), Some(("Ignore".into(), 1)));
    assert_eq!(dec(&[0x01]), Some(("Ignore".into(), 1)));
    // the table editor's structure keys, and Shift+Tab
    for (b, c) in [(0x0e, 'n'), (0x04, 'd'), (0x12, 'r'), (0x0b, 'k'), (0x05, 'e')] {
        assert_eq!(dec(&[b]), Some((format!("Ctrl({c})"), 1)));
    }
    assert_eq!(dec(b"\x1b[Z"), Some(("BackTab".into(), 3)));
}

#[test]
fn ignore_changes_nothing() {
    let mut e = ed("abcdef\nab\nabcdef");
    e.key(Key::End);
    e.key(Key::Down);
    e.select(1, 1, 2, 1);
    assert!(matches!(e.key(Key::Ignore), Effect::None));
    assert!(matches!(e.key(Key::Ctrl('n')), Effect::None));
    assert!(matches!(e.key(Key::BackTab), Effect::None));
    assert!(e.selection().is_some());
    assert!(!e.dirty());
    e.key(Key::Down); // remembered column survives Ignore
    assert_eq!(e.cursor(), (7, 3));
}

#[test]
fn every_edit_clears_selection() {
    for k in [Key::Tab, Key::Enter, Key::Backspace, Key::Delete] {
        let mut e = ed("abc\ndef");
        e.key(Key::Right);
        e.select(1, 1, 3, 2);
        e.key(k);
        assert_eq!(e.selection(), None);
    }
}

#[test]
fn delete_all_keeps_final_newline() {
    let mut e = ed("a\n");
    e.key(Key::Delete);
    assert_eq!(e.text(), "\n");
    assert!(e.dirty());
}

#[test]
fn backspace_at_start_does_nothing() {
    let mut e = ed("ab\ncd");
    e.key(Key::Backspace);
    assert_eq!(e.text(), "ab\ncd");
    assert!(!e.dirty());
    assert_eq!(e.cursor(), (1, 1));
}

#[test]
fn enter_at_column_zero() {
    let mut e = ed("ab\ncd");
    e.key(Key::Down);
    e.key(Key::Enter);
    assert_eq!(e.text(), "ab\n\ncd");
    assert_eq!(e.cursor(), (1, 3));
}

#[test]
fn join_after_multibyte_line() {
    let mut e = ed("é漢\nxy");
    e.key(Key::Down);
    e.key(Key::Backspace);
    assert_eq!(e.text(), "é漢xy");
    assert_eq!(e.cursor(), (3, 1));
    typ(&mut e, "ü");
    assert_eq!(e.text(), "é漢üxy");
}

#[test]
fn left_right_reset_want() {
    let mut e = ed("abcdef\nabcdef");
    e.key(Key::End);
    e.key(Key::Left);
    e.key(Key::Down);
    assert_eq!(e.cursor(), (6, 2));
    e.key(Key::Home);
    e.key(Key::Right);
    e.key(Key::Up);
    assert_eq!(e.cursor(), (2, 1));
}

#[test]
fn decode_station_keys() {
    let one = |b: &[u8], s: &str| assert_eq!(dec(b), Some((s.to_string(), b.len())), "{b:?}");
    one(&[0x0f], "Ctrl(o)");
    one(&[0x17], "Ctrl(w)");
    one(&[0x10], "Ctrl(p)");
    one(&[0x18], "Ctrl(x)");
    one(&[0x02], "Ctrl(b)");
    one(b"\x1b[1;5A", "Ctrl(↑)");
    one(b"\x1b[1;5B", "Ctrl(↓)");
    one(b"\x1b[1;5C", "Ctrl(→)");
    one(b"\x1b[1;5D", "Ctrl(←)");
    one(b"\x1b[1;2C", "Right"); // other modifiers stay plain arrows
}

#[test]
fn ctrl_arrows_move_like_arrows_in_the_editor() {
    let mut e = ed("abc\ndef");
    e.key(Key::Ctrl('→'));
    e.key(Key::Ctrl('↓'));
    assert_eq!(e.cursor(), (2, 2));
    e.key(Key::Ctrl('←'));
    e.key(Key::Ctrl('↑'));
    assert_eq!(e.cursor(), (1, 1));
    assert!(!e.dirty());
}

#[test]
fn lines_render_into_a_panel() {
    let mut e = ed("one\ntwo\tx\n\x1bz");
    let (l, c) = e.lines(6, 2);
    assert_eq!(l, vec!["one".to_string(), "two x".to_string()]);
    assert_eq!(c, (1, 1));
    // The cursor scrolls the view: down two lines in a 2-row panel shows lines 2 and 3.
    e.key(Key::Down);
    e.key(Key::Down);
    let (l, c) = e.lines(6, 2);
    assert_eq!(l, vec!["two x".to_string(), "?z".to_string()]);
    assert_eq!(c, (1, 2));
    // Width clips and scrolls horizontally with the cursor.
    let mut w = ed("abcdefghij");
    w.key(Key::End);
    let (l, c) = w.lines(4, 1);
    assert_eq!(l, vec!["hij".to_string()]);
    assert_eq!(c, (4, 1));
    // Zero sizes are clamped to one cell.
    let (l, _) = w.lines(0, 0);
    assert_eq!(l.len(), 1);
}

// ---- word wrap ----------------------------------------------------------------------------------

fn wrapped(t: &str, rows: u16, cols: u16) -> Editor {
    let mut e = Editor::new(t, rows, cols);
    e.key(Key::Alt('w'));
    assert!(e.wraps());
    e
}

#[test]
fn wrap_breaks_at_words() {
    let e = wrapped("the quick brown fox\nab\n", 6, 11);
    assert_eq!(e.view(), vec!["the quick ", "brown fox", "ab", "", "", ""]);
    // A word longer than the panel is cut; what follows goes on.
    let e = wrapped("a abcdefghijklmnop xy", 4, 9);
    assert_eq!(e.view(), vec!["a ", "abcdefgh", "ijklmnop ", "xy"]);
    // Off again: one row per line, scrolled sideways as before.
    let mut e = wrapped("the quick brown fox", 2, 11);
    e.key(Key::Alt('w'));
    assert_eq!(e.view(), vec!["the quick b", ""]);
    assert!(!e.dirty() && e.status("x").contains("Ln 1") && !e.wraps());
}

#[test]
fn wrap_moves_by_rows_as_seen() {
    let mut e = wrapped("the quick brown fox\nab\nlast", 4, 11);
    e.key(Key::End);
    assert_eq!(e.cursor(), (10, 1), "the row's last character, not the next row");
    e.key(Key::Down);
    assert_eq!(e.cursor(), (10, 2));
    e.key(Key::Down);
    assert_eq!(e.cursor(), (3, 3));
    e.key(Key::Up);
    assert_eq!(e.cursor(), (10, 2), "the remembered cell");
    e.key(Key::Home);
    assert_eq!(e.cursor(), (1, 2));
    typ(&mut e, "X");
    assert_eq!(e.text(), "the quick Xbrown fox\nab\nlast");
    e.key(Key::Left);
    e.key(Key::Left);
    assert_eq!(e.cursor(), (10, 1), "Left goes on into the row above");
    e.key(Key::PgDn);
    assert_eq!(e.cursor(), (5, 4));
    // The mouse, on the rows as seen.
    e.click(3, 2);
    assert_eq!(e.cursor(), (3, 2));
    e.select(1, 2, 3, 3);
    assert_eq!(e.selection(), Some(((10, 0), (2, 1))));
    // Find goes to the row it is in.
    assert!(e.find_next("fox"));
    assert_eq!(e.cursor(), (8, 2));
}

#[test]
fn wrap_leaves_a_cell_for_the_cursor() {
    let mut e = wrapped("abc", 3, 4);
    e.key(Key::End);
    assert_eq!((e.view(), e.cursor()), (vec!["abc".to_string(), "".into(), "".into()], (4, 1)));
    typ(&mut e, " ");
    assert_eq!((e.view()[0].as_str(), e.cursor()), ("abc ", (1, 2)), "a full row: the cursor is in the next");
    typ(&mut e, "d");
    assert_eq!((e.view()[1].as_str(), e.cursor()), ("d", (2, 2)));
}

#[test]
fn wrap_follows_a_resize() {
    let text = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu\n".repeat(30);
    let mut e = wrapped(&text, 10, 60);
    e.key(Key::PgDn);
    e.key(Key::PgDn);
    for (w, h) in [(20, 5), (9, 3), (70, 40), (1, 1), (25, 8)] {
        let (v, (x, y)) = e.lines(w, h);
        assert_eq!(v.len(), h as usize);
        assert!(v.iter().all(|r| r.chars().count() <= w as usize), "{w}x{h}");
        assert!(x >= 1 && x <= w && y >= 1 && y <= h, "{x},{y} in {w}x{h}");
    }
    assert_eq!(e.text(), text);
}

/// Random texts, keys and sizes: the rows are the text, whole words stay whole, the cursor is in view
/// on its own character.
#[test]
fn wrap_at_random() {
    let mut n = 88172645463325252u64;
    let mut r = |k: usize| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; (n % k as u64) as usize };
    for _ in 0..1500 {
        let text: String = (0..r(120)).map(|_| ['a', 'b', 'é', ' ', ' ', '\n', '\t', 'c', 'd'][r(9)]).collect();
        let (rows, cols) = (1 + r(8), 1 + r(24));
        let mut e = wrapped(&text, rows as u16, cols as u16);
        let whole = wrapped(&text, 400, cols as u16).view();
        if !text.contains('\t') {
            assert_eq!(whole.concat(), text.replace('\n', ""), "every character once, {cols}");
        }
        // A row begins inside a word only when that word fills a row by itself.
        if !text.contains(['\t', '\n']) {
            for k in 1..whole.len() {
                let (a, b) = (&whole[k - 1], &whole[k]);
                if !b.is_empty() && !b.starts_with(' ') && !a.ends_with(' ') { assert!(!a.contains(' ') && a.chars().count() >= cols.max(2) - 1, "{a:?} {b:?} {cols}"); }
            }
        }
        for _ in 0..30 {
            match r(14) {
                0 => e.key(Key::Up), 1 => e.key(Key::Down), 2 => e.key(Key::PgUp), 3 => e.key(Key::PgDn),
                4 => e.key(Key::Home), 5 => e.key(Key::End), 6 => e.key(Key::Left), 7 => e.key(Key::Right),
                8 => { e.click(1 + r(30) as u16, 1 + r(10) as u16); Effect::None }
                9 => e.key(Key::Char('x')), 10 => e.key(Key::Char(' ')), 11 => e.key(Key::Enter), 12 => e.key(Key::Backspace),
                _ => e.key(Key::Delete),
            };
            let (x, y) = e.cursor();
            assert!(x >= 1 && x as usize <= cols && y >= 1 && y as usize <= rows, "{x},{y} in {cols}x{rows}");
            let v = e.view();
            assert_eq!(v.len(), rows);
            // Typing a mark and taking it back lands where the cursor is shown.
            let before = e.text();
            e.key(Key::Char('Z'));
            e.key(Key::Left);
            let (x, y) = e.cursor();
            assert_eq!(e.view()[y as usize - 1].chars().nth(x as usize - 1), Some('Z'), "{:?}", e.view());
            e.key(Key::Delete);
            assert_eq!(e.text(), before);
        }
    }
}

/// A 1 MiB file of long lines: a key wraps only what is in view.
#[test]
fn wrap_stays_fast_in_a_long_file() {
    let text = format!("{}\n", "lorem ipsum dolor sit amet ".repeat(20)).repeat(1900);
    let mut e = wrapped(&text, 50, 80);
    let t = std::time::Instant::now();
    for _ in 0..300 { e.key(Key::PgDn); let _ = e.lines(80, 50); }
    for _ in 0..300 { e.key(Key::Char('x')); let _ = e.lines(80, 50); }
    assert!(t.elapsed().as_millis() < 3000, "{:?}", t.elapsed());
}
