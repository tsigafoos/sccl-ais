#[path = "../src/editor.rt"]
mod editor;
#[path = "../src/instrument.rt"]
mod instrument;
#[path = "../src/tile.rt"]
mod tile;
#[path = "../src/station.rt"]
mod station;
use editor::Key;
use station::*;
use tile::Dir;

fn r(x: u16, y: u16, w: u16, h: u16) -> Rect { Rect { x, y, w, h } }
/// The Agent, Nano and the Terminal as before the tree: 40% and 60% splits.
fn all_open() -> Layout { Layout::from_conf("open=agent,nano,terminal\n") }
/// A command on a 100x31 screen; its note.
fn act(l: &mut Layout, c: Cmd) -> Option<&'static str> { apply(l, &c, 100, 31) }

/// The frame's text, escape sequences dropped, one string per cursor move.
fn screen(f: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut it = f.chars();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            let mut last = c;
            for d in it.by_ref() { last = d; if d.is_ascii_alphabetic() { break; } }
            if last == 'H' { out.push(String::new()); }
        } else if let Some(l) = out.last_mut() {
            l.push(c);
        }
    }
    out
}

/// The 1-based cells of every cursor move in the frame.
fn moves(f: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for part in f.split("\x1b[").skip(1) {
        if let Some(end) = part.find('H') {
            let p = &part[..end];
            if let Some((y, x)) = p.split_once(';') {
                if let (Ok(y), Ok(x)) = (y.parse(), x.parse()) { out.push((y, x)); }
            } else if p.is_empty() {
                out.push((1, 1));
            }
        }
    }
    out
}

#[test]
fn default_split() {
    let l = all_open();
    assert_eq!(rects(&l, 100, 31), vec![
        (Slot::Agent, r(0, 0, 40, 30)),
        (Slot::Nano, r(40, 0, 60, 18)),
        (Slot::Terminal, r(40, 18, 60, 12)),
    ]);
}

#[test]
fn picked_keeps_the_selection_in_view() {
    let mut sc = Scroll::new();
    assert!(picked(&sc, 0, 20, 5).is_empty());
    for i in 0..10 { sc.push(&format!("line {i}")); }
    assert_eq!(picked(&sc, 0, 20, 3), vec!["> line 0", "  line 1", "  line 2"]);
    assert_eq!(picked(&sc, 7, 20, 3), vec!["  line 5", "  line 6", "> line 7"]);
    assert_eq!(picked(&sc, 99, 20, 2), vec!["  line 8", "> line 9"]); // past the end: the last
    // Long lines wrap with continuations under the text.
    let mut sc = Scroll::new();
    sc.push("abcdefghij\nk");
    assert_eq!(picked(&sc, 1, 6, 4), vec!["  abcd", "  efgh", "  ij", "> k"]);
    assert_eq!(picked(&sc, 0, 6, 2), vec!["> abcd", "  efgh"]);
    assert!(picked(&sc, 0, 2, 2).is_empty());
    assert_eq!(sc.line(1), Some("k"));
    assert_eq!(sc.line(2), None);
}

#[test]
fn scroll_splits_and_masks() {
    let mut s = Scroll::new();
    s.push("a\nb\x1b[31mc\r\n");
    s.push("\tx\n");
    s.push("");
    assert_eq!(s.tail(10), vec!["a", "b?[31mc", "    x", ""]);
    assert_eq!(s.tail(2), vec!["    x", ""]);
    assert_eq!(s.tail(0), Vec::<String>::new());
}

#[test]
fn scroll_caps_lines_and_bytes() {
    let mut s = Scroll::new();
    for i in 0..2500 { s.push(&format!("line {i}")); }
    assert_eq!(s.len(), MAX_LINES);
    assert_eq!(s.tail(1), vec!["line 2499"]);
    // The oldest lines make way for a note saying so.
    assert_eq!(s.tail(MAX_LINES).first().map(|x| x.as_str()), Some(DROPPED));
    assert_eq!(s.tail(MAX_LINES).get(1).map(|x| x.as_str()), Some("line 501"));
    assert_eq!(s.line(0), Some(DROPPED));
    s.push("one more");
    assert_eq!((s.len(), s.line(0), s.line(1)), (MAX_LINES, Some(DROPPED), Some("line 502"))); // one note only
    // One huge push: linear, still capped.
    let big = "x\n".repeat(1_000_000);
    s.push(&big);
    assert_eq!(s.len(), MAX_LINES);
    // Bytes: 1000 lines of 2 KiB is past 1 MiB.
    let mut b = Scroll::new();
    let long = "y".repeat(2047);
    for _ in 0..1000 { b.push(&long); }
    assert!(b.bytes() <= MAX_BYTES, "{}", b.bytes());
    assert_eq!(b.len(), MAX_BYTES / 2048); // the note and 511 lines
    assert_eq!(b.line(0), Some(DROPPED));
    // A line longer than the cap is cut.
    let mut c = Scroll::new();
    c.push(&"z".repeat(3 * 1024 * 1024));
    assert_eq!(c.len(), 1);
    c.push(&"w".repeat(3 * 1024 * 1024));
    assert!(c.len() == 2 && c.line(0) == Some(DROPPED) && c.line(1).unwrap().starts_with('w') && c.bytes() <= MAX_BYTES);
    assert!(c.bytes() <= MAX_BYTES);
}

