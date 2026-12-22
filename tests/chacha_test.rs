#[path = "../src/chacha.rt"]
mod chacha;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
const SUNSCREEN: &[u8] = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";

#[test]
fn chacha20_block_rfc8439_2_3_2() {
    let key: Vec<u8> = (0u8..32).collect();
    let b = chacha::block(&key, 1, &unhex("000000090000004a00000000"));
    assert_eq!(hex(&b), "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4ed2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e");
}

#[test]
fn chacha20_encrypt_rfc8439_2_4_2() {
    let key: Vec<u8> = (0u8..32).collect();
    let nonce = unhex("000000000000004a00000000");
    let ct = chacha::xor(&key, 1, &nonce, SUNSCREEN);
    assert_eq!(hex(&ct), "6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0bf91b65c5524733ab8f593dabcd62b3571639d624e65152ab8f530c359f0861d807ca0dbf500d6a6156a38e088a22b65e52bc514d16ccf806818ce91ab77937365af90bbf74a35be6b40b8eedf2785e42874d");
    assert_eq!(chacha::xor(&key, 1, &nonce, &ct), SUNSCREEN);
    assert!(chacha::xor(&key, 1, &nonce, b"").is_empty());
}

#[test]
fn poly1305_vectors() {
    let k = unhex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b");
    assert_eq!(hex(&chacha::poly1305(&k, b"Cryptographic Forum Research Group")), "a8061dc1305136c6c22b8baf0c0127a9");
    assert_eq!(hex(&chacha::poly1305(&k, b"")), "0103808afb0db2fd4abff6af4149f51b");
    assert_eq!(hex(&chacha::poly1305(&[0xffu8; 32], &[0xffu8; 100])), "b99c030d7ce939bb6607393e68656f22");
}

// Generated with Python cryptography: Poly1305.generate_tag(key, msg).hex()
const POLY_EDGES: &[(&str, &str, &str)] = &[
    ("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "", "ffffffffffffffffffffffffffffffff"),
    ("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "ffffffffffffffffffffffffffffff", "fbff27e6030028e6030028e6030028ee"),
    ("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "ffffffffffffffffffffffffffffffff", "fbffff17faffff17faffff17faffff17"),
    ("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "ffffffffffffffffffffffffffffffffff", "7cfe7ff768f81f2763f8bf565df85f86"),
    ("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "de9406b10e7023bcd692ff687f4cbc7f"),
    ("00000000000000000000000000000000ffffffffffffffffffffffffffffffff", "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "ffffffffffffffffffffffffffffffff"),
    ("0100000000000000000000000000000000000000000000000000000000000000", "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "03000000000000000000000000000000"),
    ("0200000000000000000000000000000000000000000000000000000000000000", "ffffffffffffffffffffffffffffffff00000000000000000000000000000000", "06000000000000000000000000000000"),
];

#[test]
fn poly1305_carry_edges() {
    // Expected values from Python (see the plan's helper): Poly1305.generate_tag(key, msg).hex()
    for (key, msg, want) in POLY_EDGES {
        assert_eq!(hex(&chacha::poly1305(&unhex(key), &unhex(msg))), *want, "key={key} msg={msg}");
    }
}

#[test]
fn chacha20_short_key_nonce_no_panic() {
    assert_eq!(chacha::block(b"", 0, b"").len(), 64);
}

#[test]
fn chacha20_counter_wraps() {
    let key: Vec<u8> = (0u8..32).collect();
    let nonce = unhex("000000000000004a00000000");
    let out = chacha::xor(&key, u32::MAX, &nonce, &[0u8; 65]);
    assert_eq!(out[64], chacha::block(&key, 0, &nonce)[0]);
}

const PY_EMPTY_TAG: &str = "a0784d7a4716f3feb4f64e7f4b39bf04";
const AEAD: &str = "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691";

fn aead_inputs() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    ((0x80u8..0xa0).collect(), unhex("070000004041424344454647"), unhex("50515253c0c1c2c3c4c5c6c7"))
}

#[test]
fn aead_rfc8439_2_8_2() {
    let (k, n, aad) = aead_inputs();
    let sealed = chacha::seal(&k, &n, &aad, SUNSCREEN);
    assert_eq!(hex(&sealed), AEAD);
    assert_eq!(chacha::open(&k, &n, &aad, &sealed).as_deref(), Some(SUNSCREEN));
}

#[test]
fn aead_rejects_any_change() {
    let (k, n, aad) = aead_inputs();
    let sealed = unhex(AEAD);
    for i in [0, 50, sealed.len() - 17, sealed.len() - 16, sealed.len() - 1] {
        let mut bad = sealed.clone();
        bad[i] ^= 1;
        assert_eq!(chacha::open(&k, &n, &aad, &bad), None, "byte {i}");
    }
    let mut aad2 = aad.clone();
    aad2[0] ^= 1;
    assert_eq!(chacha::open(&k, &n, &aad2, &sealed), None);
    assert_eq!(chacha::open(&k, &n, &aad, &sealed[..15]), None);
}

#[test]
fn aead_bad_lengths_and_empty() {
    let (k, n, aad) = aead_inputs();
    assert!(chacha::seal(&k[..31], &n, &aad, b"x").is_empty());
    assert!(chacha::seal(&k, &n[..11], &aad, b"x").is_empty());
    assert_eq!(chacha::open(&k, &n[..11], &aad, &unhex(AEAD)), None);
    assert_eq!(chacha::open(&k[..31], &n, &aad, &unhex(AEAD)), None);
    let e = chacha::seal(&k, &n, b"", b"");
    assert_eq!(e.len(), 16);
    assert_eq!(chacha::open(&k, &n, b"", &e), Some(Vec::new()));
    assert_eq!(hex(&e), PY_EMPTY_TAG);
}
