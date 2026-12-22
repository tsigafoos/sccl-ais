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
