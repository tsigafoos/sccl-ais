#[path = "../src/sha2.rt"]
mod sha2;
#[path = "../src/bignum.rt"]
mod bignum;
#[path = "../src/p256.rt"]
mod p256;
#[path = "../src/rsa.rt"]
mod rsa;
#[path = "../src/x509.rt"]
mod x509;

use p256::Curve;
use x509::{host_matches, parse, parse_roots, time, verify_chain, verify_signed, Error, PublicKey, SigAlg};

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// (host, certs) per line of x509_real.txt; roots get host "root".
fn real() -> Vec<(String, Vec<Vec<u8>>)> {
    let mut out = Vec::new();
    for line in include_str!("data/x509_real.txt").lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        match f.first() {
            Some(&"root") => out.push(("root".to_string(), vec![unhex(f[1])])),
            Some(&"chain") => out.push((f[1].to_string(), f[2..].iter().map(|h| unhex(h)).collect())),
            _ => {}
        }
    }
    out
}

fn chain(host: &str) -> Vec<Vec<u8>> {
    real().into_iter().find(|(h, _)| h == host).unwrap().1
}

#[test]
fn real_certs_parse() {
    let all = real();
    assert_eq!(all.len(), 6);
    for (host, certs) in &all {
        for (i, c) in certs.iter().enumerate() {
            assert!(parse(c).is_ok(), "{host} cert {i}: {:?}", parse(c).err());
        }
    }
    let a = chain("api.anthropic.com");
    let leaf = parse(&a[0]).unwrap();
    let we1 = parse(&a[1]).unwrap();
    assert!(leaf.dns_names.iter().any(|n| n.as_slice() == b"api.anthropic.com"));
    assert!(!leaf.is_ca);
    assert!(matches!(&leaf.key, PublicKey::Ec(Curve::P256, p) if p.len() == 65 && p[0] == 4));
    assert_eq!(leaf.version, 2);
    assert_eq!(leaf.sig_alg, SigAlg::EcdsaSha256);
    assert!(we1.is_ca);
    assert_eq!(we1.path_len, Some(0));
    assert_eq!(we1.sig_alg, SigAlg::EcdsaSha384);
    assert_eq!(leaf.issuer, we1.subject);
    assert_eq!(leaf.not_after, 1802893755);
    // KeyUsage bits (RFC 5280 numbering) and EKU, checked with Python.
    assert_eq!(leaf.key_usage, Some(0x01));
    assert_eq!(we1.key_usage, Some(0x61));
    assert_eq!(leaf.eku, Some(vec![unhex("2b06010505070301")]));
    assert_eq!(leaf.path_len, None);
    assert!(!leaf.unknown_critical);
    assert_eq!(&leaf.tbs[..], &a[0][4..4 + 4 + 0x327]);
    let o = parse(&chain("ollama.com")[0]).unwrap();
    assert!(matches!(&o.key, PublicKey::Rsa(n, e) if n.len() >= 256 && !e.is_empty()));
    assert_eq!(o.sig_alg, SigAlg::RsaPkcs1Sha256);
}

#[test]
fn mozilla_roots() {
    let blob = include_bytes!("data/mozilla_roots.der");
    let roots = parse_roots(blob);
    assert_eq!(roots.len(), 112);
    for r in &roots {
        assert_eq!(r.subject, r.issuer);
    }
}

#[test]
fn times() {
    assert_eq!(time(b"500101000000Z", false), Some(-631152000));
    assert_eq!(time(b"491231235959Z", false), Some(2524607999));
    assert_eq!(time(b"20260222120000Z", true), Some(1771761600));
    assert_eq!(time(b"2602221200Z", false), None);
    assert_eq!(time(b"26022212000aZ", false), None);
    assert_eq!(time(b"2026022212000aZ", true), None);
    assert_eq!(time(b"261322120000Z", false), None);
    assert_eq!(time(b"260232120000Z", false), None);
    assert_eq!(time(b"260222240000Z", false), None);
    // Month lengths with leap years.
    assert_eq!(time(b"240229000000Z", false), Some(1709164800));
    assert_eq!(time(b"230229000000Z", false), None);
    assert_eq!(time(b"21000229000000Z", true), None);
    assert_eq!(time(b"20000229000000Z", true), Some(951782400));
    assert_eq!(time(b"260431000000Z", false), None);
    // Wrong length, missing Z, wrong form.
    assert_eq!(time(b"260222120000", false), None);
    assert_eq!(time(b"260222120000Z", true), None);
    assert_eq!(time(b"20260222120000Z", false), None);
    assert_eq!(time(b"260222126000Z", false), None);
}

