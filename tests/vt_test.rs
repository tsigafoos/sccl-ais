#[path = "../src/vt.rt"]
mod vt;
#[path = "../src/lineedit.rt"]
mod lineedit;
#[path = "../src/editor.rt"]
mod editor;
use vt::*;

fn screen(cols: u16, rows: u16, bytes: &[u8]) -> Screen {
    let mut s = Screen::new(cols, rows);
    s.feed(bytes);
    s
}
fn row(s: &Screen, y: usize) -> String {
    text(&s.shown(0)[y]).trim_end().to_string()
}
fn cell(s: &Screen, x: usize, y: usize) -> Cell {
    s.shown(0)[y][x]
}
fn rows(s: &Screen) -> Vec<String> {
    s.shown(0).iter().map(|r| text(r).trim_end().to_string()).collect()
}

// ---- recorded and live transcripts ------------------------------------------------------------

/// GNU ls --color=always, recorded with script(1) on an 80x24 tty (user names changed).
#[test]
fn ls_transcript() {
    let mut s = screen(80, 24, include_bytes!("data/vt/ls.raw"));
    assert_eq!(row(&s, 0), "total 4", "{:?}", rows(&s));
    assert!(row(&s, 2).ends_with("broken -> missing"), "{}", row(&s, 2));
    let b = row(&s, 2).find("broken").unwrap();
    let c = cell(&s, b, 2);
    assert_eq!((c.ch, c.fg, c.bold), ('b', 6, true));
    let d = row(&s, 3).find("dir1").expect(&format!("{:?}", rows(&s)));
    assert_eq!((cell(&s, d, 3).fg, cell(&s, d, 3).bold), (4, true));
    // After the colour ends: default again.
    assert_eq!(cell(&s, d + 4, 3).fg, DEFAULT);
    assert!(row(&s, 7).ends_with("link -> file.txt"));
    let r = row(&s, 8).find("run.sh").unwrap();
    assert_eq!(cell(&s, r, 8).fg, 2);
    assert!(row(&s, 9).starts_with("archive.tar.gz"));
    assert!(row(&s, 9).ends_with("run.sh"));
    assert_eq!(s.cursor(), (0, 10));
    assert!(s.take_replies().is_empty());
}

/// rsh's prompt, drawn by the real line editor: typing, Backspace, Left and an insert.
#[test]
fn rsh_prompt() {
    let keys = b"ls -lx\x7f\x1b[D\x1b[Da\r";
    let mut it = keys.iter().copied();
    let mut out = String::from("\r\n\r\n\r\n\x1b[3A");
    let mut hist = Vec::new();
    let r = lineedit::read_line("rsh:/# ", &|| 40, &mut hist, &mut || it.next(), &mut |s: &str| out.push_str(s), &mut || {});
    assert!(matches!(r, lineedit::Read::Line(ref l) if l == "ls a-l"));
    let mut s = screen(40, 10, out.as_bytes());
    let shown = rows(&s);
    assert!(shown.iter().any(|l| l == "rsh:/# ls a-l"), "{shown:?}");
    assert!(s.take_replies().is_empty());
}

/// The AIS editor's own frames (`edit`): the alternate screen, rows drawn with ESC[n;1H ESC[2K, the
/// reverse-video status line, then back to the shell's screen as it was.
#[test]
fn editor_frames() {
    let (cols, rows_n) = (30u16, 8u16);
    let mut s = screen(cols, rows_n, b"rsh:/# edit /tmp/x\r\n");
    s.feed(b"\x1b[?1049h");
    let ed = editor::Editor::new("hello\nworld", rows_n - 1, cols);
    let mut f = String::from("\x1b[?25l");
    for (i, l) in ed.view().iter().enumerate() {
        f.push_str(&format!("\x1b[{};1H\x1b[2K{l}", i + 1));
    }
    let st: String = ed.status("/tmp/x").chars().chain(std::iter::repeat(' ')).take(cols as usize - 1).collect();
    let (x, y) = ed.cursor();
    f.push_str(&format!("\x1b[{rows_n};1H\x1b[2K\x1b[7m{st}\x1b[0m\x1b[{y};{x}H\x1b[?25h"));
    s.feed(f.as_bytes());
    assert!(s.alt());
    assert_eq!(row(&s, 0), "hello");
    assert_eq!(row(&s, 1), "world");
    assert!(cell(&s, 0, rows_n as usize - 1).reverse);
    assert_eq!(s.cursor(), (x - 1, y - 1));
    assert!(s.cursor_shown());
    s.feed(b"\x1b[0m\x1b[H\x1b[2J\x1b[?25h\x1b[?1049l");
    assert!(!s.alt());
    assert_eq!(row(&s, 0), "rsh:/# edit /tmp/x");
    assert_eq!(s.cursor(), (0, 1));
}

