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

use sha2::Alg;
use tls13::{
    client_hello, derive_secret, early_secret, expand_label, finished_verify_data, handshake_secret, master_secret,
    next_secret, Client, Error, Keys, State, Suite, Transcript,
};

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// The nth (from 0) value for (step, field) in RFC 8448 section 3.
fn rfc(step: &str, field: &str, nth: usize) -> Vec<u8> {
    let hits: Vec<&str> = include_str!("data/rfc8448_s3.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split(" | ").collect();
            (f.len() == 3 && f[0] == step && f[1] == field).then(|| f[2])
        })
        .collect();
    unhex(hits.get(nth).unwrap_or_else(|| panic!("no {step} | {field} #{nth}")))
}

fn hs_msgs() -> Vec<Vec<u8>> {
    vec![
        rfc("client: construct a ClientHello handshake message", "ClientHello", 0),
        rfc("server: construct a ServerHello handshake message", "ServerHello", 0),
        rfc("server: construct an EncryptedExtensions handshake message", "EncryptedExtensions", 0),
        rfc("server: construct a Certificate handshake message", "Certificate", 0),
        rfc("server: construct a CertificateVerify handshake message", "CertificateVerify", 0),
        rfc("server: construct a Finished handshake message", "Finished", 0),
    ]
}

struct Secrets {
    c_hs: Vec<u8>,
    s_hs: Vec<u8>,
    c_ap: Vec<u8>,
    s_ap: Vec<u8>,
}

fn schedule() -> Secrets {
    let a = Alg::Sha256;
    let msgs = hs_msgs();
    let mut t = Transcript::default();
    t.update(&msgs[0]);
    t.update(&msgs[1]);
    let h_hello = t.hash(a);
    for m in &msgs[2..] {
        t.update(m);
    }
    let h_sfin = t.hash(a);
    let early = early_secret(a);
    let shared = rfc("server: extract secret \"handshake\"", "IKM", 0);
    let hs = handshake_secret(a, &early, &shared);
    let ms = master_secret(a, &hs);
    Secrets {
        c_hs: derive_secret(a, &hs, b"c hs traffic", &h_hello),
        s_hs: derive_secret(a, &hs, b"s hs traffic", &h_hello),
        c_ap: derive_secret(a, &ms, b"c ap traffic", &h_sfin),
        s_ap: derive_secret(a, &ms, b"s ap traffic", &h_sfin),
    }
}

#[test]
fn rfc8448_schedule() {
    let a = Alg::Sha256;
    let early = early_secret(a);
    assert_eq!(early, rfc("server: extract secret \"early\"", "secret", 0));

    let shared = rfc("server: extract secret \"handshake\"", "IKM", 0);
    let c_priv = rfc("client: create an ephemeral x25519 key pair", "private key", 0);
    let s_pub = rfc("server: create an ephemeral x25519 key pair", "public key", 0);
    assert_eq!(x25519::shared(&c_priv, &s_pub).unwrap(), shared);
    let hs = handshake_secret(a, &early, &shared);
    assert_eq!(hs, rfc("server: extract secret \"handshake\"", "secret", 0));

    let msgs = hs_msgs();
    let mut t = Transcript::default();
    t.update(&msgs[0]);
    t.update(&msgs[1]);
    let h = t.hash(a);
    assert_eq!(h, rfc("server: derive secret \"tls13 c hs traffic\"", "hash", 0));
    assert_eq!(h, rfc("server: derive secret \"tls13 s hs traffic\"", "hash", 0));
    // The SHA-384 side runs too.
    assert_eq!(t.hash(Alg::Sha384), sha2::sha384(&[msgs[0].clone(), msgs[1].clone()].concat()));
    let c_hs = derive_secret(a, &hs, b"c hs traffic", &h);
    let s_hs = derive_secret(a, &hs, b"s hs traffic", &h);
    assert_eq!(c_hs, rfc("server: derive secret \"tls13 c hs traffic\"", "expanded", 0));
    assert_eq!(s_hs, rfc("server: derive secret \"tls13 s hs traffic\"", "expanded", 0));

    let ms = master_secret(a, &hs);
    assert_eq!(ms, rfc("server: extract secret \"master\"", "secret", 0));

    // Server Finished covers ClientHello..CertificateVerify.
    for m in &msgs[2..5] {
        t.update(m);
    }
    let h_cv = t.hash(a);
    // In the RFC's finished steps "hash" is the empty Expand-Label context; check finished_key instead.
    for (side, secret) in [("server", &s_hs), ("client", &c_hs)] {
        let step = format!("{side}: calculate finished \"tls13 finished\"");
        assert_eq!(&rfc(&step, "PRK", 0), secret);
        assert_eq!(expand_label(a, secret, b"finished", b"", 32), rfc(&step, "expanded", 0));
    }
    assert_eq!(
        finished_verify_data(a, &s_hs, &h_cv),
        rfc("server: calculate finished \"tls13 finished\"", "finished", 0)
    );
    t.update(&msgs[5]);
    let h_sfin = t.hash(a);
    assert_eq!(h_sfin, rfc("server: derive secret \"tls13 c ap traffic\"", "hash", 0));
    assert_eq!(
        finished_verify_data(a, &c_hs, &h_sfin),
        rfc("client: calculate finished \"tls13 finished\"", "finished", 0)
    );
    let c_ap = derive_secret(a, &ms, b"c ap traffic", &h_sfin);
    let s_ap = derive_secret(a, &ms, b"s ap traffic", &h_sfin);
    assert_eq!(c_ap, rfc("server: derive secret \"tls13 c ap traffic\"", "expanded", 0));
    assert_eq!(s_ap, rfc("server: derive secret \"tls13 s ap traffic\"", "expanded", 0));

    for (step, secret) in [
        ("server: derive write traffic keys for handshake data", &s_hs),
        ("server: derive write traffic keys for application data", &s_ap),
        ("server: derive read traffic keys for handshake data", &c_hs),
        ("client: derive write traffic keys for application data", &c_ap),
    ] {
        assert_eq!(&rfc(step, "PRK", 0), secret, "{step}");
        let key = expand_label(a, secret, b"key", b"", 16);
        let iv = expand_label(a, secret, b"iv", b"", 12);
        assert_eq!(key, rfc(step, "key expanded", 0), "{step}");
        assert_eq!(iv, rfc(step, "iv expanded", 0), "{step}");
        let k = Keys::new(Suite::Aes128GcmSha256, secret);
        assert_eq!((k.key, k.iv, k.seq), (key, iv, 0));
    }
}

#[test]
fn rfc8448_records() {
    let s = schedule();
    let aes = Suite::Aes128GcmSha256;
    let msgs = hs_msgs();

    let mut s_hs = Keys::new(aes, &s.s_hs);
    let rec = rfc("server: send handshake record", "complete record", 1);
    let (ty, pt) = s_hs.open(&rec).unwrap();
    assert_eq!(ty, 22);
    assert_eq!(pt, msgs[2..].concat());
    assert_eq!(pt, rfc("server: send handshake record", "payload", 1));
    assert_eq!(s_hs.seq, 1);

    let mut c_hs = Keys::new(aes, &s.c_hs);
    let fin = rfc("client: construct a Finished handshake message", "Finished", 0);
    assert_eq!(c_hs.seal(22, &fin), rfc("client: send handshake record", "complete record", 1));
    assert_eq!(c_hs.seq, 1);

    // Server application key: NewSessionTicket (seq 0), data (1), alert (2).
    let mut s_ap = Keys::new(aes, &s.s_ap);
    let (ty, pt) = s_ap.open(&rfc("server: send handshake record", "complete record", 2)).unwrap();
    assert_eq!((ty, pt), (22, rfc("server: construct a NewSessionTicket handshake message", "NewSessionTicket", 0)));
    let (ty, pt) = s_ap.open(&rfc("server: send application_data record", "complete record", 0)).unwrap();
    assert_eq!((ty, pt), (23, rfc("server: send application_data record", "payload", 0)));
    let (ty, pt) = s_ap.open(&rfc("server: send alert record", "complete record", 0)).unwrap();
    assert_eq!((ty, pt), (21, rfc("server: send alert record", "payload", 0)));
    assert_eq!(s_ap.seq, 3);

    // Client application key: data (seq 0), alert (1). Seal and open both.
    let mut c_ap = Keys::new(aes, &s.c_ap);
    let data = rfc("client: send application_data record", "payload", 0);
    let data_rec = rfc("client: send application_data record", "complete record", 0);
    assert_eq!(c_ap.seal(23, &data), data_rec);
    let alert = rfc("client: send alert record", "payload", 0);
    let alert_rec = rfc("client: send alert record", "complete record", 0);
    assert_eq!(c_ap.seal(21, &alert), alert_rec);
    let mut c_ap_r = Keys::new(aes, &s.c_ap);
    assert_eq!(c_ap_r.open(&data_rec), Some((23, data)));
    assert_eq!(c_ap_r.open(&alert_rec), Some((21, alert)));
    // Wrong sequence number: replaying the first record fails.
    assert_eq!(c_ap_r.open(&data_rec), None);
    assert_eq!(c_ap_r.seq, 2);
}