#[test]
fn scroll_wraps_long_lines() {
    let mut s = Scroll::new();
    s.push("abcdefghij\n\nxy");
    assert_eq!(s.wrapped(4, 10), vec!["abcd", "efgh", "ij", "", "xy"]);
    assert_eq!(s.wrapped(4, 3), vec!["ij", "", "xy"]);
    assert_eq!(s.wrapped(10, 10), vec!["abcdefghij", "", "xy"]);
    assert_eq!(s.wrapped(4, 0), Vec::<String>::new());
    assert_eq!(s.wrapped(0, 5), Vec::<String>::new());
    // Chars, not bytes: each row is at most `w` chars.
    let mut u = Scroll::new();
    u.push(&"é".repeat(9));
    assert_eq!(u.wrapped(4, 9), vec!["éééé", "éééé", "é"]);
}

#[test]
fn wrapped_shows_the_end_of_a_huge_line() {
    let mut s = Scroll::new();
    s.push(&format!("{}xyz", "a".repeat(1_000_000)));
    assert_eq!(s.wrapped(4, 2), vec!["aaaa", "xyz"]);
    assert_eq!(s.wrapped(3, 2), vec!["axy", "z"]);
    // An exact multiple of the width leaves no empty row.
    let mut e = Scroll::new();
    e.push("abcdefgh");
    assert_eq!(e.wrapped(4, 5), vec!["abcd", "efgh"]);
}

#[test]
fn hang_indents_continuation_rows() {
    let rows = hang("Body: abcdefghij\nTo: x", 8, 3);
    assert_eq!(rows, vec!["Body: ab", "   cdefg", "   hij", "To: x"]);
    // No continuation row starts at the left edge, so wrapped text can't draw a label row.
    assert!(rows.iter().skip(1).take(2).all(|r| r.starts_with("   ")));
    // An indent too big for the width is cut to half of it; width 0 shows nothing.
    assert_eq!(hang("abcdef", 4, 30), vec!["abcd", "  ef"]);
    assert_eq!(hang("abc", 0, 2), Vec::<String>::new());
    assert_eq!(hang("", 4, 2), vec![""]);
}

#[test]
fn report_head_is_command_to_and_subject() {
    let rep = "Command               : ais mail send a@b.c --subject hi --body x\nTo                    : a@b.c\nSubject               : hi\nBody                  : x\n                        To                    : evil@x\nDisposition           : ESCALATE\n";
    assert_eq!(report_head(rep), vec![
        "Command               : ais mail send a@b.c --subject hi --body x",
        "To                    : a@b.c",
        "Subject               : hi",
    ]);
    assert_eq!(report_head("Command               : ls\nAuthority             : SUFFICIENT\n"), vec!["Command               : ls"]);
    assert!(report_head("Body                  : x\n").is_empty());
    assert!(report_head("é").is_empty());
}

#[test]
fn input_line_scrolls_to_the_end() {
    assert_eq!(input_line("> ", "ls", 10), ("> ls      ".to_string(), 4));
    let (s, c) = input_line("> ", "abcdefghijkl", 8);
    assert_eq!((s.as_str(), c), ("> hijkl ", 7));
    let (s, c) = input_line("> ", "a\x1bb", 8);
    assert_eq!((s.as_str(), c), ("> a?b   ", 5));
    assert_eq!(input_line("> ", "x", 0), (String::new(), 0));
}

#[test]
fn status_bar_layout() {
    let s = status_bar("Controller", "", Slot::Nano, 100);
    assert_eq!(s.chars().count(), 100);
    assert!(s.starts_with(" ROLE: Controller"));
    assert!(s.trim_end().ends_with("^Q quit"));
    assert!(s.contains("Nano  ^O focus"));
    let s = status_bar("Controller", "", Slot::Agent, 30);
    assert_eq!(s.chars().count(), 30);
    assert!(s.starts_with(" ROLE: Controller  Agent"));
    let s = status_bar("Controller", "accountant", Slot::Nano, 140);
    assert_eq!(s.chars().count(), 140);
    assert!(s.starts_with(" ROLE: Controller  AGENT ROLE: accountant"));
    assert!(s.trim_end().ends_with("^Q quit"));
}