/// The usual 256-colour table, and 24-bit colour.
#[test]
fn colours_256_and_rgb() {
    let mut t = String::new();
    for i in 0..256 {
        t.push_str(&format!("\x1b[48;5;{i}m \x1b[0m"));
        if i % 16 == 15 {
            t.push_str("\r\n");
        }
    }
    let s = screen(20, 20, t.as_bytes());
    for i in 0..256usize {
        assert_eq!(cell(&s, i % 16, i / 16).bg, i as u32);
        assert_eq!(cell(&s, i % 16, i / 16).fg, DEFAULT);
    }
    let s = screen(10, 2, b"\x1b[38;2;1;2;3;48;2;255;128;0mX\x1b[38;5;300mY\x1b[39;49mZ");
    assert_eq!(cell(&s, 0, 0).fg, RGB | 0x010203);
    assert_eq!(cell(&s, 0, 0).bg, RGB | 0xff8000);
    assert_eq!(cell(&s, 1, 0).fg, 255); // index capped
    assert_eq!((cell(&s, 2, 0).fg, cell(&s, 2, 0).bg), (DEFAULT, DEFAULT));
    assert_eq!(rgb(16), 0x000000);
    assert_eq!(rgb(196), 0xff0000);
    assert_eq!(rgb(231), 0xffffff);
    assert_eq!(rgb(232), 0x080808);
    assert_eq!(rgb(255), 0xeeeeee);
}

#[test]
fn sgr_attributes() {
    let s = screen(20, 2, b"\x1b[1;7;31;42ma\x1b[22mb\x1b[27mc\x1b[93;104md\x1b[2;4me\x1b[mf");
    let a = cell(&s, 0, 0);
    assert_eq!((a.bold, a.reverse, a.fg, a.bg), (true, true, 1, 2));
    assert_eq!((cell(&s, 1, 0).bold, cell(&s, 1, 0).reverse), (false, true));
    assert!(!cell(&s, 2, 0).reverse);
    assert_eq!((cell(&s, 3, 0).fg, cell(&s, 3, 0).bg), (11, 12));
    assert_eq!(cell(&s, 4, 0).fg, 11); // 2 and 4 change nothing
    assert_eq!(cell(&s, 5, 0), Cell { ch: 'f', ..BLANK });
}

// ---- the alternate screen and resize -------------------------------------------------------------

#[test]
fn alternate_screen_in_and_out() {
    let mut s = screen(10, 3, b"one\r\ntwo\r\nthree\r\nfour");
    assert_eq!(s.back_len(), 1);
    s.feed(b"\x1b[?1049h");
    assert_eq!(rows(&s), vec!["", "", ""]);
    s.feed(b"a\r\nb\r\nc\r\nd\r\ne");
    assert_eq!(s.back_len(), 1, "the alternate screen never scrolls into the scrollback");
    s.feed(b"\x1b[?1049l");
    assert_eq!(rows(&s), vec!["two", "three", "four"]);
    assert_eq!(s.cursor(), (4, 2));
    // Twice on or twice off changes nothing.
    s.feed(b"\x1b[?1049l\x1b[?1049h\x1b[?1049h\x1b[?1049l");
    assert_eq!(rows(&s), vec!["two", "three", "four"]);
}

#[test]
fn resize_keeps_content() {
    let mut s = screen(20, 5, b"l1\r\nl2\r\nl3\r\nlonger line four\r\nl5");
    s.resize(10, 3);
    assert_eq!(s.size(), (10, 3));
    assert_eq!(rows(&s), vec!["l3", "longer lin", "l5"]);
    assert_eq!(s.cursor(), (2, 2));
    assert_eq!(s.back_len(), 2);
    s.resize(20, 6);
    assert_eq!(rows(&s), vec!["l3", "longer lin", "l5", "", "", ""]);
    let shown = s.shown(2);
    assert_eq!(text(&shown[0]).trim_end(), "l1");
    assert_eq!(text(&shown[2]).trim_end(), "l3");
    // Resize while the alternate screen is up: both screens keep their size.
    s.feed(b"\x1b[?1049hX");
    s.resize(8, 2);
    s.feed(b"\x1b[?1049l");
    assert_eq!(s.size(), (8, 2));
    assert_eq!(s.shown(0).len(), 2);
    assert!(s.shown(0).iter().all(|r| r.len() == 8));
    // Absurd sizes are cut.
    s.resize(0, 0);
    assert_eq!(s.size(), (1, 1));
    s.resize(60000, 60000);
    assert_eq!(s.size(), (MAX_COLS, MAX_ROWS));
}

