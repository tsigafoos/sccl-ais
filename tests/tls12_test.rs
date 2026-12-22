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

use sha2::Alg;
use tls12::{key_block, master_secret, prf, verify_data, Client as Client12, Keys12, State as S12, Suite12};
use tls13::{Client as Client13, Error, State as S13};

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn alg(s: &str) -> Alg {
    if s == "sha384" { Alg::Sha384 } else { Alg::Sha256 }
}

fn suite(s: &str) -> Suite12 {
    Suite12::from_id(u16::from_str_radix(s, 16).unwrap()).unwrap()
}

const DATA: &str = include_str!("data/tls12_vectors.txt");

fn lines(kind: &str) -> Vec<Vec<&'static str>> {
    DATA.lines().filter(|l| l.starts_with(kind)).map(|l| l.split(' ').skip(1).collect()).collect()
}

#[test]
fn prf_vectors() {
    let ls = lines("prf ");
    assert_eq!(ls.len(), 11);
    for f in ls {
        let got = prf(alg(f[0]), &unhex(f[1]), &unhex(f[2]), &unhex(f[3]), f[4].parse().unwrap());
        assert_eq!(got, unhex(f[5]), "{f:?}");
    }
}

#[test]
fn master_and_finished() {
    for f in lines("ms ") {
        assert_eq!(master_secret(alg(f[0]), &unhex(f[1]), &unhex(f[2])), unhex(f[3]));
    }
    for f in lines("fin ") {
        assert_eq!(verify_data(alg(f[0]), &unhex(f[1]), &unhex(f[2]), &unhex(f[3])), unhex(f[4]));
    }
}

#[test]
fn key_blocks() {
    let ls = lines("kb ");
    assert_eq!(ls.len(), 12);
    for f in ls {
        let s = suite(f[0]);
        let (c, sv) = key_block(s, &unhex(f[1]), &unhex(f[2]), &unhex(f[3]));
        assert_eq!((c.key, c.iv, c.seq), (unhex(f[4]), unhex(f[6]), 0));
        assert_eq!((sv.key, sv.iv, sv.seq), (unhex(f[5]), unhex(f[7]), 0));
        assert_eq!(c.suite, s);
    }
}

#[test]
fn records() {
    let ls = lines("rec ");
    assert_eq!(ls.len(), 156);
    for f in ls {
        let s = suite(f[0]);
        let (key, iv, seq, ty) = (unhex(f[1]), unhex(f[2]), f[3].parse::<u64>().unwrap(), f[4].parse::<u8>().unwrap());
        let (plain, rec) = (unhex(f[5]), unhex(f[6]));
        let mk = || Keys12 { suite: s, key: key.clone(), iv: iv.clone(), seq };
        let mut k = mk();
        assert_eq!(k.seal(ty, &plain).as_deref(), Some(&rec[..]), "seal {f:?}");
        assert_eq!(k.seq, seq + 1);
        let body = &rec[5..];
        let mut k = mk();
        assert_eq!(k.open(ty, body), Some(plain.clone()), "open");
        assert_eq!(k.seq, seq + 1);
        let mut bad = body.to_vec();
        *bad.last_mut().unwrap() ^= 1;
        let mut k = mk();
        assert_eq!(k.open(ty, &bad), None);
        assert_eq!(k.seq, seq);
        // wrong type changes the AAD
        assert_eq!(mk().open(ty ^ 1, body), None);
    }
}

#[test]
fn limits() {
    let mk = |id| Keys12 { suite: suite(id), key: vec![7; if id == "c02b" { 16 } else { 32 }], iv: vec![1; if id == "cca9" { 12 } else { 4 }], seq: 0 };
    for id in ["c02b", "cca9"] {
        let mut k = mk(id);
        assert_eq!(k.open(23, &vec![0u8; (1 << 14) + 2049]), None);
        assert_eq!(k.open(23, &[0u8; 7]), None);
        assert_eq!(k.open(23, &[0u8; 15]), None);
        assert!(k.seal(23, &vec![0u8; (1 << 14) + 1]).is_none());
        assert_eq!(k.seq, 0);
        k.seq = u64::MAX;
        assert!(k.seal(23, b"x").is_none());
        let mut j = mk(id);
        let r = j.seal(23, b"x").unwrap();
        k.seq = u64::MAX;
        assert_eq!(k.open(23, &r[5..]), None);
        assert_eq!(k.seq, u64::MAX);
    }
}

#[test]
fn suites() {
    let ids: [(u16, bool, usize, usize, Alg); 6] = [
        (0xc02b, false, 16, 4, Alg::Sha256),
        (0xc02c, false, 32, 4, Alg::Sha384),
        (0xcca9, false, 32, 12, Alg::Sha256),
        (0xc02f, true, 16, 4, Alg::Sha256),
        (0xc030, true, 32, 4, Alg::Sha384),
        (0xcca8, true, 32, 12, Alg::Sha256),
    ];
    for (id, rsa, kl, il, a) in ids {
        let s = Suite12::from_id(id).unwrap();
        assert_eq!((s.rsa(), s.key_len(), s.iv_len(), s.alg()), (rsa, kl, il, a));
    }
    assert!(Suite12::from_id(0x1301).is_none());
    assert!(Suite12::from_id(0xc013).is_none());
}

