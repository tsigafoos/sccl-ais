#[path = "../src/lineedit.rt"]
mod lineedit;
use lineedit::*;

fn feed(keys: &[u8], hist: &mut Vec<String>) -> Read {
    let mut it = keys.iter().copied();
    let mut screen = String::new();
    read_line("> ", hist, &mut || it.next(), &mut |s: &str| screen.push_str(s))
}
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
