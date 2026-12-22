# TLS Stage 2e: AES-GCM Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A proven, pure `src/aesgcm.rt` with AES-128 and AES-256 in GCM mode (NIST SP 800-38D), for `TLS_AES_128_GCM_SHA256`, `TLS_AES_256_GCM_SHA384` and the TLS 1.2 ECDHE AES-GCM suites.

**Architecture:** AES is a port of BearSSL's constant-time 32-bit bitsliced implementation (`aes_ct`): no S-box table, so there are no secret-indexed lookups. GHASH multiplies in GF(2^128) bit by bit with masks, which is constant time and simple. GCM is used only with 12-byte nonces, the only size TLS uses. `seal` and `open` mirror `src/chacha.rt`.

**Tech Stack:** Rattle (`.rt`, a Rust dialect), rustc host tests (`tests/run.sh`), Rattle proofs on OMEN (`boot/prove.sh`). Vectors come from FIPS-197 and the McGrew-Viega GCM paper, and match Python `cryptography` 50.0.2.

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md` (Stages, item 2: "then AES-GCM"; module table: "`src/aesgcm.rt` | pure | AES-128 and AES-256 in GCM mode, bitsliced or fixed-schedule"; Testing: "NIST CAVP (SHA, AES) ... Wycheproof (... AES-GCM)").

## Global Constraints

- `src/aesgcm.rt` is pure: no I/O, no `std::fs`, no `sys::`, no C imports. The C import count stays 29.
- Every function carries `#[never_panics]` once `boot/prove.sh aesgcm` proves it. A function that can't be proven stays unmarked, and the commit message says why.
- Constant time: no S-box or other lookup table, and no branch, loop bound or index that depends on key, nonce, plaintext, H or tag bytes. GHASH selects with masks. The tag compare ORs every byte difference and decides once.
- Wrong lengths never panic. A key that isn't 16 or 32 bytes, or a nonce that isn't 12 bytes, makes `seal` return an empty Vec and `open` return `None`.
- Rattle-dialect limits:
  - write constructors as `pub fn default()`, not `#[derive(Default)]`
  - collect `Result`s with loops, never `collect::<Result<..>>()`
  - no `std::mem::take`, and no explicit lifetimes
  - put `#[derive(Drop)]` on structs and enums that hold `String` or `Vec`
  - in proven functions, use `get()` instead of indexing, and use `wrapping_*`, checked or saturating arithmetic
  - mask before narrowing casts, for example `(x & 0xff) as u8`; the prover needs it
- Every commit keeps `bash tests/run.sh` passing. The last task also checks that `boot/build-rattle.sh` still builds on OMEN.

## Reference vectors (matched with Python `cryptography` 50.0.2)

```text
AES block (FIPS-197 C.1 / C.3), plaintext 00112233445566778899aabbccddeeff:
  key 000102..0f                    -> 69c4e0d86a7b0430d8cdb78070b4c55a
  key 000102..1f                    -> 8ea2b7ca516745bfeafc49904b496089
  key 16 x 00, plaintext 16 x 00    -> 66e94bd4ef8a2c3b884cfa59ca342b2e
  key 32 x ff, plaintext 16 x ff    -> d5f93d6d3311cb309f23621b02fbd5e2

GCM (McGrew-Viega test cases; output is ciphertext || tag):
  TC1  key 16 x 00, nonce 12 x 00, no aad, empty pt   -> 58e2fccefa7e3061367f1d57a4e7455a
  TC2  key 16 x 00, nonce 12 x 00, no aad, pt 16 x 00 -> 0388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf
  TC13 key 32 x 00, nonce 12 x 00, no aad, empty pt   -> 530f8afbc74536b9a963b4f1c4cb738b
  TC4  key K = feffe9928665731c6d6a8f9467308308, nonce N = cafebabefacedbaddecaf888,
       aad A = feedfacedeadbeeffeedfacedeadbeefabaddad2,
       pt P = d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39
       -> 42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e0915bc94fbc3221a5db94fae95ae7121a47
  TC16 key K || K (32 bytes), same N, A, P
       -> 522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f66276fc6ece0f4e1768cddf8853bb2d551b
```

