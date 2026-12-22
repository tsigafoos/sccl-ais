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
