#[path = "../src/editor.rt"]
mod editor;
#[path = "../src/instrument.rt"]
mod instrument;
#[path = "../src/station.rt"]
mod station;
use editor::Key;
use station::*;

fn r(x: u16, y: u16, w: u16, h: u16) -> Rect { Rect { x, y, w, h } }
fn all_open() -> Layout { let mut l = Layout::first_run(); l.open = [true, true, true]; l }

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
fn first_run_is_the_agent_alone() {
    let l = Layout::first_run();
    assert_eq!((l.split_x, l.split_y, l.open, l.max, l.focus), (40, 60, [true, false, false], None, Slot::Agent));
    assert_eq!(rects(&l, 100, 30), vec![(Slot::Agent, r(0, 0, 100, 29))]);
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
fn closed_panels_give_their_space() {
    let mut l = all_open();
    l.open = [true, true, false];
    assert_eq!(rects(&l, 100, 31), vec![(Slot::Agent, r(0, 0, 40, 30)), (Slot::Nano, r(40, 0, 60, 30))]);
    l.open = [true, false, true];
    assert_eq!(rects(&l, 100, 31), vec![(Slot::Agent, r(0, 0, 40, 30)), (Slot::Terminal, r(40, 0, 60, 30))]);
}

#[test]
fn maximized_takes_all() {
    let mut l = all_open();
    l.max = Some(Slot::Terminal);
    assert_eq!(rects(&l, 80, 25), vec![(Slot::Terminal, r(0, 0, 80, 24))]);
    // A maximized panel that is closed is ignored.
    l.open = [true, true, false];
    assert_eq!(rects(&l, 80, 25).len(), 2);
}

#[test]
fn out_of_range_ratios_are_clamped() {
    let mut l = all_open();
    l.split_x = 0;
    l.split_y = 255;
    assert_eq!(rects(&l, 100, 31), vec![
        (Slot::Agent, r(0, 0, 20, 30)),
        (Slot::Nano, r(20, 0, 80, 24)),
        (Slot::Terminal, r(20, 24, 80, 6)),
    ]);
}

#[test]
fn too_small_screen_has_no_panels() {
    let l = all_open();
    assert!(rects(&l, 39, 30).is_empty());
    assert!(rects(&l, 100, 11).is_empty());
    assert!(rects(&l, 0, 0).is_empty());
    // The smallest screen: every panel has a title row and a line.
    for (_, x) in rects(&l, 40, 12) { assert!(x.w >= 8 && x.h >= 2, "{x:?}"); }
    let f = compose(&[], "status", 30, 10);
    assert!(screen(&f).concat().contains("screen too small"));
}

#[test]
fn instruments_split_right_or_down() {
    let mut l = Layout::first_run();
    assert_eq!(l.open_inst("system", false), Ok(Slot::Inst(0)));
    assert_eq!(rects(&l, 100, 31), vec![(Slot::Agent, r(0, 0, 40, 30)), (Slot::Inst(0), r(40, 0, 60, 30))]);
    l.open_inst("mail", true).unwrap();
    assert_eq!(rects(&l, 100, 31), vec![
        (Slot::Agent, r(0, 0, 40, 30)),
        (Slot::Inst(0), r(40, 0, 60, 15)),
        (Slot::Inst(1), r(40, 15, 60, 15)),
    ]);
    l.open = [true, true, true];
    assert_eq!(l.open_inst("data", false), Ok(Slot::Inst(2)));
    assert_eq!(rects(&l, 100, 31), vec![
        (Slot::Agent, r(0, 0, 40, 30)),
        (Slot::Nano, r(40, 0, 20, 18)),
        (Slot::Terminal, r(40, 18, 20, 12)),
        (Slot::Inst(0), r(60, 0, 20, 15)),
        (Slot::Inst(1), r(60, 15, 20, 15)),
        (Slot::Inst(2), r(80, 0, 20, 30)),
    ]);
    // Six panels at most.
    assert_eq!(l.count(), 6);
    assert!(l.open_inst("events", false).unwrap_err().contains("at most 6 panels"));
    l.open[2] = false;
    l.open_inst("events", false).unwrap();
    assert!(l.open(Slot::Terminal).is_err());
    assert_eq!(l.open(Slot::Nano), Ok(())); // already open: focused
    assert_eq!(l.focus, Slot::Nano);
    // A down split with only the Agent open goes under the Agent.
    let mut l = Layout::first_run();
    l.open_inst("events", true).unwrap();
    assert_eq!(rects(&l, 100, 31), vec![(Slot::Agent, r(0, 0, 100, 15)), (Slot::Inst(0), r(0, 15, 100, 15))]);
}

#[test]
fn closing_an_instrument_moves_the_later_ones_up() {
    let mut l = Layout::first_run();
    for n in ["a", "b", "c"] { l.open_inst(n, false).unwrap(); }
    l.max = Some(Slot::Inst(2));
    l.focus = Slot::Inst(1);
    apply(&mut l, &Cmd::Close);
    assert_eq!(l.insts, vec![("a".to_string(), false), ("c".to_string(), false)]);
    assert_eq!((l.max, l.focus), (Some(Slot::Inst(1)), Slot::Inst(1)));
    apply(&mut l, &Cmd::Close);
    assert_eq!((l.max, l.focus), (None, Slot::Agent));
    // Focus cycles through instruments after the Terminal.
    l.open = [true, false, true];
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Terminal);
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Inst(0));
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Agent);
    l.remove_inst(7); // no such panel: nothing
    assert_eq!(l.insts.len(), 1);
}