// Computed with Python `cryptography` (HKDFExpand with a hand-built HkdfLabel, AESGCM,
// ChaCha20Poly1305, nonce = iv XOR seq). Secret = 01 02 .. hash length; plaintext below, type 23.
const PT: &[u8] = b"rattle tls13 vector";
const AES256_KEY: &str = "ab56e7ea07eaef99986a0f0accb58f3ac7db5ce322196d9667722ed2a63d8a64";
const AES256_IV: &str = "fc4dc87e05fa4337db00ad3d";
const AES256_UPD: &str = "9e4bc452eeb9e7499109414487d6da7ce8db5b1aa75c7ef63008edb44e0dfbe3f7e1d8689e00d4e5859bb784f637fb74";
const AES256_REC_0: &str = "1703030024826e174aed82e546bad29e29767f7843fa20dd88a1a11b9ac6ccc8a6feedf1786075cfb2";
const AES256_REC_1: &str = "1703030024ada163ac87b39d873be23b1d39fe737ba7377214539e9eefd09ff4560255307c2d9a4ca2";
const AES256_REC_100000005: &str = "170303002477e5be28fdbf36363b3e5af963f5a11ec0d417d4697c8a343738e57e43c8fbc20a5e86b2";
const CHACHA_KEY: &str = "db41e1e1dfca2c286e8b260708507ec443640314513151be46574cdf061fb816";
const CHACHA_IV: &str = "fc73b522c6809e028f922c68";
const CHACHA_UPD: &str = "ebf1d6d4afa5f7dddc88b36831eeb3bc06442dd689b178268aba45a02bd81f07";
const CHACHA_REC_0: &str = "17030300246267d6d76c8c4c86a64dc8cd6a6ee5ff32f07442adfb656ae9ccf2d3ad02b28f6c8042d9";
const CHACHA_REC_1: &str = "17030300249bbac4959c1b9d22820bed8ceb4b554c6e46fb03bc499e6018c53abfaaa554750c277c1d";
const CHACHA_REC_100000005: &str = "1703030024e756abccaef4668ebfeeb3e4fd4ff906ca4ff02e485d8170ffa9540ff12b026b0d3d9cdf";

#[test]
fn other_suites() {
    assert_eq!(Suite::from_id(0x1301), Some(Suite::Aes128GcmSha256));
    assert_eq!(Suite::from_id(0x1302), Some(Suite::Aes256GcmSha384));
    assert_eq!(Suite::from_id(0x1303), Some(Suite::Chacha20Poly1305Sha256));
    assert_eq!(Suite::from_id(0x1304), None);
    assert_eq!(Suite::from_id(0x0000), None);
    let cases = [
        (Suite::Aes256GcmSha384, Alg::Sha384, 48, 32, AES256_KEY, AES256_IV, AES256_UPD, [AES256_REC_0, AES256_REC_1, AES256_REC_100000005]),
        (Suite::Chacha20Poly1305Sha256, Alg::Sha256, 32, 32, CHACHA_KEY, CHACHA_IV, CHACHA_UPD, [CHACHA_REC_0, CHACHA_REC_1, CHACHA_REC_100000005]),
    ];
    for (suite, alg, hl, kl, key, iv, upd, recs) in cases {
        assert_eq!(suite.alg(), alg);
        assert_eq!(suite.key_len(), kl);
        let secret: Vec<u8> = (1..=hl as u8).collect();
        assert_eq!(expand_label(alg, &secret, b"key", b"", kl), unhex(key));
        assert_eq!(expand_label(alg, &secret, b"iv", b"", 12), unhex(iv));
        assert_eq!(next_secret(alg, &secret), unhex(upd));
        let k = Keys::new(suite, &secret);
        assert_eq!((k.key.clone(), k.iv.clone(), k.seq), (unhex(key), unhex(iv), 0));
        for (seq, rec) in [0u64, 1, (1 << 32) + 5].into_iter().zip(recs) {
            let mut w = Keys::new(suite, &secret);
            w.seq = seq;
            assert_eq!(w.seal(23, PT), unhex(rec), "{suite:?} seq {seq}");
            assert_eq!(w.seq, seq + 1);
            let mut r = Keys::new(suite, &secret);
            r.seq = seq;
            assert_eq!(r.open(&unhex(rec)), Some((23, PT.to_vec())), "{suite:?} seq {seq}");
            assert_eq!(r.seq, seq + 1);
        }
    }
    assert_eq!(Suite::Aes128GcmSha256.alg(), Alg::Sha256);
    assert_eq!(Suite::Aes128GcmSha256.key_len(), 16);
}

/// A record sealed by hand over an arbitrary inner plaintext (for padding/size cases).
fn raw_record(k: &Keys, outer: u8, inner: &[u8]) -> Vec<u8> {
    let mut nonce = k.iv.clone();
    for (i, b) in k.seq.to_be_bytes().iter().enumerate() {
        nonce[4 + i] ^= b;
    }
    let n = inner.len() + 16;
    let hdr = vec![outer, 3, 3, (n >> 8) as u8, n as u8];
    [hdr.clone(), aesgcm::seal(&k.key, &nonce, &hdr, inner)].concat()
}