/// Each screen has its own ESC 7: a program that saves its cursor doesn't move the shell's.
#[test]
fn saved_cursor_is_per_screen() {
    let mut s = screen(20, 5, b"\x1b[3;5H\x1b[?1049h\x1b[1;1H\x1b7\x1b[5;9H\x1b8");
    assert_eq!(s.cursor(), (0, 0));
    s.feed(b"\x1b[?1049l");
    assert_eq!(s.cursor(), (4, 2));
    // Without 1049's save, the main screen's own ESC 7 is still there afterwards.
    s.feed(b"\x1b[2;2H\x1b7\x1b[?1047h\x1b[4;4H\x1b7\x1b[?1047l\x1b8");
    assert_eq!(s.cursor(), (1, 1));
}

/// A window made smaller under a full-screen program: the shell's lines go to the scrollback.
#[test]
fn shrinking_under_the_alternate_screen_keeps_the_main_rows() {
    let mut s = screen(20, 5, b"l1\r\nl2\r\nl3\r\nl4\r\nl5");
    s.feed(b"\x1b[?1049hX");
    s.resize(20, 2);
    assert_eq!(s.back_len(), 3);
    s.feed(b"\x1b[?1049l");
    assert_eq!(rows(&s), vec!["l4", "l5"]);
    assert_eq!(s.cursor(), (2, 1));
    let all: Vec<String> = (0..2).map(|y| text(&s.shown(3)[y]).trim_end().to_string()).collect();
    assert_eq!(all, vec!["l1", "l2"]);
    // The cursor near the top: the empty rows at the bottom go, nothing else.
    let mut s = screen(20, 5, b"l1\x1b[?1049h");
    s.resize(20, 2);
    s.feed(b"\x1b[?1049l");
    assert_eq!((s.back_len(), row(&s, 0)), (0, "l1".to_string()));
}

// What this thread has allocated and not freed.
struct Count;
thread_local! { static LIVE: std::cell::Cell<isize> = const { std::cell::Cell::new(0) }; }
unsafe impl std::alloc::GlobalAlloc for Count {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        let _ = LIVE.try_with(|c| c.set(c.get() + l.size() as isize));
        unsafe { std::alloc::System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) {
        let _ = LIVE.try_with(|c| c.set(c.get() - l.size() as isize));
        unsafe { std::alloc::System.dealloc(p, l) }
    }
}
#[global_allocator]
static COUNT: Count = Count;

/// The scrollback takes no more memory than it counts: short, long and empty lines, on a wide screen.
#[test]
fn scrollback_memory_is_what_it_says() {
    for line in ["ab\r\n".to_string(), "\r\n".to_string(), format!("{}\r\n", "x".repeat(300))] {
        let mut s = Screen::new(400, 10);
        let before = LIVE.with(|c| c.get());
        for _ in 0..5000 { s.feed(line.as_bytes()); }
        let real = LIVE.with(|c| c.get()) - before;
        assert!(s.back_len() > 180, "{}", s.back_len()); // a full scrollback makes room, it isn't emptied
        assert!(real as usize <= s.back_bytes() + 1024, "{real} bytes, {} counted", s.back_bytes());
        assert!(s.back_bytes() <= vt::MAX_BYTES);
    }
}

// ---- cursor movement, erase, insert/delete, regions ----------------------------------------------

#[test]
fn deferred_wrap_and_tabs() {
    let mut s = screen(5, 3, b"abcde");
    assert_eq!(s.cursor(), (4, 0));
    s.feed(b"f");
    assert_eq!(rows(&s), vec!["abcde", "f", ""]);
    let s = screen(5, 3, b"abcde\r\n");
    assert_eq!(rows(&s), vec!["abcde", "", ""]); // no blank line from the pending wrap
    let s = screen(5, 3, b"\x1b[?7labcdefg");
    assert_eq!(rows(&s), vec!["abcdg", "", ""]);
    let s = screen(20, 2, b"a\tb\tc\x08\x08X");
    assert_eq!(row(&s, 0), "a       b      Xc");
    let s = screen(10, 2, b"\t\t\t\tZ");
    assert_eq!(row(&s, 0), "         Z");
}

