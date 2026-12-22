#[path = "../src/bignum.rt"]
mod bignum;
#[path = "../src/sha2.rt"]
mod sha2;
#[path = "../src/rsa.rt"]
mod rsa;

use rsa::Hash;

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn digest(h: Hash, m: &[u8]) -> Vec<u8> {
    match h {
        Hash::Sha256 => sha2::sha256(m),
        Hash::Sha384 => sha2::sha384(m),
        Hash::Sha512 => sha2::sha512(m),
    }
}

#[test]
fn wycheproof_rsa() {
    let data = include_str!("data/rsa_wycheproof.txt");
    let (mut n_cases, mut fails) = (0, Vec::new());
    let (mut pss, mut hash, mut slen, mut n, mut e) = (false, Hash::Sha256, 0usize, Vec::new(), Vec::new());
    for line in data.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let f: Vec<&str> = line.split(' ').collect();
        if f[0] == "k" {
            pss = f[1] == "pss";
            hash = match f[2] { "sha256" => Hash::Sha256, "sha384" => Hash::Sha384, _ => Hash::Sha512 };
            slen = f[3].parse().unwrap();
            n = unhex(f[4]);
            e = unhex(f[5]);
            continue;
        }
        let d = digest(hash, &unhex(f[2]));
        let sig = unhex(f[3]);
        let got = if pss { rsa::verify_pss(&n, &e, hash, &d, &sig, slen) } else { rsa::verify_pkcs1(&n, &e, hash, &d, &sig) };
        let ok = match f[1] { "valid" => got, "invalid" => !got, _ => true };
        if !ok {
            fails.push(format!("{} want {} got {}", f[0], f[1], got));
        }
        n_cases += 1;
    }
    assert_eq!(n_cases, 1434);
    assert!(fails.is_empty(), "{} failures: {:?}", fails.len(), &fails[..fails.len().min(20)]);
}

