#[path = "../src/mailnet.rt"]
mod mailnet;
#[path = "../src/imap.rt"]
mod imap;
#[path = "../src/smtp.rt"]
mod smtp;
#[path = "../src/join.rt"]
mod join;
#[path = "../src/net.rt"]
mod net;
#[path = "../src/dhcp.rt"]
mod dhcp;
#[path = "../src/dns.rt"]
mod dns;
#[path = "../src/http.rt"]
mod http;
#[path = "../src/sntp.rt"]
mod sntp;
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
#[path = "../src/mime.rt"]
mod mime;

// Stand-in for sys.rt. Scripted (default): only 127.0.0.1 connects, reads replay queued
// chunks, nothing touches the network. Real (the AIS_MAIL_PROBE test only): std sockets.
mod sys {
    use std::cell::RefCell;
    use std::collections::{HashMap, VecDeque};
    use std::io::{Read, Write};
    use std::net::{TcpStream, UdpSocket};
    use std::time::Duration;
    #[derive(Default)]
    pub struct Script {
        pub recv: VecDeque<Vec<u8>>,
        pub written: Vec<Vec<u8>>,
        pub closed: bool,
        pub real: bool,
        tcp: HashMap<i32, TcpStream>,
        udp: HashMap<i32, UdpSocket>,
        next: i32,
    }
    thread_local! { pub static SCRIPT: RefCell<Script> = RefCell::new(Script::default()); }
    fn real() -> bool { SCRIPT.with(|s| s.borrow().real) }
    pub struct IfInfo { pub up: bool, pub mac: [u8; 6], pub ip: [u8; 4], pub mask: [u8; 4] }
    pub fn if_up(_: &str, _: bool) -> i32 { -1 }
    pub fn if_info(_: &str) -> Option<IfInfo> { None }
    pub fn if_addr(_: &str, _: [u8; 4], _: [u8; 4]) -> i32 { -1 }
    pub fn route_default(_: &str, _: [u8; 4]) -> i32 { -1 }
    pub fn set_clock(_: u64, _: u32) -> i32 { -1 }
    pub fn udp_open(_: &str, _: u16) -> i32 {
        if !real() { return -1; }
        SCRIPT.with(|s| {
            let mut s = s.borrow_mut();
            s.next += 1;
            let fd = 100 + s.next;
            s.udp.insert(fd, UdpSocket::bind("0.0.0.0:0").unwrap());
            fd
        })
    }
    pub fn udp_send(fd: i32, ip: [u8; 4], port: u16, d: &[u8]) -> i32 {
        SCRIPT.with(|s| s.borrow().udp.get(&fd).map(|u| u.send_to(d, (std::net::Ipv4Addr::from(ip), port)).map(|_| 0).unwrap_or(-1)).unwrap_or(-1))
    }
    pub fn udp_recv(fd: i32, ms: u32) -> Option<(Vec<u8>, [u8; 4])> {
        SCRIPT.with(|s| {
            let s = s.borrow();
            let u = s.udp.get(&fd)?;
            u.set_read_timeout(Some(Duration::from_millis(ms.max(1) as u64))).ok()?;
            let mut b = [0u8; 2048];
            let (n, from) = u.recv_from(&mut b).ok()?;
            let ip = match from.ip() { std::net::IpAddr::V4(v) => v.octets(), _ => return None };
            Some((b[..n].to_vec(), ip))
        })
    }
    pub fn close(fd: i32) {
        SCRIPT.with(|s| {
            let mut s = s.borrow_mut();
            if fd == 7 { s.closed = true; }
            s.tcp.remove(&fd);
            s.udp.remove(&fd);
        })
    }
    pub fn tcp_connect(ip: [u8; 4], port: u16, ms: u32) -> i32 {
        if real() {
            return SCRIPT.with(|s| {
                let mut s = s.borrow_mut();
                match TcpStream::connect_timeout(&(ip, port).into(), Duration::from_millis(ms as u64)) {
                    Ok(t) => { s.next += 1; let fd = 100 + s.next; s.tcp.insert(fd, t); fd }
                    Err(_) => -111,
                }
            });
        }
        if ip != [127, 0, 0, 1] { return -1; }
        7
    }
    pub fn tcp_write(fd: i32, d: &[u8]) -> i32 {
        SCRIPT.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(t) = s.tcp.get_mut(&fd) { return if t.write_all(d).is_ok() { 0 } else { -104 }; }
            if fd != 7 { return -1; }
            if !d.is_empty() { s.written.push(d.to_vec()); }
            0
        })
    }
    pub fn tcp_recv(fd: i32, ms: u32) -> Result<Vec<u8>, i32> {
        SCRIPT.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(t) = s.tcp.get_mut(&fd) {
                t.set_read_timeout(Some(Duration::from_millis(ms.max(1) as u64))).map_err(|_| -5)?;
                let mut b = vec![0u8; 16384];
                return match t.read(&mut b) {
                    Ok(n) => { b.truncate(n); Ok(b) }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => Err(-110),
                    Err(_) => Err(-104),
                };
            }
            if fd != 7 { return Err(-1); }
            Ok(s.recv.pop_front().unwrap_or_default())
        })
    }
    pub fn random(n: usize) -> Option<Vec<u8>> {
        if !real() { return None; }
        let mut b = vec![0u8; n];
        std::fs::File::open("/dev/urandom").ok()?.read_exact(&mut b).ok()?;
        Some(b)
    }
}