#[test]
fn cursor_moves() {
    let s = screen(10, 5, b"\x1b[3;4HX\x1b[AY\x1b[2BZ\x1b[5DW\x1b[2CV");
    assert_eq!(rows(&s), vec!["", "    Y", "   X", " W  VZ", ""]);
    let s = screen(10, 5, b"\x1b[99;99HE\x1b[HS\x1b[3GG\x1b[4dD\x1b[2FF\x1b[EN");
    assert_eq!(rows(&s), vec!["S G", "F", "N", "   D", "         E"]);
    let s = screen(10, 3, b"ab\x1b7\x1b[3;5Hc\x1b8d\x1b[s\x1b[3;1He\x1b[uf");
    assert_eq!(rows(&s), vec!["abdf", "", "e   c"]);
    let s = screen(10, 3, b"x\x1b[10;5f\x1b[0;0Hy");
    assert_eq!(row(&s, 0), "y");
}

#[test]
fn erase_and_edit() {
    let full = b"0123456789\r\nabcdefghij\r\nABCDEFGHIJ";
    let mut s = screen(10, 3, full);
    s.feed(b"\x1b[2;5H\x1b[K");
    assert_eq!(rows(&s), vec!["0123456789", "abcd", "ABCDEFGHIJ"]);
    s.feed(b"\x1b[1K");
    assert_eq!(rows(&s), vec!["0123456789", "", "ABCDEFGHIJ"]);
    let mut s = screen(10, 3, full);
    s.feed(b"\x1b[2;5H\x1b[J");
    assert_eq!(rows(&s), vec!["0123456789", "abcd", ""]);
    let mut s = screen(10, 3, full);
    s.feed(b"\x1b[2;5H\x1b[1J");
    assert_eq!(rows(&s), vec!["", "     fghij", "ABCDEFGHIJ"]);
    s.feed(b"\x1b[2J");
    assert_eq!(rows(&s), vec!["", "", ""]);
    let mut s = screen(10, 3, full);
    s.feed(b"\x1b[1;3H\x1b[2P");
    assert_eq!(row(&s, 0), "01456789");
    s.feed(b"\x1b[3@");
    assert_eq!(row(&s, 0), "01   45678");
    s.feed(b"\x1b[2X");
    assert_eq!(row(&s, 0), "01   45678");
    s.feed(b"\x1b[1;1H\x1b[2X");
    assert_eq!(row(&s, 0), "     45678");
    s.feed(b"\x1b[1;1H\x1b[99P");
    assert_eq!(row(&s, 0), "");
    // Erased cells take the pen's background (BCE).
    let s = screen(4, 1, b"ab\x1b[44m\x1b[1;1H\x1b[K");
    assert_eq!(cell(&s, 3, 0).bg, 4);
}

#[test]
fn lines_and_regions() {
    let full = b"1\r\n2\r\n3\r\n4\r\n5";
    let mut s = screen(5, 5, full);
    s.feed(b"\x1b[2;1H\x1b[L");
    assert_eq!(rows(&s), vec!["1", "", "2", "3", "4"]);
    s.feed(b"\x1b[2M");
    assert_eq!(rows(&s), vec!["1", "3", "4", "", ""]);
    let mut s = screen(5, 5, full);
    s.feed(b"\x1b[2;4r\x1b[4;1H\n\n");
    assert_eq!(rows(&s), vec!["1", "4", "", "", "5"]);
    assert_eq!(s.back_len(), 0, "a region not at the top never fills the scrollback");
    s.feed(b"\x1b[2;1H\x1bM\x1bM");
    assert_eq!(rows(&s), vec!["1", "", "", "4", "5"]);
    s.feed(b"\x1b[S");
    assert_eq!(rows(&s), vec!["1", "", "4", "", "5"]);
    s.feed(b"\x1b[2T");
    assert_eq!(rows(&s), vec!["1", "", "", "", "5"]);
    // A bad region (top not above bottom) is ignored.
    let mut s = screen(5, 5, full);
    s.feed(b"\x1b[4;2r\x1b[5;1H\n");
    assert_eq!(rows(&s), vec!["2", "3", "4", "5", ""]);
    let mut s = screen(5, 3, b"a\x1bDb\x1bEc");
    assert_eq!(rows(&s), vec!["a", " b", "c"]);
    s.feed(b"\x1b[31m\x1bc");
    assert_eq!(rows(&s), vec!["", "", ""]);
    assert_eq!(s.cursor(), (0, 0));
    s.feed(b"x");
    assert_eq!(cell(&s, 0, 0).fg, DEFAULT);
}

