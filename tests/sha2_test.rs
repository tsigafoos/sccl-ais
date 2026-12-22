#[path = "../src/sha2.rt"]
mod sha2;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn sha256_vectors() {
    assert_eq!(hex(&sha2::sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hex(&sha2::sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(hex(&sha2::sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    assert_eq!(hex(&sha2::sha256(&vec![b'a'; 1_000_000])),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

#[test]
fn sha256_padding_edges() {
    // 55, 56, 63, 64 and 65 bytes cross the one-block / two-block padding boundary.
    for n in [55usize, 56, 63, 64, 65, 119, 120, 128] {
        let data: Vec<u8> = (0..n).map(|i| i as u8).collect();
        let one = sha2::sha256(&data);
        let mut s = sha2::Sha256::default();
        for b in &data {
            s.update(&[*b]);
        }
        assert_eq!(s.finish(), one, "n={n}");
    }
}

#[test]
fn sha256_split_anywhere_and_finish_twice() {
    let data: Vec<u8> = (0..300u32).map(|i| (i * 7) as u8).collect();
    let want = sha2::sha256(&data);
    for cut in 0..=data.len() {
        let mut s = sha2::Sha256::default();
        s.update(&data[..cut]);
        let mid = s.finish();
        assert_eq!(mid, sha2::sha256(&data[..cut]), "cut={cut}");
        s.update(&data[cut..]);
        assert_eq!(s.finish(), want, "cut={cut}");
    }
}

const M896: &[u8] = b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu";

#[test]
fn sha512_vectors() {
    assert_eq!(hex(&sha2::sha512(b"")), "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e");
    assert_eq!(hex(&sha2::sha512(b"abc")), "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f");
    assert_eq!(hex(&sha2::sha512(M896)), "8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018501d289e4900f7e4331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909");
}

#[test]
fn sha384_vectors() {
    assert_eq!(hex(&sha2::sha384(b"")), "38b060a751ac96384cd9327eb1b1e36a21fdb71114be07434c0cc7bf63f6e1da274edebfe76f65fbd51ad2f14898b95b");
    assert_eq!(hex(&sha2::sha384(b"abc")), "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7");
    assert_eq!(hex(&sha2::sha384(M896)), "09330c33f71147e83d192fc782cd1b4753111b173b3b05d22fa08086e3b0f712fcc7c71a557e2db966c3e9fa91746039");
}

#[test]
fn sha512_and_384_stream_like_one_shot() {
    let data: Vec<u8> = (0..400u32).map(|i| (i * 13) as u8).collect();
    for n in [0usize, 111, 112, 127, 128, 129, 239, 240, 256, 400] {
        let d = &data[..n];
        let mut s = sha2::Sha512::default();
        let mut t = sha2::Sha512::sha384();
        for x in d {
            s.update(&[*x]);
            t.update(&[*x]);
        }
        assert_eq!(s.finish(), sha2::sha512(d), "512 n={n}");
        assert_eq!(t.finish(), sha2::sha384(d), "384 n={n}");
        assert_eq!(t.finish().len(), 48);
    }
}

use sha2::Alg;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn hmac_rfc4231() {
    // Case 1
    let k = vec![0x0bu8; 20];
    assert_eq!(hex(&sha2::hmac(Alg::Sha256, &k, b"Hi There")), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
    assert_eq!(hex(&sha2::hmac(Alg::Sha384, &k, b"Hi There")), "afd03944d84895626b0825f4ab46907f15f9dadbe4101ec682aa034c7cebc59cfaea9ea9076ede7f4af152e8b2fa9cb6");
    // Case 2
    assert_eq!(hex(&sha2::hmac(Alg::Sha256, b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    // Case 6: key longer than the block is hashed first
    let k = vec![0xaau8; 131];
    let m = b"Test Using Larger Than Block-Size Key - Hash Key First";
    assert_eq!(hex(&sha2::hmac(Alg::Sha256, &k, m)), "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
    assert_eq!(hex(&sha2::hmac(Alg::Sha384, &k, m)), "4ece084485813e9088d2c63a041bc5b44f9ef1012a2b588f3cd11f05033ac4c60c2ef6ab4030fe8296248df163f44952");
}

const PY_K64_SHA256: &str = "583812b1fafb74c0758058316df305bda81c05674df3313f9e2c792f1a2299c1";
const PY_K128_SHA384: &str = "17ef835ef82e637ac71ec3806b2113f228870f71b42c8d6515c4b5c737e97df49bdcae6036a0037c011299e63f27f585";

#[test]
fn hmac_key_exactly_one_block() {
    // 64-byte key for SHA-256 and 128-byte key for SHA-384 are used as is, not hashed.
    // Expected values come from Python's hmac module (see Step 1 note).
    let k64 = vec![0x11u8; 64];
    let k128 = vec![0x22u8; 128];
    assert_eq!(hex(&sha2::hmac(Alg::Sha256, &k64, b"x")), PY_K64_SHA256);
    assert_eq!(hex(&sha2::hmac(Alg::Sha384, &k128, b"x")), PY_K128_SHA384);
}

#[test]
fn hkdf_rfc5869_case1() {
    let ikm = vec![0x0bu8; 22];
    let salt = unhex("000102030405060708090a0b0c");
    let info = unhex("f0f1f2f3f4f5f6f7f8f9");
    let prk = sha2::hkdf_extract(Alg::Sha256, &salt, &ikm);
    assert_eq!(hex(&prk), "077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5");
    assert_eq!(hex(&sha2::hkdf_expand(Alg::Sha256, &prk, &info, 42)),
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865");
}

#[test]
fn hkdf_rfc5869_case3_empty_salt_and_info() {
    let ikm = vec![0x0bu8; 22];
    let prk = sha2::hkdf_extract(Alg::Sha256, b"", &ikm);
    assert_eq!(hex(&prk), "19ef24a32c717b167f33a91d6f648bdf96596776afdb6377ac434c1c293ccb04");
    assert_eq!(hex(&sha2::hkdf_expand(Alg::Sha256, &prk, b"", 42)),
        "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8");
}

#[test]
fn hkdf_lengths() {
    let prk = sha2::hkdf_extract(Alg::Sha384, b"salt", b"ikm");
    assert_eq!(prk.len(), 48);
    assert_eq!(sha2::hkdf_expand(Alg::Sha384, &prk, b"i", 0).len(), 0);
    assert_eq!(sha2::hkdf_expand(Alg::Sha384, &prk, b"i", 255 * 48).len(), 255 * 48);
    assert!(sha2::hkdf_expand(Alg::Sha384, &prk, b"i", 255 * 48 + 1).is_empty());
    // A prefix of a longer output equals the shorter output.
    let long = sha2::hkdf_expand(Alg::Sha384, &prk, b"i", 100);
    assert_eq!(&long[..49], &sha2::hkdf_expand(Alg::Sha384, &prk, b"i", 49)[..]);
    assert_eq!(sha2::hash(Alg::Sha384, b"abc"), sha2::sha384(b"abc"));
    assert_eq!((sha2::len(Alg::Sha256), sha2::len(Alg::Sha384)), (32, 48));
}
