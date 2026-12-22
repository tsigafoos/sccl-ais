#[path = "../src/x25519.rt"]
mod x25519;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn rfc7748_vectors() {
    assert_eq!(hex(&x25519::x25519(
        &unhex("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4"),
        &unhex("e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c"))),
        "c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552");
    assert_eq!(hex(&x25519::x25519(
        &unhex("4b66e9d4d1b4673c5ad22691957d6af5c11b6421e0ea01d42ca4169e7918ba0d"),
        &unhex("e5210f12786811d3f4b7959d0538ae2c31dbe7106fc03c3efc4cd549c715a493"))),
        "95cbde9476e8907d7aade45cb4b873f88b595a68799fa152e6f8f7647aac7957");
}

#[test]
fn rfc7748_iterated() {
    let mut k = vec![0u8; 32];
    k[0] = 9;
    let mut u = k.clone();
    for i in 1..=1000 {
        let r = x25519::x25519(&k, &u);
        u = k;
        k = r;
        if i == 1 {
            assert_eq!(hex(&k), "422c8e7a6227d7bca1350b3e2bb7279f7897b87bb6854b783c60e80311ae3079");
        }
    }
    assert_eq!(hex(&k), "684cf59ba83309552800ef566f2f4d3c1c3887c49360e3875f2eb94d99532c51");
}

#[test]
fn rfc7748_dh() {
    let a = unhex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a");
    let b = unhex("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb");
    let pa = x25519::public_key(&a);
    let pb = x25519::public_key(&b);
    assert_eq!(hex(&pa), "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a");
    assert_eq!(hex(&pb), "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f");
    let s1 = x25519::shared(&a, &pb).unwrap();
    assert_eq!(hex(&s1), "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742");
    assert_eq!(x25519::shared(&b, &pa), Some(s1));
}

#[test]
fn low_order_and_bad_lengths() {
    let a = unhex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a");
    assert_eq!(x25519::shared(&a, &[0u8; 32]), None);
    let mut one = [0u8; 32];
    one[0] = 1;
    assert_eq!(x25519::shared(&a, &one), None);
    // p = 2^255 - 19 (little-endian) reduces to u = 0.
    let p = unhex("edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f");
    assert_eq!(x25519::shared(&a, &p), None);
    // A point of order 8.
    let o8 = unhex("e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800");
    assert_eq!(x25519::shared(&a, &o8), None);
    assert_eq!(x25519::x25519(b"", b"").len(), 32);
    assert_eq!(x25519::x25519(&[1u8; 40], &[2u8; 40]).len(), 32);
}