#[test]
fn plaintext_cap_replay_explicit() {
    // 16385-byte plaintext sealed straight through the AEAD (Keys12::seal refuses it).
    let aad = |seq: u64, n: usize| {
        let mut a = seq.to_be_bytes().to_vec();
        a.extend_from_slice(&[23, 3, 3, (n >> 8) as u8, n as u8]);
        a
    };
    let big = vec![9u8; (1 << 14) + 1];
    let mut k = Keys12 { suite: suite("c02b"), key: vec![7; 16], iv: vec![1; 4], seq: 0 };
    let mut body = 0u64.to_be_bytes().to_vec();
    body.extend(aesgcm::seal(&k.key, &[&k.iv[..], &body[..]].concat(), &aad(0, big.len()), &big));
    assert_eq!(k.open(23, &body), None);
    assert_eq!(k.seq, 0);
    let mut c = Keys12 { suite: suite("cca9"), key: vec![7; 32], iv: vec![1; 12], seq: 0 };
    let mut nonce = c.iv.clone();
    nonce[11] ^= 0; // seq 0
    let body = chacha::seal(&c.key, &nonce, &aad(0, big.len()), &big);
    assert_eq!(c.open(23, &body), None);
    assert_eq!(c.seq, 0);

    // replay: the same body at seq+1 fails (AAD binds seq; ChaCha nonce too).
    for (id, kl, il) in [("c02b", 16, 4), ("cca9", 32, 12)] {
        let mk = || Keys12 { suite: suite(id), key: vec![5; kl], iv: vec![2; il], seq: 0 };
        let rec = mk().seal(23, b"hello").unwrap();
        let mut k = mk();
        assert_eq!(k.open(23, &rec[5..]), Some(b"hello".to_vec()));
        assert_eq!(k.open(23, &rec[5..]), None);
        assert_eq!(k.seq, 1);
    }

    // GCM: an explicit nonce other than seq still opens (RFC 5288 3); the AAD seq stays bound.
    let mut k = Keys12 { suite: suite("c02b"), key: vec![7; 16], iv: vec![1; 4], seq: 3 };
    let ex = [0xaau8; 8];
    let mut body = ex.to_vec();
    body.extend(aesgcm::seal(&k.key, &[&k.iv[..], &ex[..]].concat(), &aad(3, 5), b"hello"));
    assert_eq!(k.open(23, &body), Some(b"hello".to_vec()));
    let mut k = Keys12 { suite: suite("c02b"), key: vec![7; 16], iv: vec![1; 4], seq: 4 };
    assert_eq!(k.open(23, &body), None);
}

// ---- the client state machine: a synthetic server built from tls12's own crypto, then live openssl ----

// Copied from tls13_test.rs (a shared test module is not worth adding).
fn b64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/').collect();
    let mut out = Vec::new();
    for ch in bytes.chunks(4) {
        let mut acc = 0u32;
        for (i, c) in ch.iter().enumerate() {
            acc |= (val(*c) as u32) << (18 - 6 * i);
        }
        for i in 0..ch.len() - 1 {
            out.push((acc >> (16 - 8 * i)) as u8);
        }
    }
    out
}

fn pem_blocks(pem: &str) -> Vec<Vec<u8>> {
    pem.split("-----BEGIN").skip(1).map(|b| b64(b.split("-----").nth(1).unwrap())).collect()
}

fn roots() -> Vec<x509::Cert> {
    vec![x509::parse(include_bytes!("data/tls/root.der")).unwrap()]
}

/// (tag, content) of the DER element at `*p`.
fn der(b: &[u8], p: &mut usize) -> (u8, Vec<u8>) {
    let tag = b[*p];
    let mut len = b[*p + 1] as usize;
    *p += 2;
    if len & 0x80 != 0 {
        let k = len & 0x7f;
        len = b[*p..*p + k].iter().fold(0, |a, x| a << 8 | *x as usize);
        *p += k;
    }
    let v = b[*p..*p + len].to_vec();
    *p += len;
    (tag, v)
}

/// (n, d) of the test RSA leaf key (PKCS#8).
fn rsa_key() -> (Vec<u8>, Vec<u8>) {
    let k = &pem_blocks(include_str!("data/tls/leaf_rsa.key"))[0];
    let mut p = 0;
    let (_, outer) = der(k, &mut p);
    let mut q = 0;
    der(&outer, &mut q);
    der(&outer, &mut q);
    let (_, octets) = der(&outer, &mut q);
    let mut r = 0;
    let (_, rsa) = der(&octets, &mut r);
    let mut s = 0;
    der(&rsa, &mut s);
    let (_, n) = der(&rsa, &mut s);
    der(&rsa, &mut s);
    let (_, d) = der(&rsa, &mut s);
    (n, d)
}

/// RSASSA-PSS-SHA256 signature, salt length 32, for a 2048-bit key.
fn pss_sign(n: &[u8], d: &[u8], msg: &[u8]) -> Vec<u8> {
    let salt = [0x5a; 32];
    let h = sha2::sha256(&[&[0u8; 8][..], &sha2::sha256(msg), &salt].concat());
    let mut db = vec![0u8; 256 - 32 - 32 - 2];
    db.push(1);
    db.extend_from_slice(&salt);
    let mut mask = Vec::new();
    for counter in 0u32.. {
        if mask.len() >= db.len() {
            break;
        }
        mask.extend(sha2::sha256(&[&h[..], &counter.to_be_bytes()].concat()));
    }
    for (x, m) in db.iter_mut().zip(mask) {
        *x ^= m;
    }
    db[0] &= 0x7f;
    let em = [db, h, vec![0xbc]].concat();
    let mont = bignum::Mont::new(&bignum::from_be(n)).unwrap();
    bignum::to_be(&mont.pow(&bignum::from_be(&em), &bignum::from_be(d)), 256)
}

fn hsm(ty: u8, body: &[u8]) -> Vec<u8> {
    let n = body.len();
    [vec![ty, (n >> 16) as u8, (n >> 8) as u8, n as u8], body.to_vec()].concat()
}

fn ext(t: u16, d: &[u8]) -> Vec<u8> {
    [t.to_be_bytes().to_vec(), (d.len() as u16).to_be_bytes().to_vec(), d.to_vec()].concat()
}

fn plain(ty: u8, body: &[u8]) -> Vec<u8> {
    [vec![ty, 3, 3, (body.len() >> 8) as u8, body.len() as u8], body.to_vec()].concat()
}

fn chain(name: &str) -> Vec<Vec<u8>> {
    match name {
        "ec" => pem_blocks(include_str!("data/tls/chain_ec.pem")),
        _ => pem_blocks(include_str!("data/tls/chain_rsa.pem")),
    }
}


fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn have_openssl() -> bool {
    std::process::Command::new("openssl").arg("version").output().map(|o| o.status.success()).unwrap_or(false)
}

/// An `openssl s_server`, killed on drop (also when an assert fails).
struct Server {
    child: std::process::Child,
    port: u16,
    log: std::path::PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.log);
    }
}

fn data_path(name: &str) -> String {
    format!("{}/data/tls/{name}", std::path::Path::new(file!()).parent().unwrap().display())
}

