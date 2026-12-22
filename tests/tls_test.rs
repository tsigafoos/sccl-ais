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
}

/// TCP EOF before close_notify: closed() is false, so net.rt reports tls::CUT.
#[test]
fn cut_before_close_is_not_closed() {
    let (mut s, lines, _) = load();
    let roots = roots();
    let _ = s.output();
    for (d, b) in lines.iter().skip(1) {
        if *d != 's' {
            continue;
        }
        let app = s.feed(b, &roots).unwrap();
        let _ = s.output();
        if !app.is_empty() {
            break;
        }
    }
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
    assert!(s.feed(&[1, 2, 3], &[]).is_err());
}
