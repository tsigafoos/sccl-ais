#[path = "../src/bignum.rt"]
mod bignum;
#[path = "../src/sha2.rt"]
mod sha2;
#[path = "../src/p256.rt"]
mod p256;

use p256::Curve;

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn wycheproof_p256_and_p384() {
    let data = include_str!("data/ecdsa_wycheproof.txt");
    let (mut n, mut fails) = (0, Vec::new());
    for line in data.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let f: Vec<&str> = line.split(' ').collect();
        let (curve, hash) = match f[0] {
            "p256" => (Curve::P256, sha2::sha256(&unhex(f[4]))),
            _ => (Curve::P384, sha2::sha384(&unhex(f[4]))),
        };
        let got = p256::verify_der(curve, &unhex(f[3]), &hash, &unhex(f[5]));
        let ok = match f[2] { "valid" => got, "invalid" => !got, _ => true };
        if !ok {
            fails.push(format!("{} tc{} want {} got {}", f[0], f[1], f[2], got));
        }
        n += 1;
    }
    assert_eq!(n, 988);
    assert!(fails.is_empty(), "{} failures: {:?}", fails.len(), &fails[..fails.len().min(20)]);
}

const P256_KEY: &str = "04f9ebe464147cc102d92324d099d927c1a50e42d57a08a116ffec0a29819d8c6570baf7d12888902a6a0c1d67add103123c859ab69bf8e9431c9384930d4b7eee";
/// (message, r, s) signed with P256_KEY by Python cryptography 50.0.2.
const P256_SIGS: [(&str, &str, &str); 20] = [
    ("m0", "22b0cb7550bde5ff876ff167e78a41865e238ec6bfc61c74b82941cb919a4b24", "9fd5d5bcdf87c816de601017815fa855646dbe79c1a50b27c2c65b84007fbf23"),
    ("m1", "959b6b7365e49d2e3a496705c700b441ad441603cb19a2296d27f6eada8519c9", "36ee8a5a385a8bef29f7e919c3f8e6c1eb67faf492764c43d933ee9a811b3d04"),
    ("m2", "39195590af91a52b9b9fbaed96fad5dfbd247b10c23d43328c0a817ce5c1f8f7", "53953269369288aea3575b73af23e09e16aa542526b69cb0ad618c3a3cb3ca10"),
    ("m3", "565c1c639193699d64100fd5c3fc0eb39fd4391caeaa456902ca160d68a5bab4", "ef0de60748f28c644eeb26ec91a778fe34faca3ef21da6a3bf232e19c68c3bf0"),
    ("m4", "bf60a93afb90f153f0a602546e5269722a792a8801359969edfbeb8f6526eeea", "9419cd8b58277c086a5732e8e85a1aacf92405cc6b661f238fa1ef0efce3d1e3"),
    ("m5", "01ad51acd742a8c2a26a86756a5c3ad339641593a14c7218bbe5a0e71efcc62f", "4af3b60847da4c57dded9cab82a829775c688db05323b89c3fc44bd653aedb5d"),
    ("m6", "5aefbfb72cfd23d6a03299529942a7408a59438f9a2b9c99f1359e3b99cb0ac8", "73d6ca058e21c88bfdb94c7351765c702980bf7aa85373b4c8d761e68f3a3599"),
    ("m7", "651dc42a2083ae3b5572280f20b6cf166e097983da93f6ac06c400d1de0305c0", "89ed1c13f09fb2c7aaa571d33e68968310c13834bdbe5ca6debb67f8c50d8087"),
    ("m8", "d7b847e21bdf2ebe94737dff7e7f7cf4b0762a56f7eb40e9aec0f14b7257f42a", "52ba55cb16e471c6067dabadab61fb6d06cda8fa7b5dcdf412f64b0f03f0a7ab"),
    ("m9", "2bff1a33e78b13a58a3691ca27d13cdd5ea50cda55f2316d11f96774f6bfc76a", "37924989bb3d4281880d8fa358ca24b9b7d84ca7d51016c246e48bace290bdc6"),
    ("m10", "5435d86fa39d50331840b8ae2e3c780a34ebb299fc94a4f0515347cb0a2ad17d", "fc804cd009f233fce971a90eb795a1acf6439d8af5686dd5c48d3b37a02b3e50"),
    ("m11", "c6063fd8df4bd8f27b927ebc88414a0cf243b901c51aa920cf96695d786611dc", "cdc0a070fe2c47726084502bbb5c5ee57c3a05d660b3294035762c9137eaab3e"),
    ("m12", "6ed6fb29dd61ae27f4a23ed0fb7f6fe1eebe07a2367688b4e44bb7d93602b711", "201e935cf396df5e6741742d4e30726ea98ca3524a4e7c1e8e2455ae2866462b"),
    ("m13", "9226afdeab4485559e7be900698938183ebfcf13b3628a5d9cefd5c1f322d6a6", "99cc09bbaa176dac7366c6463a79d8dff58143aed4ced90200dc9adfb8feb782"),
    ("m14", "d8be6e4f8fea5daa3ed8a3187c0d09a2e942672ce6921be1fa97fa23c1340f5b", "35de1c5e959e436f9c7ab89b1128857b418d8763890d28b8c96641a4031c2947"),
    ("m15", "c86fc7365592700c3032a48b321b6070aff72fb4180243b50dcde5676be10237", "4066b1764dcdbbefd401bbf99a5ab54eca986f7e8daa5be089a1377080af4be0"),
    ("m16", "45f86102b9b974d7e74a79ac6945cbca666bcaaf047305c26bcd818428897837", "c6fa78919a920980226b526fd1d6f5bc6ac0b65be2d83bd887ca491a8d537cf0"),
    ("m17", "83d82ac09563e601007f48bc42543457aa67e6b23b8d3092afecea02dbfbd7ec", "ff1a4e688d1010b4c9ad78b78b1e7a3d2008e671d778dbfb1173168c03d44143"),
    ("m18", "2a59fd75b53f5c225e4eb9372d20feecde5b36c4f2c486f84ce6fcaa15497c8f", "f2d2787e1d8684eb328d023fad7c413a3290b0c61b5b53b36984b2eec943bb29"),
    ("m19", "4e6de95458e85a668770567748eaad3bb88c056751ca196de7e291f356b52340", "6b5f053601d2fba5a70b73c5abd52118000e2cc136833d85212de71111289c6c"),
];
const P384_KEY: &str = "04bfd152465458e5b9f1a903eafef03095ebfd52c5f9ea97be74de9194355fcfb40ec097315adf6afdefba21f44b625b4817058eff9a1ad175a4675e9c730cb028ec76aec544f7a56d58164d8cfc0402b489c4e74c918dc3a77f5c219d31b8e245";
/// (message, r, s) signed with P384_KEY by Python cryptography 50.0.2.
const P384_SIGS: [(&str, &str, &str); 20] = [
    ("m0", "7d2223414ed3081451e0606cab08e0caa90a8690ea2a18233562b2c07d0d710e429201fe6ef764a7da6943f06a67fec3", "aa18240c18a10970e6da5a68d6c76a37221280de9564aaa3fb0cfb3cfe3f10faf3e75160103de78bd0da217ad0a41fd7"),
    ("m1", "e78fa14819850d3105e32328cfd9fb9f3896633d9b1130fcd4a70d42a79924dd7a92ed96d60babbe1bc83b3aed1701a9", "5f678962791bfc601065a2349a74ff4b896d7905a098afc25a465304b94798e2a0bb6dca6b0a50f92b469743b20cacf9"),
    ("m2", "64fe907954d1ef868b98be0aa38b5930d9f81a493798b20b44d3f74e7d944e53adde9be8900a0e36c1460c9e929f6d4d", "83de7e7bbca39a3b680d3499a09b7309ba4ce08f1b2791007c91d3ba775f697131105b1d4a4b2c5c8d09552ed8665352"),
    ("m3", "a729aea191f0aa91d09c7c783ef9c37541fe338f226501dd6f99ab49e8c4c741d210be9c34f86313a22a381993aefa6c", "2a99a3a2424fd899420ac415eb169711747cc1b75809160c069f9d9658590e65d8d5382ac358d7741c14a39c5e79233d"),
    ("m4", "eccea98054aae25c16bd62b0e9cdcf277ea4383eb498110eff31f9335b1ee1787dc9c62d73489ce5e0fd3c566c853dff", "3ab9a114c75c848389d80ee8fd3b255c736a036c863523f4ab73e90b97b983babd132afbd3bb4f825a8cfc90b009bd14"),
    ("m5", "a4eb783b84ef389b5c0321383904e55ab236e4503d0cd81a4ff4df6ee6281b43e17be6920c8f7b2ad2081f1339a9c33b", "6d6aa35aab20884736ab1c964e6798f098e9b5a89a495abd6a1afe3e30a5faa355d36e0c1ff96bb2ef3ede2d388341e3"),
    ("m6", "ebd2586a8829e174db26c03beab10defd3a566987464d64b01f679399adb319ab09b8d7da2ac709a7d2a7b1a1291ea81", "b67bd44a9d512bff7b10d42876864d0ce963db04608f80cb3f1e697a2419c7f7ac0ce1abf9e495cb22bed83461ee40d8"),
    ("m7", "1024078bf3ae85167fed80bb113443fb49166e27517374da0171635a5835dc40d0ad7237b6795c5ea9ddf6a891408632", "4ccb9c140b9dceb21bd7e0d5f0850fe18070cdccc9724205bab660148f4955b0e4e4006ceb477c8c6d5f83aff5e07752"),
    ("m8", "d21fc0881d0e4aa614d2f7d59a8367b5208528aeacb44463c72f68946d6e081d81f437c88f2eca9a74cf9a102f347d8a", "13ec5512b15565719e298a813f26caa25fe460aa9f153b96a643a97a4a76fd2654097cd5a0e2bfb2cab72f7fc9782909"),
    ("m9", "a9a53c6ab6f384b1599c0ef98b653b4e088ed4279895e37dfd477b497d9b006ce206682c9b16decf6676c2746724f2d5", "ae540a645e24a094aca3e9cf81d12fdaf813e0caa78a894fbb3969d6359bc49e29b2b91a9662e07c89e997539f765b28"),
    ("m10", "7cfe3d5662be53687cae15a119d10124984882fe6270bd48ef38f94a4b0fbc6c8e47288c63c1f01eae88969b9c55e9c4", "c4bbdec53a04009c83f9e03b5995cdfbb9b1eab059ca8d04e0faf6ebff04fd4cf8e8ab793ad4aa07dab4ec0944e0f57e"),
    ("m11", "c1c2c6fb4c4ee1c20f257a26945e89c6a14c68f197a242b890ef86745796fa929ba4a8e5646338c422791f07f2b49286", "8564168f8f9357722ac6433b84465e90b0ccec716a4e8a112b6966729371a6a704e7acc29fcf7dccccf25c35904e47d7"),
    ("m12", "fe565e20326050cda3c4a7f3254f2339cafb3e71eab625cb6b4f4a67823ff55dbd450f673d6249948760ae3cd8b8e14b", "6dd94c91ad2e1981e366ed1827f28d6be85408ab172adfe081c87cb483524553f3db0a385ba4b39ee233909e8810b2e8"),
    ("m13", "fe86a0544be27f18118a8887b638b9be6ad8c6fbc4a16185f740f9a246a9db80f880e404b83e7c8c32421cccc31a420b", "54a0303b6482ae3a0ccb6993f96ebe57a2645dfe36c1dbd303b294f55408906f3e1301b66960ac01f64d57eac9ebbd9d"),
    ("m14", "3c319d75a30945ee04d6ee11d30b8964ded97e062bc6947665df679531f4d8377cdc491a9613c937a3d2de5704493bf6", "0acb87d0bd86e4e460d428ab636311643e9605a51b028f47fc15cd5b8d948f0c29f0109a3f2abe481e16b954017d1f50"),
    ("m15", "b0bc4bebedc3c26e3ef78be117747a1e97e33efe7eb7a2ab880494cee5f62dcceb5b6f6b2c2e31ccc767e3c002b777c7", "5cde524ed8305634b020513cb31a4ab5ba43291fd0068762852d6f06c75834fedc7b1a4cf5ad223e34358a1eb4d7ae67"),
    ("m16", "86e73ee26697edda41369fcfaadbc2456c4eedba6a62119d0b79cc03d56245f8a0426a7bb4e3c6be681d3a091577bdd4", "5adad1199e675c9752118b6528ce6661ec55e8f4325e5878e114f7de92a147e13de38258facbca5eb0ecabe87f76146f"),
    ("m17", "401072d59533b4d18b034eff5b0a0cd03504e17a91de45e4e2ebd5f05483c558881f612a0f9bc673c26176f486088f44", "ad72a3cf9263f28d68ed0609ec0e31791dc6ee2f27e5e6810b3afbefbccf808a7eb11ee68303c991ceec2da52ab3c590"),
    ("m18", "81c2d0f60c81921e9c04f3a25535af0809a0f604425b72733dba6a343c197e799fe8bef6afafd75e10a3c8a51f3139f0", "26a491ac153efe8162399e9e619c1a99742b5328781bc01ebc452bf90bfa4905ae9b0319b261b8889bda0fddd1a5db9c"),
    ("m19", "6db35bb06f734693c610c0b96ffea8a3b362515c951ac0ec1973b30291db1b22ab80d3156f1c304bfb7265d5758dc9fc", "c4ac88d3182ecc7afe706342a7f6605b5cc5480c1651f5a465459d29327406663f9678b69ca0f46eb2a5041fa0546314"),
];