/// `c` with `extra` inserted at `at`, both 2-byte long-form lengths of Certificate and TBS grown to match.
fn grow(c: &[u8], at: usize, extra: &[u8]) -> Vec<u8> {
    let mut v = c.to_vec();
    for p in [2usize, 6] {
        let l = u16::from_be_bytes([v[p], v[p + 1]]) + extra.len() as u16;
        v[p..p + 2].copy_from_slice(&l.to_be_bytes());
    }
    v.splice(at..at, extra.iter().copied());
    v
}

#[test]
fn malformed() {
    let leaf = chain("api.anthropic.com").remove(0);
    for n in 0..leaf.len() {
        assert_eq!(parse(&leaf[..n]).err(), Some(Error::Malformed), "truncated to {n}");
    }
    // Trailing garbage.
    let mut t = leaf.clone();
    t.push(0);
    assert_eq!(parse(&t).err(), Some(Error::Malformed));

    // Version [0] at offset 8: a0 03 02 01 02. Re-encode its length as 81 03.
    assert_eq!(&leaf[8..13], &[0xa0, 0x03, 0x02, 0x01, 0x02]);
    let mut long = grow(&leaf, 9, &[0x81]);
    assert_eq!(&long[8..11], &[0xa0, 0x81, 0x03]);
    assert_eq!(parse(&long).err(), Some(Error::Malformed));
    // Control: undoing the change gives back the original bytes, so grow() edited the right place.
    long.remove(9);
    for p in [2usize, 6] {
        let l = u16::from_be_bytes([long[p], long[p + 1]]) - 1;
        long[p..p + 2].copy_from_slice(&l.to_be_bytes());
    }
    assert_eq!(long, leaf);

    // Outer signatureAlgorithm after the TBS: 30 0a 06 08 2a8648ce3d040302 (ecdsa-with-SHA256).
    let tbs_end = 8 + u16::from_be_bytes([leaf[6], leaf[7]]) as usize;
    assert_eq!(&leaf[tbs_end..tbs_end + 12], &unhex("300a06082a8648ce3d040302")[..]);
    let mut m = leaf.clone();
    m[tbs_end + 11] = 0x03;
    assert_eq!(parse(&m).err(), Some(Error::Malformed));

    // Signature BIT STRING: 03 48 00 ...; a non-zero unused-bits byte.
    assert_eq!(&leaf[tbs_end + 12..tbs_end + 15], &[0x03, 0x48, 0x00]);
    let mut b = leaf.clone();
    b[tbs_end + 14] = 0x01;
    assert_eq!(parse(&b).err(), Some(Error::Malformed));
}

#[test]
fn unsupported_key() {
    // The one P-521 Mozilla root.
    let blob = include_bytes!("data/mozilla_roots.der");
    let mut pos = 0usize;
    let mut unsupported = 0;
    while pos < blob.len() {
        let len = 4 + u16::from_be_bytes([blob[pos + 2], blob[pos + 3]]) as usize;
        assert_eq!(blob[pos + 1], 0x82);
        if let Err(e) = parse(&blob[pos..pos + len]) {
            assert_eq!(e, Error::UnsupportedAlgorithm);
            unsupported += 1;
        }
        pos += len;
    }
    assert_eq!(pos, blob.len());
    assert_eq!(unsupported, 1);
}

#[test]
fn error_names() {
    assert_eq!(Error::Expired.name(), "certificate expired");
    assert_eq!(Error::HostnameMismatch.name(), "hostname mismatch");
    assert_eq!(Error::UnknownIssuer.name(), "unknown root");
    assert_eq!(Error::Malformed.name(), "malformed certificate");
}

