#[path = "../src/dhcp.rt"]
mod dhcp;
#[path = "../src/dns.rt"]
mod dns;

const MAC: [u8; 6] = [0x52, 0x54, 0, 0x12, 0x34, 0x56];

fn opt<'a>(p: &'a [u8], code: u8) -> Option<&'a [u8]> {
    let mut i = 240;
    while i < p.len() && p[i] != 255 {
        if p[i] == 0 { i += 1; continue; }
        let len = p[i + 1] as usize;
        if p[i] == code { return Some(&p[i + 2..i + 2 + len]); }
        i += 2 + len;
    }
    None
}

#[test]
fn discover_is_a_broadcast_bootrequest() {
    let p = dhcp::discover(0xdeadbeef, MAC, "sccl");
    assert!(p.len() >= 300);
    assert_eq!(&p[0..3], &[1, 1, 6]);
    assert_eq!(&p[4..8], &[0xde, 0xad, 0xbe, 0xef]);
    assert_eq!(p[10], 0x80);
    assert_eq!(&p[28..34], &MAC);
    assert_eq!(&p[236..240], &[99, 130, 83, 99]);
    assert_eq!(opt(&p, 53), Some(&[1u8][..]));
    assert_eq!(opt(&p, 12), Some(&b"sccl"[..]));
    assert_eq!(opt(&p, 55), Some(&[1u8, 3, 6, 15, 51, 54][..]));
}

#[test]
fn request_names_the_offer_and_server() {
    let p = dhcp::request(7, MAC, [10, 0, 2, 15], [10, 0, 2, 2], "");
    assert_eq!(opt(&p, 53), Some(&[3u8][..]));
    assert_eq!(opt(&p, 50), Some(&[10u8, 0, 2, 15][..]));
    assert_eq!(opt(&p, 54), Some(&[10u8, 0, 2, 2][..]));
    assert_eq!(opt(&p, 12), None);
}

fn reply(kind: u8, xid: u32) -> Vec<u8> {
    let mut p = vec![0u8; 236];
    p[0] = 2; p[1] = 1; p[2] = 6;
    p[4..8].copy_from_slice(&xid.to_be_bytes());
    p[16..20].copy_from_slice(&[10, 0, 2, 15]);
    p[28..34].copy_from_slice(&MAC);
    p.extend_from_slice(&[99, 130, 83, 99]);
    p.extend_from_slice(&[53, 1, kind, 1, 4, 255, 255, 255, 0, 3, 4, 10, 0, 2, 2, 6, 8, 10, 0, 2, 3, 1, 1, 1, 1,
        51, 4, 0, 0, 0x0e, 0x10, 54, 4, 10, 0, 2, 2, 15, 4, b'l', b'a', b'n', 0, 0, 255]);
    p
}

#[test]
fn offer_is_read_in_full() {
    let r = dhcp::parse(&reply(dhcp::OFFER, 7), 7, MAC).unwrap();
    assert_eq!(r.kind, dhcp::OFFER);
    assert_eq!(r.ip, [10, 0, 2, 15]);
    assert_eq!(r.mask, [255, 255, 255, 0]);
    assert_eq!(r.router, Some([10, 0, 2, 2]));
    assert_eq!(r.dns, vec![[10, 0, 2, 3], [1, 1, 1, 1]]);
    assert_eq!(r.lease_secs, 3600);
    assert_eq!(r.server, [10, 0, 2, 2]);
    assert_eq!(r.domain, "lan");
    assert_eq!(dhcp::prefix(r.mask), 24);
}

#[test]
fn replies_for_someone_else_are_ignored() {
    assert!(dhcp::parse(&reply(dhcp::ACK, 7), 8, MAC).is_none());
    assert!(dhcp::parse(&reply(dhcp::ACK, 7), 7, [0; 6]).is_none());
    let mut bad = reply(dhcp::ACK, 7);
    bad.truncate(250); // option runs past the end
    assert!(dhcp::parse(&bad, 7, MAC).is_none());
    assert!(dhcp::parse(&[0u8; 100], 7, MAC).is_none());
}