#[test]
fn records_reject() {
    let s = schedule();
    let aes = Suite::Aes128GcmSha256;
    let fresh = || Keys::new(aes, &s.s_hs);
    let good = rfc("server: send handshake record", "complete record", 1);

    // Flipped ciphertext bit, flipped tag bit, flipped header (AAD) bit.
    for at in [5, good.len() / 2, good.len() - 1, 2] {
        let mut bad = good.clone();
        bad[at] ^= 0x01;
        let mut k = fresh();
        assert_eq!(k.open(&bad), None, "flip at {at}");
        assert_eq!(k.seq, 0);
    }
    // Wrong outer type.
    for ty in [22u8, 21, 20, 0] {
        let mut bad = good.clone();
        bad[0] = ty;
        assert_eq!(fresh().open(&bad), None);
        assert_eq!(fresh().open(&raw_record(&fresh(), ty, b"x\x16")), None);
    }
    // Length field disagrees with the record.
    assert_eq!(fresh().open(&good[..good.len() - 1]), None);
    let mut longer = good.clone();
    longer.push(0);
    assert_eq!(fresh().open(&longer), None);

    // Padding: stripped; all zeros rejected.
    let k = fresh();
    assert_eq!(fresh().open(&raw_record(&k, 23, b"hi\x17\x00\x00\x00")), Some((23, b"hi".to_vec())));
    assert_eq!(fresh().open(&raw_record(&k, 23, b"\x16")), Some((22, vec![])));
    assert_eq!(fresh().open(&raw_record(&k, 23, &[0u8; 40])), None);
    assert_eq!(fresh().open(&raw_record(&k, 23, &[0u8; 1])), None);
    assert_eq!(fresh().open(&raw_record(&k, 23, &[])), None);

    // Sizes: ciphertext limit 2^14 + 256, inner plaintext limit 2^14 + 1 (content + type).
    let mut big = vec![0x41u8; 1 << 14];
    big.push(23);
    assert_eq!(fresh().open(&raw_record(&k, 23, &big)).map(|(t, p)| (t, p.len())), Some((23, 1 << 14)));
    let mut over = vec![0x41u8; (1 << 14) + 1];
    over.push(23);
    assert_eq!(fresh().open(&raw_record(&k, 23, &over)), None);
    // Padding counts toward the 2^14 + 1 inner limit (RFC 8446 5.4), not just the ciphertext limit.
    let mut padded = b"a\x17".to_vec();
    padded.resize((1 << 14) + 1, 0);
    assert_eq!(fresh().open(&raw_record(&k, 23, &padded)), Some((23, b"a".to_vec())));
    padded.push(0);
    assert_eq!(fresh().open(&raw_record(&k, 23, &padded)), None);
    padded.resize((1 << 14) + 256 - 16, 0);
    assert_eq!(fresh().open(&raw_record(&k, 23, &padded)), None);

    // Shorter than the tag, and shorter than a header.
    for n in [0usize, 1, 4, 5, 6, 20] {
        let mut r = vec![23u8, 3, 3, 0, n.saturating_sub(5) as u8];
        r.resize(n.max(5), 0xaa);
        r.truncate(n);
        assert_eq!(fresh().open(&r), None, "len {n}");
    }

    // Sealing an oversized plaintext gives nothing and leaves seq alone.
    let mut w = fresh();
    assert_eq!(w.seal(23, &vec![0u8; (1 << 14) + 1]), Vec::<u8>::new());
    assert_eq!(w.seq, 0);
    assert_eq!(w.seal(23, &vec![0u8; 1 << 14]).len(), 5 + (1 << 14) + 1 + 16);
    assert_eq!(w.seq, 1);
    // Exhausted sequence numbers.
    w.seq = u64::MAX;
    assert_eq!(w.seal(23, b"x"), Vec::<u8>::new());
    w.seq = u64::MAX;
    assert_eq!(w.open(&good), None);
}

#[test]
fn fuzz() {
    let s = schedule();
    let good = rfc("server: send handshake record", "complete record", 1);
    let mut x: u64 = 0x9e3779b97f4a7c15;
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for suite in [Suite::Aes128GcmSha256, Suite::Aes256GcmSha384, Suite::Chacha20Poly1305Sha256] {
        let mut k = Keys::new(suite, &s.s_hs[..]);
        for i in 0..3000 {
            let n = (rnd() % 301) as usize;
            let mut r: Vec<u8> = (0..n).map(|_| rnd() as u8).collect();
            // Half the time, a plausible header with a matching length.
            if i % 2 == 0 && n >= 5 {
                r[0] = 23;
                r[1] = 3;
                r[2] = 3;
                r[3] = ((n - 5) >> 8) as u8;
                r[4] = (n - 5) as u8;
            }
            assert_eq!(k.open(&r), None);
        }
        // Mutations of a real record.
        for _ in 0..1000 {
            let mut r = good.clone();
            let at = (rnd() as usize) % r.len();
            r[at] ^= (rnd() as u8) | 1;
            let _ = Keys::new(suite, &s.s_hs).open(&r);
        }
    }
}

// ---------------------------------------------------------------- handshake (Task 2)

#[test]
fn hello_bytes() {
    let public = x25519::public_key(&[0x11; 32]);
    let m = client_hello("example.com", &[1; 32], &[2; 32], &public);
    let mut p = 0usize;
    let mut take = |n: usize| {
        let v = m[p..p + n].to_vec();
        p += n;
        v
    };
    assert_eq!(take(1), [1]);
    assert_eq!(take(3), [0, 0, 211]);
    assert_eq!(take(2), [3, 3]);
    assert_eq!(take(32), [1; 32]);
    assert_eq!(take(1), [32]);
    assert_eq!(take(32), [2; 32]);
    // TLS 1.3 suites, then c02b c02c cca9 (ECDSA) and c02f c030 cca8 (RSA).
    assert_eq!(take(2), [0, 18]);
    assert_eq!(take(6), [0x13, 1, 0x13, 2, 0x13, 3]);
    assert_eq!(take(6), [0xc0, 0x2b, 0xc0, 0x2c, 0xcc, 0xa9]);
    assert_eq!(take(6), [0xc0, 0x2f, 0xc0, 0x30, 0xcc, 0xa8]);
    assert_eq!(take(2), [1, 0]);
    assert_eq!(take(2), [0, 120]);
    // server_name
    assert_eq!(take(4), [0, 0, 0, 16]);
    assert_eq!(take(5), [0, 14, 0, 0, 11]);
    assert_eq!(take(11), b"example.com");
    // supported_groups
    // supported_groups: x25519, secp256r1, secp384r1
    assert_eq!(take(12), [0, 10, 0, 8, 0, 6, 0, 0x1d, 0, 0x17, 0, 0x18]);
    // ec_point_formats: uncompressed only
    assert_eq!(take(6), [0, 11, 0, 2, 1, 0]);
    // signature_algorithms
    assert_eq!(take(6), [0, 13, 0, 18, 0, 16]);
    assert_eq!(take(16), [4, 3, 5, 3, 8, 4, 8, 5, 8, 6, 4, 1, 5, 1, 6, 1]);
    // extended_master_secret
    assert_eq!(take(4), [0, 23, 0, 0]);
    // supported_versions: 1.3, 1.2
    assert_eq!(take(9), [0, 43, 0, 5, 4, 3, 4, 3, 3]);
    // key_share
    assert_eq!(take(10), [0, 51, 0, 38, 0, 36, 0, 0x1d, 0, 32]);
    assert_eq!(take(32), public);
    // renegotiation_info: empty renegotiated_connection
    assert_eq!(take(5), [0xff, 1, 0, 1, 0]);
    assert_eq!(p, m.len());
    assert_eq!(m.len(), 215);

    let mut c = Client::new("example.com", &[1; 32], &[2; 32], &[0x11; 32], NOW);
    assert_eq!(c.take_output(), [vec![22, 3, 1, 0, 215], m].concat());
    assert_eq!(c.take_output(), Vec::<u8>::new());
    assert_eq!(c.state(), State::WaitServerHello);
    assert_eq!(c.suite(), None);
}

#[test]
fn bad_constructor_input_fails_before_sending() {
    let bad = [
        Client::new("example.com", &[1; 31], &[2; 32], &[0x11; 32], NOW),
        Client::new("example.com", &[1; 32], &[2; 33], &[0x11; 32], NOW),
        Client::new("example.com", &[1; 32], &[2; 32], &[], NOW),
        Client::new("example.com", &[1; 32], &[2; 32], &[0; 32], NOW),
        Client::with_hello(&rfc("client: construct a ClientHello handshake message", "ClientHello", 0), &[0x11; 16], "server", NOW),
    ];
    for mut c in bad {
        assert_eq!(c.state(), State::Failed);
        assert_eq!(c.take_output(), Vec::<u8>::new());
        assert_eq!(c.recv(&[22, 3, 3, 0, 0], &[]), Err(Error::IllegalParameter));
        assert_eq!(c.send(b"x"), Err(Error::IllegalParameter));
        c.close();
        assert_eq!(c.take_output(), Vec::<u8>::new());
    }
}