#[test]
fn modes() {
    let mut s = Screen::new(10, 3);
    assert!(s.cursor_shown() && !s.app_cursor() && !s.bracketed_paste());
    s.feed(b"\x1b[?25l\x1b[?1;2004h");
    assert!(!s.cursor_shown() && s.app_cursor() && s.bracketed_paste());
    s.feed(b"\x1b[?25;1;2004h\x1b[?1l\x1b[?2004l");
    assert!(s.cursor_shown() && !s.app_cursor() && !s.bracketed_paste());
    // ANSI (non-private) modes are ignored: insert mode never turns on.
    s.feed(b"\x1b[4hab\x1b[1;1HX");
    assert_eq!(row(&s, 0), "Xb");
}

// ---- answer-back ---------------------------------------------------------------------------------

#[test]
fn replies_are_fixed() {
    let mut s = screen(10, 5, b"\x1b[c\x1b[0c\x1b[5n\x1b[3;7H\x1b[6n");
    assert_eq!(s.take_replies(), b"\x1b[?1;2c\x1b[?1;2c\x1b[0n\x1b[3;7R".to_vec());
    assert!(s.take_replies().is_empty());
    // No reply to DA2, DECRQM, XTVERSION, private DSR, window ops or title reports.
    s.feed(b"\x1b[>c\x1b[?6n\x1b[?25$p\x1b[>0q\x1b[21t\x1b[14t\x1b[18t\x1bZ\x1b[?996n\x05");
    assert!(s.take_replies().is_empty());
    // Replies are capped, never unbounded.
    for _ in 0..10_000 {
        s.feed(b"\x1b[c");
    }
    assert!(s.take_replies().len() <= MAX_REPLY);
}

#[test]
fn strings_are_swallowed() {
    let mut s = screen(40, 3, b"a\x1b]0;rm -rf /\x07b\x1b]2;title\x1b\\c\x1bPq#0;\x1b\\d\x1b_apc\x1b\\e\x1b^pm\x1b\\f\x1bXsos\x1b\\g");
    assert_eq!(row(&s, 0), "abcdefg");
    assert!(s.take_replies().is_empty());
    // A string with ESC and another byte ends there; the new sequence runs.
    s.feed(b"\x1b]0;x\x1b[31mR");
    assert_eq!(cell(&s, 7, 0).fg, 1);
    // A string longer than MAX_STRING ends at it; the rest shows.
    let mut long = b"\x1b]0;".to_vec();
    long.extend(std::iter::repeat(b'x').take(MAX_STRING + 3));
    let s = screen(40, 3, &long);
    assert_eq!(row(&s, 0), "xxxxx"); // "0;" and 4094 x swallowed
}

#[test]
fn bad_sequences_are_ignored() {
    let s = screen(20, 3, b"a\x1b[?999zb\x1b[1 qc\x1b[1;2;3$xd\x1b[=5ue\x1b%Gf\x1b(Bg\x1b#8h\x1b=\x1b>i\x1bQj");
    assert_eq!(row(&s, 0), "abcdefghij");
    // Parameters: at most 32, each at most 9999 (so a huge count is just 9999).
    let mut many = b"\x1b[".to_vec();
    for _ in 0..100 {
        many.extend_from_slice(b"1;");
    }
    many.extend_from_slice(b"31mX");
    let s = screen(5, 2, &many);
    assert_eq!(row(&s, 0), "X");
    let mut big = b"x\x1b[".to_vec();
    big.extend(std::iter::repeat(b'9').take(10_000));
    big.extend_from_slice(b"@y");
    let s = screen(5, 2, &big);
    assert_eq!(row(&s, 0), "xy");
    // C0 inside a CSI is carried out; CAN cancels the sequence.
    let s = screen(10, 3, b"ab\x1b[1\nCc\x1b[3\x18Dd");
    assert_eq!(rows(&s), vec!["ab", "   cDd", ""]);
    // Lone and nested ESC.
    let s = screen(10, 3, b"\x1b\x1b[32mG\x1b");
    assert_eq!(cell(&s, 0, 0).fg, 2);
}