#[test]
fn ips_show_and_parse() {
    assert_eq!(dhcp::show([192, 168, 1, 20]), "192.168.1.20");
    assert_eq!(dhcp::parse_ip("8.8.4.4"), Some([8, 8, 4, 4]));
    assert_eq!(dhcp::parse_ip("1.2.3"), None);
    assert_eq!(dhcp::parse_ip("1.2.3.300"), None);
}

#[test]
fn dns_query_encodes_labels() {
    let q = dns::query(0x1234, "example.com.").unwrap();
    assert_eq!(&q[0..4], &[0x12, 0x34, 0x01, 0x00]);
    assert_eq!(&q[12..], &[7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 3, b'c', b'o', b'm', 0, 0, 1, 0, 1]);
    assert!(dns::query(1, "bad..name").is_none());
    assert!(dns::query(1, "semi;colon.com").is_none());
}

#[test]
fn dns_answer_follows_cname_and_compression() {
    let q = dns::query(9, "www.example.com").unwrap();
    let mut r = q.clone();
    r[2] = 0x81; r[3] = 0x80; // response, no error
    r[7] = 2; // two answers
    // CNAME www -> example.com (pointer to offset 16), then A example.com 93.184.216.34
    r.extend_from_slice(&[0xC0, 12, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xC0, 16]);
    r.extend_from_slice(&[0xC0, 16, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 93, 184, 216, 34]);
    assert_eq!(dns::parse(&r, 9), Some(dns::Answer::Found(vec![[93, 184, 216, 34]])));
    assert_eq!(dns::parse(&r, 10), None);
    let mut nx = q.clone();
    nx[2] = 0x81; nx[3] = 0x83;
    assert_eq!(dns::parse(&nx, 9), Some(dns::Answer::NoSuchName));
    let mut cut = r.clone();
    cut.truncate(r.len() - 2);
    assert_eq!(dns::parse(&cut, 9), None);
}

#[path = "../src/wifi.rt"]
mod wifi;
#[path = "../src/net.rt"]
mod net;
#[path = "../src/http.rt"]
mod http;
#[path = "../src/tls.rt"]
mod tls;
#[path = "../src/tls13.rt"]
mod tls13;
#[path = "../src/tls12.rt"]
mod tls12;
#[path = "../src/x509.rt"]
mod x509;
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
// Stand-in for sys.rt: a thread-local script. With nothing queued every call fails,
// so nothing touches the host's network; tests queue randomness and server chunks to replay a session.
mod sys {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    #[derive(Default)]
    pub struct Script {
        pub random: Option<Vec<u8>>,
        pub recv: VecDeque<Result<Vec<u8>, i32>>,
        pub connected: Vec<([u8; 4], u16)>,
        pub written: Vec<Vec<u8>>,
        pub closed: bool,
        pub random_calls: usize,
    }
    thread_local! { pub static SCRIPT: RefCell<Script> = RefCell::new(Script::default()); }
    pub struct IfInfo { pub up: bool, pub mac: [u8; 6], pub ip: [u8; 4], pub mask: [u8; 4] }
    pub fn run(_: &[u8], _: &[u8], _: &[u8], _: bool) -> i32 { -1 }
    pub fn run_to(_: &[u8], _: &str) -> i32 { -1 }
    pub fn run_quiet(_: &[u8]) -> i32 { -1 }
    pub fn if_up(_: &str, _: bool) -> i32 { -1 }
    pub fn spawn(_: &[u8], _: &str) -> i32 { -1 }
    pub fn if_info(_: &str) -> Option<IfInfo> { None }
    pub fn if_addr(_: &str, _: [u8; 4], _: [u8; 4]) -> i32 { -1 }
    pub fn route_default(_: &str, _: [u8; 4]) -> i32 { -1 }
    pub fn udp_open(_: &str, _: u16) -> i32 { -1 }
    pub fn udp_send(_: i32, _: [u8; 4], _: u16, _: &[u8]) -> i32 { -1 }
    pub fn udp_recv(_: i32, _: u32) -> Option<(Vec<u8>, [u8; 4])> { None }
    pub fn set_clock(_: u64, _: u32) -> i32 { -1 }
    pub fn close(fd: i32) { if fd == 7 { SCRIPT.with(|s| s.borrow_mut().closed = true); } }
    pub fn tcp_connect(ip: [u8; 4], port: u16, _: u32) -> i32 {
        // Only the replay (127.0.0.1) connects; any other address still fails.
        if ip != [127, 0, 0, 1] { return -1; }
        SCRIPT.with(|s| s.borrow_mut().connected.push((ip, port)));
        7
    }
    pub fn tcp_write(fd: i32, d: &[u8]) -> i32 {
        if fd != 7 { return -1; }
        if !d.is_empty() { SCRIPT.with(|s| s.borrow_mut().written.push(d.to_vec())); }
        0
    }
    pub fn tcp_recv(fd: i32, _: u32) -> Result<Vec<u8>, i32> {
        if fd != 7 { return Err(-1); }
        SCRIPT.with(|s| s.borrow_mut().recv.pop_front().unwrap_or(Ok(vec![])))
    }
    pub fn random(_: usize) -> Option<Vec<u8>> {
        SCRIPT.with(|s| { let mut s = s.borrow_mut(); s.random_calls += 1; s.random.take() })
    }
}

