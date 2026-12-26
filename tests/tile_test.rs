#[path = "../src/tile.rt"]
mod tile;
use tile::*;

const W: u16 = 151;
const H: u16 = 52;

fn at(t: &Tree, id: u16) -> (u32, u32, u32, u32) {
    let a = t.places(id, W, H).into_iter().find(|(p, _)| *p == id).unwrap().1;
    (a.x, a.y, a.w, a.h)
}
fn row(n: u16) -> Tree {
    let part = SHARE / n as u32;
    let cols: Vec<_> = (0..n).map(|i| (if i + 1 == n { SHARE - part * (n as u32 - 1) } else { part }, vec![(i, SHARE)])).collect();
    Tree::columns(&cols).unwrap()
}

/// A small xorshift: the same cases every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}
const DIRS: [Dir; 4] = [Dir::Left, Dir::Right, Dir::Up, Dir::Down];

/// Panels cover the area exactly without overlap, none under the minimum.
fn check(t: &Tree, focus: u16, w: u16, h: u16) {
    let p = t.places(focus, w, h);
    assert!(p.iter().any(|(i, _)| *i == focus), "the focus always shows");
    let mut cells = vec![0u8; w as usize * h as usize];
    for (_, a) in &p {
        assert!(a.x + a.w <= w as u32 && a.y + a.h <= h as u32, "{a:?} in {w}x{h}: {}", t.text());
        if w >= MIN_W && h >= MIN_H { assert!(a.w >= MIN_W as u32 && a.h >= MIN_H as u32, "{a:?} in {w}x{h}: {}", t.text()); }
        for y in a.y..a.y + a.h { for x in a.x..a.x + a.w { cells[(y * w as u32 + x) as usize] += 1; } }
    }
    assert!(cells.iter().all(|c| *c == 1), "{w}x{h}: {}", t.text());
    if t.fits(w, h) { assert_eq!(p.len(), t.ids().len()); }
}

#[test]
fn split_every_way_and_flatten() {
    let mut t = Tree::one(0);
    assert_eq!(t.text(), "0p0:1000000");
    t.split(0, Dir::Right, 1, W, H).unwrap();
    assert_eq!((at(&t, 0), at(&t, 1)), ((0, 0, 75, 52), (75, 0, 76, 52)));
    t.split(1, Dir::Down, 2, W, H).unwrap();
    assert_eq!((at(&t, 1), at(&t, 2)), ((75, 0, 76, 26), (75, 26, 76, 26)));
    t.split(0, Dir::Up, 3, W, H).unwrap();
    assert_eq!((at(&t, 3), at(&t, 0)), ((0, 0, 75, 26), (0, 26, 75, 26)));
    t.split(0, Dir::Left, 4, W, H).unwrap();
    assert_eq!((at(&t, 4).0, at(&t, 0).0), (0, 37));
    // The same direction gives a peer, not a nested split.
    let mut t = Tree::one(0);
    t.split(0, Dir::Right, 1, W, H).unwrap();
    t.split(1, Dir::Left, 2, W, H).unwrap();
    assert_eq!(t.text(), "0r:1000000 1p0:500000 1p2:250000 1p1:250000");
    assert_eq!(t.ids(), vec![0, 2, 1]);
}

#[test]
fn a_split_that_cannot_fit_is_refused() {
    let mut t = Tree::one(0);
    assert!(t.split(0, Dir::Right, 1, 33, 30).is_err());
    assert!(t.split(0, Dir::Down, 1, 100, 7).is_err());
    assert_eq!(t, Tree::one(0), "a refusal changes nothing");
    t.split(0, Dir::Right, 1, 34, 30).unwrap();
    assert!(t.split(0, Dir::Right, 1, 200, 30).is_err(), "already there");
    assert!(t.split(9, Dir::Right, 2, 200, 30).is_err(), "no such panel");
    let mut t = row(9);
    assert!(t.split(0, Dir::Down, 20, 999, 999).is_err(), "nine at most");
}

