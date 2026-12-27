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
    assert!(!m.held());
    m.feed(ev(1, 0x110, 1));
    assert!(m.held(), "a drag goes on until the button is up");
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
    m.feed(ev(3, 1, 400));
    assert!(matches!(syn(&mut m), Action::None));
    assert!(matches!(syn(&mut m), Action::None));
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
    m.feed(ev(2, 6, 3)); // horizontal wheel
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
    // x: the full range moves half the screen (+40 cells from 1); y: inverted range gives range 1, so a huge jump clamps.
    assert!(matches!(syn(&mut m), Action::Pointer { x: 41, y: 1 }));
}

#[test]
fn slow_touchpad_strokes_add_up() {
    let mut m = Mouse::new(80, 25);
    m.set_abs_range(0, 0, 4000);
    m.feed(ev(1, 0x14a, 1));
    m.feed(ev(3, 0, 1000));
    syn(&mut m);
    // 6 counts alone is 0 sixteenths (6*640/4000); 100 of them is 600*640/4000 = 96 sixteenths = 6 cells.
    let mut x = 1000;
    let mut cx = 41;
    for _ in 0..100 { x += 6; m.feed(ev(3, 0, x)); if let Action::Pointer { x: px, .. } = syn(&mut m) { cx = px; } }
    assert_eq!(cx, 47);
    m.feed(ev(3, 0, x));
    m.feed(ev(2, 0, 0));
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(3, 0, x + 6));
    assert!(matches!(syn(&mut m), Action::None));
}

#[test]
fn abs_before_touch_in_one_frame() {
    let mut m = Mouse::new(80, 25);
    m.set_abs_range(0, 0, 1000);
    m.feed(ev(3, 0, 100));
    m.feed(ev(1, 0x14a, 1));
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(3, 0, 150));
    assert!(matches!(syn(&mut m), Action::Pointer { x: 43, y: 13 }));
}

#[test]
fn left_up_without_down_is_none() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x110, 0));
    assert!(matches!(syn(&mut m), Action::None));
}

#[test]
fn zero_screen_and_flat_abs_range() {
    let mut z = Mouse::new(0, 0);
    assert!(matches!(rel(&mut z, 500, 500), Action::None));
    let mut m = Mouse::new(80, 25);
    m.set_abs_range(0, 5, 5);
    m.set_abs_range(1, 9, 3);
    m.feed(ev(1, 0x14a, 1));
    m.feed(ev(3, 0, 0));
    m.feed(ev(3, 1, 0));
    syn(&mut m);
    m.feed(ev(3, 0, 1000));
    m.feed(ev(3, 1, -1000));
    assert!(matches!(syn(&mut m), Action::Pointer { x: 80, y: 1 }));
}

#[test]
fn two_finger_click_pastes() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x14d, 1));
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Paste));
    m.feed(ev(1, 0x110, 0));
    assert!(matches!(syn(&mut m), Action::None));
    // the release is swallowed once: the next click is an ordinary one
    m.feed(ev(1, 0x14d, 0));
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Select { xs: 41, ys: 13, xe: 41, ye: 13 }));
}

#[test]
fn click_before_second_finger_in_a_frame_pastes() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x110, 1));
    m.feed(ev(1, 0x14d, 1));
    assert!(matches!(syn(&mut m), Action::Paste));
    m.feed(ev(1, 0x110, 0));
    assert!(matches!(syn(&mut m), Action::None));
}

#[test]
fn three_fingers_paste_and_release_may_lag_fingers() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x14e, 1));
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Paste));
    m.feed(ev(1, 0x14e, 0));
    syn(&mut m);
    m.feed(ev(1, 0x110, 0));
    assert!(matches!(syn(&mut m), Action::None));
}

#[test]
fn one_finger_drag_unchanged() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x145, 1));
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Select { xs: 41, ys: 13, xe: 41, ye: 13 }));
    assert!(matches!(rel(&mut m, 16, 0), Action::Select { xs: 41, ys: 13, xe: 43, ye: 13 }));
    m.feed(ev(1, 0x110, 0));
    assert!(matches!(syn(&mut m), Action::Select { xs: 41, ys: 13, xe: 43, ye: 13 }));
}

#[test]
fn second_finger_lifted_then_click_is_a_drag() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x14d, 1));
    syn(&mut m);
    m.feed(ev(1, 0x14d, 0));
    syn(&mut m);
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Select { .. }));
}

#[test]
fn reset_drops_pending_paste_and_drag() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(1, 0x111, 1)); // right click from while a command ran, frame not yet ended
    m.reset();
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Select { .. }));
    m.reset();
    assert!(matches!(rel(&mut m, 8, 0), Action::Pointer { x: 42, y: 13 }));
}

#[test]
fn syn_dropped_resets_buttons_drag_and_pending_abs() {
    let mut m = Mouse::new(80, 25);
    m.set_abs_range(0, 0, 1000);
    m.set_abs_range(1, 0, 1000);
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Select { .. }));
    // touch, then a pending ABS jump and a two-finger flag lost to SYN_DROPPED
    m.feed(ev(1, 0x14a, 1));
    m.feed(ev(3, 0, 100));
    syn(&mut m);
    m.feed(ev(1, 0x14d, 1));
    m.feed(ev(3, 0, 900));
    assert!(matches!(m.feed(ev(0, 3, 0)), Action::None));
    // the drag ended and the pending x was dropped: a quiet frame is not a Select or a move
    assert!(matches!(syn(&mut m), Action::None));
    // the stale two-finger flag no longer turns a click into a paste
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Select { xs: 41, ys: 13, xe: 41, ye: 13 }));
}