#[test]
fn rfc8448_replay() {
    let ch = rfc("client: construct a ClientHello handshake message", "ClientHello", 0);
    let private = rfc("client: create an ephemeral x25519 key pair", "private key", 0);
    let sh = rfc("server: send handshake record", "complete record", 0);
    let flight = rfc("server: send handshake record", "complete record", 1);
    let c_hs = schedule().c_hs;

    let mut c = Client::with_hello(&ch, &private, "server", 1500000000);
    assert_eq!(c.take_output(), rfc("client: send handshake record", "complete record", 0));
    assert_eq!(c.recv(&sh, &[]), Ok(()));
    assert_eq!(c.state(), State::WaitEncryptedExtensions);
    assert_eq!(c.suite(), Some(Suite::Aes128GcmSha256));
    assert_eq!(Suite::from_id(0x1301), c.suite());
    let err = c.recv(&flight, &[]).unwrap_err();
    assert!(matches!(err, Error::Certificate(_)), "{err:?}");
    // The RFC 8448 leaf has no SAN, and x509::verify_chain checks the host before the issuer,
    // so this is HostnameMismatch (bad_certificate), not UnknownIssuer (unknown_ca).
    assert_eq!(err, Error::Certificate(x509::Error::HostnameMismatch));
    assert_eq!(c.state(), State::Failed);
    let out = c.take_output();
    assert_eq!(Keys::new(Suite::Aes128GcmSha256, &c_hs).open(&out), Some((21, vec![2, 42])));
    assert_eq!(c.recv(b"more", &[]), Err(err));

    // The same bytes, one at a time.
    let mut d = Client::with_hello(&ch, &private, "server", 1500000000);
    d.take_output();
    let mut last = Ok(());
    for b in [sh, flight].concat() {
        last = d.recv(&[b], &[]);
    }
    assert_eq!(last, Err(err));
    assert_eq!(d.take_output(), out);
}

const NOW: i64 = 1_800_000_000;
const CPRIV: [u8; 32] = [0x11; 32];
const SPRIV: [u8; 32] = [0x22; 32];
const SUITES: [(Suite, u16); 3] =
    [(Suite::Aes128GcmSha256, 0x1301), (Suite::Aes256GcmSha384, 0x1302), (Suite::Chacha20Poly1305Sha256, 0x1303)];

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

fn key_share(group: u16, key: &[u8]) -> Vec<u8> {
    ext(51, &[group.to_be_bytes().to_vec(), (key.len() as u16).to_be_bytes().to_vec(), key.to_vec()].concat())
}

fn sh_exts() -> Vec<u8> {
    [ext(43, &[3, 4]), key_share(0x1d, &x25519::public_key(&SPRIV))].concat()
}

fn sh_msg(random: &[u8], sid: &[u8], suite: u16, compression: u8, exts: &[u8]) -> Vec<u8> {
    let mut b = vec![3, 3];
    b.extend_from_slice(random);
    b.push(sid.len() as u8);
    b.extend_from_slice(sid);
    b.extend_from_slice(&suite.to_be_bytes());
    b.push(compression);
    b.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    b.extend_from_slice(exts);
    hsm(2, &b)
}

fn default_sh(suite: u16) -> Vec<u8> {
    sh_msg(&[0x33; 32], &[9; 32], suite, 0, &sh_exts())
}

fn chain(name: &str) -> Vec<Vec<u8>> {
    match name {
        "ec" => pem_blocks(include_str!("data/tls/chain_ec.pem")),
        _ => pem_blocks(include_str!("data/tls/chain_rsa.pem")),
    }
}

/// A new client for "localhost" and its ClientHello message.
fn client() -> (Client, Vec<u8>) {
    let mut c = Client::new("localhost", &[7; 32], &[9; 32], &CPRIV, NOW);
    let out = c.take_output();
    let ch = out[5..].to_vec();
    (c, ch)
}

/// A test-only TLS 1.3 server built from the key schedule.
struct Srv {
    suite: Suite,
    alg: Alg,
    tr: Vec<u8>,
    hs: Vec<u8>,
    c_hs: Vec<u8>,
    s_hs: Vec<u8>,
    c_ap: Vec<u8>,
    s_ap: Vec<u8>,
    /// Server write keys (handshake, then application).
    w: Keys,
    /// For reading the client's records.
    r: Keys,
}

impl Srv {
    fn new(ch: &[u8], suite: Suite, sh: &[u8]) -> Srv {
        let alg = suite.alg();
        let tr = [ch, sh].concat();
        let shared = x25519::shared(&SPRIV, &x25519::public_key(&CPRIV)).unwrap();
        let hs = handshake_secret(alg, &early_secret(alg), &shared);
        let h = sha2::hash(alg, &tr);
        let c_hs = derive_secret(alg, &hs, b"c hs traffic", &h);
        let s_hs = derive_secret(alg, &hs, b"s hs traffic", &h);
        Srv {
            suite,
            alg,
            tr,
            w: Keys::new(suite, &s_hs),
            r: Keys::new(suite, &c_hs),
            hs,
            c_hs,
            s_hs,
            c_ap: vec![],
            s_ap: vec![],
        }
    }

    fn add(&mut self, m: Vec<u8>) -> Vec<u8> {
        self.tr.extend_from_slice(&m);
        m
    }

    fn ee(&mut self, exts: &[u8]) -> Vec<u8> {
        let body = [(exts.len() as u16).to_be_bytes().to_vec(), exts.to_vec()].concat();
        self.add(hsm(8, &body))
    }

    fn cert(&mut self, chain: &[Vec<u8>]) -> Vec<u8> {
        let mut list = Vec::new();
        for c in chain {
            list.extend_from_slice(&hsm(0, c)[1..]);
            list.extend_from_slice(&[0, 0]);
        }
        self.add(hsm(11, &[vec![0], hsm(0, &list)[1..].to_vec()].concat()))
    }

    fn cv_content(&self) -> Vec<u8> {
        [vec![0x20; 64], b"TLS 1.3, server CertificateVerify\0".to_vec(), sha2::hash(self.alg, &self.tr)].concat()
    }

    fn cv(&mut self, scheme: u16, sig: &[u8]) -> Vec<u8> {
        let body = [scheme.to_be_bytes().to_vec(), (sig.len() as u16).to_be_bytes().to_vec(), sig.to_vec()].concat();
        self.add(hsm(15, &body))
    }

    fn cv_rsa(&mut self) -> Vec<u8> {
        let (n, d) = rsa_key();
        let sig = pss_sign(&n, &d, &self.cv_content());
        self.cv(0x0804, &sig)
    }

    fn fin_data(&self) -> Vec<u8> {
        finished_verify_data(self.alg, &self.s_hs, &sha2::hash(self.alg, &self.tr))
    }

    fn fin_raw(&mut self, vd: &[u8]) -> Vec<u8> {
        let m = self.add(hsm(20, vd));
        let h = sha2::hash(self.alg, &self.tr);
        let ms = master_secret(self.alg, &self.hs);
        self.c_ap = derive_secret(self.alg, &ms, b"c ap traffic", &h);
        self.s_ap = derive_secret(self.alg, &ms, b"s ap traffic", &h);
        m
    }

    fn fin(&mut self) -> Vec<u8> {
        let vd = self.fin_data();
        self.fin_raw(&vd)
    }

    /// The whole default encrypted flight (RSA leaf), as one record.
    fn flight(&mut self) -> Vec<u8> {
        let msgs = [self.ee(&[]), self.cert(&chain("rsa")), self.cv_rsa(), self.fin()].concat();
        self.w.seal(22, &msgs)
    }

    /// Checks the client's CCS and Finished, then switches both directions to application keys.
    fn finish(&mut self, out: &[u8]) {
        assert_eq!(&out[..6], &[20, 3, 3, 0, 1, 1]);
        let vd = finished_verify_data(self.alg, &self.c_hs, &sha2::hash(self.alg, &self.tr));
        assert_eq!(self.r.open(&out[6..]), Some((22, hsm(20, &vd))));
        self.w = Keys::new(self.suite, &self.s_ap);
        self.r = Keys::new(self.suite, &self.c_ap);
    }

    /// Every record in `out`, opened with the client-direction keys.
    fn read(&mut self, out: &[u8]) -> Vec<(u8, Vec<u8>)> {
        let mut v = Vec::new();
        let mut p = 0;
        while p < out.len() {
            let n = 5 + ((out[p + 3] as usize) << 8 | out[p + 4] as usize);
            v.push(self.r.open(&out[p..p + n]).expect("client record opens"));
            p += n;
        }
        v
    }
}

