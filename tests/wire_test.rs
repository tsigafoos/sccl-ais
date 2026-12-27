#[path = "../src/req.rt"]
mod req;
#[path = "../src/wire.rt"]
mod wire;
use wire::*;

fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }

#[test]
fn to_agent_round_trips() {
    for m in [ToAgent::Task("list my files".into()), ToAgent::Act(s(&["ls", "-1", "/home/agent"])),
              ToAgent::Reply("yes, go on".into()), ToAgent::End, ToAgent::Approver,
              ToAgent::Answer(7, true, "ab".repeat(32)), ToAgent::Answer(8, false, String::new())] {
        assert_eq!(decode_to(&encode_to(&m)), Some(m.clone()), "{m:?}");
    }
}

#[test]
fn from_agent_round_trips_with_root_bytes() {
    let root = b"net-up\0".to_vec();
    for m in [FromAgent::Say("Scout: done".into()), FromAgent::Wait, FromAgent::Done("12 in, 3 out".into()),
              FromAgent::Ask(3, "Command : ais net up\nDisposition: ESCALATE".into(), root.clone()),
              FromAgent::Ask(4, "report".into(), Vec::new()), FromAgent::Busy, FromAgent::Error("no link".into())] {
        assert_eq!(decode_from(&encode_from(&m)), Some(m.clone()), "{m:?}");
    }
}

#[test]
fn text_with_nul_is_flattened_not_split() {
    let m = decode_from(&encode_from(&FromAgent::Say("a\0b".into())));
    assert_eq!(m, Some(FromAgent::Say("a b".into())));
}

#[test]
fn junk_is_refused() {
    assert_eq!(decode_to(b""), None);
    assert_eq!(decode_to(b"Z"), None);
    assert_eq!(decode_to(b"N7\0maybe\0"), None);
    assert_eq!(decode_to(b"Nx\0y\0"), None);
    assert_eq!(decode_from(b"K1\0zz\0r"), None);
    assert_eq!(decode_to(&vec![b'T'; MAX_MSG + 1]), None);
    assert_eq!(decode_to(b"A"), None); // an act with no words
}

#[test]
fn exec_words_and_results() {
    let w = s(&["cp", "a b", "c"]);
    assert_eq!(decode_words(&encode_words(&w).unwrap()), Some(w));
    assert_eq!(encode_words(&s(&["x\0y"])), None);
    assert_eq!(encode_words(&[]), None);
    assert_eq!(decode_words(b"\0x"), None); // empty command
    assert_eq!(decode_result(&encode_result("out\n", 2)), Some(("out\n".to_string(), 2)));
    assert_eq!(decode_result(&encode_result("", -9)), Some((String::new(), -9)));
    assert_eq!(decode_result(b"x\0out"), None);
    // A long output is cut to one record, on a character boundary, never dropped.
    let long = "\u{e9}".repeat(MAX_MSG);
    let m = encode_result(&long, 10);
    assert!(m.len() <= MAX_MSG);
    let (o, st) = decode_result(&m).unwrap();
    assert_eq!(st, 10);
    assert!(o.len() >= MAX_MSG - 5 && long.starts_with(&o));
}

/// Review 11b I1: the mind withdraws an Ask it stopped waiting for (timed out, or the Terminal left).
#[test]
fn cancel_names_the_ask_it_withdraws() {
    for id in [1u32, 999_999_999] {
        assert_eq!(decode_from(&encode_from(&FromAgent::Cancel(id))), Some(FromAgent::Cancel(id)));
    }
    assert_eq!(encode_from(&FromAgent::Cancel(42)), b"C42".to_vec());
    assert_eq!(decode_from(b"C"), None);
    assert_eq!(decode_from(b"Cx"), None);
    assert_eq!(decode_from(b"C1234567890"), None);
}
