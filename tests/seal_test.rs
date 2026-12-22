#[path = "../src/sha2.rt"]
mod sha2;

#[path = "../src/seal.rt"]
mod seal;

#[test]
fn sha256_empty() {
    assert_eq!(seal::hex(&seal::sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
}
#[test]
fn sha256_abc() {
    assert_eq!(seal::hex(&seal::sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}
#[test]
fn sha256_448_bits() {
    assert_eq!(seal::hex(&seal::sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
}
#[test]
fn seal_known_answer() {
    // Computed with the pre-sha2 seal.rt (723195a).
    assert_eq!(seal::seal_with("correct horse", b"0123456789abcdef", 1000),
        "sha256i$1000$30313233343536373839616263646566$ee4e2b6bc343a71702b0ba2112c02029998806740b72dcc1f7e009290e58eaa3");
}
#[test]
fn seal_round_trip() {
    let s = seal::seal_with("correct horse", b"0123456789abcdef", 1000);
    assert!(s.starts_with("sha256i$1000$"));
    assert!(seal::is_seal(&s));
    assert!(seal::check("correct horse", &s));
    assert!(!seal::check("correct horsf", &s));
    assert!(!seal::check("", &s));
}
#[test]
fn check_rejects_garbage() {
    assert!(!seal::check("x", "not a seal"));
    assert!(!seal::check("x", "sha256i$0$00$00"));
    assert!(!seal::is_seal("sha256i$10$zz$00"));
}