#[test]
fn instruments_are_saved_and_restored() {
    let mut l = Layout::first_run();
    l.open_inst("system", false).unwrap();
    l.open_inst("mail", true).unwrap();
    l.max = Some(Slot::Inst(1));
    let text = l.to_conf();
    assert!(text.contains("max=instrument:1\nfile=\ninstruments=system,mail down\n"), "{text}");
    let back = Layout::from_conf(&text);
    assert_eq!((back.insts.clone(), back.max, back.focus), (l.insts.clone(), Some(Slot::Inst(1)), Slot::Inst(1)));
    // Bad names are dropped, a maximized instrument must be open, six panels at most.
    let l = Layout::from_conf("open=agent,nano,terminal\ninstruments=a,Bad,b c,x;y, c down ,d,e,f\nmax=instrument:9\n");
    assert_eq!(l.insts, vec![("a".to_string(), false), ("b".to_string(), false), ("c".to_string(), true)]);
    assert_eq!(l.max, None);
    assert_eq!(Layout::from_conf("max=instrument:x\n").max, None);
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
fn rects_tile_the_screen() {
    for (sx, sy) in [(20, 20), (40, 60), (80, 80), (35, 45)] {
        for (cols, rows) in [(40u16, 12u16), (80, 25), (213, 61), (65535, 65535)] {
            let mut l = all_open();
            l.split_x = sx;
            l.split_y = sy;
            let rs = rects(&l, cols, rows);
            let area: u64 = rs.iter().map(|(_, x)| x.w as u64 * x.h as u64).sum();
            assert_eq!(area, cols as u64 * (rows as u64 - 1));
            for (_, x) in rs { assert!(x.x as u32 + x.w as u32 <= cols as u32 && x.y as u32 + x.h as u32 <= rows as u32 - 1); }
        }
    }
}

#[test]
fn conf_round_trip() {
    let mut l = all_open();
    l.split_x = 55;
    l.split_y = 30;
    l.open = [true, false, true];
    l.max = Some(Slot::Terminal);
    l.file = "/vault/notes.txt".into();
    let text = l.to_conf();
    assert!(text.contains("split_x=55\nsplit_y=30\nopen=agent,terminal\nmax=terminal\nfile=/vault/notes.txt\n"), "{text}");
    let back = Layout::from_conf(&text);
    assert_eq!(back.focus, Slot::Terminal); // focus starts on the maximized panel
    l.focus = Slot::Terminal;
    assert_eq!(back, l);
    let first = Layout::first_run();
    assert_eq!(Layout::from_conf(&first.to_conf()), first);
    assert!(first.to_conf().contains("open=agent\nmax=\nfile=\n"));
}

#[test]
fn conf_bad_values() {
    let l = Layout::from_conf("split_x=abc\nsplit_y=-3\nopen=nano,bogus\nmax=nano\n");
    assert_eq!((l.split_x, l.split_y), (40, 60));
    assert_eq!(l.open, [true, true, false]); // the Agent is always open
    assert_eq!(l.max, Some(Slot::Nano));
    let l = Layout::from_conf("split_x=5\nsplit_y=99999999999\nmax=terminal\n# c\nnonsense\n=x\n");
    assert_eq!((l.split_x, l.split_y), (20, 60)); // too big to be a number here: the default
    assert_eq!(l.max, None); // the Terminal is not open
    assert_eq!(l.focus, Slot::Agent);
    let l = Layout::from_conf(" split_y = 95 \nopen=\nmax=Agent\nfile=a\x1bb\n");
    assert_eq!(l.split_y, 80);
    assert_eq!(l.open, [true, false, false]);
    assert_eq!(l.max, None);
    assert_eq!(l.file, "a?b");
    assert_eq!(Layout::from_conf(""), Layout::first_run());
}

#[test]
fn command_mapping() {
    assert!(matches!(command(Key::Ctrl('o')), Cmd::FocusNext));
    assert!(matches!(command(Key::Ctrl('w')), Cmd::Close));
    assert!(matches!(command(Key::Ctrl('p')), Cmd::Open));
    assert!(matches!(command(Key::Ctrl('x')), Cmd::Maximize));
    assert!(matches!(command(Key::Ctrl('→')), Cmd::Wider));
    assert!(matches!(command(Key::Ctrl('←')), Cmd::Narrower));
    assert!(matches!(command(Key::Ctrl('↓')), Cmd::Taller));
    assert!(matches!(command(Key::Ctrl('↑')), Cmd::Shorter));
    assert!(matches!(command(Key::Quit), Cmd::Quit));
    assert!(matches!(command(Key::Char('a')), Cmd::Pass(Key::Char('a'))));
    assert!(matches!(command(Key::Save), Cmd::Pass(Key::Save)));
    assert!(matches!(command(Key::Ctrl('n')), Cmd::Pass(Key::Ctrl('n'))));
    assert!(matches!(command(Key::Left), Cmd::Pass(Key::Left)));
}

#[test]
fn focus_cycles_open_panels() {
    let mut l = Layout::first_run();
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Agent); // alone
    l.open = [true, true, true];
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Nano);
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Terminal);
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Agent);
    l.open = [true, false, true];
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Terminal);
}

