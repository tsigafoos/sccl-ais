#[path = "../src/editor.rt"]
mod editor;
#[path = "../src/instrument.rt"]
mod instrument;
#[path = "../src/tile.rt"]
mod tile;
#[path = "../src/station.rt"]
mod station;
#[path = "../src/fb.rt"]
mod fb;
#[path = "../src/psf.rt"]
mod psf;
#[path = "../src/theme.rt"]
mod theme;
#[path = "../src/vt.rt"]
mod vt;
#[path = "../src/ui.rt"]
mod ui;
use station::{Layout, Rect, Slot};
use ui::*;

const TER16: &[u8] = include_bytes!("../fonts/ter-v16n.psf");
const TER24: &[u8] = include_bytes!("../fonts/ter-v24n.psf");

fn hash(c: &fb::Canvas) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for p in &c.px { for b in p.to_le_bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } }
    h
}
fn teal() -> theme::Theme { theme::builtin("teal").unwrap() }
type Panels = Vec<(Slot, Rect, String, Vec<String>, bool)>;
fn scene<'a>(p: &'a Panels, status: &'a str, first: bool) -> Scene<'a> {
    Scene { panels: p, status, clock: "12:00", cursor: None, sel: None, first_run: first, ask: None, cells: &[] }
}
/// The station's own panel list for a layout on a cols x rows grid, each with `lines`.
fn panels(l: &Layout, cols: u16, rows: u16, lines: &[&str]) -> Panels {
    station::rects(l, cols, rows).into_iter().map(|(s, r)| (s, r, s.title().to_string(), lines.iter().map(|x| x.to_string()).collect(), s == l.focus)).collect()
}

#[test]
fn grid_fits_the_surface_and_qemu() {
    let f24 = psf::parse(TER24).unwrap();
    let f16 = psf::parse(TER16).unwrap();
    assert_eq!(pitch(&f24), (14, 26));
    // Surface Pro 7: 2736 x 1824.
    assert_eq!(grid(2736, 1824, &f24), (194, 69));
    assert_eq!(grid(1280, 800, &f24), (90, 30));
    assert_eq!(grid(1280, 800, &f16), (127, 44));
    assert_eq!(grid(0, 0, &f24), (0, 0));
    assert_eq!(grid(u32::MAX, u32::MAX, &f16), (0xffff, 0xffff));
}

#[test]
fn cells_and_pixels_agree() {
    let f = psf::parse(TER24).unwrap();
    let (w, h) = (1280, 800);
    let (x, y) = cell_px(w, h, &f, 3, 2);
    assert_eq!(cell_at(w, h, &f, x, y), (4, 3));
    assert_eq!(cell_at(w, h, &f, x + 13, y + 25), (4, 3));
    assert_eq!(cell_at(w, h, &f, -100, -100), (1, 1));
    assert_eq!(cell_at(w, h, &f, 99999, 99999), (90, 30));
}

#[test]
fn first_run_paints_and_is_stable() {
    let f = psf::parse(TER24).unwrap();
    let (cols, rows) = grid(1280, 800, &f);
    let l = Layout::first_run();
    let p = panels(&l, cols, rows, &[]);
    let mut c = fb::Canvas::new(1280, 800, 0);
    paint(&mut c, &f, &teal(), &scene(&p, " ROLE: Controller", true));
    let t = teal();
    // The background shows at the corner, the panel inside, the status bar at the bottom.
    assert_eq!(c.get(0, 0), Some(t.bg));
    let (sx, sy) = cell_px(1280, 800, &f, 0, rows - 1);
    assert_eq!(c.get(sx, sy), Some(t.title));
    // The large AIS is drawn in the accent colour.
    assert!(c.px.iter().any(|&p| p == t.accent));
    assert_eq!(hash(&c), FIRST_RUN);
    // Without first run there is no AIS: a different picture.
    let mut d = fb::Canvas::new(1280, 800, 0);
    paint(&mut d, &f, &t, &scene(&p, " ROLE: Controller", false));
    assert_ne!(hash(&d), FIRST_RUN);
}
const FIRST_RUN: u64 = 15208336999761861991;