#[test]
fn utf8() {
    let s = screen(10, 2, "héllo €𝄞".as_bytes());
    assert_eq!(row(&s, 0), "héllo €𝄞");
    // Bad bytes, overlong forms, surrogates, a cut sequence and C1 controls.
    let s = screen(20, 2, b"a\xffb\xc0\xafc\xe0\x80\x80d\xed\xa0\x80e\xe2\x82f\xc2\x85g\xf5h");
    assert_eq!(row(&s, 0), "a\u{fffd}b\u{fffd}\u{fffd}c\u{fffd}d\u{fffd}e\u{fffd}fg\u{fffd}h");
    // A sequence cut by ESC: the ESC still works.
    let s = screen(10, 2, b"\xe2\x82\x1b[31mX");
    assert_eq!(row(&s, 0), "\u{fffd}X");
    assert_eq!(cell(&s, 1, 0).fg, 1);
}

// ---- floods and fuzz -----------------------------------------------------------------------------

#[test]
fn flood_keeps_caps() {
    let mut s = Screen::new(80, 24);
    let lines: Vec<u8> = (0..50_000).flat_map(|i| format!("line {i}\r\n").into_bytes()).collect();
    s.feed(&lines);
    assert!(s.back_len() <= vt::MAX_LINES && s.back_len() > 1_000);
    assert_eq!(row(&s, 22), "line 49999");
    let top = s.shown(s.back_len());
    assert_eq!(text(&top[0]).trim_end(), format!("line {}", 50_000 - 23 - s.back_len()));
    // Long coloured lines: the byte cap binds before the line cap.
    let mut s = Screen::new(1000, 10);
    let line: Vec<u8> = std::iter::repeat(b'#').take(1000).chain(b"\r\n".iter().copied()).collect();
    for _ in 0..3_000 {
        s.feed(b"\x1b[41m");
        s.feed(&line);
    }
    assert!(s.back_bytes() <= vt::MAX_BYTES);
    assert!(s.back_len() < 100);
    s.feed(b"\x1b[3J");
    assert_eq!((s.back_len(), s.back_bytes()), (0, 0));
}

#[test]
fn random_bytes_never_panic() {
    let mut seed = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut s = Screen::new(80, 24);
    for round in 0..400 {
        let n = (next() % 4096) as usize;
        let mut b = Vec::with_capacity(n);
        for _ in 0..n {
            let r = next();
            // Lean on the bytes that drive the parser.
            b.push(match r % 8 {
                0 => 0x1b,
                1 => b"[;?0123456789"[(r >> 8) as usize % 13],
                2 => b"HJKLMPXST@rmhlsuncdfABCDEFG"[(r >> 8) as usize % 27],
                _ => (r >> 16) as u8,
            });
        }
        s.feed(&b);
        if round % 37 == 0 {
            s.resize((next() % 200) as u16, (next() % 80) as u16);
        }
        let (c, r) = s.size();
        let (x, y) = s.cursor();
        assert!(x < c && y < r);
        let shown = s.shown((next() % 3000) as usize);
        assert_eq!(shown.len(), r as usize);
        assert!(shown.iter().all(|l| l.len() == c as usize));
        assert!(s.take_replies().len() <= MAX_REPLY);
        assert!(s.back_len() <= vt::MAX_LINES && s.back_bytes() <= vt::MAX_BYTES);
    }
}

#[test]
fn prompt_marks_say_when_the_shell_is_at_its_prompt() {
    let mut v = Screen::new(20, 4);
    assert!(!v.at_prompt());
    v.feed(b"\x1b]133;A\x07agent@sph:/# ");
    assert!(v.at_prompt());
    v.feed(b"\x1b]133;C\x07");
    assert!(!v.at_prompt());
    v.feed(b"\x1b]133;A\x1b\\"); // ST ends it too
    assert!(v.at_prompt());
    // Other strings, and longer ones, change nothing; nothing is printed.
    v.feed(b"\x1b]133;C;x\x07\x1b]0;title\x07\x1bP133;C\x1b\\");
    assert!(v.at_prompt());
    assert_eq!(text(&v.shown(0)[0]).trim_end(), "agent@sph:/#");
}
