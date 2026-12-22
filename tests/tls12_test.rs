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

use sha2::Alg;
use tls12::{key_block, master_secret, prf, verify_data, Keys12, Suite12};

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
