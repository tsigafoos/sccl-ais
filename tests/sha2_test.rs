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
        let (d, b) = (&data[..n], &data[..n]);
        let mut s = sha2::Sha512::default();
        let mut t = sha2::Sha512::sha384();
        for x in b {
            s.update(&[*x]);
            t.update(&[*x]);
        }
        assert_eq!(s.finish(), sha2::sha512(d), "512 n={n}");
        assert_eq!(t.finish(), sha2::sha384(d), "384 n={n}");
        assert_eq!(t.finish().len(), 48);
    }
}