Python helpers for any new vector:

```python
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
e = Cipher(algorithms.AES(key), modes.ECB()).encryptor(); e.update(block) + e.finalize()
AESGCM(key).encrypt(nonce12, pt, aad_or_None)   # ciphertext || tag
```

---

### Task 1: constant-time AES block cipher

**Files:**
- Create: `src/aesgcm.rt`
- Create: `tests/aesgcm_test.rs`
- Modify: `src/main.rt` (add `mod aesgcm;` in alphabetical order, before `mod agent;`)
- Modify: `tests/run.sh` line 10 (add `aesgcm` to `names`, right after `x25519`)

**Interfaces:**
- Produces:
  - `pub struct Aes` (`#[derive(Clone, Drop)]`) holding the bitsliced round keys (`Vec<u32>`) and the round count
  - `pub fn Aes::new(key: &[u8]) -> Option<Aes>` (None unless the key is 16 or 32 bytes). A named constructor is fine; `default()` is not needed.
  - `pub fn encrypt_block(&self, block: &[u8]) -> Vec<u8>` (16 bytes out; missing input bytes read as 0)

- [ ] **Step 1: Write the failing tests** in `tests/aesgcm_test.rs`:

```rust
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
```

AES-192 is rejected: TLS does not use it.

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh aesgcm`
Expected: FAIL; the compiler can't find `src/aesgcm.rt`.

- [ ] **Step 3: Implement** by porting BearSSL `aes_ct` (files `aes_ct.c` and `aes_ct_enc.c`; MIT licensed, by Thomas Pornin). Port it from your knowledge of that code; there is no copy in this repo.
  - `bitslice_sbox(q: &mut [u32; 8])`: the Boyar-Peralta S-box circuit, as in `br_aes_ct_bitslice_Sbox`. It is straight-line XOR, AND and NOT on eight words, with no table.
  - `ortho(q: &mut [u32; 8])`: the swap network (`SWAPN` with masks 0x55555555, 0x33333333, 0x0F0F0F0F).
  - Key schedule (`br_aes_ct_keysched` plus `br_aes_ct_skey_expand`):
    - The S-box in the schedule goes through `bitslice_sbox` too, via `sub_word`.
    - Rcon is a public constant table, indexed only by the round number, which is fine.
    - Store the expanded `Vec<u32>` of `2 * (rounds + 1) * 4` words; BearSSL calls it `skey`.
  - Encrypt (`br_aes_ct_bitslice_encrypt` with `add_round_key`, `shift_rows`, `mix_columns`): load one block into `q[0], q[2], q[4], q[6]` (little-endian words), leave `q[1], q[3], q[5], q[7]` zero (BearSSL encrypts two blocks at once; we use one), `ortho`, run the rounds, `ortho`, and store.
  - The first `//!` line is exactly `//! AES-128 and AES-256 in GCM mode (NIST SP 800-38D).` and the second is `//! Pure: no I/O. Constant time: bitsliced AES (BearSSL aes_ct port, MIT) with no S-box table; masked GHASH.`
  - Mark every function `#[never_panics]`. Use `get`/`get_mut` or fixed-array indices with literal or `& 7` indexes, and `wrapping_*`.
  - Cross-check 500 random keys and blocks for each key size against Python (`modes.ECB`) in `/tmp/claude-1000/s/724976697486/scratchpad`, not in the repo, and record the result in the report.

Add `mod aesgcm;` to `src/main.rt`, and add `aesgcm` after `x25519` in `tests/run.sh`.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh aesgcm && bash tests/run.sh`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/aesgcm.rt tests/aesgcm_test.rs src/main.rt tests/run.sh
git commit -m "aesgcm: constant-time bitsliced AES-128/256 (BearSSL aes_ct port)"
```

---

### Task 2: GHASH and GCM `seal` / `open`

**Files:**
- Modify: `src/aesgcm.rt` (append)
- Modify: `tests/aesgcm_test.rs` (append)