fn check_signed(curve: Curve, key: &str, sigs: &[(&str, &str, &str)]) {
    let key = unhex(key);
    for (m, r, s) in sigs {
        let hash = match curve {
            Curve::P256 => sha2::sha256(m.as_bytes()).to_vec(),
            Curve::P384 => sha2::sha384(m.as_bytes()).to_vec(),
        };
        let (r, s) = (unhex(r), unhex(s));
        assert!(p256::verify(curve, &key, &hash, &r, &s), "{curve:?} {m}");
        let mut h2 = hash.clone();
        h2[5] ^= 0x10;
        assert!(!p256::verify(curve, &key, &h2, &r, &s), "{curve:?} {m} hash flip");
        let mut r2 = r.clone();
        r2[7] ^= 0x01;
        assert!(!p256::verify(curve, &key, &hash, &r2, &s), "{curve:?} {m} r flip");
        let mut k2 = key.clone();
        let last = k2.len() - 1;
        k2[last] ^= 0x01;
        assert!(!p256::verify(curve, &k2, &hash, &r, &s), "{curve:?} {m} y flip");
    }
}

#[test]
fn python_signed() {
    check_signed(Curve::P256, P256_KEY, &P256_SIGS);
    check_signed(Curve::P384, P384_KEY, &P384_SIGS);
}

