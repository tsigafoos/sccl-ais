#[path = "../src/sha2.rt"]
mod sha2;
#[path = "../src/aesgcm.rt"]
mod aesgcm;
#[path = "../src/chacha.rt"]
mod chacha;
#[path = "../src/x25519.rt"]
mod x25519;
#[path = "../src/bignum.rt"]
mod bignum;
#[path = "../src/p256.rt"]
mod p256;
#[path = "../src/rsa.rt"]
mod rsa;
#[path = "../src/x509.rt"]
mod x509;
#[path = "../src/tls13.rt"]
mod tls13;
#[path = "../src/tls12.rt"]
mod tls12;
#[path = "../src/tls.rt"]
mod tls;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn roots() -> Vec<x509::Cert> {
    vec![x509::parse(include_bytes!("data/tls/root.der")).unwrap()]
}

#[test]
fn sni_host_rules() {
    assert_eq!(tls::sni_host("API.Anthropic.com.").unwrap(), "api.anthropic.com");
    assert_eq!(tls::sni_host("localhost").unwrap(), "localhost");
    assert!(tls::sni_host("").is_err());
    assert!(tls::sni_host(".").is_err());
    assert!(tls::sni_host("100.125.182.76").is_err());
    assert!(tls::sni_host("::1").is_err());
    // Same rule as x509 host matching, plus the 253-byte DNS limit.
    assert_eq!(tls::sni_host("My-Host_1.Example.com").unwrap(), "my-host_1.example.com");
    for bad in ["a..b", ".x", "*.x", "a b", "a/b", "127.1", "0x7f.1", "example.123"] {
        assert!(tls::sni_host(bad).is_err(), "{bad}");
    }
    assert!(tls::sni_host("0x7f.1").unwrap_err().contains("IP address"));
    let long = format!("{}.com", "a".repeat(249)); // 253 bytes; like x509, no 63-byte label limit
    assert!(tls::sni_host(&long).is_ok());
    assert!(tls::sni_host(&format!("a{long}")).is_err()); // 254 bytes
}

#[test]
fn start_refuses_low_clock_and_short_randomness() {
    let r = [7u8; 96];
    let e = tls::start("example.com", &r, tls::TIME_FLOOR - 1, b"x".to_vec()).err().unwrap();
    assert!(e.contains("clock"), "{e}");
    let e = tls::start("example.com", &r[..95], tls::TIME_FLOOR, b"x".to_vec()).err().unwrap();
    assert!(e.contains("random"), "{e}");
    let e = tls::start("example.com", &[0u8; 96], tls::TIME_FLOOR, b"x".to_vec()).err().unwrap();
    assert!(e.contains("random"), "{e}"); // all-zero X25519 key is refused by tls13 as well
    let mut s = tls::start("example.com", &r, tls::TIME_FLOOR, b"x".to_vec()).unwrap();
    let hello = s.output();
    assert_eq!(hello.get(0), Some(&22u8)); // a handshake record: the ClientHello
}

const REQUEST: &[u8] = b"GET / HTTP/1.0\r\n\r\n";

/// Parsed trace: the session started from its header, plus its c/s lines.
fn load() -> (tls::Session, Vec<(char, Vec<u8>)>, Vec<u8>) {
    let t = include_str!("data/tls/trace_ec_aes128.txt");
    let field = |k: &str| -> &str {
        t.lines().find_map(|l| l.strip_prefix(&format!("{k} "))).unwrap_or_else(|| panic!("no {k}"))
    };
    let mut rnd = unhex(field("random"));
    rnd.extend(unhex(field("session_id")));
    rnd.extend(unhex(field("private")));
    let s = tls::start(field("host"), &rnd, field("now").parse().unwrap(), REQUEST.to_vec()).unwrap();
    let lines = t
        .lines()
        .filter_map(|l| {
            let (d, h) = l.split_once(' ')?;
            (d == "c" || d == "s").then(|| (d.chars().next().unwrap(), unhex(h)))
        })
        .collect();
    (s, lines, unhex(field("r")))
}