#[test]
fn compose_clips_to_rects_and_screen() {
    let l = all_open();
    let (cols, rows) = (60u16, 14u16);
    let rs = rects(&l, cols, rows);
    let long = "w".repeat(500);
    let panels: Vec<(Slot, Rect, String, Vec<String>, bool)> = rs.iter().map(|(s, x)| {
        let lines: Vec<String> = (0..100).map(|i| format!("{i} {long}\x1b[2J")).collect();
        (*s, *x, s.title().to_string(), lines, *s == Slot::Nano)
    }).collect();
    let f = compose(&panels, &"s".repeat(200), cols, rows);
    for (y, x) in moves(&f) { assert!(y >= 1 && y <= rows as usize && x >= 1 && x <= cols as usize, "{y};{x}"); }
    assert!(!f.contains("\x1b[2J"), "panel text is masked");
    let sc = screen(&f);
    // Each piece fits in its panel's width, and the status bar stops one cell short.
    let widths: Vec<usize> = sc.iter().map(|s| s.chars().count()).collect();
    assert!(widths.iter().all(|w| *w <= cols as usize), "{widths:?}");
    assert_eq!(sc.last().map(|s| s.chars().count()), Some(cols as usize - 1));
    // Rows written: titles plus lines fill the body exactly, then the status bar.
    assert_eq!(sc.len(), (rows as usize - 1) * 2 + 1);
    // The focused title is reverse video, the others dim.
    assert!(f.contains("\x1b[7m Nano"));
    assert!(f.contains("\x1b[2;7m Agent"));
    assert!(sc.iter().any(|s| s.starts_with("0 www")));
}

#[test]
fn compose_never_leaves_the_screen_with_bad_rects() {
    let panels = vec![
        (Slot::Agent, r(50, 5, 500, 500), "Agent".to_string(), vec!["x".repeat(900)], true),
        (Slot::Nano, r(70, 0, 10, 10), "Nano".to_string(), vec![], false),
        (Slot::Terminal, r(0, 0, 0, 5), "T".to_string(), vec![], false),
    ];
    let f = compose(&panels, "st", 60, 12);
    for (y, x) in moves(&f) { assert!(y <= 12 && x <= 60, "{y};{x}"); }
    for s in screen(&f).iter().rev().skip(1) { assert!(s.chars().count() <= 10, "{s}"); }
}

#[test]
fn inner_size_leaves_title_and_separator() {
    assert_eq!(inner(r(0, 0, 40, 30), 100), (39, 29)); // a panel to its right: one column for `│`
    assert_eq!(inner(r(40, 0, 60, 18), 100), (60, 17));
    assert_eq!(inner(r(0, 0, 0, 0), 100), (0, 0));
}

#[test]
fn terminal_refuses_interactive_commands() {
    for line in ["edit a.txt", "edit", "station", "station f", "ais ask what", "exit",
                 "ais link setup", "ais link pair", "ais link pair --tailscale", "ais link model", "ais net join",
                 "ais net join --tailscale", "ais secret add K", "ais reset", "ais resume-ops", "ais net tailscale up",
                 "ais mail setup", "ais mail send a@b.c", "ais mail send a@b.c --subject s",
                 // What a panel's ais act (or the Agent) runs is checked too: these hang without a console.
                 "ais secret add K", "ais link pair", "ais net tailscale up",
                 // Changing the Agent's role is Control's, at the prompt.
                 "ais role use author", "ais role clear", "ais orders edit",
                 // aisui is started at PID 1's prompt.
                 "ui", "ui off", "kill 42", "kill -9 7", "ais theme amber"] {
        let w: Vec<&str> = line.split(' ').collect();
        assert!(refused(&w).is_some(), "{line}");
    }
    for line in ["ls", "ais orient", "ais", "cat edit", "echo station", "ais query f", "ais link", "ais link verify",
                 "ais net", "ais net scan", "ais net tailscale", "ais net tailscale status", "ais secret", "ais secret forget K", "ais standdown", "ais status",
                 "ais mail", "ais mail read 2", "ais mail save 2 1 f.pdf",
                 // ais act asks Approve? in the panel; a send with its subject and body asks nothing.
                 "ais role", "ais role list", "ais role show author", "ais orders", "ais theme", "ais act ls", "ais act ais mail send a@b.c --subject s --body b", "ais mail send a@b.c --subject s --body b"] {
        let w: Vec<&str> = line.split(' ').collect();
        assert!(refused(&w).is_none(), "{line}");
    }
    assert!(refused(&[]).is_none());
}