/// A client and server at Connected.
fn connect(suite: Suite, id: u16) -> (Client, Srv) {
    let roots = roots();
    let (mut c, ch) = client();
    let sh = default_sh(id);
    let mut s = Srv::new(&ch, suite, &sh);
    assert_eq!(c.recv(&plain(22, &sh), &roots), Ok(()));
    assert_eq!(c.state(), State::WaitEncryptedExtensions);
    assert_eq!(c.recv(&plain(20, &[1]), &roots), Ok(()));
    let flight = s.flight();
    assert_eq!(c.recv(&flight, &roots), Ok(()));
    assert_eq!(c.state(), State::Connected);
    assert_eq!(c.suite(), Some(suite));
    s.finish(&c.take_output());
    (c, s)
}

#[test]
fn synthetic_server() {
    let roots = roots();
    for (suite, id) in SUITES {
        let (mut c, mut s) = connect(suite, id);
        // Application data both ways, the client side split into 2^14-byte records.
        c.send(b"hello").unwrap();
        assert_eq!(s.read(&c.take_output()), vec![(23, b"hello".to_vec())]);
        let big = vec![0x42u8; 40000];
        c.send(&big).unwrap();
        let recs = s.read(&c.take_output());
        assert_eq!(recs.iter().map(|r| r.1.len()).collect::<Vec<_>>(), vec![16384, 16384, 40000 - 32768]);
        assert_eq!(recs.iter().flat_map(|r| r.1.clone()).collect::<Vec<_>>(), big);
        let r = s.w.seal(23, b"world");
        assert_eq!(c.recv(&r, &roots), Ok(()));
        assert_eq!(c.take_app_data(), b"world");

        // NewSessionTicket: ignored.
        let nst = hsm(4, &[0, 0, 0x0e, 0x10, 1, 2, 3, 4, 2, 0xaa, 0xbb, 0, 3, 1, 2, 3, 0, 0]);
        let r = s.w.seal(22, &nst);
        assert_eq!(c.recv(&r, &roots), Ok(()));
        assert_eq!(c.take_output(), Vec::<u8>::new());

        // KeyUpdate(update_not_requested): new read key only.
        let r = s.w.seal(22, &hsm(24, &[0]));
        assert_eq!(c.recv(&r, &roots), Ok(()));
        assert_eq!(c.take_output(), Vec::<u8>::new());
        s.s_ap = next_secret(s.alg, &s.s_ap);
        s.w = Keys::new(suite, &s.s_ap);
        let r = s.w.seal(23, b"k1");
        assert_eq!(c.recv(&r, &roots), Ok(()));
        assert_eq!(c.take_app_data(), b"k1");

        // KeyUpdate(update_requested): the reply goes under the old write key, then both move.
        let r = s.w.seal(22, &hsm(24, &[1]));
        assert_eq!(c.recv(&r, &roots), Ok(()));
        assert_eq!(s.read(&c.take_output()), vec![(22, hsm(24, &[0]))]);
        s.s_ap = next_secret(s.alg, &s.s_ap);
        s.w = Keys::new(suite, &s.s_ap);
        s.c_ap = next_secret(s.alg, &s.c_ap);
        s.r = Keys::new(suite, &s.c_ap);
        c.send(b"after").unwrap();
        assert_eq!(s.read(&c.take_output()), vec![(23, b"after".to_vec())]);
        let r = s.w.seal(23, b"k2");
        assert_eq!(c.recv(&r, &roots), Ok(()));
        assert_eq!(c.take_app_data(), b"k2");

        // close_notify: Closed, later data ignored, sending refused.
        let r = [s.w.seal(21, &[1, 0]), s.w.seal(23, b"late")].concat();
        assert_eq!(c.recv(&r, &roots), Ok(()));
        assert_eq!(c.state(), State::Closed);
        assert_eq!(c.take_app_data(), Vec::<u8>::new());
        assert_eq!(c.recv(b"\x17\x03\x03", &roots), Ok(()));
        assert_eq!(c.send(b"x"), Err(Error::Closed));
        c.close();
        assert_eq!(s.read(&c.take_output()), vec![(21, vec![1, 0])]);

        // The client closing first.
        let (mut c, mut s) = connect(suite, id);
        c.close();
        assert_eq!(c.state(), State::Closed);
        assert_eq!(s.read(&c.take_output()), vec![(21, vec![1, 0])]);
        c.close();
        assert_eq!(c.take_output(), Vec::<u8>::new());
        assert_eq!(c.send(b"x"), Err(Error::Closed));
    }
    // Byte-at-a-time delivery, with SH and the flight in one stream.
    let (mut c, ch) = client();
    let sh = default_sh(0x1301);
    let mut s = Srv::new(&ch, Suite::Aes128GcmSha256, &sh);
    for b in [plain(22, &sh), s.flight()].concat() {
        assert_eq!(c.recv(&[b], &roots), Ok(()));
    }
    assert_eq!(c.state(), State::Connected);
    s.finish(&c.take_output());
    // Sending before the handshake is refused.
    let (mut c, _) = client();
    assert_eq!(c.send(b"x"), Err(Error::Unexpected));
}

/// Expect `got` to be `want`, with exactly the plaintext alert `code` queued.
#[track_caller]
fn plain_fail(c: &mut Client, got: Result<(), Error>, want: Error, code: u8) {
    assert_eq!(got, Err(want));
    assert_eq!(c.state(), State::Failed);
    assert_eq!(c.take_output(), vec![21, 3, 3, 0, 2, 2, code], "{want:?}");
    assert_eq!(c.recv(&[22, 3, 3, 0], &roots()), Err(want));
    assert_eq!(c.take_output(), Vec::<u8>::new());
}

/// Expect `got` to be `want`, with exactly one alert record `code` under the client's `keys`.
#[track_caller]
fn enc_fail(c: &mut Client, got: Result<(), Error>, want: Error, code: u8, keys: &mut Keys) {
    assert_eq!(got, Err(want));
    assert_eq!(c.state(), State::Failed);
    assert_eq!(keys.open(&c.take_output()), Some((21, vec![2, code])), "{want:?}");
    assert_eq!(c.send(b"x"), Err(want));
    assert_eq!(c.recv(&[], &roots()), Err(want));
    assert_eq!(c.take_output(), Vec::<u8>::new());
}

/// A client fed `sh` (as a plaintext record).
fn after_sh(sh: &[u8]) -> (Client, Result<(), Error>) {
    let (mut c, _) = client();
    let r = c.recv(&plain(22, sh), &roots());
    (c, r)
}

/// A client past a good ServerHello, and the server.
fn past_sh() -> (Client, Srv) {
    let (mut c, ch) = client();
    let sh = default_sh(0x1301);
    let s = Srv::new(&ch, Suite::Aes128GcmSha256, &sh);
    assert_eq!(c.recv(&plain(22, &sh), &roots()), Ok(()));
    (c, s)
}

/// A TLS 1.2 ServerHello: legacy_version `version`, no supported_versions, extended_master_secret.
fn sh12(version: [u8; 2], random: &[u8]) -> Vec<u8> {
    let mut m = sh_msg(random, &[9; 32], 0xc02f, 0, &ext(23, &[]));
    m[4..6].copy_from_slice(&version);
    m
}

#[test]
fn tls12_server_hello_hands_off() {
    let (mut c, ch) = client();
    let sh = sh12([3, 3], &[0x33; 32]);
    assert_eq!(c.recv(&plain(22, &sh), &roots()), Ok(()));
    assert_eq!(c.state(), State::Tls12);
    assert_eq!(c.take_output(), Vec::<u8>::new());
    // Terminal for tls13: no sending, close does nothing.
    assert_eq!(c.send(b"x"), Err(Error::Unexpected));
    c.close();
    assert_eq!(c.take_output(), Vec::<u8>::new());
    assert_eq!(c.state(), State::Tls12);
    let h = c.take_handoff().unwrap();
    assert_eq!(h.hello, ch);
    assert_eq!(h.server_hello, sh);
    assert_eq!(h.hs_rest, Vec::<u8>::new());
    assert_eq!(h.records, Vec::<u8>::new());
    assert_eq!(h.private, CPRIV.to_vec());
    assert_eq!(h.host, "localhost");
    assert_eq!(h.now, NOW);
    assert!(c.take_handoff().is_none());
    assert_eq!(c.recv(&[22], &roots()), Err(Error::Unexpected));
    assert_eq!(c.take_output(), Vec::<u8>::new());
}

