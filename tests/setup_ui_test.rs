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
#[path = "../src/zones.rt"]
mod zones;
#[path = "../src/provider.rt"]
mod provider;
#[path = "../src/setup.rt"]
mod setup;
#[path = "../src/wizard.rt"]
mod wizard;
#[path = "../src/setup_ui.rt"]
mod setup_ui;
use editor::Key;
use setup_ui::*;
use std::collections::BTreeMap;

const TER16: &[u8] = include_bytes!("../fonts/ter-v16n.psf");

fn typed(s: &mut Setup, t: &str) {
    for c in t.chars() { assert!(!s.key(Key::Char(c))); }
}

fn keys<const N: usize>(s: &mut Setup, ks: [Key; N]) -> bool {
    let mut done = false;
    for k in ks { assert!(!done, "done before the last key"); done = s.key(k); }
    done
}

fn map(a: Vec<(&'static str, String)>) -> BTreeMap<String, String> {
    a.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

fn shown(s: &Setup) -> String {
    s.view().lines.iter().map(|l| l.1.clone()).collect::<Vec<_>>().join("\n")
}

/// The text wizard's HAPPY path (tests/wizard_test.rs), the same answers given in Guided.
fn guided_happy(s: &mut Setup) -> bool {
    use Key::*;
    assert!(!keys(s, [Enter, Enter, Enter])); // choose (Guided), 01 theme, 02
    typed(s, "Smith");
    assert!(!s.key(Enter));
    typed(s, "hunter2hunter2");
    assert!(!s.key(Tab));
    typed(s, "hunter2hunter2");
    assert!(!keys(s, [Enter, Enter])); // 04, 04b seal-all
    typed(s, "Gliff");
    assert!(!keys(s, [Enter, Enter, Enter])); // region, zone (Pacific)
    typed(s, "Nightjar");
    assert!(!keys(s, [Enter, Enter])); // 06, 07
    assert!(!keys(s, [Right, Enter, Right, Enter, Enter])); // Ollama, model 1, address later
    assert!(!keys(s, [Right, Enter, Right, Enter, Enter])); // 09: report, wit, destructive
    keys(s, [Enter, Enter, Enter]) // 10, 11, 12 (terminal)
}

#[test]
fn guided_gives_the_text_wizards_answers() {
    let mut s = Setup::new(&[], false, 3);
    assert!(guided_happy(&mut s));
    let mut input = std::io::Cursor::new(b"\n\nSmith\nhunter2hunter2\nhunter2hunter2\n\nGliff\n1\n1\nNightjar\n\n2\n1\n\n2\n2\n1\n\n\n\n\n".to_vec());
    let mut out = Vec::new();
    fn no_echo(_: bool) {}
    let mut io = wizard::Io { input: &mut input, out: &mut out, echo: no_echo, type_ms: 0, seed: 3, skip: &[], key_file: false };
    let text = wizard::run(&mut io, 1_766_239_200).unwrap();
    assert_eq!(map(s.answers()), text);
}

#[test]
fn enter_on_choose_is_guided_and_form_is_one_down() {
    let mut s = Setup::new(&[], false, 0);
    assert!(shown(&s).contains("Guided"));
    s.key(Key::Enter);
    assert_eq!(s.mode, Mode::Guided);
    assert!(shown(&s).contains("01 / Welcome"));
    s.key(Key::Esc);
    assert_eq!(s.mode, Mode::Choose);
    s.key(Key::Down);
    s.key(Key::Enter);
    assert_eq!(s.mode, Mode::Form);
}

#[test]
fn theme_is_first_and_recolours_as_it_moves() {
    let mut s = Setup::new(&[], false, 0);
    assert_eq!(s.view().theme, 0);
    s.key(Key::Enter);
    assert_eq!(s.rows()[0].key, "theme");
    s.key(Key::Right);
    assert_eq!(s.view().theme, 1);
    assert_eq!(s.val("theme"), "amber");
    s.key(Key::Right);
    s.key(Key::Right);
    assert_eq!(s.view().theme, 0); // round the end
    s.key(Key::Left);
    assert_eq!(s.val("theme"), "mono");
    // Form: first too.
    let mut f = Setup::new(&[], false, 0);
    f.key(Key::Down);
    f.key(Key::Enter);
    assert_eq!(f.rows()[0].key, "theme");
}

#[test]
fn guided_back_and_refusals() {
    use Key::*;
    let mut s = Setup::new(&[], false, 0);
    keys(&mut s, [Enter, Enter, Enter]);
    assert!(shown(&s).contains("03 / Establish Identity"));
    s.key(Enter); // empty designation
    assert!(shown(&s).contains(setup::REQUIRED));
    assert!(shown(&s).contains("03 / Establish Identity"));
    s.key(Esc);
    assert!(shown(&s).contains("02 / The Controller"));
    s.key(Enter);
    typed(&mut s, "Smith");
    s.key(Enter);
    typed(&mut s, "short");
    keys(&mut s, [Tab]);
    typed(&mut s, "short");
    s.key(Enter);
    assert!(shown(&s).contains(setup::SHORT_CODE));
    assert_eq!(s.focus, 0);
}

#[test]
fn skip_leaves_out_the_vault_screen() {
    let mut s = Setup::new(&["04b"], false, 0);
    keys(&mut s, [Key::Enter, Key::Enter, Key::Enter]);
    typed(&mut s, "Smith");
    s.key(Key::Enter);
    typed(&mut s, "hunter2hunter2");
    s.key(Key::Tab);
    typed(&mut s, "hunter2hunter2");
    s.key(Key::Enter);
    assert!(shown(&s).contains("05 / Sphere of Influence"));
    s.key(Key::Esc);
    assert!(shown(&s).contains("04 / Establish Clearance"));
}

#[test]
fn form_checks_everything_on_done() {
    use Key::*;
    let mut s = Setup::new(&[], false, 0);
    keys(&mut s, [Down, Enter]);
    let n = s.rows().len();
    // Straight to Done: the empty designation is refused and focused.
    for _ in 0..n { s.key(Tab); }
    assert!(shown(&s).contains("[ Done ]"));
    assert!(!s.key(Enter));
    assert_eq!(s.rows()[s.focus].key, "controller");
    assert!(shown(&s).contains(setup::REQUIRED));
    typed(&mut s, "Smith");
    s.key(Tab);
    typed(&mut s, "hunter2hunter2");
    s.key(Down);
    typed(&mut s, "hunter2hunter2");
    // Up and Shift+Tab go back.
    s.key(Up);
    assert_eq!(s.rows()[s.focus].key, "code");
    s.key(BackTab);
    assert_eq!(s.rows()[s.focus].key, "controller");
    for _ in 0..n + 5 { s.key(Tab); }
    assert!(!s.key(Enter));
    assert_eq!(s.rows()[s.focus].key, "sphere");
    s.key(Right);
    assert_eq!(s.val("sphere"), "Langley");
    for _ in 0..n + 5 { s.key(Tab); }
    // Anthropic by default: the key may wait, the model must be named.
    assert!(!s.key(Enter));
    assert_eq!(s.rows()[s.focus].key, "agent");
    typed(&mut s, "?");
    for _ in 0..n + 5 { s.key(Tab); }
    assert!(!s.key(Enter));
    assert_eq!(s.rows()[s.focus].key, "model");
    s.key(Right);
    for _ in 0..n + 5 { s.key(Tab); }
    assert!(s.key(Enter));
    let a = map(s.answers());
    assert_eq!(a["agent"], wizard::CODENAMES[0]);
    assert_eq!(a["provider"], "anthropic");
    assert_eq!(a["model"], "claude-opus-5-5");
    assert_eq!(a["endpoint"], setup::default_endpoint("anthropic"));
    assert!(!a.contains_key("api_key"));
    assert_eq!(a["theme"], "teal");
    assert_eq!(a["hq"], "terminal");
}

#[test]
fn region_change_resets_zone_and_other_asks_offset() {
    let mut s = Setup::new(&[], false, 0);
    keys(&mut s, [Key::Down, Key::Enter]);
    let at = s.rows().iter().position(|r| r.key == "region").unwrap();
    s.focus = at;
    s.key(Key::Left); // UTC, or type an offset
    assert_eq!(s.val("timezone"), "utc");
    s.key(Key::Tab);
    s.key(Key::Right);
    assert_eq!(s.val("timezone"), "other");
    assert_eq!(s.rows()[at + 2].key, "utc_offset");
    assert!(shown(&s).contains(setup::OTHER_ZONE));
}

#[test]
fn secrets_never_reach_the_drawing_process() {
    let mut s = Setup::new(&[], false, 0);
    keys(&mut s, [Key::Down, Key::Enter, Key::Tab, Key::Tab]);
    typed(&mut s, "hunter2hunter2");
    let p = setup_ui::encode(&s.view());
    assert!(!p.windows(7).any(|w| w == b"hunter2"));
    assert!(shown(&s).contains(&"\u{2022}".repeat(14)));
    // The API key too.
    let key = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";
    let at = s.rows().iter().position(|r| r.key == "api_key").unwrap();
    s.focus = at;
    typed(&mut s, key);
    let p = setup_ui::encode(&s.view());
    assert!(!p.windows(10).any(|w| w == &key.as_bytes()[..10]));
}

#[test]
fn key_file_leaves_out_the_key() {
    let s = Setup::new(&[], true, 0);
    let mut s = s;
    keys(&mut s, [Key::Down, Key::Enter]);
    assert!(!s.rows().iter().any(|r| r.key == "api_key"));
}

#[test]
fn view_round_trips_and_bad_messages_are_refused() {
    let mut s = Setup::new(&[], false, 0);
    for k in [Key::Enter, Key::Right] { s.key(k); }
    let v = s.view();
    assert_eq!(decode(&encode(&v)), Some(v));
    assert_eq!(decode(&[]), None);
    assert_eq!(decode(&[3]), None);
    assert_eq!(decode(&[0, 9, b'x', b'\n']), None);
    assert_eq!(decode(&[0, 1, b'x']), None);
    let v = View { theme: 0, lines: vec![(S_BODY, "a\u{7}b".to_string())] };
    assert_eq!(decode(&encode(&v)).unwrap().lines[0].1, "a b");
    let big = View { theme: 0, lines: vec![(S_BODY, "x".repeat(10_000)); 3] };
    assert!(encode(&big).len() <= MAX_MSG);
}

#[test]
fn every_page_paints_in_every_theme() {
    let font = psf::parse(TER16).unwrap();
    let mut s = Setup::new(&[], false, 0);
    let mut c = fb::Canvas::new(640, 400, 0);
    let mut tiny = fb::Canvas::new(20, 20, 0);
    for k in [Key::Enter, Key::Right, Key::Enter, Key::Enter, Key::Enter] {
        for name in theme::NAMES { paint(&mut c, &font, &theme::builtin(name).unwrap(), &s.view()); }
        paint(&mut tiny, &font, &theme::teal(), &s.view());
        s.key(k);
    }
    let mut f = Setup::new(&[], false, 0);
    f.key(Key::Down);
    f.key(Key::Enter);
    for _ in 0..40 { f.key(Key::Tab); paint(&mut c, &font, &theme::teal(), &f.view()); }
    // The focused line is painted in the focus colours, even at the bottom of a long Form.
    let th = theme::teal();
    assert!(c.px.iter().any(|p| *p == th.title));
}

#[test]
fn labels_lose_the_text_wizards_enter_note() {
    let mut s = Setup::new(&[], false, 0);
    s.key(Key::Enter);
    assert_eq!(s.rows()[0].label, "Theme");
    assert!(!shown(&s).contains("(Enter = 1)"));
}