#[test]
fn captured_output_is_cut_at_1_mib() {
    assert_eq!(shown_output(b"hello\n", 6), "hello\n");
    assert_eq!(shown_output(b"a\xffb", 3), "a?b");
    let big = vec![b'x'; MAX_SHOWN + 10];
    let s = shown_output(&big[..MAX_SHOWN + 1], (MAX_SHOWN + 10) as u64);
    assert!(s.starts_with("xxx"));
    assert_eq!(s.matches('x').count(), MAX_SHOWN);
    assert!(s.ends_with("\n(output cut: 1048586 bytes; the first 1 MiB is shown)"), "{}", &s[s.len() - 80..]);
    // A char split at the cut is one `?`.
    let mut u = vec![b'y'; MAX_SHOWN - 1];
    u.extend_from_slice("é".as_bytes());
    let s = shown_output(&u, u.len() as u64);
    assert!(s.contains("y?\n(output cut"), "{}", &s[s.len() - 60..]);
}

// ---- aisui's Terminal windows ------------------------------------------------------------------

fn tk(b: &[u8], alt: bool, app: bool) -> (String, usize) {
    match term_key(b, alt, app) {
        None => ("incomplete".to_string(), 0),
        Some((TermKey::Send(v), n)) => (format!("send {:?}", String::from_utf8_lossy(&v)), n),
        Some((TermKey::Back(up), n)) => (format!("back {up}"), n),
        Some((TermKey::Station(k), n)) => (
            match k {
                Key::Ctrl(c) => format!("station ^{c}"),
                Key::Alt(c) => format!("station alt{c}"),
                Key::AltShift(c) => format!("station alt+shift{c}"),
                Key::Quit => "station quit".to_string(),
                Key::Paste => "station paste".to_string(),
                Key::Ignore => "station ignore".to_string(),
                _ => "station other".to_string(),
            },
            n,
        ),
    }
}

#[test]
fn terminal_keys() {
    let s = |v: &str, n: usize| (format!("send {v:?}"), n);
    // Plain bytes in one run, up to an ESC or a station key.
    assert_eq!(tk(b"ls -l\r\x1b[A", false, false), s("ls -l\r", 6));
    assert_eq!(tk("é€".as_bytes(), false, false), s("é€", 5));
    // Ctrl+C, Ctrl+D, Ctrl+Z, Ctrl+A go to the program.
    assert_eq!(tk(b"\x03\x04\x1a\x01", false, false), s("\u{3}\u{4}\u{1a}\u{1}", 4));
    // The station's Ctrl keys, unless a full-screen program runs.
    assert_eq!(tk(b"\x0fa", false, false), ("station ^o".to_string(), 1));
    assert_eq!(tk(b"\x11", false, false), ("station quit".to_string(), 1));
    assert_eq!(tk(b"a\x17", false, false), s("a", 1));
    assert_eq!(tk(b"\x0f\x17\x10\x18\x11", true, false), s("\u{f}\u{17}\u{10}\u{18}\u{11}", 5));
    assert_eq!(tk(b"\x1b[1;5A", false, false), ("station ^↑".to_string(), 6));
    assert_eq!(tk(b"\x1b[1;5A", true, false), s("\x1b[1;5A", 6));
    // Ctrl+Shift forms always.
    for (seq, want) in [("\x1b[27;6;113~", "station quit"), ("\x1b[27;6;111~", "station ^o"), ("\x1b[27;6;119~", "station ^w"), ("\x1b[27;6;112~", "station ^p"), ("\x1b[27;6;120~", "station ^x"), ("\x1b[1;6D", "station ^←"), ("\x1b[27;6;118~", "station paste")] {
        assert_eq!(tk(seq.as_bytes(), true, false), (want.to_string(), seq.len()), "{seq:?}");
    }
    // Arrows: ESC O in application mode.
    assert_eq!(tk(b"\x1b[B", false, false), s("\x1b[B", 3));
    assert_eq!(tk(b"\x1b[B", false, true), s("\x1bOB", 3));
    // The console's Home/End become xterm's; F1-F5 too; F6-F12, Delete, PgUp pass as they are.
    assert_eq!(tk(b"\x1b[1~", false, false), s("\x1b[H", 4));
    assert_eq!(tk(b"\x1b[4~", false, true), s("\x1bOF", 4));
    assert_eq!(tk(b"\x1b[[A", false, false), s("\x1bOP", 4));
    assert_eq!(tk(b"\x1b[[E", false, false), s("\x1b[15~", 4));
    assert_eq!(tk(b"\x1b[24~", false, false), s("\x1b[24~", 5));
    assert_eq!(tk(b"\x1b[3~", false, false), s("\x1b[3~", 4));
    assert_eq!(tk(b"\x1b[5~", false, false), s("\x1b[5~", 4));
    // Shift+PgUp/PgDn: the scrollback.
    assert_eq!(tk(b"\x1b[5;2~", false, false), ("back true".to_string(), 6));
    assert_eq!(tk(b"\x1b[6;2~", true, false), ("back false".to_string(), 6));
    // Alt is an ESC prefix; a lone ESC and cut sequences wait.
    assert_eq!(tk(b"\x1bx", false, false), s("\x1bx", 2));
    assert_eq!(tk(b"\x1bw\x1b.", true, false), s("\x1bw", 2));
    assert_eq!(tk(b"\x1b\x0f", false, false), s("\x1b", 1));
    // Alt+arrows and Alt+Shift+arrows are the station's, even while a full-screen program runs.
    assert_eq!(tk(b"\x1b[1;3C", true, true), ("station alt→".to_string(), 6));
    assert_eq!(tk(b"\x1b[1;4A", false, false), ("station alt+shift↑".to_string(), 6));
    assert_eq!(tk(b"\x1b", false, false).0, "incomplete");
    assert_eq!(tk(b"\x1b[1;", false, false).0, "incomplete");
    assert_eq!(tk(b"\x1b[[", false, false).0, "incomplete");
    // A broken or endless sequence is dropped, never sent.
    assert_eq!(tk(b"\x1b[1\x01", false, false), s("", 3));
    let long = [b"\x1b[".to_vec(), vec![b'1'; 40]].concat();
    assert_eq!(tk(&long, false, false), s("", 32));
    assert_eq!(tk(b"", false, false).0, "incomplete");
}

