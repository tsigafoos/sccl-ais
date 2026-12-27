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

fn r(kind: Kind, args: &[&str]) -> Request {
    Request { kind, args: args.iter().map(|s| s.to_string()).collect() }
}
const T: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

#[test]
fn every_kind_round_trips_by_name() {
    assert_eq!(KINDS.len(), 20);
    for k in KINDS {
        assert_eq!(kind_named(k.name()), Some(k));
    }
    assert_eq!(kind_named("shell"), None);
}

#[test]
fn messages_round_trip_with_and_without_a_token() {
    let q = r(Kind::ShareFolder, &["/home/tim/proj"]);
    assert_eq!(decode_msg(&encode(&q)), Some((q.clone(), None)));
    assert_eq!(decode_msg(&encode_with(&q, Some(T))), Some((q.clone(), Some(T.to_string()))));
    // an empty argument is a real field (NetUp "" = every interface)
    let up = r(Kind::NetUp, &[""]);
    assert_eq!(decode_msg(&encode(&up)), Some((up.clone(), None)));
}

#[test]
fn malformed_messages_are_refused() {
    assert_eq!(decode_msg(b""), None);
    assert_eq!(decode_msg(b"reboot\0extra\0more"), None); // wrong arity
    assert_eq!(decode_msg(b"reboot\0t=xyz"), None); // token not 64 hex
    assert_eq!(decode_msg(b"net-up\0eth0;rm"), None);
    assert_eq!(decode_msg(&[0xff, 0xfe]), None);
    assert_eq!(decode_msg(&vec![b'a'; MAX_MSG + 1]), None);
    assert_eq!(decode_msg(b"wifi-join\0home\0short"), None); // passphrase < 8
    assert_eq!(decode_msg(b"update\0abc"), None);
    assert_eq!(decode_msg(b"rollback\0007"), None);
}

#[test]
fn share_paths_are_folders_under_a_home() {
    assert!(home_path_ok("/home/tim/proj"));
    assert!(home_path_ok("/home/tim/a/b"));
    for bad in ["/home/tim", "/home/tim/", "/etc/x", "/home/tim/../x", "/home/tim/./x", "/home/tim/.ssh",
                "/home/tim/a b", "/home//tim/x", "home/tim/x", "/home/tim/x\n",
                // systemd reads these in BindPaths= (D-T3-11): ':' splits SRC:DEST, '%' is a specifier, '\\' escapes
                "/home/tim/x:/etc", "/home/tim/a%b", "/home/tim/a\\b", "/home/tim/café"] {
        assert!(!home_path_ok(bad), "{bad}");
    }
}

#[test]
fn a_grant_names_exactly_one_plain_request() {
    let body = hex(&encode(&r(Kind::NetUp, &[""])));
    let g = r(Kind::Grant, &[T, &body]);
    assert_eq!(decode_msg(&encode(&g)).map(|x| x.0), Some(g.clone()));
    assert_eq!(inner(&body), Some(r(Kind::NetUp, &[""])));
    // a grant of a grant, a token inside, or garbage: refused
    let nested = hex(&encode(&g));
    assert!(decode_msg(&encode(&r(Kind::Grant, &[T, &nested]))).is_none());
    let with_token = hex(&encode_with(&r(Kind::Reboot, &[]), Some(T)));
    assert!(inner(&with_token).is_none());
    assert!(inner("zz").is_none());
}

#[test]
fn secrets_never_reach_the_log() {
    let j = r(Kind::WifiJoin, &["home", "hunter2hunter2"]);
    assert_eq!(logged(&j), "wifi-join home ***");
    assert_eq!(logged(&r(Kind::Rekey, &["old-code", "new-code"])), "rekey *** ***");
    let g = r(Kind::Grant, &[T, &hex(&encode(&r(Kind::Rollback, &["12"])))]);
    assert_eq!(logged(&g), "grant for rollback 12");
    assert!(!logged(&g).contains(T));
}

#[test]
fn typed_lines_that_are_requests() {
    let p = |w: &[&str]| parse_line(w);
    assert_eq!(p(&["reboot"]), Some(r(Kind::Reboot, &[])));
    assert_eq!(p(&["ais", "net", "up"]), Some(r(Kind::NetUp, &[""])));
    assert_eq!(p(&["ais", "net", "down", "wlan0"]), Some(r(Kind::NetDown, &["wlan0"])));
    assert_eq!(p(&["ais", "net", "forget", "home"]), Some(r(Kind::WifiForget, &["home"])));
    assert_eq!(p(&["ais", "standdown"]), Some(r(Kind::AgentStop, &[])));
    assert_eq!(p(&["ais", "resume-ops"]), Some(r(Kind::AgentStart, &[])));
    assert_eq!(p(&["ais", "update", "--plan"]), Some(r(Kind::UpdatePlan, &[])));
    assert_eq!(p(&["ais", "update", T]), Some(r(Kind::Update, &[T])));
    assert_eq!(p(&["ais", "rollback"]), Some(r(Kind::Rollback, &[""])));
    assert_eq!(p(&["ais", "rollback", "12"]), Some(r(Kind::Rollback, &["12"])));
    assert_eq!(p(&["ais", "share", "/home/tim/proj"]), Some(r(Kind::ShareFolder, &["/home/tim/proj"])));
    assert_eq!(p(&["ais", "browser", "install"]), Some(r(Kind::BrowserInstall, &[])));
    // not requests: wrong shape, invalid argument, or not in the set
    for w in [&["reboot", "now"][..], &["ais", "share", "/etc"], &["ais", "update"], &["ais", "net", "join", "x"],
              &["ais", "grant", T], &["sudo", "reboot"], &["ais", "net", "up", "a", "b"]] {
        assert_eq!(p(w), None, "{w:?}");
    }
}

#[test]
fn the_pid1_channel_is_unchanged() {
    assert_eq!(ALL.len(), 7);
    assert_eq!(parse(&["ais", "share", "/home/tim/x"]), None);
}

#[test]
fn answers_are_capped_at_max_answer() {
    let a = answer(DONE, &"x".repeat(10000));
    assert_eq!(a.len(), MAX_ANSWER);
    assert_eq!(read_reply(&a).0, DONE);
}

#[test]
fn iwd_names_plain_and_hex() {
    assert_eq!(iwd_file("Home Net-1"), "Home Net-1.psk");
    assert_eq!(iwd_file("café"), "=636166c3a9.psk");
    assert_eq!(iwd_psk("hunter2hunter2"), "[Security]\nPassphrase=hunter2hunter2\n");
}

/// Task 9c: aisd's answers keep their lines (an update plan, `plan ID` first); nothing else gets through.
#[test]
fn aisd_answers_keep_newlines_only() {
    let (c, t) = read_answer(&answer(DONE, "plan ab\nkernel linux\x1b[2J\r\tx\n"));
    assert_eq!((c, t.as_str()), (DONE, "plan ab\nkernel linux [2J  x\n"));
    assert_eq!(read_answer(&[9, b'x']).0, FAILED);
}
