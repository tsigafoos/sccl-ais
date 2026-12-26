#[path = "../src/req.rt"]
mod req;
use req::*;

#[test]
fn the_typed_commands_are_the_whole_set() {
    assert_eq!(parse(&["reboot"]), Some(Req::Reboot));
    assert_eq!(parse(&["poweroff"]), Some(Req::PowerOff));
    assert_eq!(parse(&["ais", "net", "up"]), Some(Req::NetUp));
    assert_eq!(parse(&["ais", "net", "down"]), Some(Req::NetDown));
    assert_eq!(parse(&["ais", "net", "tailscale", "up"]), Some(Req::TailscaleUp));
    assert_eq!(parse(&["ais", "browser", "show"]), Some(Req::BrowserShow));
    assert_eq!(parse(&["ais", "browser", "hide"]), Some(Req::BrowserHide));
    for r in ALL {
        assert_eq!(parse(r.words()), Some(r), "{r:?}");
    }
}

#[test]
fn anything_else_is_not_a_request() {
    for w in [
        &[][..], &["reboot", "now"], &["poweroff", "-f"], &["ais", "net"], &["ais", "net", "up", "wlan0"],
        &["ais", "net", "status"], &["ais", "net", "tailscale"], &["ais", "net", "tailscale", "down"],
        &["ais", "net", "tailscale", "up", "--x"], &["exit"], &["halt"], &["ais", "reset"], &["Reboot"],
        &["ais", "act", "reboot"], &["", "reboot"], &["ais", "browser"], &["ais", "browser", "status"],
        &["ais", "browser", "show", "x"], &["ais", "browser", "install", "f"],
    ] {
        assert_eq!(parse(w), None, "{w:?}");
    }
}

#[test]
fn a_message_is_exactly_one_known_byte() {
    for r in ALL {
        assert_eq!(decode(&[r.byte()]), Some(r));
        assert_eq!(from_name(r.name()), Some(r));
    }
    assert_eq!(decode(&[]), None);
    assert_eq!(decode(&[ALL[0].byte(), 0]), None);
    let known: Vec<u8> = ALL.iter().map(|r| r.byte()).collect();
    for b in 0..=255u8 {
        if !known.contains(&b) {
            assert_eq!(decode(&[b]), None, "{b}");
        }
    }
    assert_eq!(from_name(""), None);
    assert_eq!(from_name("reboot "), None);
    // Names and bytes are all different.
    for a in ALL {
        for b in ALL {
            assert_eq!(a == b, a.byte() == b.byte());
            assert_eq!(a == b, a.name() == b.name());
        }
    }
}

#[test]
fn replies_round_trip_and_stay_small() {
    assert_eq!(read_reply(&reply(DONE, "")), (DONE, String::new()));
    assert_eq!(read_reply(&reply(REFUSED, "no")), (REFUSED, "no".to_string()));
    let long = "é".repeat(MAX_REPLY);
    let m = reply(FAILED, &long);
    assert!(m.len() <= MAX_REPLY);
    let (c, t) = read_reply(&m);
    assert_eq!(c, FAILED);
    assert!(long.starts_with(&t) && !t.is_empty());
    // Nothing, or a code it does not know: failed.
    assert_eq!(read_reply(&[]).0, FAILED);
    assert_eq!(read_reply(&[9, b'x']).0, FAILED);
    // Bad UTF-8 is shown, not trusted.
    assert_eq!(read_reply(&[DONE, 0xff]).0, DONE);
}

#[test]
fn shown_text_has_no_control_characters() {
    let (_, t) = read_reply(&reply(REFUSED, "a\x1b[2Jb\nc"));
    assert!(!t.chars().any(|c| c.is_control()), "{t:?}");
}
