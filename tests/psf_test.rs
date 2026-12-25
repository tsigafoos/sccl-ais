#[path = "../src/psf.rt"]
mod psf;
use psf::*;

const TER24: &[u8] = include_bytes!("../fonts/ter-v24n.psf");
const TER16: &[u8] = include_bytes!("../fonts/ter-v16n.psf");
const TER32: &[u8] = include_bytes!("../fonts/ter-v32n.psf");

/// A PSF2 header: `n` glyphs of w x h, flags, then the glyph bytes and `tail`.
fn psf2(n: u32, w: u32, h: u32, flags: u32, glyphs: &[u8], tail: &[u8]) -> Vec<u8> {
    let size = (w + 7) / 8 * h;
    let mut v = vec![0x72, 0xb5, 0x4a, 0x86];
    for x in [0, 32, flags, n, size, h, w] { v.extend_from_slice(&x.to_le_bytes()); }
    v.extend_from_slice(glyphs);
    v.extend_from_slice(tail);
    v
}

#[test]
fn terminus_files_parse() {
    for (b, w, h) in [(TER16, 8, 16), (TER24, 12, 24), (TER32, 16, 32)] {
        let f = parse(b).unwrap();
        assert_eq!((f.w, f.h, f.count()), (w, h, 512));
        assert_eq!(f.bytes(), ((w as usize + 7) / 8) * h as usize);
        // Every printable ASCII character and the box-drawing line the station uses.
        for c in (0x20u8..0x7f).map(|b| b as char).chain(['│', '─', '┌']) {
            assert!(f.glyph(c).is_some(), "{c:?} missing at {h}px");
        }
        assert!(f.glyph('\u{10ffff}').is_none());
    }
}

#[test]
fn terminus_a_has_ink_and_space_has_none() {
    let f = parse(TER24).unwrap();
    assert!(f.glyph('A').unwrap().iter().any(|&b| b != 0));
    assert!(f.glyph(' ').unwrap().iter().all(|&b| b == 0));
    assert_ne!(f.glyph('A'), f.glyph('B'));
}

#[test]
fn no_unicode_table_means_glyph_n_is_char_n() {
    let mut g = vec![0u8; 300 * 8];
    g[65 * 8] = 0xff;
    let f = parse(&psf2(300, 8, 8, 0, &g, &[])).unwrap();
    assert_eq!(f.glyph('A').unwrap()[0], 0xff);
    assert!(f.glyph('\u{ff}').is_some());
    assert!(f.glyph('\u{100}').is_none());
}

#[test]
fn unicode_table_maps_and_skips_sequences() {
    let g = vec![1u8, 2];
    // glyph 0: 'x' and '€', then a sequence 'a'+U+0301 (skipped); glyph 1: 'y'.
    let mut t = b"x".to_vec();
    t.extend_from_slice("€".as_bytes());
    t.push(0xfe);
    t.extend_from_slice("a\u{301}".as_bytes());
    t.push(0xff);
    t.extend_from_slice(b"y\xff");
    let f = parse(&psf2(2, 8, 1, 1, &g, &t)).unwrap();
    assert_eq!(f.glyph('x'), Some(&[1u8][..]));
    assert_eq!(f.glyph('€'), Some(&[1u8][..]));
    assert_eq!(f.glyph('y'), Some(&[2u8][..]));
    assert!(f.glyph('a').is_none());
}

#[test]
fn refusals() {
    assert!(parse(b"").is_err());
    assert!(parse(b"\x36\x04\x00\x10").is_err()); // PSF1
    assert!(parse(&psf2(1, 65, 8, 0, &[0; 72], &[])).is_err()); // too wide
    assert!(parse(&psf2(1, 8, 65, 0, &[0; 65], &[])).is_err()); // too tall
    assert!(parse(&psf2(1, 0, 8, 0, &[], &[])).is_err());
    assert!(parse(&psf2(1025, 8, 1, 0, &[0; 1025], &[])).is_err()); // too many
    assert!(parse(&psf2(0, 8, 1, 0, &[], &[])).is_err());
    assert!(parse(&psf2(4, 8, 8, 0, &[0; 31], &[])).is_err()); // glyphs cut short
    assert!(parse(&psf2(1, 8, 1, 1, &[0], b"x")).is_err()); // table cut short
    // A header whose glyph size does not match w x h.
    let mut b = psf2(1, 8, 2, 0, &[0, 0], &[]);
    b[20] = 3;
    assert!(parse(&b).is_err());
    // Every truncation of a real font is refused or parses, never panics.
    for n in (0..TER16.len()).step_by(97) { let _ = parse(&TER16[..n]); }
}

#[test]
fn largest_allowed_glyph() {
    let f = parse(&psf2(1, 64, 64, 0, &[0xaa; 512], &[])).unwrap();
    assert_eq!(f.glyph('\0').unwrap().len(), 512);
}
