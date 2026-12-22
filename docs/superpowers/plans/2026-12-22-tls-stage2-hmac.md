# TLS Stage 2b: HMAC and HKDF Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Proven, pure HMAC (RFC 2104) and HKDF (RFC 5869) over SHA-256 and SHA-384, which TLS 1.3 uses for every key and the Finished messages.

**Architecture:** They go into `src/sha2.rt`, as the spec's module table says ("SHA-256, SHA-384 and SHA-512, plus HMAC and HKDF"). A small `Alg` enum picks SHA-256 or SHA-384 at run time, because TLS picks the hash from the cipher suite. HMAC keeps the existing streaming structs. HKDF is built on HMAC.

**Tech Stack:** Rattle (`.rt`, a Rust dialect), rustc host tests (`tests/run.sh`), Rattle proofs on OMEN (`boot/prove.sh`).

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md` (Stages, item 2: "then HMAC and HKDF").

## Global Constraints

- `src/sha2.rt` stays pure: no I/O, no `std::fs`, no `sys::`, no C imports. The C import count stays 29.
- Every new function carries `#[never_panics]` once `boot/prove.sh sha2` proves it. A function that can't be proven stays unmarked, and the commit message says why.
- Outputs must match RFC 4231 (HMAC) and RFC 5869 (HKDF). Check every expected value in a test against Python first: `python3 -c "import hmac,hashlib; ..."`.
- No branch or table lookup indexed by key bytes. Key bytes are only XORed and hashed.
- The existing SHA-2 API and its tests are unchanged.
- Rattle-dialect limits:
  - write constructors as `pub fn default()`, not `#[derive(Default)]`
  - collect `Result`s with loops, never `collect::<Result<..>>()`
  - no `std::mem::take`, and no explicit lifetimes
  - put `#[derive(Drop)]` on structs and enums that hold `String` or `Vec`
  - in proven functions, use `get()` instead of indexing, and use `wrapping_*`, checked or saturating arithmetic
- Every commit keeps `bash tests/run.sh` passing. The last task also checks that `boot/build-rattle.sh` still builds on OMEN.

---

### Task 1: `Alg`, `hash`, `hmac`, `hkdf_extract`, `hkdf_expand`