#[test]
fn fuzz() {
    let certs: Vec<Vec<u8>> = real().into_iter().flat_map(|(_, c)| c).collect();
    let mut s: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let mut failed = 0;
    for _ in 0..2000 {
        let mut c = certs[(next() % certs.len() as u64) as usize].clone();
        let i = (next() % c.len() as u64) as usize;
        c[i] ^= (next() % 255 + 1) as u8;
        if parse(&c).is_err() {
            failed += 1;
        }
    }
    // Most single-byte changes land in key or signature bytes and still parse; some must not.
    assert!(failed > 100, "only {failed} rejected");
}

#[test]
fn key_usage_padding() {
    // Leaf KeyUsage extension: critical, BIT STRING 03 02 07 80 (only digitalSignature).
    let leaf = chain("api.anthropic.com").remove(0);
    let ku = unhex("0603551d0f0101ff040403020780");
    let at = leaf.windows(ku.len()).position(|w| w == &ku[..]).unwrap() + ku.len() - 1;
    assert_eq!(parse(&leaf).unwrap().key_usage, Some(0x01));
    // 07 84: bit 5 (keyCertSign) set in a padding bit; must not read as a real bit.
    let mut bad = leaf.clone();
    bad[at] = 0x84;
    assert_eq!(parse(&bad).err(), Some(Error::Malformed));
    // 07 81: lowest padding bit set.
    bad[at] = 0x81;
    assert_eq!(parse(&bad).err(), Some(Error::Malformed));
}

const NOW: i64 = 1797897600;

fn real_roots() -> Vec<x509::Cert> {
    real().into_iter().filter(|(h, _)| h == "root").map(|(_, c)| parse(&c[0]).unwrap()).collect()
}

/// Runs every `case` line of a test-data file; returns (case count, failures).
fn run_cases(data: &str) -> (usize, Vec<String>) {
    let mut fails = Vec::new();
    let mut n = 0;
    for line in data.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.first() != Some(&"case") {
            continue;
        }
        n += 1;
        let (name, expect, host) = (f[1], f[2], f[3]);
        let now: i64 = f[4].parse().unwrap();
        let rc: usize = f[5].parse().unwrap();
        let roots: Vec<x509::Cert> = f[6..6 + rc].iter().map(|h| parse(&unhex(h)).unwrap()).collect();
        let chain: Vec<Vec<u8>> = f[6 + rc..].iter().filter(|h| !h.starts_with("py=")).map(|h| unhex(h)).collect();
        let got = match verify_chain(&chain, &roots, host, now) {
            Ok(_) => "ok".to_string(),
            Err(e) => format!("{e:?}"),
        };
        if got != expect {
            fails.push(format!("{name}: expected {expect}, got {got}"));
        }
    }
    (n, fails)
}

#[test]
fn generated_cases() {
    let (n, fails) = run_cases(include_str!("data/x509_cases.txt"));
    assert!(n >= 38, "only {n} cases");
    assert!(fails.is_empty(), "{} of {n} cases failed:\n{}", fails.len(), fails.join("\n"));
}

/// Adversarial chains from the Task 2 review.
#[test]
fn attack_cases() {
    let (n, fails) = run_cases(include_str!("data/x509_attacks.txt"));
    assert_eq!(n, 19, "only {n} cases");
    assert!(fails.is_empty(), "{} of {n} cases failed:\n{}", fails.len(), fails.join("\n"));
}

#[test]
fn real_chains() {
    let roots = real_roots();
    assert_eq!(roots.len(), 2);
    for host in ["api.anthropic.com", "api.openai.com", "api.x.ai", "ollama.com"] {
        let c = chain(host);
        assert!(verify_chain(&c, &roots, host, NOW).is_ok(), "{host}: {:?}", verify_chain(&c, &roots, host, NOW).err());
        assert_eq!(verify_chain(&c, &roots, host, 1900000000).err(), Some(Error::Expired), "{host}");
        assert_eq!(verify_chain(&c, &[], host, NOW).err(), Some(Error::UnknownIssuer), "{host}");
    }
    let a = chain("api.anthropic.com");
    let key = verify_chain(&a, &roots, "api.anthropic.com", NOW).unwrap();
    assert!(matches!(&key, PublicKey::Ec(Curve::P256, _)));
    assert_eq!(key, parse(&a[0]).unwrap().key);
    assert_eq!(
        verify_chain(&chain("api.openai.com"), &roots, "api.anthropic.com", NOW).err(),
        Some(Error::HostnameMismatch)
    );
}