#[test]
fn growing_takes_even_amounts_from_that_side_only() {
    // Tim's words: ctrl right grows the active column right and takes an even amount from each
    // column on the right.
    let mut t = row(4);
    let was: Vec<_> = (0..4).map(|i| at(&t, i)).collect();
    t.grow(1, Dir::Right, W, H).unwrap();
    let now: Vec<_> = (0..4).map(|i| at(&t, i)).collect();
    assert_eq!(now[0], was[0]);
    assert_eq!((now[1].0, now[1].2), (was[1].0, was[1].2 + 8));
    assert_eq!((now[2].2, now[3].2), (was[2].2 - 4, was[3].2 - 4));
    // Ctrl left is the mirror image.
    let mut t = row(4);
    t.grow(2, Dir::Left, W, H).unwrap();
    let now: Vec<_> = (0..4).map(|i| at(&t, i)).collect();
    assert_eq!(now[3], was[3]);
    assert_eq!((now[0].2, now[1].2, now[2].2), (was[0].2 - 4, was[1].2 - 4, was[2].2 + 8));
    // Tim: nothing on that side, the panel gets smaller; only its neighbour takes the space.
    let was: Vec<_> = (0..4).map(|i| at(&t, i)).collect();
    t.grow(3, Dir::Right, W, H).unwrap();
    let now: Vec<_> = (0..4).map(|i| at(&t, i)).collect();
    assert_eq!((now[0], now[1]), (was[0], was[1]));
    assert!(now[3].2 < was[3].2 && now[3].0 > was[3].0 && now[2].2 > was[2].2);
    assert_eq!(now[3].0 + now[3].2, was[3].0 + was[3].2, "its far edge stays");
    let was0 = at(&t, 0);
    t.grow(0, Dir::Left, W, H).unwrap();
    assert!(at(&t, 0).2 < was0.2 && at(&t, 0).0 == was0.0);
    // No split that way at all: a note, no change.
    let before = t.clone();
    assert!(t.grow(0, Dir::Down, W, H).unwrap_err().contains("nothing on that side"));
    assert_eq!(t, before);
}

#[test]
fn growing_rows_only_changes_that_column() {
    let mut t = row(2);
    t.split(0, Dir::Down, 2, W, H).unwrap();
    t.split(1, Dir::Down, 3, W, H).unwrap();
    let other = (at(&t, 1), at(&t, 3));
    t.grow(0, Dir::Down, W, H).unwrap();
    assert_eq!((at(&t, 0).3, at(&t, 2).3), (28, 24));
    assert_eq!((at(&t, 1), at(&t, 3)), other);
    // Left and right move the whole column they are in.
    t.grow(2, Dir::Right, W, H).unwrap();
    assert_eq!((at(&t, 0).2, at(&t, 2).2), (82, 82));
}

#[test]
fn a_sibling_at_its_minimum_gives_nothing() {
    let mut t = Tree::columns(&[(400_000, vec![(0, SHARE)]), (120_000, vec![(1, SHARE)]), (480_000, vec![(2, SHARE)])]).unwrap();
    while at(&t, 1).2 > MIN_W as u32 { t.grow(0, Dir::Right, W, H).unwrap(); }
    let was = at(&t, 2).2;
    t.grow(0, Dir::Right, W, H).unwrap();
    assert_eq!(at(&t, 1).2, MIN_W as u32);
    assert_eq!(at(&t, 2).2, was - 7);
    for _ in 0..40 { let _ = t.grow(0, Dir::Right, W, H); }
    assert_eq!((at(&t, 1).2, at(&t, 2).2), (17, 17));
    assert!(t.grow(0, Dir::Right, W, H).unwrap_err().contains("smallest"));
}

#[test]
fn an_edge_evens_up_and_never_sticks() {
    // Two rows, each of two columns; the lower one's border is 10 cells right of the upper one's.
    let mut t = Tree::one(0);
    t.split(0, Dir::Down, 2, W, H).unwrap();
    t.split(0, Dir::Right, 1, W, H).unwrap();
    t.split(2, Dir::Right, 3, W, H).unwrap();
    let b = t.grab(74, 40, W, H).unwrap();
    t.drag(b, 84, 40, W, H);
    assert_eq!((at(&t, 1).0, at(&t, 3).0), (75, 85));
    // One step is 7: 82 comes within a step of 85, and lands on it.
    t.grow(0, Dir::Right, W, H).unwrap();
    assert_eq!((at(&t, 1).0, at(&t, 3).0), (85, 85));
    t.grow(0, Dir::Right, W, H).unwrap();
    assert_eq!(at(&t, 1).0, 92, "the next press leaves it");
    t.grow(1, Dir::Left, W, H).unwrap();
    assert_eq!(at(&t, 1).0, 85, "and back onto it");
    t.grow(1, Dir::Left, W, H).unwrap();
    assert_eq!(at(&t, 1).0, 78);
}

#[test]
fn closing_gives_the_space_in_proportion() {
    let mut t = Tree::columns(&[(500_000, vec![(0, SHARE)]), (200_000, vec![(1, SHARE)]), (300_000, vec![(2, SHARE)])]).unwrap();
    assert!(t.remove(0));
    assert_eq!(t.text(), "0r:1000000 1p1:400000 1p2:600000");
    assert!(t.remove(2) && !t.remove(1) && !t.remove(5));
    assert_eq!(t, Tree::one(1));
    // A row left inside a row joins it.
    let mut t = Tree::one(0);
    t.split(0, Dir::Right, 1, W, H).unwrap();
    t.split(1, Dir::Down, 2, W, H).unwrap();
    t.split(1, Dir::Right, 3, W, H).unwrap();
    assert_eq!(t.text(), "0r:1000000 1p0:500000 1c:500000 2r:500000 3p1:500000 3p3:500000 2p2:500000");
    assert!(t.remove(2));
    assert_eq!(t.text(), "0r:1000000 1p0:500000 1p1:250000 1p3:250000");
}