#[test]
fn errno_text_names_the_common_failures() {
    assert_eq!(net::errno_text(-111), "connection refused");
    assert_eq!(net::errno_text(-110), "timed out");
    assert_eq!(net::errno_text(-11), "timed out");
    assert_eq!(net::errno_text(-113), "no route to host");
    assert_eq!(net::errno_text(-101), "network unreachable");
    assert_eq!(net::errno_text(-104), "connection reset");
    assert_eq!(net::errno_text(-5), "error 5");
}

#[test]
fn fetch_refuses_bad_input_and_names_the_failed_connect() {
    let err = |m: &str, u: &str| net::fetch(m, u, "", None).unwrap_err();
    assert!(err("GET", "ftp://x").contains("not a valid URL"));
    let tls_err = |roots: &str| net::fetch_with("GET", "https://x/", "", None, roots).unwrap_err();
    assert_eq!(tls_err("/nonexistent/roots.der"), "no root certificates in /nonexistent/roots.der");
    // Roots present but no randomness: fail closed, never a weak ClientHello.
    let roots = std::env::temp_dir().join(format!("net_test_roots_{}.der", std::process::id()));
    std::fs::write(&roots, include_bytes!("data/tls/root.der")).unwrap();
    let e = tls_err(roots.to_str().unwrap());
    let _ = std::fs::remove_file(&roots);
    assert!(e.contains("no randomness"), "{e}");
    assert!(err("get", "http://x/").contains("bad HTTP method"));
    let e = err("GET", "http://1.2.3.4/");
    assert!(e.starts_with("could not connect to 1.2.3.4:80"), "{e}");
}

#[test]
fn scan_keeps_strongest_per_ssid() {
    let text = "bssid / frequency / signal level / flags / ssid\n\
        aa:bb:cc:00:00:01\t2437\t-70\t[WPA2-PSK-CCMP][ESS]\tHome\n\
        aa:bb:cc:00:00:02\t5180\t-52\t[WPA2-PSK-CCMP][ESS]\tHome\n\
        aa:bb:cc:00:00:03\t2412\t-80\t[ESS]\tCafe Guest\n\
        aa:bb:cc:00:00:04\t2412\t-60\t[WPA2-PSK-CCMP][ESS]\t\n\
        aa:bb:cc:00:00:05\t2412\t-75\t[RSN-SAE-CCMP][ESS]\tCaf\\xc3\\xa9\n";
    let s = wifi::parse_scan(text);
    assert_eq!(s.len(), 3);
    assert_eq!(s[0], wifi::Seen { ssid: "Home".into(), signal: -52, secured: true, freq: 5180 });
    assert_eq!(s[1].ssid, "Café");
    assert!(s[1].secured);
    assert!(!s[2].secured);
    assert_eq!(wifi::bars(-52), "||||");
    assert_eq!(wifi::bars(-90), "....");
}