fn script(chunks: &[&[u8]]) {
    sys::SCRIPT.with(|s| {
        let mut s = s.borrow_mut();
        s.recv = chunks.iter().map(|c| c.to_vec()).collect();
        s.written.clear();
        s.closed = false;
    });
}

fn written() -> String {
    sys::SCRIPT.with(|s| s.borrow().written.iter().map(|w| String::from_utf8_lossy(w).into_owned()).collect())
}

const PW: &str = "fake-password-for-tests";

#[test]
fn smtp_refuses_a_server_without_starttls() {
    script(&[b"220 hi\r\n", b"250-mail\r\n250 AUTH PLAIN\r\n"]);
    let e = mailnet::smtp_send("localhost", 587, "u@x.y", PW, "u@x.y", "d@e.f", b"body").unwrap_err();
    assert!(e.contains("does not offer STARTTLS"), "{e}");
    assert_eq!(written(), "EHLO ais\r\n");
    assert!(sys::SCRIPT.with(|s| s.borrow().closed));
}

#[test]
fn smtp_refuses_bytes_injected_before_tls() {
    script(&[b"220 hi\r\n", b"250-mail\r\n250 STARTTLS\r\n", b"220 go ahead\r\n250 AUTH PLAIN\r\n"]);
    let e = mailnet::smtp_send("localhost", 587, "u@x.y", PW, "u@x.y", "d@e.f", b"body").unwrap_err();
    assert!(e.contains("before TLS"), "{e}");
    assert_eq!(written(), "EHLO ais\r\nSTARTTLS\r\n");
}

#[test]
fn smtp_never_logs_in_before_tls() {
    // STARTTLS accepted: TLS must start before anything else is sent. Here it cannot
    // (no roots on the build host, no randomness in the script), so nothing else goes.
    script(&[b"220 hi\r\n", b"250-mail\r\n250-STARTTLS\r\n250 AUTH PLAIN\r\n", b"220 go ahead\r\n"]);
    let e = mailnet::smtp_send("localhost", 587, "u@x.y", PW, "u@x.y", "d@e.f", b"body").unwrap_err();
    assert!(e.contains("root certificates") || e.contains("randomness"), "{e}");
    let w = written();
    assert_eq!(w, "EHLO ais\r\nSTARTTLS\r\n");
    assert!(!w.contains("AUTH") && !w.contains(PW));
}

#[test]
fn smtp_shows_server_errors_masked() {
    script(&[b"554 go \x1b[31maway\r\n"]);
    let e = mailnet::smtp_send("localhost", 587, "u@x.y", PW, "u@x.y", "d@e.f", b"body").unwrap_err();
    assert_eq!(e, "localhost did not greet: 554 go ?[31maway");
    assert!(mailnet::smtp_send("localhost", 587, "u", PW, "bad", "d@e.f", b"x").is_err());
    assert!(mailnet::smtp_send("localhost", 587, "u", PW, "a@b.c", "d@e.f\r\nRCPT TO:<x@y.z>", b"x").is_err());
}

