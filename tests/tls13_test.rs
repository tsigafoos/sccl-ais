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
    derive_secret, early_secret, expand_label, finished_verify_data, handshake_secret, master_secret, next_secret, Keys,
    Suite, Transcript,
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
    // Padding may carry it to the ciphertext limit, but not past.
    let mut padded = b"a\x17".to_vec();
    padded.resize((1 << 14) + 256 - 16, 0);
    assert_eq!(fresh().open(&raw_record(&k, 23, &padded)), Some((23, b"a".to_vec())));
    padded.push(0);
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