// One 3072-bit key from Python `cryptography` (rsa.generate_private_key(65537, 3072)), signing b"ais".
const PY_N: &str = "9d68640146ec47cac6c44f64394376a3c2a833a6e338a5f563798e5e0db18eecd487c71c203e3969ad7b857cc4a2b5297505e709bf23a3d41354e8b282bac0515d4a66d5dbe77d36acfd4aa27afd42e44422aafee731d66c89dc7baceba6552a5bc0201be5291e304fe50a26cc7f3c57eb2fafb063f9c2c745d95d0f36e465cb54cb43b0bd622a3be938a5fcc53538153bbd2b313caf8bca9c477f9b0f3d8ea775f933a00b6e201025eef1c4a116bb40babf49c81875e25dfdda98f0c12fa833187d5117f42e127105a1f4935b1c6954bae4da4ed809da89bf689bd6536ed70b2a7a0671b97af3866eaac1bc91088cae2f543ab83b7c90709fef3d509d7966beba9f67f669fadc4b1e7603051c42fed0845df0ddc0d170dd0c0a235590adf8e65fd9e24cd6939e737fa3af8a0557310c00d92ecd8d8f186d3fc0ea826b61179d8968987eeab57b77786f3875bfeb29bb6af11e1e8b198a82b22f323f0006b5146da76671aa93b23e353276da815ae61973c4a2dfd06c3f68e7836061991c3d77";
const PY_E: &str = "010001";
const PY_PKCS1_256: &str = "7ccb8743d0e1204ad5f37b81b346c48925a62f28505e32120316901850af613cb80ae8458075ee8af10921ebd22df514f778c5b2571bb319dece858857de8fec403f96b62edc1dab41c29052e5e99d9202973b5934ef767bac8bb720cb8e55ecee6ab86132482e272ce3f0bb73fae60711d8de4bdf42e8c31e6187bc3413fd3a48574d19a1ee4646ad28e84f37ceac244376cebf5ae4075903ff789a4ec0df9781534c78d708b2e808529f69bcd96ac96bd1ccceffb46c8ec0a8307c5c2c5aca2f1d3d4d32e26093016ed8b7668645f2cc930ccbfc0b581638dcd492480635dc247343b2ed506a1fbad9c645bae763bc25947e0fdd989e27d5132d1b005d96e671a34410d162210a9f3deeb20a2305bece84dcfdff8897d18a0b696300ad554468c929a97e5077d0ccc5c5d3fab2182082958a13cd01b5363b552528bab5be367094d125eb2c7e37ae4b777e66fc13bf21ee2aa73b77ada38ed2d17adc5c2894b1de336f81bf1ba9142318391ea29927f2c11847daa2f515ec817f6851a6d425";
const PY_PSS_256: &str = "8109ffede0bb0da2fcf7a939d8727410ac403c73d1a6ffc4e50b52bc9d52daf6d85d2cedd76c0e42e553e6fe6ca4a47b55823e9341bff9b8036742ec50285efe0cf5dbcf16cbb50beac592a422d793344cf0262b5226296b160310ac2c06dc79fb724ec631e0e37e27884b9839a1d4636233cc71119a6f157ee89f640a39a5c35e35e3c15f4317b5bb4cd1b5fcc178ee3221d13b2e01fbc3b6951ddc24bc9ff081634b43a8ad01a97fd327fa822632a98c593431a7142f7ebb5a61b5094f2dca97a9823036b0a2f22fd35952e5d6bdd2faaf7b7fc8c4b7425e319593e71871723da820974cd620866266f226daf1261c890ed191891d0d61ec5c0d71183590426be4bcc1e75ac4630037cc9af66ea3f3f82100411b66408bdbfdec2481c0492ddf7d7e285b559c202a2b29ede90d45f842c1564f1aa45f5e7e2f142aec20d28139d4802344e7391592ddc781bab5c01f475fe5143b06cf7f87b341d78f57010210777b5cff1aab0f7eaf863d1b32315e08007c5b74e582ec136b6b87c78310f8";
const PY_PKCS1_384: &str = "09f9c02d546fa53dd0ba2e59446f6965623f7ed2327a6ed76999eacc768ab548bf1f51d50d5ba31730cafd2942dfc99a1c63674b4549ec1a05c2b00fad177a5d8fd71c5904b48733f740507a5f25c747ae486efa070aebfad8cbdc1e686af981f841142f4576233c1571acfa1e047e1017e5754f4f18951e94ab0d99044fcfa059cb6ac4b31abccc1351cdfd5937fe08592632f58437bd342ca2d473ce2fd1b5fd2076d9e8f9783cca77f4360e73130aea67f14273077379f26993d4c7428831267b341622d856b7bbc584f11337d59d4b800ef4434c3f0208d2040be4b92cb05460434702537da2f7b9dcdc6f234fc40ea09dbe9bea0fe160b742bc95c3f5c05952621ed29d40f10c8cb7ac379edaa7deb50cebf493e9fc7f878dc57b62ed7cf5682c13504b7dd717f0a307605bd09bfbd51c6a948a6a046e2cbaaa094ce7ec80da52f7555cb840e74b31a41c7a41d76435209f2548512eb7962d7e5e5a15832b092614126ac7a76e38cd2c57db9f930983ba42492cda9d3b98db2ae36d5ea8";
const PY_PSS_384: &str = "6e9dec7b6a44f1b97338b703df93f8f3b2a2bc1a3000bd8c6f3fa02b85d1e06c4d7a4237ec32a5d01984add84fa662248d19034d919145f4d1b5d636dd5b85604de5cfd61ed4db983fd471fdf22d2b7dde5b1d526d4b5f5dd75f72ce51a41356cf79a97655857e3a0c4154c64555c561895d601fa8e358905a5d487a170701ba0fa0362d190c30118a430cae117692fea2be0bb96f7d0efdc752f7ee56c81bd687102e82527f6336646eee62a1c2be4ff4f1d6757474e9ce4196cbc651b301e5a24c0f9ebe9e592ee1942a5363b03b21c8ac969c22d2273ac662d146d3414423469fa7cf005dbf7fcb432c2690ba276ebd9935c58455ada613c68914933334a97fee2271d52f41db35a00b8c938206276b778e77978de046522101133aa36f329c2c3c01b95640b317f89e73ec19617ce2aacd429de4909dfef852a904c9ecd247cfcfdecb33c12940290a775de4f68ec64dbc65556101002509cac1aa10112e039e2fa942fccbccf57982fa186c9f25c680afc976f556f7a4a1ab5b0ce7d3a6";
const PY_PKCS1_512: &str = "9af0f944f81b17eab1d38e2ef29bf2cd4d73dd2e9c72b13888b1d0b81f7367fb0faf93c4f45295308b778fbcb8af96894c917fc22d8835c97aff357020bf1c4f9127c1944c18aa6a566c663d45f3c3e3df74dc1fac79788ffa5ee0eeb512188197380c19836ce420f2d16555fa1103dabd743ae0d2957bdcb0f28aaf9cb8c9557530119032bbfd13b8fb1b491b2838f37f4a9db603c003fc80292cdbc331978670e091effbf417bf33cc0e43b39a7cc3cd86ac7f1b41ed2219b12e23b7c6ed901283198ef13c87f426211238acfaed85debb176f5b44fd81dc2135009e777033385c295b135c7adf319766830f68b719fa1875e8a5ffbfb792b8f8fe42bc8220795190a0e54236127556f32ae402ad3e03745dcaf1bd83ac5fe02884d87993fc6e99cd3dfe5f3c46e4c95f84047a717c1db4cfa0211dc9d6e2cc6a03e80646dfaf38e0ceea5e9b526b1b2224589bdadbb94ba8d3a62f085764009eba42eff6b7572d3e6e46968c150f4d0f903858d66fe17b3d93225b31cc8aead8741f97856a";
const PY_PSS_512: &str = "20e91de047f4cfc128b14e973d786784d22f2fb4f788c5e7fa83f470a7c6852e82358954e5831b4ccac75db0922773470ec39d7fb044cfee7693b43e6dd8ca63cfd99b983cb8712f3396a447f9ab8ff5b56328f5e651622573de592f87a1e14be75bf0fd889e6226f446eb43fa81fc7221c0c449c83aa23f643b264d729d7d95c8e3f6e6f5b0b1376fa1025fb56eded6408fe37662174bbc13e4078379faefc5afe22f4afbed51f298e663191fdd02faace9e34db49163193104e1aabb9cc2d2c7a7731cabe533e5ca50f44214349d4b8ee09f1d2a0b1cadb6e0a246f5dff7470ac75e173d1615f028a16080d4ba0918eb3105ba810f3f74fedee6912769092aab2c57368cb568c774191772b83bf0ff3bb6dbfe15b9a8374130326936df3078e5709d5e0d8088c7177b964afc8c77104623d80c3e6e2665806881f046ed61f1e14afc540d80b9fd7955ff5d9f009068bc975d2a5bb2aee1ca48e6c3d0735dc5a091268c0f3eaea7bb139e18ad1dda0b6b635f513211a804cbd370c46267b827";