#[test]
fn imap_conversation_without_tls() {
    script(&[
        b"* OK ready\r\n",
        b"* 3 EXISTS\r\n* OK [UIDVALIDITY 1] ok\r\na1 OK [READ-ONLY] done\r\n",
        b"* 2 FETCH (RFC822.SIZE 500 BODY[HEADER.FIELDS (DATE FROM SUBJECT)] {12}\r\nSubject: b\r\n",
        b")\r\n* 3 FETCH (RFC822.SIZE 70 BODY[HEADER.FIELDS (DATE FROM SUBJECT)] {12}\r\nSubject: c\r\n)\r\n* 1 FETCH (RFC822.SIZE 9 BODY[HEADER.FIELDS (DATE FROM SUBJECT)] {12}\r\nSubject: a\r\n)\r\n* 4 EXISTS\r\na2 OK done\r\n",
        b"* 2 FETCH (UID 22 RFC822.SIZE 500)\r\na3 OK\r\n",
        b"* 2 FETCH (UID 22 BODY[] {5}\r\nhello)\r\na4 OK\r\n",
        b"a5 NO [NONEXISTENT] gone\x07\r\n",
        b"* BYE bye\r\na6 OK\r\n",
    ]);
    let link = mailnet::Link::connect("localhost", 143).unwrap();
    let mut im = mailnet::Imap::greet(link).unwrap();
    assert_eq!(im.login("u", PW).unwrap_err(), "refusing to log in without TLS");
    assert_eq!(written(), "");
    assert_eq!(im.examine().unwrap(), 3);
    let l = im.list(20).unwrap();
    assert_eq!(l.iter().map(|f| f.seq).collect::<Vec<_>>(), vec![3, 2, 1]);
    assert_eq!(l[0].size, Some(70));
    assert_eq!(l[1].data, b"Subject: b\r\n");
    assert_eq!(im.size(2).unwrap(), (22, 500));
    assert!(im.size(9).unwrap_err().contains("no message 9"));
    assert_eq!(im.fetch(22).unwrap(), b"hello");
    assert_eq!(im.fetch(23).unwrap_err(), "localhost: NO [NONEXISTENT] gone?");
    assert_eq!(im.fetch(24).unwrap_err(), "localhost closed the session: BYE bye");
    assert_eq!(written(), "a1 EXAMINE \"INBOX\"\r\n\
        a2 FETCH 1:3 (RFC822.SIZE BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT)]<0.8192>)\r\n\
        a3 FETCH 2 (UID RFC822.SIZE)\r\n\
        a4 UID FETCH 22 BODY.PEEK[]\r\n\
        a5 UID FETCH 23 BODY.PEEK[]\r\n\
        a6 UID FETCH 24 BODY.PEEK[]\r\n");
    im.logout();
}

#[test]
fn imap_greeting_must_be_ok() {
    script(&[b"* BYE too busy\r\n"]);
    let link = mailnet::Link::connect("localhost", 143).unwrap();
    assert_eq!(mailnet::Imap::greet(link).err().unwrap(), "localhost did not greet: BYE too busy");
    script(&[]);
    let link = mailnet::Link::connect("localhost", 143).unwrap();
    assert!(mailnet::Imap::greet(link).err().unwrap().contains("closed the connection"));
}

/// Opt-in, real network: AIS_MAIL_PROBE=1 bash tests/run.sh mailnet. TLS handshake, IMAP
/// CAPABILITY, SMTP EHLO and STARTTLS against mail.2gooddogs.com. Never logs in.
#[test]
fn probe_mail_server() {
    if std::env::var("AIS_MAIL_PROBE").as_deref() != Ok("1") {
        return;
    }
    sys::SCRIPT.with(|s| s.borrow_mut().real = true);
    // The host's CA bundle as concatenated DER, the format of the image's roots.der.
    let bundle = std::env::var("AIS_CA_BUNDLE").unwrap_or("/etc/ssl/certs/ca-certificates.crt".to_string());
    let pem = std::fs::read_to_string(&bundle).unwrap();
    let mut der = Vec::new();
    for block in pem.split("-----BEGIN CERTIFICATE-----").skip(1) {
        der.extend(mime::b64(block.split("-----END").next().unwrap().as_bytes()));
    }
    let roots = std::env::temp_dir().join(format!("mail_probe_roots_{}.der", std::process::id()));
    std::fs::write(&roots, der).unwrap();
    let r = mailnet::probe("mail.2gooddogs.com", 993, 587, roots.to_str().unwrap());
    let _ = std::fs::remove_file(&roots);
    let lines = r.unwrap();
    for l in &lines {
        eprintln!("probe: {l}");
    }
    assert!(lines.iter().any(|l| l == "smtp: STARTTLS offered: true"));
}