**Interfaces:**
- Consumes: `Aes::new`, `Aes::encrypt_block`.
- Produces:
  - `pub fn seal(key: &[u8], nonce: &[u8], aad: &[u8], plaintext: &[u8]) -> Vec<u8>` (ciphertext || 16-byte tag; empty on a bad key or nonce length)
  - `pub fn open(key: &[u8], nonce: &[u8], aad: &[u8], sealed: &[u8]) -> Option<Vec<u8>>` (None on bad lengths, `sealed` shorter than 16, or a tag mismatch; it decrypts only after the tag matches)

- [ ] **Step 1: Write the failing tests** (append):

```rust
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
```

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh aesgcm`
Expected: FAIL; `seal` is not found.

- [ ] **Step 3: Implement** (SP 800-38D):
  - `H = encrypt_block(0^16)`. `J0 = nonce || 00000001`.
  - The counter blocks for the plaintext start at `inc32(J0)`. `inc32` increments the last 4 bytes big-endian, wrapping. The keystream is `encrypt_block` of each counter block; XOR it into the data and let the last partial block truncate.
  - `ghash(h, aad, ct)`: process `aad` zero-padded to 16, then `ct` zero-padded to 16, then a block holding `(aad.len()*8) as u64` and `(ct.len()*8) as u64` big-endian. For each block, `y = gf_mul(y ^ block, h)`.
  - `gf_mul(x, y)`: the textbook right-shift algorithm (SP 800-38D Algorithm 1) on two `u64` halves.
    - Loop over all 128 bits of x.
    - `mask = 0u64.wrapping_sub(bit)` selects whether `v` is XORed into `z`.
    - `v` shifts right one bit; XOR `0xe1 << 56` into the high half with a mask from the bit shifted out.
    - Use no `if` on data bits.
  - The tag is `encrypt_block(J0) XOR ghash`.
  - `open` computes the tag over the received ciphertext, compares with a constant-time `ct_eq` (same shape as in `src/chacha.rt`), and only then decrypts.
  - Mark every function `#[never_panics]`.
  - Cross-check 500 random cases (key 16 and 32, aad 0..64 bytes, plaintext 0..300 bytes) against Python `AESGCM` in the scratchpad, and record the result in the report.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh aesgcm && bash tests/run.sh`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/aesgcm.rt tests/aesgcm_test.rs
git commit -m "aesgcm: GHASH and GCM seal/open"
```

---

### Task 3: Prove, check the build, update the README

**Files:**
- Modify: `src/aesgcm.rt` (only if the prover rejects a shape)
- Modify: `README.md`

- [ ] **Step 1: Prove on OMEN**

```bash
rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/prove.sh aesgcm 2>&1 | tail -20'
```

Expected: `Build completed successfully`. If a goal fails, change the function's shape and keep its logic. Earlier modules needed masks before narrowing casts. Re-run `bash tests/run.sh aesgcm` after each change.

- [ ] **Step 2: Negative control.** In the OMEN copy only, add an unguarded index such as `let _ = key[40];` to `seal`, re-run, and expect a FAIL. Then restore the file with rsync.

- [ ] **Step 3: Whole-crate build**

```bash
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/build-rattle.sh 2>&1 | tail -3'
```

Expected: the build succeeds.

- [ ] **Step 4: README by hand.** Do not run `boot/proof-status.sh` on the laptop.
  - Add a row in file order (`aesgcm` sorts before `chacha`), in the same format, including "Tested against FIPS-197 and the McGrew-Viega GCM vectors." The first cell is "`src/aesgcm.rt`: AES-128 and AES-256 in GCM mode (NIST SP 800-38D)".
  - Raise the fully proven count from 10 to 11 everywhere, and add AES-GCM to the module list line and the crypto audit-disclaimer sentence.
  - Add one line under the proof table: "AES is a port of BearSSL's constant-time `aes_ct` (MIT, Thomas Pornin)."
  - Leave the "Other" count alone if it counts only files without their own row.

- [ ] **Step 5: Run everything and commit**

Run: `bash tests/run.sh`
Expected: all PASS.

```bash
git add src/aesgcm.rt README.md
git commit -m "aesgcm: proven never to panic; README row"
```