#[test]
fn verify_signed_direct() {
    let a = chain("api.anthropic.com");
    let leaf = parse(&a[0]).unwrap();
    let we1 = parse(&a[1]).unwrap();
    assert!(verify_signed(SigAlg::EcdsaSha256, &we1.key, &leaf.tbs, &leaf.sig));
    let mut tbs = leaf.tbs.clone();
    tbs[100] ^= 1;
    assert!(!verify_signed(SigAlg::EcdsaSha256, &we1.key, &tbs, &leaf.sig));
    assert!(!verify_signed(SigAlg::Other, &we1.key, &leaf.tbs, &leaf.sig));
    assert!(!verify_signed(SigAlg::RsaPkcs1Sha256, &we1.key, &leaf.tbs, &leaf.sig));
    // Parse checks only the point's prefix and length: an off-curve point must just fail.
    if let PublicKey::Ec(c, p) = &we1.key {
        let mut p = p.clone();
        p[64] ^= 1;
        assert!(!verify_signed(SigAlg::EcdsaSha256, &PublicKey::Ec(*c, p), &leaf.tbs, &leaf.sig));
    }
    // RSA n/e are not range-checked by parse: degenerate values must just fail.
    for (n, e) in [(vec![0u8], vec![3u8]), (vec![1u8; 256], vec![0u8]), (vec![0xffu8; 256], vec![1u8])] {
        assert!(!verify_signed(SigAlg::RsaPkcs1Sha256, &PublicKey::Rsa(n.clone(), e.clone()), &leaf.tbs, &[1u8; 256]));
        assert!(!verify_signed(SigAlg::RsaPssSha256, &PublicKey::Rsa(n, e), &leaf.tbs, &[1u8; 256]));
    }
}

#[test]
fn host_names_hostile() {
    let mut leaf = parse(&chain("api.anthropic.com")[0]).unwrap();
    let names: [&[u8]; 9] = [
        b"", b".", b"api..anthropic.com", b".api.anthropic.com", b"api.anthropic.com.",
        b"api.anthropic.com\0", b"api.anthr\xc3\xb3pic.com", b"*", b"*.",
    ];
    for n in names {
        leaf.dns_names = vec![n.to_vec()];
        for host in ["api.anthropic.com", "", ".", "x.", "api..anthropic.com"] {
            assert!(!host_matches(&leaf, host), "{:?} vs {host:?}", String::from_utf8_lossy(n));
        }
    }
    leaf.dns_names = vec![b"API.Anthropic.COM".to_vec()];
    assert!(host_matches(&leaf, "api.anthropic.com"));
    assert!(!host_matches(&leaf, "api.anthropic.com.."));
    assert!(!host_matches(&leaf, "api.anthr\u{f3}pic.com"));
    leaf.dns_names = vec![b"a*.anthropic.com".to_vec(), b"*.*.com".to_vec(), b"api.*.com".to_vec()];
    assert!(!host_matches(&leaf, "api.anthropic.com"));
    leaf.dns_names = vec![b"::1".to_vec(), b"[::1]".to_vec()];
    assert!(!host_matches(&leaf, "::1"));
    assert!(!host_matches(&leaf, "[::1]"));
}

#[test]
fn hostile() {
    let a = chain("api.anthropic.com");
    let mut c = vec![a[0].clone()];
    for _ in 0..64 {
        c.push(a[1].clone());
    }
    // Store holds only GTS Root R1, which did not issue WE1: every copy of WE1 is a dead end.
    let r1: Vec<x509::Cert> = real_roots().into_iter().filter(|r| matches!(r.key, PublicKey::Rsa(..))).collect();
    assert_eq!(r1.len(), 1);
    let t = std::time::Instant::now();
    assert!(verify_chain(&c, &r1, "api.anthropic.com", NOW).is_err());
    assert!(t.elapsed().as_secs_f64() < 5.0, "took {:?}", t.elapsed());
}
