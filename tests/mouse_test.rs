#[path = "../src/mouse.rt"]
mod mouse;
use mouse::*;

fn ev(kind: u16, code: u16, value: i32) -> Event { Event { kind, code, value } }
fn syn(m: &mut Mouse) -> Action { m.feed(ev(0, 0, 0)) }
fn rel(m: &mut Mouse, x: i32, y: i32) -> Action {
    if x != 0 { m.feed(ev(2, 0, x)); }
    if y != 0 { m.feed(ev(2, 1, y)); }
    syn(m)
}
// 80x25 starts at cell (41,13).

#[test]
fn right_80_counts_moves_10_cells() {
    let mut m = Mouse::new(80, 25);
    assert!(matches!(rel(&mut m, 80, 0), Action::Pointer { x: 51, y: 13 }));
}

#[test]
fn clamps_at_all_edges() {
    let mut m = Mouse::new(80, 25);
    assert!(matches!(rel(&mut m, 100000, 0), Action::Pointer { x: 80, y: 13 }));
    assert!(matches!(rel(&mut m, 0, 100000), Action::Pointer { x: 80, y: 25 }));
    assert!(matches!(rel(&mut m, -100000, 0), Action::Pointer { x: 1, y: 25 }));
    assert!(matches!(rel(&mut m, 0, -100000), Action::Pointer { x: 1, y: 1 }));
}

#[test]
fn sub_cell_motion_accumulates() {
    let mut m = Mouse::new(80, 25);
    assert!(matches!(rel(&mut m, 4, 0), Action::None));
    assert!(matches!(rel(&mut m, 4, 0), Action::Pointer { x: 42, y: 13 }));
}

#[test]
fn left_drag_selects() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Select { xs: 41, ys: 13, xe: 41, ye: 13 }));
    assert!(matches!(rel(&mut m, 16, 8), Action::Select { xs: 41, ys: 13, xe: 43, ye: 14 }));
    assert!(matches!(rel(&mut m, 16, 0), Action::Select { xs: 41, ys: 13, xe: 45, ye: 14 }));
    m.feed(ev(1, 0x110, 0));
    assert!(matches!(syn(&mut m), Action::Select { xs: 41, ys: 13, xe: 45, ye: 14 }));
    assert!(matches!(rel(&mut m, 8, 0), Action::Pointer { x: 46, y: 14 }));
}

#[test]
fn right_and_middle_click_paste() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x111, 1));
    assert!(matches!(syn(&mut m), Action::Paste));
    m.feed(ev(1, 0x111, 0));
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(1, 0x112, 1));
    assert!(matches!(syn(&mut m), Action::Paste));
}

#[test]
fn touchpad_first_contact_moves_nothing() {
    let mut m = Mouse::new(80, 25);
    m.set_abs_range(0, 0, 1000);
    m.set_abs_range(1, 0, 500);
    m.feed(ev(1, 0x14a, 1));
    m.feed(ev(3, 0, 900));
    m.feed(ev(3, 1, 400));
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(3, 0, 950)); // 50/1000 of half of 80 = 2 cells
    assert!(matches!(syn(&mut m), Action::Pointer { x: 43, y: 13 }));
    m.feed(ev(1, 0x14a, 0));
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(1, 0x14a, 1));
    m.feed(ev(3, 0, 100)); // a new finger: a jump again moves nothing
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(3, 1, 400));
    m.feed(ev(3, 1, 350)); // -50/500 of half of 25 rows = -1.25 rows
    assert!(matches!(syn(&mut m), Action::Pointer { x: 43, y: 12 }));
}

#[test]
fn touch_tap_as_left_is_a_click() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x110, 1));
    m.feed(ev(1, 0x110, 0));
    assert!(matches!(syn(&mut m), Action::Select { xs: 41, ys: 13, xe: 41, ye: 13 }));
}

#[test]
fn quiet_frames_and_ignored_events() {
    let mut m = Mouse::new(80, 25);
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(2, 8, 3)); // wheel
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(3, 0, 5)); // abs without a finger down
    assert!(matches!(syn(&mut m), Action::None));
}

#[test]
fn one_by_one_screen() {
    let mut m = Mouse::new(1, 1);
    assert!(matches!(rel(&mut m, 1000, -1000), Action::None));
    let mut z = Mouse::new(0, 0);
    assert!(matches!(rel(&mut z, 1000, 1000), Action::None));
}

#[test]
fn extreme_values_clamp() {
    let mut m = Mouse::new(80, 25);
    assert!(matches!(rel(&mut m, i32::MAX, i32::MAX), Action::Pointer { x: 80, y: 25 }));
    assert!(matches!(rel(&mut m, i32::MIN, i32::MIN), Action::Pointer { x: 1, y: 1 }));
    m.set_abs_range(0, i32::MIN, i32::MAX);
    m.set_abs_range(1, i32::MAX, i32::MIN);
    m.feed(ev(1, 0x14a, 1));
    m.feed(ev(3, 0, i32::MIN));
    m.feed(ev(3, 1, i32::MAX));
    syn(&mut m);
    m.feed(ev(3, 0, i32::MAX));
    m.feed(ev(3, 1, i32::MIN));
    syn(&mut m);
}