#[test]
fn handoff_carries_trailing_bytes() {
    let (mut c, _) = client();
    let sh = sh12([3, 3], &[0x33; 32]);
    let cert = hsm(11, &[0, 0, 3, 0, 0, 0]);
    let partial = vec![22, 3, 3, 0, 40, 14, 0];
    // A complete record after the handoff point must not be processed either.
    let later = plain(22, &hsm(14, &[]));
    assert_eq!(c.recv(&[plain(22, &[sh.clone(), cert.clone()].concat()), later.clone()].concat(), &roots()), Ok(()));
    assert_eq!(c.state(), State::Tls12);
    assert_eq!(c.recv(&partial, &roots()), Ok(()));
    assert_eq!(c.take_output(), Vec::<u8>::new());
    let h = c.take_handoff().unwrap();
    assert_eq!(h.server_hello, sh);
    assert_eq!(h.hs_rest, cert);
    assert_eq!(h.records, [later, partial].concat());
    assert!(c.take_handoff().is_none());
}

#[test]
fn downgrade_sentinel_fails() {
    assert_eq!(Error::Downgrade.name(), "server signalled a TLS downgrade (possible attack)");
    assert_eq!(Error::NoExtendedMasterSecret.name(), "server does not support the extended master secret");
    for last in [1u8, 0] {
        let mut random = [0x33u8; 32];
        random[24..32].copy_from_slice(&[b'D', b'O', b'W', b'N', b'G', b'R', b'D', last]);
        let (mut c, r) = after_sh(&sh12([3, 3], &random));
        plain_fail(&mut c, r, Error::Downgrade, 47);
        assert!(c.take_handoff().is_none());
    }
    // Any other final byte is no sentinel.
    let mut random = [0x33u8; 32];
    random[24..32].copy_from_slice(b"DOWNGRD\x02");
    let (mut c, r) = after_sh(&sh12([3, 3], &random));
    assert_eq!(r, Ok(()));
    assert_eq!(c.state(), State::Tls12);
}

#[test]
fn tls11_fails() {
    let (mut c, r) = after_sh(&sh12([3, 2], &[0x33; 32]));
    plain_fail(&mut c, r, Error::ProtocolVersion, 70);
    // The sentinel does not matter when the version is refused anyway.
    let mut random = [0x33u8; 32];
    random[24..32].copy_from_slice(b"DOWNGRD\x00");
    let (mut c, r) = after_sh(&sh12([3, 2], &random));
    plain_fail(&mut c, r, Error::ProtocolVersion, 70);
}

#[test]
fn supported_versions_0303_fails() {
    let spub = x25519::public_key(&SPRIV);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0xc02f, 0, &[ext(43, &[3, 3]), ext(23, &[])].concat()));
    plain_fail(&mut c, r, Error::IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 0, &[ext(43, &[3, 3]), key_share(0x1d, &spub)].concat()));
    plain_fail(&mut c, r, Error::IllegalParameter, 47);
    assert!(c.take_handoff().is_none());
}

