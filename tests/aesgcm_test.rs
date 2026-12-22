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

const P: &str = "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39";
const A: &str = "feedfacedeadbeeffeedfacedeadbeefabaddad2";
const K: &str = "feffe9928665731c6d6a8f9467308308";
const N: &str = "cafebabefacedbaddecaf888";
const TC4: &str = "42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e0915bc94fbc3221a5db94fae95ae7121a47";
const TC16: &str = "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f66276fc6ece0f4e1768cddf8853bb2d551b";

#[test]
fn gcm_mcgrew_viega() {
    let z12 = [0u8; 12];
    assert_eq!(hex(&aesgcm::seal(&[0u8; 16], &z12, b"", b"")), "58e2fccefa7e3061367f1d57a4e7455a");
    assert_eq!(hex(&aesgcm::seal(&[0u8; 16], &z12, b"", &[0u8; 16])), "0388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf");
    assert_eq!(hex(&aesgcm::seal(&[0u8; 32], &z12, b"", b"")), "530f8afbc74536b9a963b4f1c4cb738b");
    let (k, n, a, p) = (unhex(K), unhex(N), unhex(A), unhex(P));
    assert_eq!(hex(&aesgcm::seal(&k, &n, &a, &p)), TC4);
    let kk = [k.clone(), k.clone()].concat();
    assert_eq!(hex(&aesgcm::seal(&kk, &n, &a, &p)), TC16);
    assert_eq!(aesgcm::open(&k, &n, &a, &unhex(TC4)), Some(p.clone()));
    assert_eq!(aesgcm::open(&kk, &n, &a, &unhex(TC16)), Some(p));
}

#[test]
fn gcm_rejects_any_change() {
    let (k, n, a) = (unhex(K), unhex(N), unhex(A));
    let sealed = unhex(TC4);
    for i in [0, 30, sealed.len() - 17, sealed.len() - 16, sealed.len() - 1] {
        let mut bad = sealed.clone();
        bad[i] ^= 0x80;
        assert_eq!(aesgcm::open(&k, &n, &a, &bad), None, "byte {i}");
    }
    let mut a2 = a.clone();
    a2[19] ^= 1;
    assert_eq!(aesgcm::open(&k, &n, &a2, &sealed), None);
    assert_eq!(aesgcm::open(&k, &n, &a, &sealed[..15]), None);
}

#[test]
fn gcm_bad_lengths() {
    let (k, n, a) = (unhex(K), unhex(N), unhex(A));
    assert!(aesgcm::seal(&k[..15], &n, &a, b"x").is_empty());
    assert!(aesgcm::seal(&k, &n[..11], &a, b"x").is_empty());
    assert_eq!(aesgcm::open(&k, &n[..11], &a, &unhex(TC4)), None);
    assert_eq!(aesgcm::open(&[0u8; 24], &n, &a, &unhex(TC4)), None);
}
