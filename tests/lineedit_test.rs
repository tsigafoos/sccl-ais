#[path = "../src/lineedit.rt"]
mod lineedit;
use lineedit::*;

fn feed(keys: &[u8], hist: &mut Vec<String>) -> Read {
    let mut it = keys.iter().copied();
    let mut screen = String::new();
    read_line("> ", &|| 80, hist, &mut || it.next(), &mut |s: &str| screen.push_str(s), &mut || {})
}
/// Like feed, and counts the paste hook's calls.
fn feed_paste(keys: &[u8]) -> (Read, usize) {
    let mut it = keys.iter().copied();
    let mut pastes = 0;
    let r = read_line("> ", &|| 80, &mut Vec::new(), &mut || it.next(), &mut |_: &str| {}, &mut || pastes += 1);
    (r, pastes)
}
const CTRL_SHIFT_C: &[u8] = b"\x1b[27;6;99~";
const CTRL_SHIFT_V: &[u8] = b"\x1b[27;6;118~";
fn line(s: &str) -> Read { Read::Line(s.to_string()) }
const UP: &[u8] = b"\x1b[A";
const DOWN: &[u8] = b"\x1b[B";
const LEFT: &[u8] = b"\x1b[D";

#[test]
fn typing_and_enter() {
    let mut h = Vec::new();
    assert_eq!(feed(b"ls -1\r", &mut h), line("ls -1"));
    assert_eq!(h, ["ls -1"]);
}

#[test]
fn up_and_down_walk_history_and_keep_the_draft() {
    let mut h = vec!["one".to_string(), "two".to_string()];
    assert_eq!(feed(&[UP, b"\r"].concat(), &mut h), line("two"));
    let mut h = vec!["one".to_string(), "two".to_string()];
    assert_eq!(feed(&[UP, UP, UP, b"\r"].concat(), &mut h), line("one"));
    let mut h = vec!["one".to_string(), "two".to_string()];
    assert_eq!(feed(&[b"dra".as_slice(), UP, UP, DOWN, DOWN, b"ft\r"].concat(), &mut h), line("draft"));
}

#[test]
fn editing_in_the_middle() {
    let mut h = Vec::new();
    assert_eq!(feed(&[b"ac".as_slice(), LEFT, b"b\r"].concat(), &mut h), line("abc"));
    assert_eq!(feed(b"abx\x7fc\r", &mut h), line("abc"));
    assert_eq!(feed(&[b"abc".as_slice(), b"\x01", b"\x1b[3~", b"\r"].concat(), &mut h), line("bc"));
    assert_eq!(feed(b"junk\x15ok\r", &mut h), line("ok"));
}

#[test]
fn ctrl_keys_and_utf8() {
    let mut h = Vec::new();
    assert_eq!(feed(b"\x04", &mut h), Read::End);
    assert_eq!(feed(b"oops\x03", &mut h), line(""));
    assert_eq!(feed("caf\u{e9}\x7f\u{e8}\r".as_bytes(), &mut h), line("caf\u{e8}"));
    assert_eq!(feed(b"a\tb\r", &mut h), line("ab"));
}

#[test]
fn history_skips_blanks_and_repeats_and_is_capped() {
    let mut h = Vec::new();
    remember(&mut h, "  ");
    remember(&mut h, "ls");
    remember(&mut h, "ls");
    assert_eq!(h, ["ls"]);
    for i in 0..600 { remember(&mut h, &format!("c{i}")); }
    assert_eq!(h.len(), MAX_HISTORY);
    assert_eq!(h.last().unwrap(), "c599");
}

/// A tiny terminal: applies CR, LF, ESC[nA/B/C/D, ESC[J, ESC[K and printable text with auto-wrap,
/// so the test sees what the screen shows.
fn screen(bytes: &str, w: usize, h: usize) -> Vec<String> {
    let mut g = vec![vec![' '; w]; h];
    let (mut r, mut c, mut pending) = (0usize, 0usize, false);
    let cs: Vec<char> = bytes.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let ch = cs[i];
        if ch == '\x1b' && cs.get(i + 1) == Some(&'[') {
            let mut j = i + 2; let mut n = 0usize; let mut has = false;
            while cs[j].is_ascii_digit() { n = n * 10 + cs[j].to_digit(10).unwrap() as usize; j += 1; has = true; }
            let n1 = if has { n } else { 1 };
            match cs[j] {
                'A' => r = r.saturating_sub(n1), 'B' => r += n1, 'C' => c = (c + n1).min(w - 1), 'D' => c = c.saturating_sub(n1),
                'J' => { for x in c..w { g[r][x] = ' '; } for y in r + 1..h { g[y] = vec![' '; w]; } }
                'K' => for x in c..w { g[r][x] = ' ' },
                _ => {}
            }
            pending = false; i = j + 1; continue;
        }
        match ch {
            '\r' => { c = 0; pending = false; }
            '\n' => { r += 1; pending = false; }
            _ => {
                if pending { r += 1; c = 0; pending = false; }
                g[r][c] = ch;
                if c == w - 1 { pending = true; } else { c += 1; }
            }
        }
        i += 1;
    }
    g.into_iter().map(|row| row.into_iter().collect::<String>().trim_end().to_string()).filter(|l| !l.is_empty()).collect()
}