#[test]
fn server_misbehaves() {
    use Error::*;
    let roots = roots();
    let spub = x25519::public_key(&SPRIV);
    let hrr = unhex("cf21ad74e59a6111be1d8c021e65b891c2a211167abb8c5e079e09e2c8a8339c");

    // ServerHello.
    let (mut c, r) = after_sh(&sh_msg(&hrr, &[9; 32], 0x1301, 0, &sh_exts()));
    assert_eq!(r, Err(HelloRetryRequest));
    assert_eq!(c.take_output(), Vec::<u8>::new());
    assert_eq!(c.state(), State::Failed);
    assert_eq!(HelloRetryRequest.name(), "server sent HelloRetryRequest (not supported)");
    // (No supported_versions: TLS 1.2, tested in tls12_server_hello_hands_off and below.)
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 0, &[ext(43, &[3, 3]), key_share(0x1d, &spub)].concat()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[8; 32], 0x1301, 0, &sh_exts()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[], 0x1301, 0, &sh_exts()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1304, 0, &sh_exts()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 1, &sh_exts()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 0, &[ext(43, &[3, 4]), key_share(0x17, &spub)].concat()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 0, &[ext(43, &[3, 4]), key_share(0x1d, &spub[..31])].concat()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 0, &[ext(43, &[3, 4]), key_share(0x1d, &[0; 32])].concat()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 0, &ext(43, &[3, 4])));
    plain_fail(&mut c, r, IllegalParameter, 47);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 0, &[sh_exts(), ext(41, &[0, 0])].concat()));
    plain_fail(&mut c, r, UnsupportedExtension, 110);
    let (mut c, r) = after_sh(&sh_msg(&[0x33; 32], &[9; 32], 0x1301, 0, &[sh_exts(), ext(43, &[3, 4])].concat()));
    plain_fail(&mut c, r, IllegalParameter, 47);
    // A trailing byte inside the ServerHello body.
    let (mut c, r) = after_sh(&hsm(2, &[&default_sh(0x1301)[4..], &[0]].concat()));
    plain_fail(&mut c, r, Decode, 50);
    // A plaintext record over 2^14 before ServerHello; a CCS or application_data first.
    let (mut c, _) = client();
    let r = c.recv(&[22, 3, 3, 0x40, 1], &roots);
    plain_fail(&mut c, r, RecordOverflow, 22);
    let (mut c, _) = client();
    let r = c.recv(&plain(20, &[1]), &roots);
    plain_fail(&mut c, r, Unexpected, 10);
    let (mut c, _) = client();
    let r = c.recv(&plain(23, &[1; 20]), &roots);
    plain_fail(&mut c, r, Unexpected, 10);

    let c_hs = |s: &Srv| Keys::new(s.suite, &s.c_hs);

    // Leftover handshake bytes at the ServerHello key change: refused before any key is made.
    let (mut c, _) = client();
    let sh = default_sh(0x1301);
    let r = c.recv(&plain(22, &[sh.clone(), vec![8, 0, 0]].concat()), &roots);
    plain_fail(&mut c, r, Unexpected, 10);

    // Encrypted flight.
    let (mut c, mut s) = past_sh();
    let ee = s.ee(&ext(16, &[0, 3, 2, b'h', b'2']));
    let r = c.recv(&s.w.seal(22, &ee), &roots);
    enc_fail(&mut c, r, UnsupportedExtension, 110, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let ee = s.ee(&ext(0x1234, &[]));
    let r = c.recv(&s.w.seal(22, &ee), &roots);
    enc_fail(&mut c, r, UnsupportedExtension, 110, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let ee = s.ee(&[ext(10, &[0, 2, 0, 0x1d]), ext(0, &[]), ext(1, &[2])].concat());
    let msgs = [ee, hsm(13, &[0, 0, 0])].concat();
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, ClientCertRequested, 116, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let cert = s.cert(&chain("rsa"));
    let r = c.recv(&s.w.seal(22, &cert), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let msgs = [s.ee(&[]), s.ee(&[])].concat();
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let msgs = [s.ee(&[]), s.cert(&chain("ec")), s.cv(0x0503, &[0x30; 70])].concat();
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, IllegalParameter, 47, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let msgs = [s.ee(&[]), s.cert(&chain("rsa")), s.cv(0x0401, &[1; 256])].concat();
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, IllegalParameter, 47, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let msgs = [s.ee(&[]), s.cert(&chain("rsa")), s.cv(0x0403, &[1; 70])].concat();
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, IllegalParameter, 47, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let (n, d) = rsa_key();
    let mut msgs = [s.ee(&[]), s.cert(&chain("rsa"))].concat();
    let mut sig = pss_sign(&n, &d, &s.cv_content());
    sig[100] ^= 1;
    msgs.extend(s.cv(0x0804, &sig));
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, DecryptError, 51, &mut c_hs(&s));
    // A good signature over a different transcript (the content without EE).
    let (mut c, mut s) = past_sh();
    let mut msgs = [s.ee(&[]), s.cert(&chain("rsa"))].concat();
    let sig = pss_sign(&n, &d, &[0x20; 98]);
    msgs.extend(s.cv(0x0804, &sig));
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, DecryptError, 51, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let mut msgs = [s.ee(&[]), s.cert(&chain("rsa")), s.cv_rsa()].concat();
    let mut vd = s.fin_data();
    vd[31] ^= 0x80;
    msgs.extend(s.fin_raw(&vd));
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, DecryptError, 51, &mut c_hs(&s));
    // Certificate errors map to alerts: wrong host, no roots.
    let (mut c, mut s) = past_sh();
    let msgs = [s.ee(&[]), s.cert(&chain("rsa"))].concat();
    let r = c.recv(&s.w.seal(22, &msgs), &[]);
    enc_fail(&mut c, r, Certificate(x509::Error::UnknownIssuer), 48, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let msgs = [s.ee(&[]), hsm(11, &[0, 0, 0, 0])].concat();
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, Decode, 50, &mut c_hs(&s));

    // CCS rules.
    let (mut c, s) = past_sh();
    assert_eq!(c.recv(&plain(20, &[1]), &roots), Ok(()));
    let r = c.recv(&plain(20, &[1]), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));
    let (mut c, s) = past_sh();
    let r = c.recv(&plain(20, &[2]), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));
    let (mut c, mut s) = connect(Suite::Aes128GcmSha256, 0x1301);
    let r = c.recv(&plain(20, &[1]), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut s.r);
    // A plaintext handshake record (or alert) after ServerHello.
    let (mut c, mut s) = past_sh();
    let ee = s.ee(&[]);
    let r = c.recv(&plain(22, &ee), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));
    let (mut c, s) = past_sh();
    let r = c.recv(&plain(21, &[2, 40]), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));

    // Record layer.
    let (mut c, s) = past_sh();
    let r = c.recv(&[23, 3, 3, 0x41, 0x01], &roots);
    enc_fail(&mut c, r, RecordOverflow, 22, &mut c_hs(&s));
    // Inner plaintext over 2^14 + 1: caught on the header, before decryption.
    let (mut c, s) = past_sh();
    let r = c.recv(&[23, 3, 3, 0x40, 0x12], &roots);
    enc_fail(&mut c, r, RecordOverflow, 22, &mut c_hs(&s));
    let (mut c, mut s) = past_sh();
    let ee = s.ee(&[]);
    let mut rec = s.w.seal(22, &ee);
    rec[7] ^= 1;
    let r = c.recv(&rec, &roots);
    enc_fail(&mut c, r, BadRecordMac, 20, &mut c_hs(&s));
    let (mut c, s) = past_sh();
    let rec = raw_record(&Keys::new(s.suite, &s.s_hs), 23, &[0; 10]);
    let r = c.recv(&rec, &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));
    // Leftover handshake bytes at the Finished key change: no client Finished is sent.
    let (mut c, mut s) = past_sh();
    let msgs = [s.ee(&[]), s.cert(&chain("rsa")), s.cv_rsa(), s.fin(), vec![4, 0]].concat();
    let r = c.recv(&s.w.seal(22, &msgs), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));
    // ... and at a KeyUpdate.
    let (mut c, mut s) = connect(Suite::Chacha20Poly1305Sha256, 0x1303);
    let r = s.w.seal(22, &[hsm(24, &[0]), vec![4]].concat());
    let r = c.recv(&r, &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut s.r);
    // A handshake message split across records, interleaved with an alert.
    let (mut c, mut s) = past_sh();
    let ee = s.ee(&[]);
    let r1 = s.w.seal(22, &ee[..2]);
    let r2 = s.w.seal(21, &[1, 0]);
    let r = c.recv(&[r1, r2].concat(), &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut c_hs(&s));

    // Post-handshake.
    let (mut c, mut s) = connect(Suite::Aes256GcmSha384, 0x1302);
    let r = s.w.seal(22, &hsm(24, &[2]));
    let r = c.recv(&r, &roots);
    enc_fail(&mut c, r, IllegalParameter, 47, &mut s.r);
    let (mut c, mut s) = connect(Suite::Aes256GcmSha384, 0x1302);
    let r = s.w.seal(22, &hsm(20, &[0; 48]));
    let r = c.recv(&r, &roots);
    enc_fail(&mut c, r, Unexpected, 10, &mut s.r);
    let (mut c, mut s) = connect(Suite::Aes256GcmSha384, 0x1302);
    let r = s.w.seal(22, &hsm(4, &[0; 5]));
    let r = c.recv(&r, &roots);
    enc_fail(&mut c, r, Decode, 50, &mut s.r);

    // A fatal alert from the server: no alert back.
    let (mut c, mut s) = past_sh();
    let r = s.w.seal(21, &[2, 40]);
    assert_eq!(c.recv(&r, &roots), Err(Alert(40)));
    assert_eq!(c.state(), State::Failed);
    assert_eq!(c.take_output(), Vec::<u8>::new());
    assert_eq!(Alert(40).name(), "TLS alert: handshake_failure");
    assert_eq!(Certificate(x509::Error::Expired).name(), x509::Error::Expired.name());
    let (mut c, _) = client();
    assert_eq!(c.recv(&plain(21, &[2, 70]), &roots), Err(Alert(70)));
    assert_eq!(c.take_output(), Vec::<u8>::new());

    // close_notify before Connected is a failure, not a clean close, and gets no alert back.
    let (mut c, _) = client();
    assert_eq!(c.recv(&plain(21, &[1, 0]), &roots), Err(Alert(0)));
    assert_eq!(c.state(), State::Failed);
    assert_eq!(c.take_output(), Vec::<u8>::new());
    assert_eq!(c.recv(&[], &roots), Err(Alert(0)));
    let (mut c, mut s) = past_sh();
    let ee = s.ee(&[]);
    let r = [s.w.seal(22, &ee), s.w.seal(21, &[1, 0])].concat();
    assert_eq!(c.recv(&r, &roots), Err(Alert(0)));
    assert_eq!(c.state(), State::Failed);
    assert_eq!(c.take_output(), Vec::<u8>::new());
    assert_eq!(c.recv(&[], &roots), Err(Alert(0)));
    assert_eq!(c.send(b"x"), Err(Alert(0)));
}

#[test]
fn handshake_fuzz() {
    let roots = roots();
    let (_, ch) = client();
    let sh = default_sh(0x1301);
    let mut s = Srv::new(&ch, Suite::Aes128GcmSha256, &sh);
    let sh_rec = plain(22, &sh);
    let good = [sh_rec.clone(), plain(20, &[1]), s.flight()].concat();
    // Bytes the client may ignore: the legacy record versions of the plaintext records.
    let ccs = sh_rec.len();
    let ignored = [1, 2, ccs + 1, ccs + 2];
    let mut x: u64 = 0x2545f4914f6cdd1d;
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut connected = 0;
    for _ in 0..2000 {
        let mut m = good.clone();
        let mut hit = Vec::new();
        for _ in 0..1 + rnd() % 3 {
            let at = (rnd() as usize) % m.len();
            m[at] ^= (rnd() as u8) | 1;
            hit.push(at);
        }
        let (mut c, _) = client();
        let _ = c.recv(&m, &roots);
        if !matches!(c.state(), State::Failed | State::Connected | State::Tls12) {
            // Waiting on a record whose length grew: what follows completes it, then fails.
            let _ = c.recv(&vec![0u8; 1 << 15], &roots);
        }
        match c.state() {
            State::Connected => {
                connected += 1;
                assert!(hit.iter().all(|h| ignored.contains(h)), "connected after mutating {hit:?}");
            }
            // A mutated supported_versions can read as a TLS 1.2 ServerHello: handed off, not connected.
            State::Failed | State::Tls12 => {}
            st => panic!("ended in {st:?} after mutating {hit:?}"),
        }
    }
    assert!(connected < 2000);
}

// ---- live tests against `openssl s_server`, and a recorded trace ----