/// The recorded session replayed through Session: identical client bytes, the request sent
/// automatically on Connected, the exact response, then closed().
#[test]
fn trace_through_session() {
    let (mut s, lines, r) = load();
    let roots = roots();
    assert!(lines.len() > 4);
    let mut app = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let (d, b) = &lines[i];
        if *d == 's' {
            app.extend(s.feed(b, &roots).unwrap());
            i += 1;
            let out = s.output();
            if !out.is_empty() {
                assert_eq!(lines[i], ('c', out), "line {i}");
                i += 1;
            }
        } else {
            let out = if i == 0 {
                s.output()
            } else {
                s.close();
                s.output()
            };
            assert_eq!(*b, out, "line {i}");
            i += 1;
        }
    }
    assert_eq!(app, r);
    assert!(s.closed());
    // The server's close_notify does not set tls13's close_sent: our close() still queues
    // one encrypted close_notify (an application_data record on the wire).
    s.close();
    let out = s.output();
    assert_eq!(out.first(), Some(&23u8));
    assert_eq!(out.len(), 5 + 2 + 1 + 16); // one record: header, alert, inner type, tag
    s.close();
    assert!(s.output().is_empty()); // once only
}

/// Server Finished, the response and close_notify in one read: the request was never
/// sent, so the session refuses instead of returning a response to nothing.
#[test]
fn server_close_before_request_is_an_error() {
    let (mut s, lines, _) = load();
    let _ = s.output();
    let all: Vec<u8> = lines.iter().filter(|(d, _)| *d == 's').flat_map(|(_, b)| b.clone()).collect();
    let e = s.feed(&all, &roots()).err().unwrap();
    assert!(e.contains("before the request was sent"), "{e}");
    assert!(!s.output().windows(REQUEST.len()).any(|w| w == REQUEST)); // sealed anyway; not sent at all
}

/// Unknown root: a named error and exactly one alert record, no application data after it.
#[test]
fn unknown_root_gives_one_alert() {
    let (mut s, lines, _) = load();
    let _ = s.output();
    let first = &lines.iter().find(|(d, _)| *d == 's').unwrap().1;
    let e = s.feed(first, &[]).err().unwrap();
    assert!(e.contains("unknown root"), "{e}");
    let out = s.output();
    assert!(out.len() > 5);
    let len = u16::from_be_bytes([out[3], out[4]]) as usize;
    assert_eq!(out.len(), 5 + len, "one record only");
    assert_eq!(len, 2 + 1 + 16); // an encrypted alert (handshake keys), not the request
}

/// TCP EOF before close_notify: closed() is false, so net.rt reports tls::CUT.
#[test]
fn cut_before_close_is_not_closed() {
    let (mut s, lines, _) = load();
    let roots = roots();
    let _ = s.output();
    // One record at a time: how the recorded TCP reads split records is timing, and the last
    // read may carry the response and the close_notify together.
    let stream: Vec<u8> = lines.iter().skip(1).filter(|(d, _)| *d == 's').flat_map(|(_, b)| b.clone()).collect();
    let mut p = 0;
    let mut got = false;
    while p < stream.len() {
        let end = p + 5 + u16::from_be_bytes([stream[p + 3], stream[p + 4]]) as usize;
        let app = s.feed(&stream[p..end], &roots).unwrap();
        let _ = s.output();
        p = end;
        if !app.is_empty() {
            got = true;
            break;
        }
    }
    assert!(got);
    assert!(p < stream.len(), "the close_notify is still unread");
    assert!(!s.closed());
}

/// A bad server byte gives a one-line error from tls13::Error::name, not a panic.
#[test]
fn bad_server_bytes_give_named_error() {
    let mut s = tls::start("example.com", &[7u8; 96], tls::TIME_FLOOR, b"x".to_vec()).unwrap();
    let _ = s.output();
    let e = s.feed(&[21, 3, 3, 0, 2, 2, 40], &[]).err().unwrap(); // plaintext fatal alert 40
    assert!(e.contains("handshake_failure"), "{e}");
    let _ = s.output(); // the alert, if any; must not panic
    assert_eq!(s.feed(&[1, 2, 3], &[]).err().unwrap(), e); // latched: the same error again
}

fn sh12_record(exts: &[u8]) -> Vec<u8> {
    let mut body = vec![3, 3];
    body.extend_from_slice(&[0x33; 32]);
    body.push(32);
    body.extend_from_slice(&[7; 32]); // the session id: random[32..64]
    body.extend_from_slice(&[0xc0, 0x2f, 0]);
    body.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    body.extend_from_slice(exts);
    let msg = [vec![2, 0, 0, body.len() as u8], body].concat();
    [vec![22, 3, 3, 0, msg.len() as u8], msg].concat()
}