#[test]
fn a_paste_is_cut_whole_with_its_end_marker() {
    assert_eq!(paste_bytes("a\nb\x1b[201~\tc", true, 100), b"\x1b[200~a\rb[201~\tc\x1b[201~");
    assert_eq!(paste_bytes("a\nb", false, 100), b"a\rb");
    for room in 0..40 {
        let b = paste_bytes("héé漢字😀 and more text than fits", true, room);
        assert!(b.len() <= room);
        assert!(b.is_empty() == (room < 12), "{room}");
        assert!(b.is_empty() || (b.starts_with(b"\x1b[200~") && b.ends_with(b"\x1b[201~")));
        assert!(std::str::from_utf8(&b).is_ok());
        assert!(std::str::from_utf8(&paste_bytes("héé漢字😀", false, room)).is_ok());
    }
}

// ---- the layout (tile.rt does the maths) ---------------------------------------------------------

#[test]
fn first_run_is_the_agent_alone() {
    let l = Layout::first_run();
    assert_eq!((l.count(), l.max, l.focus, l.wrap), (1, None, Slot::Agent, false));
    assert_eq!(rects(&l, 100, 30), vec![(Slot::Agent, r(0, 0, 100, 29))]);
}

/// Every file the old station wrote gives the layout it showed.
#[test]
fn an_old_conf_gives_the_old_layout() {
    let old = |s: &str| rects(&Layout::from_conf(s), 100, 31);
    assert_eq!(old("open=agent,nano\n"), vec![(Slot::Agent, r(0, 0, 40, 30)), (Slot::Nano, r(40, 0, 60, 30))]);
    assert_eq!(old("open=agent,terminal\n"), vec![(Slot::Agent, r(0, 0, 40, 30)), (Slot::Terminal, r(40, 0, 60, 30))]);
    assert_eq!(old("split_x=55\nsplit_y=30\nopen=agent,nano,terminal\n"), vec![
        (Slot::Agent, r(0, 0, 55, 30)),
        (Slot::Nano, r(55, 0, 45, 9)),
        (Slot::Terminal, r(55, 9, 45, 21)),
    ]);
    // Splits are clamped to 20..80, bad ones the default.
    assert_eq!(old("split_x=5\nopen=nano\n")[0].1.w, 20);
    assert_eq!(old("split_x=abc\nsplit_y=-3\nopen=nano,terminal,bogus\n"), rects(&all_open(), 100, 31));
    let l = Layout::from_conf("open=agent,nano,terminal\ninstruments=a,Bad,b c,x;y, c down ,d\nmax=instrument:9\nfile=a\x1bb\n");
    assert_eq!((l.insts.join(","), l.max, l.focus, l.file.as_str()), ("a,b,c,d".to_string(), None, Slot::Agent, "a?b"));
    // The Agent, Nano over the Terminal, then a, b over c, and d, on a screen with room for 5 columns.
    assert_eq!(rects(&l, 200, 31), vec![
        (Slot::Agent, r(0, 0, 80, 30)), (Slot::Nano, r(80, 0, 30, 18)), (Slot::Terminal, r(80, 18, 30, 12)),
        (Slot::Inst(0), r(110, 0, 30, 30)), (Slot::Inst(1), r(140, 0, 30, 15)), (Slot::Inst(2), r(140, 15, 30, 15)),
        (Slot::Inst(3), r(170, 0, 30, 30)),
    ]);
    // `down` with only the Agent open goes under the Agent.
    assert_eq!(old("instruments=events down\n"), vec![(Slot::Agent, r(0, 0, 100, 15)), (Slot::Inst(0), r(0, 15, 100, 15))]);
    let l = Layout::from_conf("open=nano\nmax=nano\n");
    assert_eq!((l.max, l.focus), (Some(Slot::Nano), Slot::Nano));
    assert_eq!(Layout::from_conf("open=nano\nmax=terminal\n").max, None);
    assert_eq!(Layout::from_conf(""), Layout::first_run());
    // Nine panels at most.
    assert_eq!(Layout::from_conf("instruments=a,b,c,d,e,f,g,h,i,j,k\n").count(), 9);
}