/// Starts s_server with `extra` args and waits until it accepts connections.
fn server(kind: &str, extra: &[&str]) -> Server {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let log = std::env::temp_dir().join(format!("tls12_srv_{}_{port}.log", std::process::id()));
    let f = std::fs::File::create(&log).unwrap();
    let child = std::process::Command::new("openssl")
        .args(["s_server", "-accept", &format!("127.0.0.1:{port}")])
        .args(["-cert", &data_path(&format!("leaf_{kind}.pem")), "-key", &data_path(&format!("leaf_{kind}.key"))])
        .args(["-cert_chain", &data_path("intermediate.pem"), "-www", "-quiet"])
        .args(extra)
        .stdout(f.try_clone().unwrap())
        .stderr(f)
        .stdin(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let srv = Server { child, port, log };
    let t = std::time::Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(t.elapsed().as_secs() < 5, "s_server did not start: {}", std::fs::read_to_string(&srv.log).unwrap_or_default());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    srv
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

const NOW: i64 = 1_800_000_000;
const CR: [u8; 32] = [7; 32];
const SID: [u8; 32] = [9; 32];
const CPRIV: [u8; 32] = [0x11; 32];
const SPRIV: [u8; 32] = [0x22; 32];
const SR: [u8; 32] = [0x33; 32];
const REQUEST: &[u8] = b"GET / HTTP/1.0\r\n\r\n";

fn sh12_full(suite: u16, compression: u8, exts: &[u8]) -> Vec<u8> {
    let mut b = vec![3, 3];
    b.extend_from_slice(&SR);
    b.push(32);
    b.extend_from_slice(&[5; 32]); // a session id: ignored
    b.extend_from_slice(&suite.to_be_bytes());
    b.push(compression);
    b.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    b.extend_from_slice(exts);
    hsm(2, &b)
}

fn sh12(suite: u16, exts: &[u8]) -> Vec<u8> {
    sh12_full(suite, 0, exts)
}

fn ok_exts() -> Vec<u8> {
    [ext(0xff01, &[0]), ext(11, &[1, 0]), ext(23, &[])].concat()
}

/// A tls13 client fed `first`, which must give State::Tls12, handed off to tls12. Also the ClientHello.
fn hand_off(first: &[u8]) -> (Client12, Vec<u8>) {
    let mut c = Client13::new("localhost", &CR, &SID, &CPRIV, NOW);
    let ch = c.take_output()[5..].to_vec();
    assert_eq!(c.recv(first, &roots()), Ok(()));
    assert_eq!(c.state(), S13::Tls12);
    (Client12::from_handoff(c.take_handoff().unwrap(), &roots()), ch)
}

/// A test-only TLS 1.2 server built from tls12's own crypto.
struct Srv12 {
    suite: Suite12,
    tr: Vec<u8>,
    master: Vec<u8>,
    /// Client-direction keys (to read the client), server-direction keys (to write).
    ck: Option<Keys12>,
    sk: Option<Keys12>,
}

impl Srv12 {
    fn new(ch: &[u8], sh: &[u8], id: u16) -> Srv12 {
        Srv12 { suite: Suite12::from_id(id).unwrap(), tr: [ch, sh].concat(), master: vec![], ck: None, sk: None }
    }

    fn add(&mut self, m: Vec<u8>) -> Vec<u8> {
        self.tr.extend_from_slice(&m);
        m
    }

    fn cert(&mut self, kind: &str) -> Vec<u8> {
        let mut list = Vec::new();
        for c in chain(kind) {
            list.extend_from_slice(&hsm(0, &c)[1..]);
        }
        self.add(hsm(11, &hsm(0, &list)[1..]))
    }

    fn params(group: u16) -> Vec<u8> {
        [vec![3], group.to_be_bytes().to_vec(), vec![32], x25519::public_key(&SPRIV)].concat()
    }

    fn ske(&mut self, params: &[u8], scheme: u16, sig: &[u8]) -> Vec<u8> {
        let body = [params, &scheme.to_be_bytes(), &(sig.len() as u16).to_be_bytes(), sig].concat();
        self.add(hsm(12, &body))
    }

    /// The RSA leaf's PSS-SHA256 signature over client_random || server_random || params.
    fn rsa_sig(params: &[u8]) -> Vec<u8> {
        let (n, d) = rsa_key();
        pss_sign(&n, &d, &[&CR[..], &SR, params].concat())
    }

    fn ske_rsa(&mut self) -> Vec<u8> {
        let p = Srv12::params(0x1d);
        let sig = Srv12::rsa_sig(&p);
        self.ske(&p, 0x0804, &sig)
    }

    fn shd(&mut self) -> Vec<u8> {
        self.add(hsm(14, &[]))
    }

    /// Checks the client's flight (CKE, CCS, Finished) and derives both directions' keys.
    fn flight(&mut self, out: &[u8]) {
        assert_eq!(&out[..5], &[22, 3, 3, 0, 37]);
        let cke = out[5..42].to_vec();
        assert_eq!(cke, hsm(16, &[vec![32], x25519::public_key(&CPRIV)].concat()));
        self.tr.extend_from_slice(&cke);
        let alg = self.suite.alg();
        let h = sha2::hash(alg, &self.tr);
        let pms = x25519::shared(&SPRIV, &x25519::public_key(&CPRIV)).unwrap();
        self.master = master_secret(alg, &pms, &h);
        let (ck, sk) = key_block(self.suite, &self.master, &CR, &SR);
        assert_eq!(&out[42..48], &[20, 3, 3, 0, 1, 1]);
        let mut ck = ck;
        assert_eq!(&out[48..51], &[22, 3, 3]);
        assert_eq!(((out[51] as usize) << 8 | out[52] as usize), out.len() - 53);
        let fin = ck.open(22, &out[53..]).expect("client Finished opens");
        assert_eq!(fin, hsm(20, &verify_data(alg, &self.master, b"client finished", &h)));
        self.tr.extend_from_slice(&fin);
        self.ck = Some(ck);
        self.sk = Some(sk);
    }

    fn fin(&self) -> Vec<u8> {
        let alg = self.suite.alg();
        hsm(20, &verify_data(alg, &self.master, b"server finished", &sha2::hash(alg, &self.tr)))
    }

    fn seal(&mut self, ty: u8, p: &[u8]) -> Vec<u8> {
        self.sk.as_mut().unwrap().seal(ty, p).unwrap()
    }

    /// Every record in `out`, opened with the client-direction keys.
    fn read(&mut self, out: &[u8]) -> Vec<(u8, Vec<u8>)> {
        let mut v = Vec::new();
        let mut p = 0;
        while p < out.len() {
            let n = (out[p + 3] as usize) << 8 | out[p + 4] as usize;
            let ty = out[p];
            v.push((ty, self.ck.as_mut().unwrap().open(ty, &out[p + 5..p + 5 + n]).expect("client record opens")));
            p += 5 + n;
        }
        v
    }
}

/// An RSA-suite client at WaitCcs (its flight read by the server).
fn at_ccs(id: u16) -> (Client12, Srv12) {
    let sh = sh12(id, &ok_exts());
    let (mut c, ch) = hand_off(&plain(22, &sh));
    assert_eq!(c.state(), S12::WaitCertificate);
    let mut s = Srv12::new(&ch, &sh, id);
    let msgs = [s.cert("rsa"), s.ske_rsa(), s.shd()].concat();
    assert_eq!(c.recv(&plain(22, &msgs), &roots()), Ok(()));
    assert_eq!(c.state(), S12::WaitCcs);
    s.flight(&c.take_output());
    (c, s)
}

fn connect(id: u16) -> (Client12, Srv12) {
    let (mut c, mut s) = at_ccs(id);
    let fin = s.fin();
    let rec = [plain(20, &[1]), s.seal(22, &fin)].concat();
    assert_eq!(c.recv(&rec, &roots()), Ok(()));
    assert_eq!(c.state(), S12::Connected);
    assert!(c.take_output().is_empty());
    (c, s)
}

/// The client failed with `want`, sent exactly the plaintext alert `alert` (or nothing), and stays failed.
fn plain_fail(c: &mut Client12, got: Result<(), Error>, want: Error, alert: Option<u8>) {
    assert_eq!(got, Err(want));
    assert_eq!(c.state(), S12::Failed);
    match alert {
        Some(a) => assert_eq!(c.take_output(), vec![21, 3, 3, 0, 2, 2, a]),
        None => assert!(c.take_output().is_empty()),
    }
    assert_eq!(c.recv(&[22, 3, 3, 0, 0], &roots()), Err(want));
    assert_eq!(c.send(b"x"), Err(want));
    assert!(c.take_output().is_empty());
}

/// As plain_fail, after our flight: the alert is encrypted.
fn enc_fail(c: &mut Client12, s: &mut Srv12, got: Result<(), Error>, want: Error, alert: u8) {
    assert_eq!(got, Err(want));
    assert_eq!(c.state(), S12::Failed);
    assert_eq!(s.read(&c.take_output()), vec![(21, vec![2, alert])]);
    assert_eq!(c.recv(&[], &roots()), Err(want));
    assert!(c.take_output().is_empty());
}

/// A ServerHello the tls12 client must refuse.
fn sh_fail(sh: &[u8], want: Error, alert: u8) {
    let (mut c, _) = hand_off(&plain(22, sh));
    let got = c.recv(&[], &roots());
    plain_fail(&mut c, got, want, Some(alert));
}

#[test]
fn synthetic_rsa_suites_connect() {
    for id in [0xc02f, 0xc030, 0xcca8] {
        let (mut c, mut s) = connect(id);
        assert_eq!(c.suite(), Suite12::from_id(id));
        c.send(REQUEST).unwrap();
        assert_eq!(s.read(&c.take_output()), vec![(23, REQUEST.to_vec())]);
        let resp = [s.seal(23, b"HTTP/1.0 200 ok\r\n"), s.seal(23, b"body"), s.seal(21, &[1, 0])].concat();
        assert_eq!(c.recv(&resp, &roots()), Ok(()));
        assert_eq!(c.take_app_data(), b"HTTP/1.0 200 ok\r\nbody");
        assert!(c.closed());
        assert_eq!(c.send(b"x"), Err(Error::Closed));
        c.close();
        assert_eq!(s.read(&c.take_output()), vec![(21, vec![1, 0])]);
        c.close();
        assert!(c.take_output().is_empty()); // once only
    }
}

#[test]
fn whole_flight_in_the_server_hello_record() {
    // ServerHello..ServerHelloDone in one record: tls13 hands off the rest (hs_rest), tls12 answers at once.
    let id = 0xc02f;
    let sh = sh12(id, &ok_exts());
    let mut c13 = Client13::new("localhost", &CR, &SID, &CPRIV, NOW);
    let ch = c13.take_output()[5..].to_vec();
    let mut s = Srv12::new(&ch, &sh, id);
    // ServerHello and Certificate in one record (the Certificate becomes hs_rest), then a second
    // record split in two: its start is buffered by tls13 (records), the rest arrives after Tls12.
    let rec = [plain(22, &[sh.clone(), s.cert("rsa")].concat()), plain(22, &[s.ske_rsa(), s.shd()].concat())].concat();
    let cut = rec.len() - 100;
    assert_eq!(c13.recv(&rec[..cut], &roots()), Ok(()));
    assert_eq!(c13.state(), S13::Tls12);
    assert_eq!(c13.recv(&rec[cut..], &roots()), Ok(()));
    let mut c = Client12::from_handoff(c13.take_handoff().unwrap(), &roots());
    assert_eq!(c.state(), S12::WaitCcs);
    s.flight(&c.take_output());
}

#[test]
fn send_before_connected_is_refused() {
    let (mut c, _) = at_ccs(0xc02f);
    assert_eq!(c.send(b"secret"), Err(Error::Unexpected));
    assert!(c.take_output().is_empty());
}

#[test]
fn sh_without_ems() {
    sh_fail(&sh12(0xc02f, &[ext(0xff01, &[0]), ext(11, &[1, 0])].concat()), Error::NoExtendedMasterSecret, 40);
    // No extensions block at all: tls13's ServerHello parser already refuses it (decode_error).
    let mut sh = sh12(0xc02f, &[]);
    sh.truncate(sh.len() - 2);
    sh[3] -= 2;
    let mut c = Client13::new("localhost", &CR, &SID, &CPRIV, NOW);
    let _ = c.take_output();
    assert_eq!(c.recv(&plain(22, &sh), &roots()), Err(Error::Decode));
}

#[test]
fn sh_unknown_extension() {
    sh_fail(&sh12(0xc02f, &[ok_exts(), ext(35, &[])].concat()), Error::UnsupportedExtension, 110);
    // key_share in a TLS 1.2 ServerHello: "anything else".
    let ks = ext(51, &[[0u8, 0x1d, 0, 32].to_vec(), x25519::public_key(&SPRIV)].concat());
    sh_fail(&sh12(0xc02f, &[ok_exts(), ks].concat()), Error::UnsupportedExtension, 110);
}

#[test]
fn sh_renegotiation_info_not_empty() {
    sh_fail(&sh12(0xc02f, &[ext(23, &[]), ext(0xff01, &[1, 0])].concat()), Error::IllegalParameter, 40);
}

#[test]
fn sh_other_checks() {
    sh_fail(&sh12(0x1301, &ok_exts()), Error::IllegalParameter, 47); // a TLS 1.3 suite
    sh_fail(&sh12(0x009c, &ok_exts()), Error::IllegalParameter, 47); // RSA key exchange
    sh_fail(&sh12_full(0xc02f, 1, &ok_exts()), Error::IllegalParameter, 47);
    sh_fail(&sh12(0xc02f, &[ok_exts(), ext(23, &[])].concat()), Error::IllegalParameter, 47); // duplicate
    sh_fail(&sh12(0xc02f, &[ext(23, &[]), ext(11, &[1, 1])].concat()), Error::IllegalParameter, 47);
    sh_fail(&sh12(0xc02f, &[ext(23, &[0])].concat()), Error::Decode, 50);
    // server_name, empty, is allowed.
    let (c, _) = hand_off(&plain(22, &sh12(0xc02f, &[ok_exts(), ext(0, &[])].concat())));
    assert_eq!(c.state(), S12::WaitCertificate);
}

#[test]
fn certificate_key_must_match_suite() {
    for (id, kind) in [(0xc02f, "ec"), (0xc02b, "rsa")] {
        let sh = sh12(id, &ok_exts());
        let (mut c, ch) = hand_off(&plain(22, &sh));
        let mut s = Srv12::new(&ch, &sh, id);
        let got = c.recv(&plain(22, &s.cert(kind)), &roots());
        plain_fail(&mut c, got, Error::IllegalParameter, Some(47));
    }
}

/// A client at WaitKeyExchange for suite `id` with the `kind` leaf.
fn at_ske(id: u16, kind: &str) -> (Client12, Srv12) {
    let sh = sh12(id, &ok_exts());
    let (mut c, ch) = hand_off(&plain(22, &sh));
    let mut s = Srv12::new(&ch, &sh, id);
    assert_eq!(c.recv(&plain(22, &s.cert(kind)), &roots()), Ok(()));
    assert_eq!(c.state(), S12::WaitKeyExchange);
    (c, s)
}

#[test]
fn ske_group_p256() {
    let (mut c, mut s) = at_ske(0xc02f, "rsa");
    let mut params = vec![3, 0, 0x17, 65, 4];
    params.extend_from_slice(&[1; 64]);
    let sig = Srv12::rsa_sig(&params);
    let got = c.recv(&plain(22, &s.ske(&params, 0x0804, &sig)), &roots());
    plain_fail(&mut c, got, Error::IllegalParameter, Some(47));
}

#[test]
fn ske_pss_scheme_with_ec_key() {
    let (mut c, mut s) = at_ske(0xc02b, "ec");
    let got = c.recv(&plain(22, &s.ske(&Srv12::params(0x1d), 0x0804, &[0; 64])), &roots());
    plain_fail(&mut c, got, Error::IllegalParameter, Some(47));
}

#[test]
fn ske_bad_signature() {
    let (mut c, mut s) = at_ske(0xc02f, "rsa");
    let p = Srv12::params(0x1d);
    let mut sig = Srv12::rsa_sig(&p);
    sig[100] ^= 1;
    let got = c.recv(&plain(22, &s.ske(&p, 0x0804, &sig)), &roots());
    plain_fail(&mut c, got, Error::DecryptError, Some(51));
    // A good signature over other params (another point) fails too.
    let (mut c, mut s) = at_ske(0xc02f, "rsa");
    let sig = Srv12::rsa_sig(&Srv12::params(0x1d));
    let mut other = Srv12::params(0x1d);
    other[10] ^= 1;
    let got = c.recv(&plain(22, &s.ske(&other, 0x0804, &sig)), &roots());
    plain_fail(&mut c, got, Error::DecryptError, Some(51));
}

#[test]
fn certificate_request() {
    let (mut c, mut s) = at_ske(0xc02f, "rsa");
    let cr = hsm(13, &[1, 64, 0, 2, 4, 1, 0, 0]);
    let got = c.recv(&plain(22, &[s.ske_rsa(), cr].concat()), &roots());
    plain_fail(&mut c, got, Error::ClientCertRequested, None);
}

#[test]
fn server_hello_done_not_empty() {
    let (mut c, mut s) = at_ske(0xc02f, "rsa");
    let got = c.recv(&plain(22, &[s.ske_rsa(), hsm(14, &[0])].concat()), &roots());
    plain_fail(&mut c, got, Error::Decode, Some(50));
}

#[test]
fn out_of_order_messages() {
    // SKE before Certificate.
    let sh = sh12(0xc02f, &ok_exts());
    let (mut c, ch) = hand_off(&plain(22, &sh));
    let mut s = Srv12::new(&ch, &sh, 0xc02f);
    let got = c.recv(&plain(22, &s.ske_rsa()), &roots());
    plain_fail(&mut c, got, Error::Unexpected, Some(10));
    // SHD before SKE.
    let (mut c, mut s) = at_ske(0xc02f, "rsa");
    let got = c.recv(&plain(22, &s.shd()), &roots());
    plain_fail(&mut c, got, Error::Unexpected, Some(10));
    // CCS before our flight.
    let (mut c, _) = at_ske(0xc02f, "rsa");
    let got = c.recv(&plain(20, &[1]), &roots());
    plain_fail(&mut c, got, Error::Unexpected, Some(10));
}

#[test]
fn finished_before_ccs() {
    let (mut c, mut s) = at_ccs(0xc02f);
    let fin = s.fin();
    let got = c.recv(&plain(22, &fin), &roots());
    enc_fail(&mut c, &mut s, got, Error::Unexpected, 10);
}

#[test]
fn repeated_ccs() {
    let (mut c, mut s) = at_ccs(0xc02f);
    let got = c.recv(&[plain(20, &[1]), plain(20, &[1])].concat(), &roots());
    enc_fail(&mut c, &mut s, got, Error::Unexpected, 10);
}

#[test]
fn bad_server_verify_data() {
    let (mut c, mut s) = at_ccs(0xc02f);
    let mut fin = s.fin();
    fin[15] ^= 1;
    let got = c.recv(&[plain(20, &[1]), s.seal(22, &fin)].concat(), &roots());
    enc_fail(&mut c, &mut s, got, Error::DecryptError, 51);
}

#[test]
fn app_data_before_finished() {
    let (mut c, mut s) = at_ccs(0xc02f);
    let got = c.recv(&[plain(20, &[1]), s.seal(23, b"early")].concat(), &roots());
    enc_fail(&mut c, &mut s, got, Error::Unexpected, 10);
    assert!(c.take_app_data().is_empty());
}

#[test]
fn close_notify_before_connected() {
    let (mut c, _) = at_ske(0xc02f, "rsa");
    let got = c.recv(&plain(21, &[1, 0]), &roots());
    plain_fail(&mut c, got, Error::Alert(0), None);
}

#[test]
fn record_overflow() {
    // Before the server's CCS: plaintext over 2^14.
    let (mut c, _) = at_ske(0xc02f, "rsa");
    let got = c.recv(&[22, 3, 3, 0x40, 0x01], &roots());
    plain_fail(&mut c, got, Error::RecordOverflow, Some(22));
    // After it: a body over 2^14 + 2048, refused on the header.
    let (mut c, mut s) = at_ccs(0xc02f);
    let got = c.recv(&[plain(20, &[1]), vec![23, 3, 3, 0x48, 0x01]].concat(), &roots());
    enc_fail(&mut c, &mut s, got, Error::RecordOverflow, 22);
    // A body within 2^14 + 2048 that would hold more than 2^14 plaintext bytes.
    for id in [0xc02f, 0xcca8] {
        let (mut c, mut s) = connect(id);
        let lead = if id == 0xcca8 { 0 } else { 8 };
        let n = 16384 + 1 + lead + 16;
        let mut rec = vec![23, 3, 3, (n >> 8) as u8, n as u8];
        rec.resize(5 + n, 0);
        let got = c.recv(&rec, &roots());
        enc_fail(&mut c, &mut s, got, Error::RecordOverflow, 22);
    }
}

#[test]
fn flipped_tag_after_ccs() {
    let (mut c, mut s) = at_ccs(0xc02f);
    let fin = s.fin();
    let mut rec = s.seal(22, &fin);
    *rec.last_mut().unwrap() ^= 1;
    let got = c.recv(&[plain(20, &[1]), rec].concat(), &roots());
    enc_fail(&mut c, &mut s, got, Error::BadRecordMac, 20);
}

#[test]
fn hello_request_when_connected() {
    let (mut c, mut s) = connect(0xcca8);
    let hr = s.seal(22, &hsm(0, &[]));
    assert_eq!(c.recv(&hr, &roots()), Ok(()));
    assert_eq!(c.state(), S12::Connected);
    assert_eq!(s.read(&c.take_output()), vec![(21, vec![1, 100])]);
    let data = s.seal(23, b"still here");
    assert_eq!(c.recv(&data, &roots()), Ok(()));
    assert_eq!(c.take_app_data(), b"still here");
    // Any other handshake message when Connected is unexpected.
    let m = s.seal(22, &hsm(4, &[0; 8]));
    let got = c.recv(&m, &roots());
    enc_fail(&mut c, &mut s, got, Error::Unexpected, 10);
}

#[test]
fn second_server_hello() {
    let sh = sh12(0xc02f, &ok_exts());
    let (mut c, _) = hand_off(&plain(22, &sh));
    assert_eq!(c.state(), S12::WaitCertificate);
    let got = c.recv(&plain(22, &sh), &roots());
    plain_fail(&mut c, got, Error::Unexpected, Some(10));
}

#[test]
fn certificate_twice() {
    let (mut c, mut s) = at_ske(0xc02f, "rsa");
    let got = c.recv(&plain(22, &s.cert("rsa")), &roots());
    plain_fail(&mut c, got, Error::Unexpected, Some(10));
}

#[test]
fn ske_all_zero_point() {
    // Correctly signed, so the point itself is refused (x25519 gives an all-zero secret).
    let (mut c, mut s) = at_ske(0xc02f, "rsa");
    let mut params = vec![3, 0, 0x1d, 32];
    params.extend_from_slice(&[0; 32]);
    let sig = Srv12::rsa_sig(&params);
    let got = c.recv(&plain(22, &[s.ske(&params, 0x0804, &sig), s.shd()].concat()), &roots());
    plain_fail(&mut c, got, Error::IllegalParameter, Some(47));
}

#[test]
fn encrypted_alert_after_ccs() {
    let (mut c, mut s) = at_ccs(0xc02f);
    let got = c.recv(&[plain(20, &[1]), s.seal(21, &[2, 40])].concat(), &roots());
    assert_eq!(got, Err(Error::Alert(40)));
    assert_eq!(c.state(), S12::Failed);
    assert!(c.take_output().is_empty());
    assert_eq!(c.recv(&[], &roots()), Err(Error::Alert(40)));
    assert_eq!(c.send(b"x"), Err(Error::Alert(40)));
    assert!(c.take_output().is_empty());
}

#[test]
fn unknown_record_type() {
    let (mut c, _) = at_ske(0xc02f, "rsa");
    let got = c.recv(&plain(24, &[1]), &roots());
    plain_fail(&mut c, got, Error::Unexpected, Some(10));
}

#[test]
fn ccs_body_not_one() {
    for body in [&[2u8][..], &[1, 1], &[]] {
        let (mut c, mut s) = at_ccs(0xc02f);
        let got = c.recv(&plain(20, body), &roots());
        enc_fail(&mut c, &mut s, got, Error::Unexpected, 10);
    }
}

#[test]
fn ccs_mid_handshake_fragment() {
    let (mut c, mut s) = at_ccs(0xc02f);
    let fin = s.fin();
    assert_eq!(c.recv(&plain(22, &fin[..2]), &roots()), Ok(()));
    let got = c.recv(&plain(20, &[1]), &roots());
    enc_fail(&mut c, &mut s, got, Error::Unexpected, 10);
}

#[test]
fn split_anywhere() {
    // The whole server side, fed one byte at a time.
    let id = 0xc030;
    let sh = sh12(id, &ok_exts());
    let mut c13 = Client13::new("localhost", &CR, &SID, &CPRIV, NOW);
    let ch = c13.take_output()[5..].to_vec();
    let mut s = Srv12::new(&ch, &sh, id);
    let first = plain(22, &[sh.clone(), s.cert("rsa"), s.ske_rsa(), s.shd()].concat());
    let mut i = 0;
    while c13.state() != S13::Tls12 {
        assert_eq!(c13.recv(&first[i..i + 1], &roots()), Ok(()));
        i += 1;
    }
    let mut c = Client12::from_handoff(c13.take_handoff().unwrap(), &roots());
    for b in &first[i..] {
        assert_eq!(c.recv(&[*b], &roots()), Ok(()));
    }
    s.flight(&c.take_output());
    let fin = s.fin();
    let rest = [plain(20, &[1]), s.seal(22, &fin), s.seal(23, b"hello")].concat();
    for b in &rest {
        assert_eq!(c.recv(&[*b], &roots()), Ok(()));
    }
    assert!(c.connected());
    assert_eq!(c.take_app_data(), b"hello");
}

// ---- live: tls13 hands off to tls12 against `openssl s_server -tls1_2`; a recorded trace ----

const LIVE_RANDOM: [u8; 32] = [0x41; 32];
const LIVE_SID: [u8; 32] = [0x42; 32];
const LIVE_PRIV: [u8; 32] = [0x43; 32];

/// tls13 until it hands off, then tls12: what tls.rt does, without its request logic.
enum Conn {
    V13(Client13),
    V12(Client12),
}

impl Conn {
    fn new(host: &str, random: &[u8], sid: &[u8], private: &[u8], now: i64) -> Conn {
        Conn::V13(Client13::new(host, random, sid, private, now))
    }

    fn recv(&mut self, data: &[u8], roots: &[x509::Cert]) -> Result<(), Error> {
        match self {
            Conn::V12(c) => c.recv(data, roots),
            Conn::V13(c) => {
                c.recv(data, roots)?;
                if c.state() == S13::Tls12 {
                    let mut n = Client12::from_handoff(c.take_handoff().unwrap(), roots);
                    let r = n.recv(&[], roots);
                    *self = Conn::V12(n);
                    return r;
                }
                Ok(())
            }
        }
    }

    fn output(&mut self) -> Vec<u8> {
        match self {
            Conn::V13(c) => c.take_output(),
            Conn::V12(c) => c.take_output(),
        }
    }

    fn app(&mut self) -> Vec<u8> {
        match self {
            Conn::V13(c) => c.take_app_data(),
            Conn::V12(c) => c.take_app_data(),
        }
    }

    fn v12(&mut self) -> Option<&mut Client12> {
        match self {
            Conn::V12(c) => Some(c),
            _ => None,
        }
    }
}

struct Run {
    result: Result<(), Error>,
    state: Option<S12>,
    response: Vec<u8>,
    suite: Option<Suite12>,
    trace: Vec<(char, Vec<u8>)>,
}

/// Drives the clients over TCP: handshake, request when Connected, read until close or failure.
fn drive(port: u16, host: &str, now: i64) -> Run {
    use std::io::{Read, Write};
    let mut c = Conn::new(host, &LIVE_RANDOM, &LIVE_SID, &LIVE_PRIV, now);
    let roots = roots();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    let mut trace: Vec<(char, Vec<u8>)> = Vec::new();
    let mut response = Vec::new();
    let mut result = Ok(());
    let mut sent = false;
    let flush = |c: &mut Conn, s: &mut std::net::TcpStream, trace: &mut Vec<(char, Vec<u8>)>| {
        let o = c.output();
        if !o.is_empty() {
            trace.push(('c', o.clone()));
            let _ = s.write_all(&o);
        }
    };
    flush(&mut c, &mut s, &mut trace);
    let mut buf = [0u8; 4096];
    loop {
        let n = s.read(&mut buf).unwrap_or(0);
        if n == 0 {
            break;
        }
        trace.push(('s', buf[..n].to_vec()));
        let r = c.recv(&buf[..n], &roots);
        response.extend(c.app());
        if let Some(c12) = c.v12() {
            if c12.connected() && !sent {
                sent = true;
                c12.send(REQUEST).unwrap();
            }
        }
        flush(&mut c, &mut s, &mut trace);
        if r.is_err() {
            result = r;
            break;
        }
        if c.v12().map(|c12| c12.closed()).unwrap_or(false) {
            break;
        }
    }
    let (state, suite) = match c.v12() {
        Some(c12) => (Some(c12.state()), c12.suite()),
        None => (None, None),
    };
    Run { result, state, response, suite, trace }
}

/// The ServerKeyExchange signature scheme in the server's plaintext records.
fn ske_scheme(run: &Run) -> u16 {
    let bytes: Vec<u8> = run.trace.iter().filter(|(d, _)| *d == 's').flat_map(|(_, b)| b.clone()).collect();
    let mut hs = Vec::new();
    let mut p = 0;
    while p + 5 <= bytes.len() && bytes[p] == 22 {
        let n = (bytes[p + 3] as usize) << 8 | bytes[p + 4] as usize;
        hs.extend_from_slice(&bytes[p + 5..p + 5 + n]);
        p += 5 + n;
    }
    let mut q = 0;
    while q + 4 <= hs.len() {
        let n = (hs[q + 1] as usize) << 16 | (hs[q + 2] as usize) << 8 | hs[q + 3] as usize;
        if hs[q] == 12 {
            return u16::from_be_bytes([hs[q + 40], hs[q + 41]]);
        }
        q += 4 + n;
    }
    panic!("no ServerKeyExchange");
}

fn write_trace(path: &str, now: i64, run: &Run) {
    let mut t = format!(
        "# recorded against openssl s_server -tls1_2 (EC leaf, ECDHE-ECDSA-CHACHA20-POLY1305); c = client sent, s = client received\nhost localhost\nrandom {}\nsession_id {}\nprivate {}\nnow {now}\n",
        hex(&LIVE_RANDOM),
        hex(&LIVE_SID),
        hex(&LIVE_PRIV)
    );
    t.push_str(&format!("r {}\n", hex(&run.response)));
    for (d, b) in &run.trace {
        t.push_str(&format!("{d} {}\n", hex(b)));
    }
    std::fs::write(path, t).unwrap();
}

fn ok_run(run: &Run, what: &str) {
    assert_eq!(run.result, Ok(()), "{what}");
    assert_eq!(run.state, Some(S12::Closed), "{what}");
    assert!(run.response.starts_with(b"HTTP/1.0 200 ok"), "{what}: {:?}", String::from_utf8_lossy(&run.response));
}

#[test]
fn live_openssl_tls12() {
    if !have_openssl() {
        eprintln!("live_openssl_tls12: openssl not on PATH, skipped");
        return;
    }
    let suites = [
        ("ec", "ECDHE-ECDSA-AES128-GCM-SHA256", 0xc02b),
        ("ec", "ECDHE-ECDSA-AES256-GCM-SHA384", 0xc02c),
        ("ec", "ECDHE-ECDSA-CHACHA20-POLY1305", 0xcca9),
        ("rsa", "ECDHE-RSA-AES128-GCM-SHA256", 0xc02f),
        ("rsa", "ECDHE-RSA-AES256-GCM-SHA384", 0xc030),
        ("rsa", "ECDHE-RSA-CHACHA20-POLY1305", 0xcca8),
    ];
    for (kind, name, id) in suites {
        let srv = server(kind, &["-tls1_2", "-groups", "X25519", "-cipher", name]);
        let now = unix_now();
        let run = drive(srv.port, "localhost", now);
        ok_run(&run, name);
        assert_eq!(run.suite, Suite12::from_id(id), "{name}");
        if id == 0xcca9 {
            if let Ok(p) = std::env::var("TLS12_RECORD_TRACE") {
                write_trace(&p, now, &run);
            }
        }
    }
    // Signature scheme variants.
    for (kind, sigalgs, scheme) in [("ec", "ECDSA+SHA384", 0x0503), ("rsa", "RSA+SHA256", 0x0401), ("rsa", "rsa_pss_rsae_sha256", 0x0804)] {
        let srv = server(kind, &["-tls1_2", "-groups", "X25519", "-sigalgs", sigalgs]);
        let run = drive(srv.port, "localhost", unix_now());
        ok_run(&run, sigalgs);
        assert_eq!(ske_scheme(&run), scheme, "{sigalgs}");
    }

    // wrong host: bad_certificate (42) to the server.
    let srv = server("rsa", &["-tls1_2", "-msg"]);
    let run = drive(srv.port, "example.com", unix_now());
    assert_eq!(run.result, Err(Error::Certificate(x509::Error::HostnameMismatch)));
    assert_eq!(run.trace.last().unwrap(), &('c', vec![21, 3, 3, 0, 2, 2, 42]));
    drop(srv);

    // no extended master secret.
    let srv = server("rsa", &["-tls1_2", "-no_ems"]);
    let run = drive(srv.port, "localhost", unix_now());
    assert_eq!(run.result, Err(Error::NoExtendedMasterSecret));
    assert_eq!(run.trace.last().unwrap(), &('c', vec![21, 3, 3, 0, 2, 2, 40]));
    drop(srv);

    // CBC only, and an ECDSA suite with an RSA certificate: no common suite, the server refuses (40).
    let srv = server("rsa", &["-tls1_2", "-cipher", "ECDHE-RSA-AES128-SHA"]);
    assert_eq!(drive(srv.port, "localhost", unix_now()).result, Err(Error::Alert(40)));
    drop(srv);
    let srv = server("rsa", &["-tls1_2", "-cipher", "ECDHE-ECDSA-AES128-GCM-SHA256"]);
    assert_eq!(drive(srv.port, "localhost", unix_now()).result, Err(Error::Alert(40)));
}

/// tls.rt end to end against a TLS 1.2 only server: start, feed, the request sent once, the full response.
#[test]
fn live_session_tls12() {
    use std::io::{Read, Write};
    if !have_openssl() {
        eprintln!("live_session_tls12: openssl not on PATH, skipped");
        return;
    }
    let srv = server("ec", &["-tls1_2"]);
    let rnd = [LIVE_RANDOM, LIVE_SID, LIVE_PRIV].concat();
    let mut sess = tls::start("localhost", &rnd, unix_now(), REQUEST.to_vec()).unwrap();
    let roots = roots();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    s.write_all(&sess.output()).unwrap();
    let mut response = Vec::new();
    let mut buf = [0u8; 4096];
    while !sess.closed() {
        let n = s.read(&mut buf).unwrap();
        assert!(n > 0, "cut before close_notify");
        response.extend(sess.feed(&buf[..n], &roots).unwrap());
        s.write_all(&sess.output()).unwrap();
    }
    assert!(response.starts_with(b"HTTP/1.0 200 ok"), "{:?}", String::from_utf8_lossy(&response));
    assert!(String::from_utf8_lossy(&response).contains("</HTML>") || String::from_utf8_lossy(&response).contains("</html>"));
}

#[test]
fn trace12_replay() {
    let t = include_str!("data/tls/trace12_ecdsa_chacha.txt");
    let field = |k: &str| -> &str {
        t.lines().find_map(|l| l.strip_prefix(&format!("{k} "))).unwrap_or_else(|| panic!("no {k}"))
    };
    let now: i64 = field("now").parse().unwrap();
    let mut c = Conn::new(field("host"), &unhex(field("random")), &unhex(field("session_id")), &unhex(field("private")), now);
    let roots = roots();
    let lines: Vec<(char, Vec<u8>)> = t
        .lines()
        .filter_map(|l| {
            let (d, h) = l.split_once(' ')?;
            (d == "c" || d == "s").then(|| (d.chars().next().unwrap(), unhex(h)))
        })
        .collect();
    assert!(lines.len() > 4);
    assert_eq!(lines[0], ('c', c.output()));
    let mut app = Vec::new();
    let mut sent = false;
    let mut matched = 1;
    for (i, (d, b)) in lines.iter().enumerate().skip(1) {
        if *d == 's' {
            c.recv(b, &roots).unwrap();
            app.extend(c.app());
            if let Some(c12) = c.v12() {
                if c12.connected() && !sent {
                    sent = true;
                    c12.send(REQUEST).unwrap();
                }
            }
            let out = c.output();
            if !out.is_empty() {
                assert_eq!(lines[i + 1], ('c', out), "line {}", i + 1);
                matched += 1;
            }
        }
    }
    // Every client line in the trace was produced, none skipped.
    assert_eq!(matched, lines.iter().filter(|(d, _)| *d == 'c').count());
    let c12 = c.v12().unwrap();
    assert!(c12.closed());
    assert_eq!(c12.suite(), Some(Suite12::EcdsaChacha));
    assert!(app.starts_with(b"HTTP/1.0 200 ok"));
    assert_eq!(app, unhex(field("r")));
}