#[test]
fn list_shows_a_missing_message_as_unreadable() {
    script(&[
        b"* OK ready\r\n",
        b"* 3 EXISTS\r\na1 OK done\r\n",
        b"* 3 FETCH (RFC822.SIZE 70 BODY[HEADER.FIELDS (DATE FROM SUBJECT)]<0> {12}\r\nSubject: c\r\n)\r\n* 1 FETCH (RFC822.SIZE 9)\r\na2 OK done\r\n",
    ]);
    let mut im = mailnet::Imap::greet(mailnet::Link::connect("localhost", 143).unwrap()).unwrap();
    im.examine().unwrap();
    let l = im.list(20).unwrap();
    assert_eq!(l.iter().map(|f| f.seq).collect::<Vec<_>>(), vec![3, 2, 1]);
    assert!(l[1].data.is_empty() && l[2].data.is_empty());
    assert_eq!(mime::row(l[1].seq, &l[1].data, 80), "   2  (unreadable)");
}

#[test]
fn hostile_servers_hit_limits() {
    // 101 reply lines.
    let many = "250-x\r\n".repeat(100) + "250 x\r\n";
    script(&[b"220 hi\r\n", many.as_bytes()]);
    assert_eq!(mailnet::smtp_send("localhost", 587, "u@x.y", PW, "u@x.y", "d@e.f", b"b").unwrap_err(), "server sent too much");
    // A reply over 64 KiB in all.
    let long = "250-".to_string() + &"x".repeat(40_000) + "\r\n250-" + &"y".repeat(40_000) + "\r\n250 z\r\n";
    script(&[b"220 hi\r\n", long.as_bytes()]);
    assert_eq!(mailnet::smtp_send("localhost", 587, "u@x.y", PW, "u@x.y", "d@e.f", b"b").unwrap_err(), "server sent too much");
    // Untagged responses without end.
    let flood = "* OK x\r\n".repeat(1001);
    script(&[b"* OK ready\r\n", flood.as_bytes()]);
    let mut im = mailnet::Imap::greet(mailnet::Link::connect("localhost", 143).unwrap()).unwrap();
    assert_eq!(im.examine().unwrap_err(), "server sent too much");
    // A line that never ends, past the buffer.
    let chunk = vec![b'x'; 1 << 20];
    let mut chunks: Vec<&[u8]> = vec![b"* OK ready\r\n"];
    for _ in 0..20 { chunks.push(&chunk); }
    script(&chunks);
    let mut im = mailnet::Imap::greet(mailnet::Link::connect("localhost", 143).unwrap()).unwrap();
    assert_eq!(im.examine().unwrap_err(), "server sent too much");
}

#[test]
fn literal_plus_comes_from_the_capabilities() {
    script(&[b"* OK [CAPABILITY IMAP4rev1 LITERAL+] ready\r\n"]);
    let mut im = mailnet::Imap::greet(mailnet::Link::connect("localhost", 143).unwrap()).unwrap();
    assert_eq!(im.capabilities(), Ok(true));
    assert_eq!(written(), "");
    script(&[b"* OK ready\r\n", b"* CAPABILITY IMAP4rev1 IDLE\r\na1 OK done\r\n"]);
    let mut im = mailnet::Imap::greet(mailnet::Link::connect("localhost", 143).unwrap()).unwrap();
    assert_eq!(im.capabilities(), Ok(false));
    assert_eq!(written(), "a1 CAPABILITY\r\n");
}