#[test]
fn small_canvas_golden() {
    let f = psf::parse(TER16).unwrap();
    let (cols, rows) = grid(420, 230, &f);
    assert_eq!((cols, rows), (41, 12));
    let l = Layout::from_conf("open=agent,nano,terminal");
    let mut p = panels(&l, cols, rows, &["hello", "Approve? (yes/no)"]);
    // The golden's places: one column less for the Agent than tile.rt's minimum gives.
    for (q, r) in p.iter_mut().zip([(0, 0, 16, 11), (16, 0, 25, 6), (16, 6, 25, 5)]) { q.1 = Rect { x: r.0, y: r.1, w: r.2, h: r.3 }; }
    let mut c = fb::Canvas::new(420, 230, 0);
    let s = Scene { panels: &p, status: " ROLE: Controller", clock: "09:30", cursor: Some((2, 3)), sel: Some((1, 2, 3, 2)), first_run: false, ask: Some((2, 3)), cells: &[] };
    paint(&mut c, &f, &teal(), &s);
    assert!(c.px.iter().any(|&p| p == teal().approve));
    assert_eq!(hash(&c), SMALL);
}
// Only the row being answered is in `approve` (not every line starting Approve?).
const SMALL: u64 = 4834160700253544276;

#[test]
fn too_small_says_so() {
    let f = psf::parse(TER24).unwrap();
    let mut c = fb::Canvas::new(300, 200, 0);
    let p: Panels = Vec::new();
    paint(&mut c, &f, &teal(), &scene(&p, "", false));
    assert!(c.px.iter().any(|&p| p == teal().text));
    // Zero-size and absurd scenes never panic.
    let mut z = fb::Canvas::new(0, 0, 0);
    paint(&mut z, &f, &teal(), &scene(&p, "x", true));
    let mut c2 = fb::Canvas::new(1280, 800, 0);
    let wild: Panels = vec![(Slot::Agent, Rect { x: 60000, y: 60000, w: 60000, h: 60000 }, "x".into(), vec!["y".repeat(9999)], true),
        (Slot::Nano, Rect { x: 0, y: 0, w: 60000, h: 60000 }, "\x1b[2J".into(), vec!["\u{10ffff}".into()], false)];
    let s = Scene { panels: &wild, status: &"z".repeat(5000), clock: &"9".repeat(500), cursor: Some((u16::MAX, u16::MAX)), sel: Some((u16::MAX, 0, 0, u16::MAX)), first_run: true, ask: Some((u16::MAX, 1)), cells: &[] };
    paint(&mut c2, &f, &teal(), &s);
}

#[test]
fn copy_takes_the_selected_cells_of_one_panel() {
    // Agent at x 0..39 (39 text cells, a separator), Nano at 40.. on an 100 x 30 grid.
    let mut l = Layout::from_conf("open=agent,nano");
    let rs = station::rects(&l, 100, 30);
    let p: Panels = rs.iter().map(|(s, r)| (*s, *r, String::new(), if *s == Slot::Agent { vec!["first line  ".into(), "second".into(), "third".into()] } else { vec!["nano text".into()] }, false)).collect();
    let agent = rs.iter().find(|(s, _)| *s == Slot::Agent).unwrap().1;
    let (x0, y0) = (agent.x + 1, agent.y + 2); // 1-based: the first text row
    assert_eq!(text_at(&p, 100, 30, (x0, y0, x0 + 4, y0)), "first");
    assert_eq!(text_at(&p, 100, 30, (x0 + 6, y0, x0 + 2, y0 + 2)), "line\nsecond\nthi");
    // Backwards is the same selection.
    assert_eq!(text_at(&p, 100, 30, (x0 + 2, y0 + 2, x0 + 6, y0)), "line\nsecond\nthi");
    // Past the panel's right edge stops at the panel.
    assert_eq!(text_at(&p, 100, 30, (x0, y0 + 1, 99, y0 + 1)), "second");
    // On the title row or outside every panel: nothing from the title.
    assert_eq!(text_at(&p, 100, 30, (x0, y0 - 1, x0 + 3, y0 - 1)), "");
    assert_eq!(text_at(&p, 100, 30, (1, 30, 5, 30)), "");
    let nano = rs.iter().find(|(s, _)| *s == Slot::Nano).unwrap().1;
    assert_eq!(text_at(&p, 100, 30, (nano.x + 1, nano.y + 2, nano.x + 4, nano.y + 2)), "nano");
}