**Files:**
- Modify: `src/sha2.rt` (append; update the module doc's first lines to say it also holds HMAC and HKDF, keeping the first `//!` line free of ':' after its title, because `boot/proof-status.sh` cuts there)
- Modify: `tests/sha2_test.rs` (append)

**Interfaces:**
- Consumes: `Sha256::default()`, `Sha512::sha384()`, their `update` and `finish`, and `sha256` and `sha384` from `src/sha2.rt`.
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub enum Alg { Sha256, Sha384 }`
  - `pub fn len(alg: Alg) -> usize` (32 or 48)
  - `pub fn hash(alg: Alg, data: &[u8]) -> Vec<u8>`
  - `pub fn hmac(alg: Alg, key: &[u8], data: &[u8]) -> Vec<u8>`
  - `pub fn hkdf_extract(alg: Alg, salt: &[u8], ikm: &[u8]) -> Vec<u8>` (an empty salt means `len(alg)` zero bytes, as RFC 5869 says)
  - `pub fn hkdf_expand(alg: Alg, prk: &[u8], info: &[u8], n: usize) -> Vec<u8>` (`n` bytes; an empty Vec when `n > 255 * len(alg)`)

- [ ] **Step 1: Write the failing tests** (append to `tests/sha2_test.rs`; it already has `fn hex`):

```rust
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
```

Before relying on these values, check each one in Python. For `PY_K64_SHA256` and `PY_K128_SHA384`, compute and paste the hex as two `const &str` values above the test:
`python3 -c "import hmac,hashlib;print(hmac.new(b'\x11'*64,b'x',hashlib.sha256).hexdigest());print(hmac.new(b'\x22'*128,b'x',hashlib.sha384).hexdigest())"`
Check the RFC 5869 values too, for example with `hmac.new(salt, ikm, hashlib.sha256)` for the PRK.

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh sha2`
Expected: FAIL; `Alg` and `hmac` are not found.

- [ ] **Step 3: Implement** (append to `src/sha2.rt`):

```rust
/// Which hash HMAC and HKDF use. TLS picks it from the cipher suite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alg {
    Sha256,
    Sha384,
}

/// Output length in bytes.
#[never_panics]
pub fn len(alg: Alg) -> usize {
    match alg {
        Alg::Sha256 => 32,
        Alg::Sha384 => 48,
    }
}

#[never_panics]
fn block_len(alg: Alg) -> usize {
    match alg {
        Alg::Sha256 => 64,
        Alg::Sha384 => 128,
    }
}

#[never_panics]
pub fn hash(alg: Alg, data: &[u8]) -> Vec<u8> {
    match alg {
        Alg::Sha256 => sha256(data),
        Alg::Sha384 => sha384(data),
    }
}

/// hash(prefix || data), streaming so `data` is not copied.
#[never_panics]
fn hash2(alg: Alg, prefix: &[u8], data: &[u8]) -> Vec<u8> {
    match alg {
        Alg::Sha256 => {
            let mut s = Sha256::default();
            s.update(prefix);
            s.update(data);
            s.finish()
        }
        Alg::Sha384 => {
            let mut s = Sha512::sha384();
            s.update(prefix);
            s.update(data);
            s.finish()
        }
    }
}

/// HMAC (RFC 2104).
#[never_panics]
pub fn hmac(alg: Alg, key: &[u8], data: &[u8]) -> Vec<u8> {
    let b = block_len(alg);
    let mut k = if key.len() > b { hash(alg, key) } else { key.to_vec() };
    k.resize(b, 0);
    let ipad: Vec<u8> = k.iter().map(|x| x ^ 0x36).collect();
    let opad: Vec<u8> = k.iter().map(|x| x ^ 0x5c).collect();
    let inner = hash2(alg, &ipad, data);
    hash2(alg, &opad, &inner)
}

/// HKDF-Extract (RFC 5869). An empty salt means a string of zeros of hash length.
#[never_panics]
pub fn hkdf_extract(alg: Alg, salt: &[u8], ikm: &[u8]) -> Vec<u8> {
    if salt.is_empty() {
        hmac(alg, &vec![0u8; len(alg)], ikm)
    } else {
        hmac(alg, salt, ikm)
    }
}

/// HKDF-Expand (RFC 5869): `n` bytes, or an empty Vec when `n` is over 255 hash lengths.
#[never_panics]
pub fn hkdf_expand(alg: Alg, prk: &[u8], info: &[u8], n: usize) -> Vec<u8> {
    let h = len(alg);
    if n > h.saturating_mul(255) {
        return Vec::new();
    }
    let mut out: Vec<u8> = Vec::new();
    let mut t: Vec<u8> = Vec::new();
    let mut i: u8 = 1;
    while out.len() < n {
        let mut msg = t.clone();
        msg.extend_from_slice(info);
        msg.push(i);
        t = hmac(alg, prk, &msg);
        out.extend_from_slice(&t);
        i = i.wrapping_add(1);
    }
    out.truncate(n);
    out
}
```

The loop runs at most 255 times, because `n <= 255 * h`, so `i` never wraps in practice. `wrapping_add` only satisfies the prover. If the prover can't bound the `while` loop, Task 2 rewrites it as `for` over `1..=blocks` with `blocks = n.div_ceil(h)`; keep the logic.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh sha2 && bash tests/run.sh`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/sha2.rt tests/sha2_test.rs
git commit -m "sha2: HMAC and HKDF over SHA-256 and SHA-384"
```

---

### Task 2: Prove, check the build, update the README

**Files:**
- Modify: `src/sha2.rt` (only if the prover rejects a shape)
- Modify: `README.md`

- [ ] **Step 1: Prove on OMEN**

```bash
rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/prove.sh sha2 2>&1 | tail -20'
```

Expected: `Build completed successfully`. If a goal fails, change the function's shape and keep its logic. For example, replace the `map(...).collect()` pads with a `while` loop over `get`, or bound the `hkdf_expand` loop as Task 1 notes. Re-run `bash tests/run.sh sha2` after each change.

- [ ] **Step 2: Negative control.** In the OMEN copy only, change one `get(` in `src/sha2.rt` to direct indexing, re-run `boot/prove.sh sha2`, and expect a FAIL. Then restore the file with rsync.

- [ ] **Step 3: Whole-crate build**

```bash
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/build-rattle.sh 2>&1 | tail -3'
```

Expected: the build succeeds.

- [ ] **Step 4: README.** Edit the `src/sha2.rt` row by hand. Do not run `boot/proof-status.sh` on the laptop, because it has no proof results there and rewrites proven rows wrongly.
  - The row's first cell names HMAC and HKDF, matching the new first `//!` line.
  - The function count is the new total of `#[never_panics]` functions in `src/sha2.rt`.
  - Check every other line that names SHA-2 in `README.md`. Make no claim beyond "proven never to panic, tested against RFC 4231 and RFC 5869 vectors".

- [ ] **Step 5: Run everything and commit**

Run: `bash tests/run.sh`
Expected: all PASS.

```bash
git add src/sha2.rt README.md
git commit -m "sha2: HMAC and HKDF proven never to panic; README"
```