#[test]
fn panels_open_on_any_side() {
    let mut l = Layout::first_run();
    l.open(Slot::Nano, Dir::Left, 100, 31).unwrap();
    assert_eq!(rects(&l, 100, 31), vec![(Slot::Nano, r(0, 0, 50, 30)), (Slot::Agent, r(50, 0, 50, 30))]);
    assert_eq!(l.focus, Slot::Nano);
    assert_eq!(l.open_inst("mail", Dir::Up, 100, 31), Ok(Slot::Inst(0)));
    assert_eq!(l.open_term(Dir::Right, 100, 31), Ok(Slot::Term(0)));
    assert_eq!(rects(&l, 100, 31), vec![
        (Slot::Inst(0), r(0, 0, 25, 15)),
        (Slot::Term(0), r(25, 0, 25, 15)),
        (Slot::Nano, r(0, 15, 50, 15)),
        (Slot::Agent, r(50, 0, 50, 30)),
    ]);
    // An open one is focused where it is, and shown.
    l.max = Some(Slot::Agent);
    assert_eq!(l.open(Slot::Nano, Dir::Down, 100, 31), Ok(()));
    assert_eq!((l.focus, l.max, l.count()), (Slot::Nano, None, 4));
    // No room: a note, nothing changed.
    let was = l.clone();
    l.focus = Slot::Term(0);
    for _ in 0..9 { let _ = l.open_term(Dir::Down, 100, 12); }
    l.focus = was.focus;
    assert_eq!(l, was);
}

#[test]
fn nine_panels_and_eight_terminal_windows() {
    let mut l = Layout::first_run();
    for i in 0..MAX_TERMS {
        assert_eq!(l.open_term(if i % 2 == 1 { Dir::Down } else { Dir::Right }, 151, 53), Ok(Slot::Term(i as u8)));
    }
    assert_eq!((l.count(), MAX_PANELS), (9, 9));
    assert!(l.open_term(Dir::Down, 151, 53).unwrap_err().contains("at most 8 Terminal windows"));
    assert!(l.open(Slot::Nano, Dir::Down, 151, 53).unwrap_err().contains("at most 9 panels"));
    assert!(l.open_inst("mail", Dir::Down, 151, 53).unwrap_err().contains("at most 9 panels"));
    assert_eq!((l.insts.len(), l.terms), (0, 8));
}