#[test]
fn passphrase_rules() {
    assert!(wifi::check_passphrase("short").is_err());
    assert!(wifi::check_passphrase("good \"pass\" 1").is_ok());
    assert!(wifi::check_passphrase("line\nbreak!").is_err());
    assert!(wifi::check_passphrase(&"x".repeat(64)).is_err());
}

#[test]
fn network_blocks_are_hex_and_replace_on_rejoin() {
    let a = wifi::network_block("Home", Some("password1"));
    assert!(a.contains("ssid=486f6d65\n"));
    assert!(a.contains("psk=\"password1\""));
    let open = wifi::network_block("x\"}\nnetwork={", None);
    assert!(!open.contains("\"}"), "SSID text never lands raw in the config");
    let conf = wifi::save_into("", "Home", &a);
    let conf = wifi::save_into(&conf, "Cafe", &wifi::network_block("Cafe", None));
    let conf = wifi::save_into(&conf, "Home", &wifi::network_block("Home", Some("password2")));
    let blocks = wifi::saved_blocks(&conf);
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].0, "486f6d65");
    assert!(blocks[0].1.contains("password2"));
    assert!(!conf.contains("password1"));
}

#[path = "../src/tailscale.rt"]
mod tailscale;

#[test]
fn tailscale_keeps_our_dns_and_firewall() {
    let a = tailscale::up_args("sccl", true);
    assert!(a.contains(&"--accept-dns=false"));
    assert!(a.contains(&"--netfilter-mode=off"));
    assert!(a.contains(&"--qr"));
    assert_eq!(a[a.iter().position(|x| *x == "--hostname").unwrap() + 1], "sccl");
    assert_eq!(tailscale::words(&["a", "bc"]), b"a\0bc\0\0".to_vec());
}

#[path = "../src/sntp.rt"]
mod sntp;

fn sntp_reply(cookie: u64, secs: u32, frac: u32) -> Vec<u8> {
    let mut p = vec![0u8; 48];
    p[0] = 0x24; // version 4, mode 4
    p[1] = 2;
    p[24..32].copy_from_slice(&cookie.to_be_bytes());
    p[40..44].copy_from_slice(&secs.to_be_bytes());
    p[44..48].copy_from_slice(&frac.to_be_bytes());
    p
}