const ALL: [Hash; 3] = [Hash::Sha256, Hash::Sha384, Hash::Sha512];

fn py_sigs(h: Hash) -> (Vec<u8>, Vec<u8>) {
    match h {
        Hash::Sha256 => (unhex(PY_PKCS1_256), unhex(PY_PSS_256)),
        Hash::Sha384 => (unhex(PY_PKCS1_384), unhex(PY_PSS_384)),
        Hash::Sha512 => (unhex(PY_PKCS1_512), unhex(PY_PSS_512)),
    }
}

#[test]
fn python_signed() {
    let (n, e) = (unhex(PY_N), unhex(PY_E));
    for h in ALL {
        let d = digest(h, b"ais");
        let sl = d.len();
        let (p1, ps) = py_sigs(h);
        assert!(rsa::verify_pkcs1(&n, &e, h, &d, &p1), "{h:?} pkcs1");
        assert!(rsa::verify_pss(&n, &e, h, &d, &ps, sl), "{h:?} pss");
        let mut bad = d.clone();
        bad[0] ^= 1;
        assert!(!rsa::verify_pkcs1(&n, &e, h, &bad, &p1));
        assert!(!rsa::verify_pss(&n, &e, h, &bad, &ps, sl));
        for s in [&p1, &ps] {
            let mut t = s.clone();
            *t.last_mut().unwrap() ^= 1;
            assert!(!rsa::verify_pkcs1(&n, &e, h, &d, &t));
            assert!(!rsa::verify_pss(&n, &e, h, &d, &t, sl));
        }
        assert!(!rsa::verify_pss(&n, &e, h, &d, &p1, sl), "{h:?} pkcs1 as pss");
        assert!(!rsa::verify_pkcs1(&n, &e, h, &d, &ps), "{h:?} pss as pkcs1");
    }
    // Leading zero bytes of n and e are ignored.
    let (d, (p1, _)) = (digest(Hash::Sha256, b"ais"), py_sigs(Hash::Sha256));
    assert!(rsa::verify_pkcs1(&[&[0u8, 0][..], &n].concat(), &[&[0u8][..], &e].concat(), Hash::Sha256, &d, &p1));
}