/// Row-level repaint gives exactly the pixels a full paint gives, and damages only the changed rows.
#[test]
fn repaint_matches_a_full_paint() {
    let f = psf::parse(TER16).unwrap();
    let th = teal();
    let (w, h) = (1280, 800);
    let (cols, rows) = grid(w, h, &f);
    let mut l = Layout::from_conf("open=agent,nano,terminal");
    let a = panels(&l, cols, rows, &["one", "two", "three"]);
    let mut b = a.clone();
    // A changed line, a new line, and a removed line.
    b[0].3[1] = "TWO".to_string();
    b[1].3.push("four".to_string());
    b[2].3.pop();
    let (_, r0, _, _, _) = a[0];
    let cur_old = Some((r0.x + 2, r0.y + 2));
    let cur_new = Some((r0.x + 4, r0.y + 3));
    let old = Scene { panels: &a, status: " old", clock: "12:00", cursor: cur_old, sel: None, first_run: false, ask: None, cells: &[] };
    let new = Scene { panels: &b, status: " new", clock: "12:01", cursor: cur_new, sel: None, first_run: false, ask: None, cells: &[] };
    let mut c = fb::Canvas::new(w, h, th.bg);
    paint(&mut c, &f, &th, &old);
    let rects = repaint(&mut c, &f, &th, &new, &old).expect("same layout repaints rows");
    let mut full = fb::Canvas::new(w, h, th.bg);
    paint(&mut full, &f, &th, &new);
    assert!(c.px == full.px, "repaint differs from a full paint");
    // Panel 0: rows 2 (changed and old cursor) and 3 (new cursor); panel 1: row 4; panel 2: row 3; the status bar.
    assert_eq!(rects.len(), 5, "{rects:?}");
    let (_, ch) = pitch(&f);
    assert!(rects.iter().all(|r| r.h == ch));
    // Nothing changed: nothing painted.
    assert_eq!(repaint(&mut c, &f, &th, &new, &new).map(|r| r.len()), Some(0));
    assert!(c.px == full.px);
    // A cursor on the status bar (a question typed there) repaints it and still matches.
    let asking = Scene { panels: &b, status: " Find: x", clock: "12:01", cursor: Some((9, rows)), sel: None, first_run: false, ask: None, cells: &[] };
    repaint(&mut c, &f, &th, &asking, &new).unwrap();
    paint(&mut full, &f, &th, &asking);
    assert!(c.px == full.px, "status cursor");
    // A layout change, a selection or the first-run greeting needs a full paint.
    let mut moved = b.clone();
    moved[0].4 = !moved[0].4;
    let other = Scene { panels: &moved, ..asking };
    assert!(repaint(&mut c, &f, &th, &other, &asking).is_none());
    let sel = Scene { panels: &b, sel: Some((1, 2, 3, 2)), ..asking };
    assert!(repaint(&mut c, &f, &th, &sel, &asking).is_none());
    let first = Scene { panels: &b, first_run: true, ..asking };
    assert!(repaint(&mut c, &f, &th, &first, &asking).is_none());
    // A cursor in the separator column (after a full line) needs a full paint.
    let (_, r0, _, _, _) = b[0];
    let sep = Some((r0.x + r0.w, r0.y + 2));
    let on_sep = Scene { panels: &b, cursor: sep, status: " Find: x", ..asking };
    assert!(repaint(&mut c, &f, &th, &on_sep, &on_sep).is_none());
}

