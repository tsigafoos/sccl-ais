#[path = "../src/editor.rt"]
mod editor;
#[path = "../src/instrument.rt"]
mod instrument;
#[path = "../src/station.rt"]
mod station;
#[path = "../src/fb.rt"]
mod fb;
#[path = "../src/psf.rt"]
mod psf;
#[path = "../src/theme.rt"]
mod theme;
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
    Scene { panels: p, status, clock: "12:00", cursor: None, sel: None, first_run: first }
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
    let mut l = Layout::first_run();
    l.open = [true, true, true];
    let p = panels(&l, cols, rows, &["hello", "Approve? (yes/no)"]);
    let mut c = fb::Canvas::new(420, 230, 0);
    let s = Scene { panels: &p, status: " ROLE: Controller", clock: "09:30", cursor: Some((2, 3)), sel: Some((1, 2, 3, 2)), first_run: false };
    paint(&mut c, &f, &teal(), &s);
    assert!(c.px.iter().any(|&p| p == teal().approve));
    assert_eq!(hash(&c), SMALL);
}
const SMALL: u64 = 7010717189741917340;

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
    let s = Scene { panels: &wild, status: &"z".repeat(5000), clock: &"9".repeat(500), cursor: Some((u16::MAX, u16::MAX)), sel: Some((u16::MAX, 0, 0, u16::MAX)), first_run: true };
    paint(&mut c2, &f, &teal(), &s);
}

#[test]
fn copy_takes_the_selected_cells_of_one_panel() {
    // Agent at x 0..39 (39 text cells, a separator), Nano at 40.. on an 100 x 30 grid.
    let mut l = Layout::first_run();
    l.open = [true, true, false];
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