fn run_screen(keys: &[u8], w: usize) -> (Read, Vec<String>) {
    let mut it = keys.iter().copied();
    let mut out = String::new();
    let mut h = Vec::new();
    let r = read_line("$ ", &|| w, &mut h, &mut || it.next(), &mut |s: &str| out.push_str(s), &mut || {});
    (r, screen(&out, w, 20))
}

#[test]
fn wrapped_line_edits_in_place() {
    // 10 columns: "$ " + 14 chars wraps onto a second row. Left arrows and an insert must not add rows.
    let keys = [b"abcdefghijklmn".as_slice(), LEFT, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT, b"X\r"].concat();
    let (r, rows) = run_screen(&keys, 10);
    assert_eq!(r, line("abcdeXfghijklmn"));
    assert_eq!(rows, ["$ abcdeXfg", "hijklmn"]);
}

#[test]
fn exact_width_and_history_on_wrapped_lines() {
    let (r, rows) = run_screen(b"abcdefgh\x7fh\r", 10); // fills the row exactly
    assert_eq!(r, line("abcdefgh"));
    assert_eq!(rows, ["$ abcdefgh"]);
    let mut out = String::new();
    let mut h = vec!["a long command that wraps".to_string(), "ls".to_string()];
    let mut it = [UP, UP, DOWN].concat().into_iter();
    let _ = read_line("$ ", &|| 10, &mut h, &mut || it.next(), &mut |s: &str| out.push_str(s), &mut || {});
    assert_eq!(screen(&out, 10, 20), ["$ ls"]);
}

#[test]
fn ctrl_shift_v_pastes_once_and_is_consumed_whole() {
    assert_eq!(feed_paste(&[b"ab".as_slice(), CTRL_SHIFT_V, b"c\r"].concat()), (line("abc"), 1));
}

#[test]
fn ctrl_shift_c_changes_nothing() {
    assert_eq!(feed_paste(&[b"ab".as_slice(), CTRL_SHIFT_C, b"c\r"].concat()), (line("abc"), 0));
}

#[test]
fn plain_ctrl_c_still_drops_the_line() {
    assert_eq!(feed_paste(b"oops\x03"), (line(""), 0));
}

#[test]
fn unknown_csi_tilde_is_ignored_as_before() {
    assert_eq!(feed_paste(b"ab\x1b[5~c\r"), (line("abc"), 0));
    assert_eq!(feed_paste(b"ab\x1b[27;6;100~c\r"), (line("abc"), 0));
}

#[test]
fn ctrl_z_and_ctrl_backslash_are_ignored() {
    // With ISIG off at the prompt these arrive as bytes; they must not enter the line.
    assert_eq!(feed_paste(b"a\x1ab\x1cc\r"), (line("abc"), 0));
}

#[test]
fn ctrl_l_redraws_the_prompt_and_keeps_the_line() {
    let mut h = Vec::new();
    assert_eq!(feed(b"ab\x0cc\r", &mut h), line("abc"));
    // After Ctrl-L the prompt and line are drawn again, once, and editing goes on.
    let (r, rows) = run_screen(b"ab\x0cc\r", 20);
    assert_eq!(r, line("abc"));
    assert_eq!(rows, ["$ abc"]);
}

/// A window made narrow after the prompt was drawn: the line still wraps in place.
#[test]
fn a_new_width_counts_from_the_next_key() {
    let width = std::cell::Cell::new(80);
    let mut it = b"abcdefghijklmn\r".iter().copied();
    let mut out = String::new();
    let _ = read_line("$ ", &|| width.get(), &mut Vec::new(), &mut || { width.set(10); it.next() }, &mut |s: &str| out.push_str(s), &mut || {});
    assert_eq!(screen(&out, 10, 20), ["$ abcdefgh", "ijklmn"]);
}
