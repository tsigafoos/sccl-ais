#[path = "../src/aesgcm.rt"]
mod aesgcm;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn aes_fips197() {
    let pt = unhex("00112233445566778899aabbccddeeff");
    let k128: Vec<u8> = (0u8..16).collect();
    let k256: Vec<u8> = (0u8..32).collect();
    assert_eq!(hex(&aesgcm::Aes::new(&k128).unwrap().encrypt_block(&pt)), "69c4e0d86a7b0430d8cdb78070b4c55a");
    assert_eq!(hex(&aesgcm::Aes::new(&k256).unwrap().encrypt_block(&pt)), "8ea2b7ca516745bfeafc49904b496089");
    assert_eq!(hex(&aesgcm::Aes::new(&[0u8; 16]).unwrap().encrypt_block(&[0u8; 16])), "66e94bd4ef8a2c3b884cfa59ca342b2e");
    assert_eq!(hex(&aesgcm::Aes::new(&[0xffu8; 32]).unwrap().encrypt_block(&[0xffu8; 16])), "d5f93d6d3311cb309f23621b02fbd5e2");
}

#[test]
fn aes_key_lengths() {
    for n in [0usize, 15, 17, 24, 31, 33] {
        assert!(aesgcm::Aes::new(&vec![0u8; n]).is_none(), "len {n}");
    }
    assert_eq!(aesgcm::Aes::new(&[0u8; 16]).unwrap().encrypt_block(b"").len(), 16);
}