#[test]
fn sntp_request_is_a_v4_client_packet() {
    let p = sntp::request(0x0102030405060708);
    assert_eq!(p.len(), 48);
    assert_eq!(p[0], 0x23);
    assert_eq!(&p[40..48], &[1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn sntp_reply_gives_unix_time() {
    // 2026-12-21 05:30:00 UTC = 1797831000 Unix = 4006819800 NTP.
    let p = sntp_reply(42, 4_006_819_800, 0x8000_0000);
    assert_eq!(sntp::parse(&p, 42), Some((1_797_831_000, 500_000_000)));
}

#[test]
fn sntp_rejects_bad_replies() {
    let good = sntp_reply(42, 4_006_819_800, 0);
    assert_eq!(sntp::parse(&good, 43), None, "wrong cookie");
    let mut kod = good.clone();
    kod[1] = 0;
    assert_eq!(sntp::parse(&kod, 42), None, "kiss-of-death");
    let mut client = good.clone();
    client[0] = 0x23;
    assert_eq!(sntp::parse(&client, 42), None, "not a server");
    assert_eq!(sntp::parse(&good[..40], 42), None, "short");
    assert_eq!(sntp::parse(&sntp_reply(42, 2_208_988_800, 0), 42), None, "1970 is not believable");
}

#[test]
fn sntp_handles_era_one() {
    // NTP seconds wrap in Feb 2036; 100 means just after the wrap.
    let p = sntp_reply(7, 100, 0);
    assert_eq!(sntp::parse(&p, 7), Some(((1u64 << 32) + 100 - 2_208_988_800, 0)));
}

// ---- fetch_with replayed against recorded openssl sessions ----

struct Trace { random: Vec<u8>, s: Vec<Vec<u8>>, c: Vec<Vec<u8>>, r: Vec<u8> }

fn unhex(h: &str) -> Vec<u8> {
    (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn trace(text: &str) -> Trace {
    let mut t = Trace { random: vec![], s: vec![], c: vec![], r: vec![] };
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        let (k, v) = l.split_once(' ').unwrap();
        match k {
            "random" | "session_id" | "private" => t.random.extend(unhex(v)),
            "s" => t.s.push(unhex(v)),
            "c" => t.c.push(unhex(v)),
            "r" => t.r = unhex(v),
            _ => {}
        }
    }
    assert_eq!(t.random.len(), 96);
    t
}

fn tls13() -> Trace { trace(include_str!("data/tls/trace_ec_aes128.txt")) }
fn tls12() -> Trace { trace(include_str!("data/tls/trace12_ecdsa_chacha.txt")) }

/// (start, end) of each TLS record in a byte stream.
fn records(d: &[u8]) -> Vec<(usize, usize)> {
    let mut v = vec![];
    let mut i = 0;
    while i < d.len() {
        let n = 5 + ((d[i + 3] as usize) << 8 | d[i + 4] as usize);
        v.push((i, i + n));
        i += n;
    }
    assert_eq!(i, d.len());
    v
}

fn run_fetch(t: &Trace, chunks: Vec<Vec<u8>>, url: &str) -> Result<(u16, Vec<u8>), String> {
    run_fetch_with(t, chunks, url, "", None)
}

fn run_fetch_with(t: &Trace, chunks: Vec<Vec<u8>>, url: &str, headers: &str, body: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
    let roots = std::env::temp_dir().join(format!("net_test_roots_{}_{:?}.der", std::process::id(), std::thread::current().id()));
    std::fs::write(&roots, include_bytes!("data/tls/root.der")).unwrap();
    sys::SCRIPT.with(|s| {
        let mut s = s.borrow_mut();
        *s = sys::Script::default();
        s.random = Some(t.random.clone());
        s.recv = chunks.into_iter().map(Ok).collect();
    });
    let r = net::fetch_with(if body.is_some() { "POST" } else { "GET" }, url, headers, body, roots.to_str().unwrap());
    let _ = std::fs::remove_file(&roots);
    r
}

fn written() -> Vec<Vec<u8>> { sys::SCRIPT.with(|s| s.borrow().written.clone()) }
fn closed() -> bool { sys::SCRIPT.with(|s| s.borrow().closed) }

fn body_of(r: &[u8]) -> Vec<u8> {
    let i = r.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    r[i..].to_vec()
}

const URL: &str = "https://localhost:4433/";

fn check_full(t: &Trace, chunks: Vec<Vec<u8>>, close_type: u8) {
    let (code, body) = run_fetch(t, chunks, URL).unwrap();
    assert_eq!(code, 200);
    assert_eq!(body, body_of(&t.r));
    let w = written();
    assert_eq!(w[0], t.c[0], "first write is the ClientHello");
    // Our close_notify, encrypted, written last (1.3 hides the alert in type 23; 1.2 sends type 21), then the socket closed.
    assert!(w.len() > 2 && w.last().unwrap()[0] == close_type, "close_notify record last: {:?}", w.last().map(|x| x[0]));
    assert!(closed());
    sys::SCRIPT.with(|s| assert_eq!(s.borrow().connected, vec![([127, 0, 0, 1], 4433)]));
}

/// The server stream minus its last record (close_notify), re-chunked on the original line sizes.
fn cut(t: &Trace) -> Vec<Vec<u8>> {
    let all: Vec<u8> = t.s.concat();
    let last = records(&all).last().unwrap().0;
    let mut rest = all[..last].to_vec();
    let mut out = vec![];
    for c in &t.s {
        let n = c.len().min(rest.len());
        if n > 0 { out.push(rest.drain(..n).collect()); }
    }
    out
}

/// The server stream with one byte flipped inside the body of the last record before close_notify.
fn bad(t: &Trace) -> Vec<Vec<u8>> {
    let all: Vec<u8> = t.s.concat();
    let rs = records(&all);
    let (a, b) = rs[rs.len() - 2];
    assert_eq!(all[a], 23);
    let mut all = all;
    all[(a + b) / 2] ^= 1;
    let mut out = vec![];
    let mut off = 0;
    for c in &t.s { out.push(all[off..off + c.len()].to_vec()); off += c.len(); }
    out
}

const SECRETS: &str = "X-Key: SECRETMARK";

fn no_secrets(e: &str) { assert!(!e.contains("SECRETMARK") && !e.contains("BODYMARK"), "{e}"); }

fn check_bad(t: &Trace, alert_type: u8, writes: usize, alert_len: usize) {
    let e = run_fetch_with(t, bad(t), URL, SECRETS, Some(b"BODYMARK")).unwrap_err();
    assert!(e.starts_with("TLS with localhost: ") && e.contains("failed authentication"), "{e}");
    no_secrets(&e);
    let w = written();
    assert_eq!(w.len(), writes);
    assert_eq!(w.last().unwrap()[0], alert_type, "the alert record is written last");
    assert_eq!(w.last().unwrap().len(), alert_len, "an alert only, not request data");
    assert!(closed());
}

fn check_cut(t: &Trace) {
    let e = run_fetch_with(t, cut(t), URL, SECRETS, Some(b"BODYMARK")).unwrap_err();
    assert!(e.contains(tls::CUT), "{e}");
    no_secrets(&e);
    assert!(closed());
}

#[test]
fn localhost_resolves_without_dns() {
    assert_eq!(net::resolve("localhost"), Ok(vec![[127, 0, 0, 1]]));
    assert_eq!(net::resolve("LOCALHOST"), Ok(vec![[127, 0, 0, 1]]));
}

#[test]
fn https_tls13_trace() {
    let t = tls13();
    check_full(&t, t.s.clone(), 23);
}

#[test]
fn https_tls12_trace() {
    let t = tls12();
    // Split the first flight at an odd offset inside the ServerHello record.
    let mut chunks = t.s.clone();
    let first = chunks.remove(0);
    let (a, b) = first.split_at(7);
    chunks.insert(0, b.to_vec());
    chunks.insert(0, a.to_vec());
    check_full(&t, chunks, 21);
}

#[test]
fn https_cut_before_close() { check_cut(&tls13()); }

#[test]
fn https_bad_record() { check_bad(&tls13(), 23, 3, 24); }

#[test]
fn https_tls12_cut() { check_cut(&tls12()); }

#[test]
fn https_tls12_bad_record() { check_bad(&tls12(), 21, 4, 23); }

#[test]
fn http_plain_unchanged() {
    let t = tls13();
    let resp = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi".to_vec();
    let r = run_fetch(&t, vec![resp], "http://localhost:8080/x").unwrap();
    assert_eq!(r, (200, b"hi".to_vec()));
    let u = http::parse_url("http://localhost:8080/x").unwrap();
    assert_eq!(written()[0], http::request("GET", &u, "", None));
    sys::SCRIPT.with(|s| assert_eq!(s.borrow().random_calls, 0));
}