const LIVE_RANDOM: [u8; 32] = [0x31; 32];
const LIVE_SID: [u8; 32] = [0x32; 32];
const LIVE_PRIV: [u8; 32] = [0x33; 32];
const REQUEST: &[u8] = b"GET / HTTP/1.0\r\n\r\n";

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
    let log = std::env::temp_dir().join(format!("tls13_srv_{}_{port}.log", std::process::id()));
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

struct Run {
    result: Result<(), Error>,
    state: State,
    response: Vec<u8>,
    suite: Option<Suite>,
    trace: Vec<(char, Vec<u8>)>,
}

/// Drives a Client over TCP: handshake, request when Connected, read until close or failure.
fn drive(port: u16, host: &str, now: i64) -> Run {
    use std::io::{Read, Write};
    let mut c = Client::new(host, &LIVE_RANDOM, &LIVE_SID, &LIVE_PRIV, now);
    let roots = roots();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    let mut trace: Vec<(char, Vec<u8>)> = Vec::new();
    let mut response = Vec::new();
    let mut result = Ok(());
    let mut sent = false;
    let flush = |c: &mut Client, s: &mut std::net::TcpStream, trace: &mut Vec<(char, Vec<u8>)>| {
        let o = c.take_output();
        if !o.is_empty() {
            trace.push(('c', o.clone()));
            let _ = s.write_all(&o);
        }
    };
    flush(&mut c, &mut s, &mut trace);
    let mut buf = [0u8; 4096];
    loop {
        let n = s.read(&mut buf).expect("read");
        if n == 0 {
            break;
        }
        trace.push(('s', buf[..n].to_vec()));
        let r = c.recv(&buf[..n], &roots);
        response.extend(c.take_app_data());
        if c.state() == State::Connected && !sent {
            sent = true;
            c.send(REQUEST).unwrap();
        }
        flush(&mut c, &mut s, &mut trace);
        if r.is_err() {
            result = r;
            break;
        }
        // Closed, or handed off to TLS 1.2 (the server now waits for us).
        if c.state() == State::Closed || c.state() == State::Tls12 {
            break;
        }
    }
    let suite = c.suite();
    if result.is_ok() && c.state() == State::Connected {
        c.close();
        flush(&mut c, &mut s, &mut trace);
    }
    Run { result, state: c.state(), response, suite, trace }
}

fn write_trace(path: &str, now: i64, run: &Run) {
    let mut t = format!(
        "# recorded against openssl s_server (EC leaf, TLS_AES_128_GCM_SHA256); c = client sent, s = client received\nhost localhost\nrandom {}\nsession_id {}\nprivate {}\nnow {now}\n",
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

#[test]
fn live_openssl() {
    if !have_openssl() {
        eprintln!("live_openssl: openssl not on PATH, skipped");
        return;
    }
    let names = ["TLS_AES_128_GCM_SHA256", "TLS_AES_256_GCM_SHA384", "TLS_CHACHA20_POLY1305_SHA256"];
    for kind in ["ec", "rsa"] {
        for (i, name) in names.iter().enumerate() {
            let srv = server(kind, &["-tls1_3", "-ciphersuites", name]);
            let now = unix_now();
            let run = drive(srv.port, "localhost", now);
            assert_eq!(run.result, Ok(()), "{kind} {name}");
            assert_eq!(run.suite, Some(SUITES[i].0), "{kind} {name}");
            // Offering TLS 1.2 too must not change the outcome: TLS 1.3, connected and closed.
            assert_eq!(run.state, State::Closed, "{kind} {name}");
            assert!(run.response.starts_with(b"HTTP/1.0 200 ok"), "{kind} {name}: {:?}", String::from_utf8_lossy(&run.response));
            if kind == "ec" && i == 0 {
                if let Ok(p) = std::env::var("TLS_RECORD_TRACE") {
                    write_trace(&p, now, &run);
                }
            }
        }
    }

    // wrong host: the client fails on the certificate and sends bad_certificate (42).
    let srv = server("ec", &["-tls1_3", "-ciphersuites", "TLS_AES_128_GCM_SHA256", "-msg"]);
    let run = drive(srv.port, "example.com", unix_now());
    assert_eq!(run.result, Err(Error::Certificate(x509::Error::HostnameMismatch)));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let log = std::fs::read_to_string(&srv.log).unwrap();
    assert!(log.contains("bad certificate") || log.contains("bad_certificate") || log.contains("alert"), "server log: {log}");
    drop(srv);

    // server wants P-256 only. The client lists P-256 in supported_groups but sends only an x25519
    // key_share, so OpenSSL sends a HelloRetryRequest, which the client refuses without an alert.
    let srv = server("ec", &["-tls1_3", "-groups", "P-256"]);
    let run = drive(srv.port, "localhost", unix_now());
    assert_eq!(run.result, Err(Error::HelloRetryRequest));
    assert_eq!(run.trace.iter().filter(|(d, _)| *d == 'c').count(), 1);
    drop(srv);

    // server wants P-521 only, which we do not list: no common group, handshake_failure (40).
    let srv = server("ec", &["-tls1_3", "-groups", "P-521"]);
    assert_eq!(drive(srv.port, "localhost", unix_now()).result, Err(Error::Alert(40)));
    drop(srv);

    // TLS 1.2 only server, RSA leaf: the client hands off to TLS 1.2 and sends nothing more.
    let srv = server("rsa", &["-tls1_2"]);
    let run = drive(srv.port, "localhost", unix_now());
    assert_eq!(run.result, Ok(()));
    assert_eq!(run.state, State::Tls12);
    assert_eq!(run.trace.iter().filter(|(d, _)| *d == 'c').count(), 1);
    drop(srv);

    // TLS 1.2 only server, ECDSA P-256 leaf: OpenSSL needs the leaf's curve in supported_groups
    // for a TLS 1.2 ECDSA suite (RFC 8422 5.1). We list P-256, so it hands off too.
    let srv = server("ec", &["-tls1_2"]);
    let run = drive(srv.port, "localhost", unix_now());
    assert_eq!(run.result, Ok(()));
    assert_eq!(run.state, State::Tls12);
    assert_eq!(run.trace.iter().filter(|(d, _)| *d == 'c').count(), 1);
}

#[test]
fn trace_replay() {
    let t = include_str!("data/tls/trace_ec_aes128.txt");
    let field = |k: &str| -> &str {
        t.lines().find_map(|l| l.strip_prefix(&format!("{k} "))).unwrap_or_else(|| panic!("no {k}"))
    };
    let now: i64 = field("now").parse().unwrap();
    let mut c = Client::new(field("host"), &unhex(field("random")), &unhex(field("session_id")), &unhex(field("private")), now);
    let roots = roots();
    let lines: Vec<(char, Vec<u8>)> = t
        .lines()
        .filter_map(|l| {
            let (d, h) = l.split_once(' ')?;
            (d == "c" || d == "s").then(|| (d.chars().next().unwrap(), unhex(h)))
        })
        .collect();
    assert!(lines.len() > 4);
    let mut app = Vec::new();
    let mut sent = false;
    let mut i = 0;
    while i < lines.len() {
        let (d, b) = &lines[i];
        if *d == 's' {
            c.recv(b, &roots).unwrap();
            app.extend(c.take_app_data());
            i += 1;
            let out = c.take_output();
            if !out.is_empty() {
                // the client answered this chunk: the recording must show the same bytes next
                if !sent && c.state() == State::Connected {
                    sent = true;
                    c.send(REQUEST).unwrap();
                    let mut all = out;
                    all.extend(c.take_output());
                    assert_eq!(lines[i], ('c', all), "line {i}");
                } else {
                    assert_eq!(lines[i], ('c', out), "line {i}");
                }
                i += 1;
            }
        } else {
            // client-initiated: the ClientHello first, the final close_notify last
            let out = if i == 0 {
                c.take_output()
            } else {
                c.close();
                c.take_output()
            };
            assert_eq!(*b, out, "line {i}");
            i += 1;
        }
    }
    assert!(app.starts_with(b"HTTP/1.0 200 ok"));
    assert_eq!(app, unhex(field("r")));
    assert_eq!(c.suite(), Some(Suite::Aes128GcmSha256));
}
