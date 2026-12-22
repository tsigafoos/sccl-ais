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