#[test]
fn close_and_maximize() {
    let mut l = all_open();
    apply(&mut l, &Cmd::Close);
    assert_eq!(l.open, [true, true, true]); // the Agent can't be closed
    apply(&mut l, &Cmd::FocusNext);
    apply(&mut l, &Cmd::Maximize);
    assert_eq!(l.max, Some(Slot::Nano));
    apply(&mut l, &Cmd::FocusNext); // maximized: the focused panel is shown
    assert_eq!((l.focus, l.max), (Slot::Terminal, Some(Slot::Terminal)));
    apply(&mut l, &Cmd::Close);
    assert_eq!((l.open, l.max, l.focus), ([true, true, false], None, Slot::Agent));
    apply(&mut l, &Cmd::Maximize);
    apply(&mut l, &Cmd::Maximize);
    assert_eq!(l.max, None);
    apply(&mut l, &Cmd::Maximize);
    assert_eq!(l.open(Slot::Terminal), Ok(()));
    assert_eq!((l.open, l.max, l.focus), ([true, true, true], None, Slot::Terminal));
}

#[test]
fn resize_clamps() {
    let mut l = all_open();
    for _ in 0..20 { apply(&mut l, &Cmd::Wider); apply(&mut l, &Cmd::Taller); }
    assert_eq!((l.split_x, l.split_y), (80, 80));
    for _ in 0..20 { apply(&mut l, &Cmd::Narrower); apply(&mut l, &Cmd::Shorter); }
    assert_eq!((l.split_x, l.split_y), (20, 20));
    apply(&mut l, &Cmd::Wider);
    assert_eq!(l.split_x, 25);
    apply(&mut l, &Cmd::Quit);
    apply(&mut l, &Cmd::Pass(Key::Char('a')));
    assert_eq!((l.split_x, l.split_y), (25, 20));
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

#[test]
fn terminal_windows_open_side_by_side_and_close() {
    let mut l = Layout::first_run();
    assert_eq!(l.open_term(false), Ok(Slot::Term(0)));
    assert_eq!(l.open_term(false), Ok(Slot::Term(1)));
    assert_eq!(l.focus, Slot::Term(1));
    let rs = rects(&l, 120, 41);
    assert_eq!(rs, vec![(Slot::Agent, r(0, 0, 48, 40)), (Slot::Term(0), r(48, 0, 36, 40)), (Slot::Term(1), r(84, 0, 36, 40))]);
    // Down: under the last column.
    assert_eq!(l.open_term(true), Ok(Slot::Term(2)));
    let rs = rects(&l, 120, 41);
    assert_eq!(rs[2], (Slot::Term(1), r(84, 0, 36, 20)));
    assert_eq!(rs[3], (Slot::Term(2), r(84, 20, 36, 20)));
    // Focus cycles through them after the instruments, and back to the Agent.
    l.focus = Slot::Agent;
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Term(0));
    apply(&mut l, &Cmd::FocusNext);
    apply(&mut l, &Cmd::FocusNext);
    apply(&mut l, &Cmd::FocusNext);
    assert_eq!(l.focus, Slot::Agent);
    // Closing the middle one: the next takes its place and its number.
    l.focus = Slot::Term(1);
    l.max = Some(Slot::Term(2));
    apply(&mut l, &Cmd::Close);
    assert_eq!(l.terms, vec![false, true]);
    assert_eq!(l.focus, Slot::Term(1));
    assert_eq!(l.max, Some(Slot::Term(1)));
    apply(&mut l, &Cmd::Close);
    assert_eq!((l.focus, l.max), (Slot::Term(0), None));
    apply(&mut l, &Cmd::Close);
    assert_eq!(l.focus, Slot::Agent);
    assert!(l.terms.is_empty());
    // Never saved: the layout file has no trace of them.
    let mut l = Layout::first_run();
    l.open_term(false).unwrap();
    assert!(!l.to_conf().contains("term"));
}

#[test]
fn terminal_windows_are_capped() {
    let mut l = Layout::first_run();
    for i in 0..(MAX_PANELS - 1) {
        assert_eq!(l.open_term(i % 2 == 1), Ok(Slot::Term(i as u8)));
    }
    assert!(l.open_term(false).unwrap_err().contains("at most 6 panels"));
    let mut l = Layout::first_run();
    l.terms = vec![false; MAX_TERMS];
    assert!(l.open_term(false).unwrap_err().contains("at most 8 Terminal windows"));
}

fn tk(b: &[u8], alt: bool, app: bool) -> (String, usize) {
    match term_key(b, alt, app) {
        None => ("incomplete".to_string(), 0),
        Some((TermKey::Send(v), n)) => (format!("send {:?}", String::from_utf8_lossy(&v)), n),
        Some((TermKey::Back(up), n)) => (format!("back {up}"), n),
        Some((TermKey::Station(k), n)) => (
            match k {
                Key::Ctrl(c) => format!("station ^{c}"),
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
    assert_eq!(tk(b"\x1bx", false, false), s("\x1b", 1));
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
