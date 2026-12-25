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
#[path = "../src/login.rt"]
mod login;
use login::*;

const TER16: &[u8] = include_bytes!("../fonts/ter-v16n.psf");
const TER32: &[u8] = include_bytes!("../fonts/ter-v32n.psf");

fn typed(keys: &[u8]) -> Field {
    let mut f = Field::new();
    for k in keys { assert_eq!(f.key(*k), Press::Edit); }
    f
}
fn code(keys: &[u8]) -> String { typed(keys).take() }

#[test]
fn the_field_takes_what_the_text_prompt_takes() {
    assert_eq!(code(b"open sesame"), "open sesame");
    assert_eq!(code(b"  spaces round it\t"), "spaces round it");
    assert_eq!(code("clé€🔑".as_bytes()), "clé€🔑");
    assert_eq!(code(b"a\tb"), "a\tb");
    // Arrow keys and Ctrl+H are bytes of the line there, so they are here.
    assert_eq!(code(b"a\x1b[Ab\x08"), "a\x1b[Ab\x08");
    // Not UTF-8: the text prompt gives an empty line.
    assert_eq!(code(b"abc\xff"), "");
    assert_eq!(code(b""), "");
}

#[test]
fn editing_keys() {
    assert_eq!(code("abé\x7fc".as_bytes()), "abc");
    assert_eq!(code(b"\x7f\x7fab"), "ab");
    for k in [0x15u8, 0x03, 0x1c, 0x1a] {
        assert_eq!(code(&[b'x', b'y', k, b'z']), "z");
    }
    assert_eq!(code(b"one two_2 \x17x"), "one x");
    assert_eq!(code("one é\x17x".as_bytes()), "one x");
    assert_eq!(code(b"one\x17\x17x"), "x");
    assert_eq!(code(b"a\x13\x11b"), "ab");
    assert_eq!(code(b"a\x16\x15b"), "a\x15b");
    for k in [b'\n', b'\r', 0x04] { assert_eq!(typed(b"ab").key(k), Press::Submit); }
}

#[test]
fn take_and_clear_empty_the_field() {
    let mut f = typed(b"secret");
    assert_eq!(f.count(), 6);
    assert_eq!(f.take(), "secret");
    assert_eq!((f.count(), f.take()), (0, String::new()));
}

#[test]
fn dots_are_characters_and_long_codes_stop_at_the_kernels_limit() {
    assert_eq!(typed("aé€🔑".as_bytes()).count(), 4);
    let mut f = typed(&vec![b'x'; 5000]);
    assert_eq!(f.count(), MAX);
    assert_eq!(f.key(b'\n'), Press::Submit);
    assert_eq!(f.take().len(), MAX);
}

fn page(phase: Phase, dots: u16) -> Page { Page { phase, dots, ..Page::new() } }

#[test]
fn messages_round_trip_and_bad_ones_are_refused() {
    let mut p = page(Phase::Progress, 0x1234);
    p.step(1, "eth0 10.0.2.15 é");
    p.step(9, "nowhere");
    for ph in [Phase::Ask, Phase::Wrong, Phase::Verifying, Phase::Denied, Phase::Progress] {
        p.phase = ph;
        assert_eq!(decode(&encode(&p)), Some(p.clone()));
    }
    let m = encode(&p);
    for n in 0..m.len() { assert_eq!(decode(&m[..n]), None); }
    assert_eq!(decode(&[m.clone(), vec![b'x']].concat()), None);
    assert_eq!(decode(b"\x09\0\0\n\n\n\n"), None);
    assert_eq!(decode(b"\0\0\0\xff\n\n\n\n"), None);
    for k in 0..4 { p.step(k, &"é\n".repeat(5000)); }
    let m = encode(&p);
    assert!(m.len() <= MAX_MSG);
    assert!(decode(&m).is_some());
}

fn drawn(font: &[u8], w: u32, h: u32, p: &Page, clock: &str) -> fb::Canvas {
    let mut c = fb::Canvas::new(w, h, 0x123456);
    paint(&mut c, &psf::parse(font).unwrap(), &theme::teal(), p, clock);
    c
}
fn has(c: &fb::Canvas, color: u32) -> usize { c.px.iter().filter(|p| **p == color).count() }

#[test]
fn every_state_looks_different_and_errors_use_approve() {
    let t = theme::teal();
    let all = [page(Phase::Ask, 0), page(Phase::Ask, 1), page(Phase::Ask, 2), page(Phase::Wrong, 0), page(Phase::Verifying, 2), page(Phase::Denied, 0), page(Phase::Progress, 0)];
    let c: Vec<_> = all.iter().map(|p| drawn(TER16, 1280, 800, p, "")).collect();
    for a in 0..c.len() { for b in 0..a { assert!(c[a].px != c[b].px, "{a} {b}"); } }
    for (p, c) in all.iter().zip(&c) {
        assert_eq!(has(c, t.approve) > 0, matches!(p.phase, Phase::Wrong | Phase::Denied));
        assert_eq!(has(c, 0x123456), 0); // nothing of what was on the screen is left
        assert_eq!(c.px[0], t.bg);
    }
}

#[test]
fn a_dot_per_character_until_the_box_is_full() {
    let dots = |n| has(&drawn(TER16, 1280, 800, &page(Phase::Verifying, n), ""), theme::teal().text);
    let one = dots(1) - dots(0);
    assert!(one > 0);
    assert_eq!(dots(10) - dots(0), one * 10);
    assert_eq!(dots(39) - dots(0), one * 39);
    assert_eq!(dots(40), dots(39));
    assert_eq!(dots(65_535), dots(39));
}

#[test]
fn progress_lines_change_in_place() {
    let mut p = page(Phase::Progress, 0);
    p.step(0, "open");
    p.step(1, "connecting");
    let a = drawn(TER16, 1280, 800, &p, "");
    p.step(1, "eth0 10.0.2.15");
    let b = drawn(TER16, 1280, 800, &p, "");
    let rows: Vec<usize> = (0..800).filter(|y| a.px[y * 1280..(y + 1) * 1280] != b.px[y * 1280..(y + 1) * 1280]).collect();
    assert!(!rows.is_empty() && rows[rows.len() - 1] - rows[0] < 18, "{rows:?}");
}

#[test]
fn the_clock_is_in_the_corner_or_absent() {
    let t = theme::teal();
    let (a, b) = (drawn(TER16, 1280, 800, &page(Phase::Ask, 0), ""), drawn(TER16, 1280, 800, &page(Phase::Ask, 0), "12:34"));
    for y in 0..800usize { for x in 0..1280usize {
        if a.px[y * 1280 + x] != b.px[y * 1280 + x] {
            assert!(x > 1200 && y < 30);
            assert_eq!(b.px[y * 1280 + x], t.dim);
        }
    } }
    assert!(a.px != b.px);
}

#[test]
fn any_screen_size() {
    for (w, h) in [(0, 0), (1, 1), (9, 9), (30, 30), (80, 60), (200, 100), (320, 200), (640, 100), (100, 1000), (2736, 1824), (5120, 2880)] {
        for f in [TER16, TER32] {
            for p in [page(Phase::Ask, 65_535), page(Phase::Wrong, 3), page(Phase::Progress, 0)] {
                assert_eq!(drawn(f, w, h, &p, "12:34 UTC").px.len(), (w * h) as usize);
            }
        }
    }
    // A small screen still shows the box: the code can be typed.
    let t = theme::teal();
    assert!(has(&drawn(TER16, 320, 200, &page(Phase::Ask, 3), ""), t.panel) > 0);
}