#[test]
fn neighbours_and_swap() {
    let mut t = row(2);
    t.split(1, Dir::Down, 2, W, H).unwrap();
    let n = |t: &Tree, id, d| t.neighbour(id, d, W, H);
    assert_eq!((n(&t, 0, Dir::Right), n(&t, 1, Dir::Left), n(&t, 2, Dir::Left)), (Some(1), Some(0), Some(0)));
    assert_eq!((n(&t, 1, Dir::Down), n(&t, 2, Dir::Up)), (Some(2), Some(1)));
    assert_eq!((n(&t, 0, Dir::Left), n(&t, 0, Dir::Up), n(&t, 2, Dir::Right)), (None, None, None));
    // The longest shared border wins.
    t.grow(2, Dir::Up, W, H).unwrap();
    assert_eq!(n(&t, 0, Dir::Right), Some(2));
    let (a, b) = (at(&t, 0), at(&t, 2));
    t.swap(0, 2);
    assert_eq!((at(&t, 2), at(&t, 0)), (a, b));
}

#[test]
fn a_border_is_grabbed_and_dragged() {
    let mut t = row(3);
    assert_eq!(at(&t, 1), (50, 0, 50, 52));
    assert_eq!(t.grab(49, 10, W, H), Some((0, 1)), "the separator is the left panel's last column");
    assert_eq!((t.grab(50, 10, W, H), t.grab(48, 10, W, H), t.grab(150, 10, W, H)), (None, None, None));
    let last = at(&t, 2);
    t.drag((0, 1), 59, 3, W, H);
    assert_eq!((at(&t, 0).2, at(&t, 1), at(&t, 2)), (60, (60, 0, 40, 52), last));
    // As far as the minimum of the two sides.
    t.drag((0, 1), 0, 0, W, H);
    assert_eq!((at(&t, 0).2, at(&t, 2)), (17, last));
    t.drag((0, 1), 9999, 9999, W, H);
    assert_eq!((at(&t, 1).2, at(&t, 2)), (17, last));
    // Rows: the lower panel's title.
    t.split(2, Dir::Down, 3, W, H).unwrap();
    let b = t.grab(120, 26, W, H).unwrap();
    t.drag(b, 120, 30, W, H);
    assert_eq!((at(&t, 2).3, at(&t, 3)), (30, (100, 30, 51, 22)));
    // A border that is not there changes nothing.
    let was = t.clone();
    for b in [(0, 0), (0, 9), (99, 1), (1, 1)] { t.drag(b, 5, 5, W, H); }
    assert_eq!(t, was);
}

#[test]
fn text_round_trips_and_garbage_is_refused() {
    for s in [
        "", " ", "0p0", "0p0:999999", "0p0:1000000 ", " 0p0:1000000", "0p+1:1000000", "0p:1000000", "0p0:+1000000", "0p0:01000000",
        "1p0:1000000", "0r:1000000", "0r:1000000 1p0:1000000", "0r:1000000 1p0:500000 1p0:500000", "0r:1000000 1p0:500000 1p1:400000",
        "0r:1000000 1p0:1000000 1p1:0", "0r:1000000 2p0:500000 2p1:500000", "0p0:1000000 1p1:1000000", "0p0:1000000 0p1:1000000",
        "0r:1000000 1p0:500000 1r:500000 2p1:500000 2p2:500000", "0x:1000000", "0rr:1000000 1p0:500000 1p1:500000",
        "0r:1000000 1p0:500000 1c:500000", "0é0:1000000", "é", "0r:1000000 1p0:500000\t1p1:500000", "9p0:1000000",
    ] {
        assert!(Tree::parse(s).is_none(), "{s:?}");
    }
    let ten: String = (0..10).map(|i| format!(" 1p{i}:100000")).collect();
    assert!(Tree::parse(&format!("0r:1000000{ten}")).is_none());
    assert!(Tree::parse(&"0p0:1000000 ".repeat(9999)).is_none());
}