const N256: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";
const P256: &str = "ffffffff00000001000000000000000000000000ffffffffffffffffffffffff";

// Python cryptography 50.0.2: fixed key, SHA-512 digest signed on P-256 (Prehashed).
const SHA512_KEY: &str = "04471c3e758c4904285bba7e53118ed0f524adeb0757d25bd2f8e7b0d76dfa714cdd520f7aca8a8b917acc37f51de8f0c9bbe3ad858382e702dc25a12d09f7a858";
const SHA512_HASH: &str = "853ae2af95a3b6c8e208266a9ec64c9def49abd69788a448c86d912ae54e8759565f39c9c9e71e94be273db0c392274362728a5f4d0e8d4aa4fe94e78b66045e";
const SHA512_SIG: &str = "304402204ea707deaee35e933aa980e29ba5c2d809ad178d295b4ddead08bb4f1d9820c00220375791c4ab664e2698a35928e3d7e67b266f0b9c22c3ca8dde7883fd4be25c57";
// Another valid P-256 public key (private key 0xfedcba0987654321).
const OTHER_KEY: &str = "0452c6ff5b71de65d83c75d393e249ec03894370515d0b229b1c6224681f2a5030b6f323c20c20d021d611e087cf482f5297e6135cbee6d3994832164e479e6e96";