/// A TLS 1.2 ServerHello moves the session to tls12, which waits for the Certificate; the
/// request is held until the TLS 1.2 handshake completes.
#[test]
fn tls12_server_hello_moves_to_tls12() {
    let mut s = tls::start("example.com", &[7u8; 96], tls::TIME_FLOOR, b"secret".to_vec()).unwrap();
    let _ = s.output();
    assert_eq!(s.feed(&sh12_record(&[0, 23, 0, 0]), &[]).unwrap(), Vec::<u8>::new());
    assert_eq!(s.output(), Vec::<u8>::new());
    assert!(!s.closed());
    // tls12 now owns the connection: its errors come through feed, and they latch.
    let e = s.feed(&[22, 3, 3, 0, 4, 14, 0, 0, 0], &[]).err().unwrap();
    assert!(e.contains("unexpected"), "{e}");
    assert_eq!(s.output(), vec![21, 3, 3, 0, 2, 2, 10]);
    assert_eq!(s.feed(&[], &[]).err().unwrap(), e);
}

/// tls12's ServerHello checks fail inside the same feed that carried the ServerHello.
#[test]
fn tls12_server_hello_without_ems_fails_at_once() {
    let mut s = tls::start("example.com", &[7u8; 96], tls::TIME_FLOOR, b"secret".to_vec()).unwrap();
    let _ = s.output();
    let e = s.feed(&sh12_record(&[0xff, 1, 0, 1, 0]), &[]).err().unwrap();
    assert!(e.contains("extended master secret"), "{e}");
    assert_eq!(s.output(), vec![21, 3, 3, 0, 2, 2, 40]);
    assert_eq!(s.feed(&[], &[]).err().unwrap(), e);
}

/// Streaming mode: writes before the handshake wait for Connected and go out exactly as
/// start()'s request does (the recorded trace replays byte for byte); later writes go at once.
#[test]
fn stream_queues_writes_until_connected() {
    let (_, lines, r) = load();
    let t = include_str!("data/tls/trace_ec_aes128.txt");
    let field = |k: &str| -> &str { t.lines().find_map(|l| l.strip_prefix(&format!("{k} "))).unwrap() };
    let mut rnd = unhex(field("random"));
    rnd.extend(unhex(field("session_id")));
    rnd.extend(unhex(field("private")));
    let mut s = tls::stream(field("host"), &rnd, field("now").parse().unwrap()).unwrap();
    assert!(!s.connected());
    s.write(&REQUEST[..4]).unwrap();
    s.write(&REQUEST[4..]).unwrap();
    let roots = roots();
    let mut app = Vec::new();
    let mut i = 0;
    let mut after = 0;
    while i < lines.len() {
        let (d, b) = &lines[i];
        if *d == 's' {
            app.extend(s.feed(b, &roots).unwrap());
            i += 1;
            let out = s.output();
            if !out.is_empty() {
                assert_eq!(lines[i], ('c', out), "line {i}");
                i += 1;
            }
            if s.connected() && after == 0 && !s.closed() {
                // Connected: a write now is sealed at once (one application_data record).
                s.write(b"more").unwrap();
                let rec = s.output();
                assert_eq!(rec.first(), Some(&23u8));
                after = rec.len();
            }
        } else if i == 0 {
            assert_eq!(*b, s.output(), "line {i}");
            i += 1;
        } else {
            break; // the client's close in the trace: not part of this test
        }
    }
    assert_eq!(after, 5 + 4 + 1 + 16);
    assert_eq!(app, r);
    assert!(s.write(b"x").is_err() || !s.closed());
}

#[test]
fn stream_refuses_what_start_refuses() {
    assert!(tls::stream("example.com", &[7u8; 96], tls::TIME_FLOOR - 1).err().unwrap().contains("clock"));
    assert!(tls::stream("1.2.3.4", &[7u8; 96], tls::TIME_FLOOR).is_err());
    let mut s = tls::stream("example.com", &[7u8; 96], tls::TIME_FLOOR).unwrap();
    assert_eq!(s.output().first(), Some(&22u8));
}