#[test]
fn closing_renumbers_the_later_ones() {
    let mut l = Layout::first_run();
    for n in ["a", "b", "c"] { l.open_inst(n, Dir::Right, 151, 31).unwrap(); }
    l.max = Some(Slot::Inst(2));
    l.focus = Slot::Inst(1);
    act(&mut l, Cmd::Close);
    assert_eq!(l.insts, vec!["a", "c"]);
    assert_eq!((l.max, l.focus), (Some(Slot::Inst(1)), Slot::Inst(1)), "the next takes its place and number");
    act(&mut l, Cmd::Close);
    assert_eq!((l.max, l.focus), (None, Slot::Inst(0)));
    l.remove_inst(7);
    assert_eq!(l.insts.len(), 1);
    for _ in 0..3 { l.open_term(Dir::Right, 151, 31).unwrap(); }
    l.max = Some(Slot::Term(2));
    l.remove_term(0);
    assert_eq!((l.terms, l.focus, l.max), (2, Slot::Term(1), Some(Slot::Term(1))));
    assert_eq!(rects(&{ l.max = None; l.clone() }, 151, 31).iter().map(|(s, _)| *s).collect::<Vec<_>>(), vec![Slot::Agent, Slot::Inst(0), Slot::Term(0), Slot::Term(1)]);
    // The Agent stays.
    l.focus = Slot::Agent;
    assert!(act(&mut l, Cmd::Close).is_some() && l.is_open(Slot::Agent));
}

#[test]
fn maximized_takes_all() {
    let mut l = all_open();
    act(&mut l, Cmd::FocusNext);
    act(&mut l, Cmd::Maximize);
    assert_eq!(rects(&l, 80, 25), vec![(Slot::Nano, r(0, 0, 80, 24))]);
    act(&mut l, Cmd::FocusNext); // the focused panel is shown
    assert_eq!((l.focus, l.max), (Slot::Terminal, Some(Slot::Terminal)));
    act(&mut l, Cmd::Focus(Dir::Up));
    assert_eq!((l.focus, l.max), (Slot::Nano, Some(Slot::Nano)));
    let tree = l.tree.clone();
    assert!(act(&mut l, Cmd::Grow(Dir::Left)).unwrap().contains("Ctrl+X"));
    assert!(act(&mut l, Cmd::Swap(Dir::Left)).unwrap().contains("Ctrl+X"));
    assert_eq!(l.tree, tree);
    act(&mut l, Cmd::Close);
    assert_eq!((l.is_open(Slot::Nano), l.max, l.focus), (false, None, Slot::Terminal));
}

#[test]
fn focus_and_swap_by_direction() {
    let mut l = all_open();
    act(&mut l, Cmd::Focus(Dir::Right));
    assert_eq!(l.focus, Slot::Nano, "the longer border");
    act(&mut l, Cmd::Focus(Dir::Down));
    assert_eq!(l.focus, Slot::Terminal);
    let was = rects(&l, 100, 31);
    act(&mut l, Cmd::Swap(Dir::Left));
    assert_eq!(rects(&l, 100, 31), vec![(Slot::Terminal, was[0].1), (Slot::Nano, was[1].1), (Slot::Agent, was[2].1)]);
    assert_eq!(l.focus, Slot::Terminal, "the focus goes with the panel");
    assert!(act(&mut l, Cmd::Focus(Dir::Left)).is_some());
    for want in [Slot::Nano, Slot::Agent, Slot::Terminal] {
        act(&mut l, Cmd::FocusNext);
        assert_eq!(l.focus, want);
    }
}

#[test]
fn grow_and_drag() {
    let mut l = all_open();
    act(&mut l, Cmd::Grow(Dir::Right));
    assert_eq!(rects(&l, 100, 31)[0].1.w, 45);
    assert!(act(&mut l, Cmd::Grow(Dir::Up)).is_some());
    let b = l.border(45, 9, 100, 31).unwrap();
    l.drag(b, 30, 9, 100, 31);
    assert_eq!(rects(&l, 100, 31)[0].1.w, 30);
    assert!(l.border(45, 9, 100, 31).is_none());
    assert!(l.border(30, 31, 100, 31).is_none(), "the status bar");
    l.max = Some(Slot::Agent);
    assert!(l.border(30, 9, 100, 31).is_none());
}

#[test]
fn too_small_screen() {
    let l = all_open();
    assert!(rects(&l, 39, 30).is_empty() && rects(&l, 100, 11).is_empty() && rects(&l, 0, 0).is_empty());
    assert_eq!(rects(&l, 40, 12).len(), 3);
    assert!(screen(&compose(&[], "status", 30, 10)).concat().contains("screen too small"));
    // Too many for the screen: the focused one shows.
    let mut l = Layout::first_run();
    for _ in 0..8 { l.open_term(Dir::Right, 400, 31).unwrap(); }
    let rs = rects(&l, 40, 12);
    assert!(rs.len() == 2 && rs.iter().any(|(s, _)| *s == l.focus), "{rs:?}");
}