/// The asking row is painted in `approve`, chosen by where the question is, not by its words.
#[test]
fn the_asking_row_is_approve_coloured() {
    let f = psf::parse(TER16).unwrap();
    let th = teal();
    let (w, h) = (1280, 800);
    let (cols, rows) = grid(w, h, &f);
    let mut l = Layout::from_conf("open=agent,nano,terminal");
    let p = panels(&l, cols, rows, &["Approve? looks like a question", "yes"]);
    let (_, r, _, _, _) = p[0];
    let count = |c: &fb::Canvas| c.px.iter().filter(|&&x| x == th.approve).count();
    let mut plain = fb::Canvas::new(w, h, th.bg);
    paint(&mut plain, &f, &th, &Scene { panels: &p, status: "", clock: "", cursor: None, sel: None, first_run: false, ask: None, cells: &[] });
    assert_eq!(count(&plain), 0, "a line starting Approve? is not coloured by its words");
    let mut asked = fb::Canvas::new(w, h, th.bg);
    let ask = Some((r.x + 4, r.y + 3));
    paint(&mut asked, &f, &th, &Scene { panels: &p, status: "", clock: "", cursor: ask, sel: None, first_run: false, ask, cells: &[] });
    assert!(count(&asked) > 0, "the row being answered is");
}

#[test]
fn terminal_cells_are_drawn_in_colour() {
    let f = psf::parse(TER16).unwrap();
    let th = teal();
    let mut l = Layout::first_run();
    l.open_term(tile::Dir::Right, 100, 31).unwrap();
    let rs = station::rects(&l, 80, 30);
    let (cols, rows) = (80u16, 30u16);
    let (w, h) = ((cols as u32) * 10 + 8, (rows as u32) * 18 + 8);
    let (tr, tw, th_) = (rs[1].1, station::inner(rs[1].1, cols).0, station::inner(rs[1].1, cols).1);
    let mut v = vt::Screen::new(tw, th_);
    v.feed(b"\x1b[31mred\x1b[0m \x1b[7mrev\x1b[0m \x1b[48;2;1;2;3mx");
    let shown = v.shown(0);
    let lines: Vec<String> = shown.iter().map(|r| vt::text(r)).collect();
    let p: Panels = vec![(Slot::Agent, rs[0].1, "Agent".into(), vec![], false), (Slot::Term(0), tr, "Terminal 1".into(), lines.clone(), true)];
    let cells = vec![(1usize, shown.clone())];
    let mut c = fb::Canvas::new(w, h, 0);
    paint(&mut c, &f, &th, &Scene { panels: &p, status: " s", clock: "", cursor: None, sel: None, first_run: false, ask: None, cells: &cells });
    // 'r' of "red" has pixels in Approve's red; "rev" is the text colour behind; x's cell is #010203.
    let px = |col: u16, row: u16| -> Vec<u32> {
        let (x, y) = cell_px(w, h, &f, tr.x + col, tr.y + 1 + row);
        let mut out = Vec::new();
        for dy in 0..18 { for dx in 0..10 { out.push(c.get(x + dx, y + dy).unwrap()); } }
        out
    };
    assert!(px(0, 0).contains(&th.approve));
    assert!(px(4, 0).iter().filter(|p| **p == th.text).count() > 100);
    assert!(px(8, 0).contains(&0x010203));
    // Colour alone changes a row: repaint finds it and matches a full paint.
    let mut v2 = v.shown(0);
    v2[0][0].fg = 2;
    let cells2 = vec![(1usize, v2)];
    let old = Scene { panels: &p, status: " s", clock: "", cursor: None, sel: None, first_run: false, ask: None, cells: &cells };
    let new = Scene { cells: &cells2, ..old };
    let mut a = fb::Canvas::new(w, h, 0);
    paint(&mut a, &f, &th, &old);
    let rows_painted = repaint(&mut a, &f, &th, &new, &old).unwrap();
    assert_eq!(rows_painted.len(), 1);
    let mut b = fb::Canvas::new(w, h, 0);
    paint(&mut b, &f, &th, &new);
    assert_eq!(hash(&a), hash(&b));
    // Theme mapping.
    assert_eq!(color(&th, vt::DEFAULT, 7), 7);
    assert_eq!(color(&th, 0, 7), th.bg);
    assert_eq!(color(&th, 2, 7), th.accent);
    assert_eq!(color(&th, 196, 7), 0xff0000);
    assert_eq!(color(&th, vt::RGB | 0x123456, 7), 0x123456);
    let bold = vt::Cell { ch: 'b', fg: 0, bg: vt::DEFAULT, bold: true, reverse: true };
    assert_eq!(cell_colors(&th, &bold), (th.panel, th.dim));
}