#[test]
fn wheel_notches_add_up_per_frame() {
    let mut m = Mouse::new(80, 25);
    m.feed(ev(2, 8, 1));
    m.feed(ev(2, 8, 1));
    assert!(matches!(syn(&mut m), Action::Wheel { x: 41, y: 13, n: 2 }));
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(2, 8, -1));
    assert!(matches!(syn(&mut m), Action::Wheel { n: -1, .. }));
    // A hi-res wheel event (REL_WHEEL_HI_RES, 11) is not counted twice.
    m.feed(ev(2, 11, 120));
    assert!(matches!(syn(&mut m), Action::None));
}

// A Surface Type Cover (hid-multitouch): ABS_X/ABS_Y follow the first finger, BTN_TOOL_DOUBLETAP
// says two are down. Pad height 1600: a notch per 100.
fn two_fingers(m: &mut Mouse, y: i32) {
    m.feed(ev(1, 0x14a, 1));
    m.feed(ev(1, 0x145, 0));
    m.feed(ev(1, 0x14d, 1));
    m.feed(ev(3, 0, 500));
    m.feed(ev(3, 1, y));
}

#[test]
fn two_finger_vertical_motion_turns_the_wheel() {
    let mut m = Mouse::new(80, 25);
    m.set_abs_range(0, 0, 2000);
    m.set_abs_range(1, 0, 1600);
    two_fingers(&mut m, 800);
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(3, 1, 1050)); // down 250: two notches forward, 50 kept
    assert!(matches!(syn(&mut m), Action::Wheel { x: 41, y: 13, n: -2 }));
    m.feed(ev(3, 1, 1100)); // the kept 50 and 50 more: one notch
    assert!(matches!(syn(&mut m), Action::Wheel { n: -1, .. }));
    m.feed(ev(3, 0, 1500)); // sideways only: the pointer stays
    m.feed(ev(3, 1, 1060));
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(3, 1, 860)); // up 240 from 1100: two notches back
    assert!(matches!(syn(&mut m), Action::Wheel { n: 2, .. }));
    assert_eq!(m.at16(), (640, 200)); // where it started
}

#[test]
fn one_finger_after_two_moves_the_pointer_without_a_jump() {
    let mut m = Mouse::new(80, 25);
    m.set_abs_range(0, 0, 1000);
    m.set_abs_range(1, 0, 500);
    two_fingers(&mut m, 100);
    syn(&mut m);
    m.feed(ev(1, 0x14d, 0));
    m.feed(ev(1, 0x145, 1));
    m.feed(ev(3, 0, 500));
    m.feed(ev(3, 1, 400)); // the remaining finger: a jump moves nothing
    assert!(matches!(syn(&mut m), Action::None));
    m.feed(ev(3, 0, 550)); // 50/1000 of half of 80 = 2 cells
    assert!(matches!(syn(&mut m), Action::Pointer { x: 43, y: 13 }));
}

#[test]
fn two_finger_click_still_pastes_and_drag_with_two_still_selects() {
    let mut m = Mouse::new(80, 25);
    m.set_abs_range(0, 0, 1000);
    m.set_abs_range(1, 0, 1600);
    two_fingers(&mut m, 800);
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Paste));
    m.feed(ev(1, 0x110, 0));
    assert!(matches!(syn(&mut m), Action::None));
    // extreme coordinates never overflow
    m.feed(ev(3, 1, i32::MIN));
    syn(&mut m);
    m.feed(ev(3, 1, i32::MAX));
    assert!(matches!(syn(&mut m), Action::Wheel { .. }));
}

#[test]
fn place_sets_an_absolute_position_and_clamps() {
    // A Wayland pointer gives where it is, not how far it moved (aisui under niri).
    let mut m = Mouse::new(80, 25);
    m.place(16 * 9 + 3, 16 * 4);
    assert!(matches!(syn(&mut m), Action::Pointer { x: 10, y: 5 }));
    m.place(-50, 1 << 40);
    assert!(matches!(syn(&mut m), Action::Pointer { x: 1, y: 25 }));
    m.feed(ev(1, 0x110, 1));
    assert!(matches!(syn(&mut m), Action::Select { xs: 1, ys: 25, xe: 1, ye: 25 }));
}

#[test]
fn a_click_in_pixels_lands_on_the_cell_under_it() {
    // aisui under niri: a grid at pixel (4, 6) with 8x16 cells; a click on cell (9, 2) (0-based) anywhere in it.
    for (x, y) in [(4 + 9 * 8, 6 + 2 * 16), (4 + 9 * 8 + 7, 6 + 2 * 16 + 15)] {
        let mut m = Mouse::new(80, 25);
        m.place_px(x, y, 4, 6, 8, 16);
        assert!(matches!(syn(&mut m), Action::Pointer { x: 10, y: 3 }));
        m.feed(ev(1, 0x110, 1));
        syn(&mut m);
        m.feed(ev(1, 0x110, 0));
        assert!(matches!(syn(&mut m), Action::Select { xs: 10, ys: 3, xe: 10, ye: 3 }));
    }
    // Outside the grid (the margin, past the edge) clamps; a zero pitch does not divide by zero.
    let mut m = Mouse::new(80, 25);
    m.place_px(0, 0, 4, 6, 8, 16);
    assert_eq!(m.at16(), (0, 0));
    m.place_px(i64::MAX, i64::MIN, 4, 6, 0, 0);
    assert_eq!(m.at16(), (80 * 16 - 1, 0));
}