/// Random splits, closes, resizes, swaps and drags on random screens.
#[test]
fn random_changes_keep_the_rules() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut grown, mut snapped) = (0, 0);
    for case in 0..3000 {
        let (w, h) = (17 + r.next(220) as u16, 4 + r.next(70) as u16);
        let mut t = Tree::one(0);
        let mut next = 1u16;
        for _ in 0..25 {
            let ids = t.ids();
            let id = ids[r.next(ids.len())];
            let dir = DIRS[r.next(4)];
            let was = t.clone();
            match r.next(6) {
                0 | 1 => if t.split(id, dir, next, w, h).is_ok() { next += 1 } else { assert_eq!(t, was) },
                2 if r.next(3) == 0 => assert_eq!(t.remove(id), ids.len() > 1),
                3 => { if let Some(b) = t.neighbour(id, dir, w, h) { t.swap(id, b); assert_eq!(t.ids().len(), ids.len()); } }
                4 => {
                    let (x, y) = (r.next(w as usize) as u16, r.next(h as usize) as u16);
                    if let Some(b) = t.grab(x, y, w, h) {
                        t.drag(b, r.next(w as usize) as u16, r.next(h as usize) as u16, w, h);
                        // Grabbing and letting go in place changes no cell.
                        let mut u = was.clone();
                        u.drag(b, x, y, w, h);
                        assert_eq!(u.places(id, w, h), was.places(id, w, h));
                    }
                }
                _ => {
                    let res = t.grow(id, dir, w, h);
                    let (a, b) = (was.places(id, w, h), t.places(id, w, h));
                    if res.is_err() { assert_eq!(t, was); continue; }
                    grown += 1;
                    let me = a.iter().position(|(p, _)| *p == id).unwrap();
                    let (o, n) = (a[me].1, b[me].1);
                    // Nothing on that side: it shrank instead, its edge on that side staying put.
                    if n.w < o.w || n.h < o.h {
                        match dir { Dir::Left => assert_eq!(n.x, o.x), Dir::Right => assert_eq!(n.x + n.w, o.x + o.w), Dir::Up => assert_eq!(n.y, o.y), Dir::Down => assert_eq!(n.y + n.h, o.y + o.h) }
                        continue;
                    }
                    let flat = |t: &Tree| t.text().matches(['r', 'c']).count() == 1;
                    // Nothing behind the panel changes (in a nested split its own column grows whole).
                    if flat(&was) { for ((p, x), (_, y)) in a.iter().zip(b.iter()) {
                        let behind = match dir { Dir::Right => x.x + x.w <= o.x, Dir::Left => x.x >= o.x + o.w, Dir::Down => x.y + x.h <= o.y, Dir::Up => x.y >= o.y + o.h };
                        if behind { assert_eq!(x, y, "{p} behind {id} {dir:?}\n{}\n{}", was.text(), t.text()); }
                    } }
                    match dir { Dir::Left | Dir::Right => assert!(n.w >= o.w && (n.y, n.h) == (o.y, o.h)), _ => assert!(n.h >= o.h && (n.x, n.w) == (o.x, o.w)) }
                    assert_ne!(a, b, "a press always does something");
                    // Peers in one row: equal parts to within a cell, but for those that end at the minimum.
                    if flat(&was) {
                        let size = |x: &Area| if matches!(dir, Dir::Left | Dir::Right) { x.w } else { x.h };
                        let min = if matches!(dir, Dir::Left | Dir::Right) { MIN_W } else { MIN_H } as u32;
                        let gave: Vec<u32> = a.iter().zip(b.iter()).enumerate()
                            .filter(|(i, (_, y))| (if matches!(dir, Dir::Right | Dir::Down) { *i > me } else { *i < me }) && size(&y.1) > min)
                            .map(|(_, (x, y))| size(&x.1) - size(&y.1)).collect();
                        if let (Some(lo), Some(hi)) = (gave.iter().min(), gave.iter().max()) { assert!(hi - lo <= 1, "{gave:?}"); snapped += 1; }
                    }
                }
            }
            check(&t, t.ids()[0], w, h);
            // Saved and read back, and drawn on any other screen.
            assert_eq!(Tree::parse(&t.text()).as_ref(), Some(&t), "case {case}: {}", t.text());
            let ids = t.ids();
            check(&t, ids[r.next(ids.len())], 1 + r.next(240) as u16, 1 + r.next(80) as u16);
        }
    }
    assert!(grown > 2000 && snapped > 500, "{grown} {snapped}");
}

#[test]
fn extreme_screens_do_not_panic() {
    let mut t = row(9);
    for (w, h) in [(0, 0), (1, 1), (65535, 65535), (0, 65535), (16, 3)] {
        t.places(3, w, h);
        let _ = t.grow(3, Dir::Right, w, h);
        let _ = t.grab(w, h, w, h);
        t.drag((0, 1), w, h, w, h);
        t.neighbour(3, Dir::Left, w, h);
    }
    assert_eq!(t.places(8, 20, 5).len(), 1);
    assert_eq!(t.places(8, 20, 5)[0].0, 8);
}