#[test]
fn long_hash_and_wrong_key() {
    let c = Curve::P256;
    let (key, sig) = (unhex(SHA512_KEY), unhex(SHA512_SIG));
    let mut hash = unhex(SHA512_HASH);
    assert!(p256::verify_der(c, &key, &hash, &sig));
    // Bytes past the 256-bit truncation do not matter; the first byte does.
    hash[63] ^= 1;
    assert!(p256::verify_der(c, &key, &hash, &sig));
    hash[63] ^= 1;
    hash[0] ^= 1;
    assert!(!p256::verify_der(c, &key, &hash, &sig));
    hash[0] ^= 1;
    // A valid signature against a different valid key fails.
    assert!(!p256::verify_der(c, &unhex(OTHER_KEY), &hash, &sig));
}

#[test]
fn edges() {
    let key = unhex(P256_KEY);
    let hash = sha2::sha256(b"m0");
    let (r, s) = (unhex(P256_SIGS[0].1), unhex(P256_SIGS[0].2));
    let c = Curve::P256;
    assert!(p256::verify(c, &key, &hash, &r, &s));
    // Bad keys.
    let mut compressed = vec![2 + (key[64] & 1)];
    compressed.extend_from_slice(&key[1..33]);
    let mut x_is_p = key.clone();
    x_is_p[1..33].copy_from_slice(&unhex(P256));
    let mut long = key.clone();
    long.push(0);
    for k in [&[][..], &compressed, &key[..64], &long, &[0u8][..], &x_is_p] {
        assert!(!p256::verify(c, k, &hash, &r, &s), "key {k:02x?}");
    }
    // Out-of-range r and s.
    let (zero, n) = (vec![0u8], unhex(N256));
    assert!(!p256::verify(c, &key, &hash, &zero, &s));
    assert!(!p256::verify(c, &key, &hash, &r, &zero));
    assert!(!p256::verify(c, &key, &hash, &n, &s));
    assert!(!p256::verify(c, &key, &hash, &r, &n));
    assert!(!p256::verify(c, &key, &hash, &[], &s));
    // Strict DER.
    assert!(p256::parse_der_sig(&unhex("3006020101020102")).is_some());
    assert_eq!(p256::parse_der_sig(&unhex("3007020200ff020102")), Some((vec![0xff], vec![2])));
    for bad in ["3000", "300602010102010200", "3006020180020102", "308106020101020102",
                "300702020001020102", "3007020101020102", "3106020101020102", "3006030101020102",
                "30050200020102", "3006020101020202"] {
        assert_eq!(p256::parse_der_sig(&unhex(bad)), None, "{bad}");
    }
    // Never panics on random input (xorshift).
    let mut x = 0x9e3779b97f4a7c15u64;
    let mut rnd = |len: usize| -> Vec<u8> {
        (0..len).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x as u8 }).collect()
    };
    for len in 0..200 {
        let (k, h, r, s, d) = (rnd(len), rnd(len), rnd(len), rnd(len), rnd(len));
        let mut k4 = k.clone();
        if !k4.is_empty() {
            k4[0] = 4;
        }
        for curve in [Curve::P256, Curve::P384] {
            assert!(!p256::verify(curve, &k, &h, &r, &s));
            assert!(!p256::verify(curve, &k4, &h, &r, &s));
            assert!(!p256::verify(curve, &key, &h, &r, &s));
            assert!(!p256::verify_der(curve, &k4, &h, &d));
            let _ = p256::parse_der_sig(&d);
        }
    }
}