fn add_one(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    for x in v.iter_mut().rev() {
        let (y, c) = x.overflowing_add(1);
        *x = y;
        if !c {
            break;
        }
    }
    v
}

struct Xs(u64);
impl Xs {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn bytes(&mut self, max: usize) -> Vec<u8> {
        let len = (self.next() % (max as u64 + 1)) as usize;
        (0..len).map(|_| self.next() as u8).collect()
    }
}

#[test]
fn edges() {
    let (n, e) = (unhex(PY_N), unhex(PY_E));
    let h = Hash::Sha256;
    let d = digest(h, b"ais");
    let (p1, ps) = py_sigs(h);
    let both = |n: &[u8], e: &[u8], d: &[u8], sig: &[u8], sl: usize| {
        rsa::verify_pkcs1(n, e, h, d, sig) || rsa::verify_pss(n, e, h, d, sig, sl)
    };
    // Modulus size and parity.
    let mut n2047 = vec![0xffu8; 256];
    n2047[0] = 0x7f;
    let mut n4097 = vec![0xffu8; 513];
    n4097[0] = 0x01;
    let mut even = n.clone();
    *even.last_mut().unwrap() ^= 1;
    let two = |k: usize| {
        let mut s = vec![0u8; k];
        s[k - 1] = 2;
        s
    };
    assert!(!both(&n2047, &e, &d, &two(256), 32));
    assert!(!both(&n4097, &e, &d, &two(513), 32));
    assert!(!rsa::verify_pkcs1(&even, &e, h, &d, &p1));
    assert!(!rsa::verify_pss(&even, &e, h, &d, &ps, 32));
    // Exponent.
    for bad_e in [vec![1u8], vec![2], vec![1, 0, 0], n.clone(), vec![]] {
        assert!(!rsa::verify_pkcs1(&n, &bad_e, h, &d, &p1));
        assert!(!rsa::verify_pss(&n, &bad_e, h, &d, &ps, 32));
    }
    // Exponent bit length: 2^33+1 (34 bits) is rejected; 2^33-1 (33 bits) is accepted by the cap but wrong.
    for bad_e in [vec![2u8, 0, 0, 0, 1], vec![1, 255, 255, 255, 255]] {
        assert!(!rsa::verify_pkcs1(&n, &bad_e, h, &d, &p1));
        assert!(!rsa::verify_pss(&n, &bad_e, h, &d, &ps, 32));
    }
    // Signature length k-1 (drop a byte), k+1 (leading zero, or a trailing byte).
    for s in [&p1, &ps] {
        let short = s[1..].to_vec();
        let zero_pad = [&[0u8][..], s].concat();
        let mut long = s.clone();
        long.push(0);
        for t in [short, zero_pad, long] {
            assert!(!both(&n, &e, &d, &t, 32));
        }
    }
    // Signature equal to n and n+1 (same length: n's last byte is odd, so no carry out).
    assert_eq!(add_one(&n).len(), n.len());
    assert!(!both(&n, &e, &d, &n, 32));
    assert!(!both(&n, &e, &d, &add_one(&n), 32));
    // Digest of the wrong length.
    assert!(!rsa::verify_pkcs1(&n, &e, h, &d[..31], &p1));
    assert!(!rsa::verify_pss(&n, &e, h, &d[..31], &ps, 32));
    let d64 = [&d[..], &d[..]].concat();
    assert!(!rsa::verify_pkcs1(&n, &e, Hash::Sha512, &d64, &p1));
    // Salt too long: emLen = 384, hLen = 32, so sLen 351 needs 385 bytes.
    assert!(!rsa::verify_pss(&n, &e, h, &d, &ps, 351));
    assert!(!rsa::verify_pss(&n, &e, h, &d, &ps, usize::MAX));
    assert!(!rsa::verify_pss(&n, &e, h, &d, &ps, 31));
    // No panic on random input in every argument.
    let mut r = Xs(0x9e37_79b9_7f4a_7c15);
    for i in 0..300 {
        let hh = ALL[(r.next() % 3) as usize];
        let sl = match r.next() % 4 {
            0 => usize::MAX,
            1 => (r.next() % 600) as usize,
            _ => (r.next() % 70) as usize,
        };
        let dd = r.bytes(600);
        // Half the cases use the real key so the random signature reaches the padding checks.
        let real = i % 2 == 0;
        let (nn, ee, sig) = if real {
            let mut s: Vec<u8> = (0..n.len()).map(|_| r.next() as u8).collect();
            s[0] &= 0x7f;
            (n.clone(), e.clone(), s)
        } else {
            (r.bytes(600), r.bytes(600), r.bytes(600))
        };
        let dd = if i % 4 == 0 { dd.iter().copied().cycle().take(rsa_len(hh)).collect::<Vec<u8>>() } else { dd };
        let (a, b) = (rsa::verify_pkcs1(&nn, &ee, hh, &dd, &sig), rsa::verify_pss(&nn, &ee, hh, &dd, &sig, sl));
        if real {
            assert!(!a && !b, "random signature verified");
        }
    }
}