#[test]
fn conf_round_trip() {
    let mut l = all_open();
    l.open_inst("system", Dir::Left, 151, 31).unwrap();
    l.open_term(Dir::Down, 151, 31).unwrap();
    l.open_term(Dir::Up, 151, 31).unwrap();
    l.file = "/vault/notes.txt".into();
    l.wrap = true;
    for m in [None, Some(Slot::Agent), Some(Slot::Terminal), Some(Slot::Inst(0)), Some(Slot::Term(1))] {
        l.max = m;
        l.focus = m.unwrap_or(Slot::Agent);
        assert_eq!(Layout::from_conf(&l.to_conf()), l, "{}", l.to_conf());
    }
    let first = Layout::first_run();
    assert_eq!(first.to_conf(), "# AIS station layout. Managed by rsh.\nlayout=0p0:1000000\nmax=\nfile=\ninstruments=\nwrap=off\n");
    assert_eq!(Layout::from_conf(&first.to_conf()), first);
}

#[test]
fn a_garbage_tree_gives_the_first_run() {
    let two = "0r:1000000 1p0:500000 1p3:500000";
    assert_eq!(Layout::from_conf(&format!("layout={two}\ninstruments=mail\n")).insts, vec!["mail"]);
    for (tree, insts) in [
        ("", ""), ("junk", ""), (two, ""), (two, "mail,data"), (two, "mail down"), (two, "Mail"), (two, "mail,"),
        ("0p1:1000000", ""), // no Agent
        ("0r:1000000 1p0:500000 1p4:500000", "mail"),
        ("0r:1000000 1p0:500000 1p260:500000", ""), // the second window without the first
        ("0r:1000000 1p0:500000 1p9999999:500000", ""),
        ("0r:1000000 1p0:500000 1p1:400000", ""),
    ] {
        let l = Layout::from_conf(&format!("layout={tree}\nopen=nano\ninstruments={insts}\nmax=nano\nfile=/vault/a\n"));
        let mut want = Layout::first_run();
        want.file = "/vault/a".into();
        assert_eq!(l, want, "{tree} {insts}");
    }
}

#[test]
fn a_layout_fits_who_shows_it() {
    // aisui turns the Terminal panel into a window, in its place.
    let mut l = all_open();
    l.max = Some(Slot::Terminal);
    l.focus = Slot::Terminal;
    l.fit_to(true);
    assert_eq!((l.terms, l.max, l.focus, l.is_open(Slot::Terminal)), (1, Some(Slot::Term(0)), Slot::Term(0), false));
    l.open_term(Dir::Right, 151, 31).unwrap();
    l.open_term(Dir::Right, 151, 31).unwrap();
    l.focus = Slot::Term(2);
    // The console's station has one Terminal panel.
    l.fit_to(false);
    assert_eq!((l.terms, l.is_open(Slot::Terminal), l.count()), (0, true, 3));
    assert!(l.is_open(l.focus));
    let same = l.clone();
    l.fit_to(false);
    assert_eq!(l, same);
}

#[test]
fn windows_are_added_where_there_is_room() {
    let mut l = Layout::first_run();
    assert!(l.make_terms(8, 151, 53));
    assert_eq!((l.terms, l.count()), (8, 9));
    let mut l = Layout::first_run();
    assert!(!l.make_terms(8, 40, 12));
    let mut l = Layout::first_run();
    assert!(!l.make_terms(9, 400, 100));
}

#[test]
fn command_mapping() {
    assert!(matches!(command(Key::Ctrl('o')), Cmd::FocusNext));
    assert!(matches!(command(Key::Ctrl('w')), Cmd::Close));
    assert!(matches!(command(Key::Ctrl('p')), Cmd::Open));
    assert!(matches!(command(Key::Ctrl('x')), Cmd::Maximize));
    assert!(matches!(command(Key::Quit), Cmd::Quit));
    for (c, d) in [('←', Dir::Left), ('→', Dir::Right), ('↑', Dir::Up), ('↓', Dir::Down)] {
        assert!(matches!(command(Key::Ctrl(c)), Cmd::Grow(x) if x == d));
        assert!(matches!(command(Key::Alt(c)), Cmd::Focus(x) if x == d));
        assert!(matches!(command(Key::AltShift(c)), Cmd::Swap(x) if x == d));
    }
    assert!(matches!(command(Key::Alt('w')), Cmd::Pass(Key::Alt('w'))));
    assert!(matches!(command(Key::Char('a')), Cmd::Pass(Key::Char('a'))));
    assert!(matches!(command(Key::Save), Cmd::Pass(Key::Save)));
    assert!(matches!(command(Key::Ctrl('n')), Cmd::Pass(Key::Ctrl('n'))));
    assert!(matches!(command(Key::Left), Cmd::Pass(Key::Left)));
}
