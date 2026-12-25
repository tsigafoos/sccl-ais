#[path = "../src/fb.rt"]
mod fb;
use fb::*;

/// FNV-1a over the pixels: the golden checks.
fn hash(c: &Canvas) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for p in &c.px { for b in p.to_le_bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } }
    h
}
fn count(c: &Canvas, color: u32) -> usize { c.px.iter().filter(|&&p| p == color).count() }

#[test]
fn fill_clips_at_every_edge() {
    let mut c = Canvas::new(10, 8, 0);
    c.fill(Rect::new(-5, -5, 7, 7), 1); // top-left: 2x2 inside
    c.fill(Rect::new(8, -3, 10, 5), 2); // top-right: 2x2
    c.fill(Rect::new(-3, 6, 5, 10), 3); // bottom-left: 2x2
    c.fill(Rect::new(9, 7, 100, 100), 4); // bottom-right: 1x1
    assert_eq!((count(&c, 1), count(&c, 2), count(&c, 3), count(&c, 4)), (4, 4, 4, 1));
    assert_eq!(c.get(0, 0), Some(1));
    assert_eq!(c.get(9, 7), Some(4));
    // Wholly outside, or extreme: nothing, and no wrap to the next row.
    c.fill(Rect::new(10, 0, 5, 5), 9);
    c.fill(Rect::new(0, 8, 5, 5), 9);
    c.fill(Rect::new(i32::MIN, i32::MIN, u32::MAX, u32::MAX), 7);
    assert_eq!(count(&c, 9), 0);
    assert_eq!(count(&c, 7), 80);
    c.fill(Rect::new(i32::MAX, i32::MAX, u32::MAX, u32::MAX), 8);
    assert_eq!(count(&c, 8), 0);
}

#[test]
fn zero_size_canvas_takes_everything() {
    let mut c = Canvas::new(0, 0, 0);
    c.fill(Rect::new(0, 0, 10, 10), 1);
    c.glyph(0, 0, &[0xff; 8], 8, 8, 1, 2);
    c.hline(0, 0, 5, 1);
    c.vline(0, 0, 5, 1);
    c.frame(Rect::new(0, 0, 4, 4), 1);
    c.pointer(0, 0, 1, 2);
    c.invert(Rect::new(0, 0, 3, 3));
    c.restore(Rect::new(0, 0, 3, 3), &[1, 2, 3]);
    assert!(c.save(Rect::new(0, 0, 3, 3)).is_empty());
    assert!(c.px.is_empty());
    let mut w = Canvas::new(5, 0, 0);
    w.fill(Rect::new(0, 0, 5, 5), 1);
    assert!(w.px.is_empty());
}

#[test]
fn glyph_bits_msb_first_and_clipped() {
    let mut c = Canvas::new(4, 2, 0);
    // 2 rows of 3: 101, 010.
    c.glyph(0, 0, &[0b1010_0000, 0b0100_0000], 3, 2, 1, 2);
    assert_eq!(c.px, vec![1, 2, 1, 0, 2, 1, 2, 0]);
    // Hanging off the left and top: only the bottom-right bit lands.
    let mut d = Canvas::new(2, 2, 0);
    d.glyph(-2, -1, &[0b1110_0000, 0b0010_0000], 3, 2, 5, 0);
    assert_eq!(d.px, vec![5, 0, 0, 0]);
    // Missing bytes are clear.
    let mut e = Canvas::new(2, 2, 9);
    e.glyph(0, 0, &[], 2, 2, 5, 6);
    assert_eq!(e.px, vec![6; 4]);
}

#[test]
fn huge_glyph_is_cut_not_wrapped() {
    let bits = vec![0xffu8; 8 * 64];
    let mut c = Canvas::new(10, 10, 0);
    c.glyph(5, 5, &bits, 64, 64, 1, 2);
    assert_eq!(count(&c, 1), 25);
    for y in 0..10 { for x in 0..5 { assert_eq!(c.get(x, y), Some(0)); } }
    // Absurd sizes and scales end at the buffer's edge.
    c.glyph_scaled(0, 0, &bits, u32::MAX, u32::MAX, 3, 3, u32::MAX);
    assert_eq!(count(&c, 3), 100);
}

#[test]
fn scaled_glyph_doubles() {
    let mut c = Canvas::new(4, 2, 0);
    c.glyph_scaled(0, 0, &[0b1000_0000], 2, 1, 1, 2, 2);
    assert_eq!(c.px, vec![1, 1, 2, 2, 1, 1, 2, 2]);
}

#[test]
fn frame_and_lines() {
    let mut c = Canvas::new(5, 4, 0);
    c.frame(Rect::new(0, 0, 5, 4), 1);
    assert_eq!(count(&c, 1), 14);
    assert_eq!(c.get(2, 1), Some(0));
    c.hline(-2, 1, 4, 2);
    c.vline(4, -10, 100, 3);
    assert_eq!(c.get(0, 1), Some(2));
    assert_eq!(c.get(1, 1), Some(2));
    assert_eq!(count(&c, 3), 4);
}

#[test]
fn save_restore_round_trips_through_the_pointer() {
    let mut c = Canvas::new(30, 30, 7);
    c.fill(Rect::new(3, 3, 9, 9), 4);
    let before = c.px.clone();
    let r = Canvas::pointer_rect(25, 20); // hangs off the right and bottom
    let saved = c.save(r);
    assert_eq!(saved.len(), 5 * 10);
    c.pointer(25, 20, 0xffffff, 0);
    assert_ne!(c.px, before);
    c.restore(r, &saved);
    assert_eq!(c.px, before);
}

#[test]
fn pointer_golden() {
    let mut c = Canvas::new(12, 19, 0x123456);
    c.pointer(0, 0, 0xffffff, 0);
    assert_eq!(count(&c, 0), 49);
    assert_eq!(count(&c, 0xffffff), 77);
    assert_eq!(c.get(0, 0), Some(0));
    assert_eq!(c.get(1, 0), Some(0x123456));
    assert_eq!(hash(&c), POINTER_HASH);
}
const POINTER_HASH: u64 = 14797613550253772980;

#[test]
fn invert_and_cursor() {
    let mut c = Canvas::new(2, 1, 0x0000ff);
    c.cursor(Rect::new(1, 0, 5, 5));
    assert_eq!(c.px, vec![0x0000ff, 0xffff00]);
}

#[test]
fn damage_merges_past_the_limit() {
    let mut d = Damage::new(100, 100);
    d.add(Rect::new(-5, -5, 10, 10));
    assert_eq!(d.rects, vec![Rect::new(0, 0, 5, 5)]);
    d.add(Rect::new(200, 0, 5, 5)); // outside: nothing
    assert_eq!(d.rects.len(), 1);
    for i in 0..63 { d.add(Rect::new(i, i, 1, 1)); }
    assert_eq!(d.rects.len(), MAX_DAMAGE);
    d.add(Rect::new(90, 95, 20, 20));
    assert_eq!(d.rects, vec![Rect::new(0, 0, 100, 100)]);
    assert_eq!(d.take().len(), 1);
    assert!(d.rects.is_empty());
    d.all();
    assert_eq!(d.rects, vec![Rect::new(0, 0, 100, 100)]);
}

#[test]
fn union_covers_both() {
    assert_eq!(Rect::new(0, 0, 2, 2).union(&Rect::new(5, 6, 1, 1)), Rect::new(0, 0, 6, 7));
    assert_eq!(Rect::new(-3, 2, 1, 1).union(&Rect::new(0, 0, 1, 1)), Rect::new(-3, 0, 4, 3));
}