// 2049-bit key (8m+1 bits, so emLen = k - 1 and the top byte of s^e mod n is 0),
// PSS SHA-256 with the maximum salt, emLen - hLen - 2 = 256 - 32 - 2 = 222.
const N2049: &str = "0163432f50aec3ee87252c6ff6794fbc64c2eb872c076b1909d9b47040583478ee8ba88049da4e07074bc533e6ae6d7ef3e7cdebf0b09f414c8e8360fa3d71b7f37dff0943b3fc143f46114ea0642e1885c434f05f5ec0d746f154a6d6e8bbc85c32b2b12b269df24b5b709f355255e3ea178fa340faa34d0305be9fc35c228bf1c476076f8a8106f3a24733951f2aed94f387ec13c8b22c87a987516694e3204164085a4224ea7eb7554c4da16f9be85596457e4da0d3e857c1d5457279abcd7775260365a959bb8bcf85ec13280903e2f6b83ad0075bb4ef6db67412620de91e3865d6d4b9afd1867862dc7ffcd811de4aedf0a50ac97e2eb8f9526c16acdd33";
const D2049: &str = "0b3a270f516a8c133480791666baba3599a34bd27d71f4f3fea60fa8f4a4c211";
const PSS2049: &str = "010f2d5e13735ab3b7d42972ffa67550536dbddc85405802dcbb064e85a8e17437420d76309c85d813040ee44c1daae22e34c7eb35e75319543024b9b91bf464d5c76933c03c77d711c5e5b3284255a6f40038ab7ade31439658efc56ceee8b87d0dfb151a5e73eecd24575c3563fe586fc6a03b88f7acf23aab42bb2772d3fa0765625ba4cd9e461de8fd05804b62471835890dbc108a3f2bee9b8c36b37c18cd032a13b1a63cf40730adafbbfb9024e861a69252171df9c880843992fdf87d434c6c53788613a60f45c29163865aea40907f6f1113f454b8baab58333774b017d39c595655156b1c29a718354c4d33d799eb44a31b05c0e6e87c257531898037";

#[test]
fn pss_2049_max_salt() {
    let (n, e, d, sig) = (unhex(N2049), unhex(PY_E), unhex(D2049), unhex(PSS2049));
    assert_eq!(n.len(), 257);
    assert!(rsa::verify_pss(&n, &e, Hash::Sha256, &d, &sig, 222));
    assert!(!rsa::verify_pss(&n, &e, Hash::Sha256, &d, &sig, 221));
    let mut bad = sig.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(!rsa::verify_pss(&n, &e, Hash::Sha256, &d, &bad, 222));
}

fn rsa_len(h: Hash) -> usize {
    match h {
        Hash::Sha256 => 32,
        Hash::Sha384 => 48,
        Hash::Sha512 => 64,
    }
}
