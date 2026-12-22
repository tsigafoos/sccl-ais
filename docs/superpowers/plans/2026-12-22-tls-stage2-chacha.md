# TLS Stage 2c: ChaCha20-Poly1305 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A proven, pure `src/chacha.rt` with the ChaCha20-Poly1305 AEAD (RFC 8439), used by the TLS 1.3 and 1.2 cipher suites `TLS_CHACHA20_POLY1305_SHA256` and `ECDHE-*-CHACHA20-POLY1305`.

**Architecture:** One module with three layers: the ChaCha20 stream cipher, the Poly1305 one-time authenticator (26-bit limbs, poly1305-donna style, so all arithmetic fits in `u64`), and the AEAD construction `seal` and `open`. `open` returns `None` on any tag mismatch and compares tags in constant time.

**Tech Stack:** Rattle (`.rt`, a Rust dialect), rustc host tests (`tests/run.sh`), Rattle proofs on OMEN (`boot/prove.sh`). Expected values come from RFC 8439, cross-checked with Python's `cryptography` package (installed on the laptop).

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md` (Stages, item 2: "then ChaCha20-Poly1305"; Testing: "RFC 8439 (ChaCha20-Poly1305)").

## Global Constraints

- `src/chacha.rt` is pure: no I/O, no `std::fs`, no `sys::`, no C imports. The C import count stays 29.
- Every function carries `#[never_panics]` once `boot/prove.sh chacha` proves it. A function that can't be proven stays unmarked, and the commit message says why.
- No branch and no table lookup indexed by key, nonce, plaintext or tag bytes (spec Non-goals). Poly1305's final reduction uses masks, not `if`. The tag compare ORs every byte difference and decides once at the end.
- Wrong input lengths never panic: a key that isn't 32 bytes or a nonce that isn't 12 bytes makes `seal` return an empty Vec and `open` return `None`.
- Rattle-dialect limits:
  - write constructors as `pub fn default()`, not `#[derive(Default)]`
  - collect `Result`s with loops, never `collect::<Result<..>>()`
  - no `std::mem::take`, and no explicit lifetimes
  - put `#[derive(Drop)]` on structs and enums that hold `String` or `Vec`
  - in proven functions, use `get()` instead of indexing, and use `wrapping_*`, checked or saturating arithmetic
- Every commit keeps `bash tests/run.sh` passing. The last task also checks that `boot/build-rattle.sh` still builds on OMEN.

## Reference vectors (verified with Python `cryptography` 50.0.2)

```text
BLOCK  key 000102..1f, nonce 000000090000004a00000000, counter 1, 64 zero bytes in:
10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4ed2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e

ENC    key 000102..1f, nonce 000000000000004a00000000, counter 1, plaintext SUNSCREEN:
6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0bf91b65c5524733ab8f593dabcd62b3571639d624e65152ab8f530c359f0861d807ca0dbf500d6a6156a38e088a22b65e52bc514d16ccf806818ce91ab77937365af90bbf74a35be6b40b8eedf2785e42874d

POLY   key 85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b, msg "Cryptographic Forum Research Group":
a8061dc1305136c6c22b8baf0c0127a9
POLYEMPTY same key, empty msg: 0103808afb0db2fd4abff6af4149f51b
POLYFF key 32 x 0xff, msg 100 x 0xff: b99c030d7ce939bb6607393e68656f22

AEAD   key 808182..9f, nonce 070000004041424344454647, aad 50515253c0c1c2c3c4c5c6c7, plaintext SUNSCREEN; ciphertext || tag:
d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691
```

SUNSCREEN is `b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it."`

The Python helpers that produced them, for any new vector a task needs:

```python
from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms
from cryptography.hazmat.primitives.poly1305 import Poly1305
def chacha(key, ctr, nonce, data):  # counter is the first 4 bytes, little-endian
    return Cipher(algorithms.ChaCha20(key, ctr.to_bytes(4, 'little') + nonce), None).encryptor().update(data)
Poly1305.generate_tag(key, msg)
ChaCha20Poly1305(key).encrypt(nonce, pt, aad)  # ciphertext || tag
```

---

### Task 1: ChaCha20

**Files:**
- Create: `src/chacha.rt`
- Create: `tests/chacha_test.rs`
- Modify: `src/main.rt` (add `mod chacha;` in alphabetical order, before `mod conf;`)
- Modify: `tests/run.sh` line 10 (add `chacha` to `names`, right after `sha2`)

**Interfaces:**
- Produces:
  - `pub fn block(key: &[u8], counter: u32, nonce: &[u8]) -> Vec<u8>` (64 bytes; missing key or nonce bytes read as 0, and callers check lengths)
  - `pub fn xor(key: &[u8], counter: u32, nonce: &[u8], data: &[u8]) -> Vec<u8>` (data XOR keystream starting at block `counter`; the counter wraps)

- [ ] **Step 1: Write the failing tests** in `tests/chacha_test.rs`:

```rust
#[path = "../src/chacha.rt"]
mod chacha;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
const SUNSCREEN: &[u8] = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";

#[test]
fn chacha20_block_rfc8439_2_3_2() {
    let key: Vec<u8> = (0u8..32).collect();
    let b = chacha::block(&key, 1, &unhex("000000090000004a00000000"));
    assert_eq!(hex(&b), "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4ed2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e");
}

#[test]
fn chacha20_encrypt_rfc8439_2_4_2() {
    let key: Vec<u8> = (0u8..32).collect();
    let nonce = unhex("000000000000004a00000000");
    let ct = chacha::xor(&key, 1, &nonce, SUNSCREEN);
    assert_eq!(hex(&ct), "6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0bf91b65c5524733ab8f593dabcd62b3571639d624e65152ab8f530c359f0861d807ca0dbf500d6a6156a38e088a22b65e52bc514d16ccf806818ce91ab77937365af90bbf74a35be6b40b8eedf2785e42874d");
    assert_eq!(chacha::xor(&key, 1, &nonce, &ct), SUNSCREEN);
    assert!(chacha::xor(&key, 1, &nonce, b"").is_empty());
}
```

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh chacha`
Expected: FAIL; the compiler can't find `src/chacha.rt`.

- [ ] **Step 3: Write `src/chacha.rt`** (ChaCha20 part):

```rust
//! ChaCha20-Poly1305 AEAD (RFC 8439).
//! Pure: no I/O. Constant time: no branch or table lookup depends on secret bytes.

#[never_panics]
fn le32(b: &[u8], i: usize) -> u32 {
    let j = i.saturating_mul(4);
    let g = |k: usize| *b.get(j.saturating_add(k)).unwrap_or(&0) as u32;
    g(0) | (g(1) << 8) | (g(2) << 16) | (g(3) << 24)
}

#[never_panics]
fn qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    let (mut va, mut vb, mut vc, mut vd) = (s[a & 15], s[b & 15], s[c & 15], s[d & 15]);
    va = va.wrapping_add(vb); vd ^= va; vd = vd.rotate_left(16);
    vc = vc.wrapping_add(vd); vb ^= vc; vb = vb.rotate_left(12);
    va = va.wrapping_add(vb); vd ^= va; vd = vd.rotate_left(8);
    vc = vc.wrapping_add(vd); vb ^= vc; vb = vb.rotate_left(7);
    s[a & 15] = va; s[b & 15] = vb; s[c & 15] = vc; s[d & 15] = vd;
}

/// One 64-byte keystream block (RFC 8439 2.3).
#[never_panics]
pub fn block(key: &[u8], counter: u32, nonce: &[u8]) -> Vec<u8> {
    let mut init = [0u32; 16];
    init[0] = 0x61707865; init[1] = 0x3320646e; init[2] = 0x79622d32; init[3] = 0x6b206574;
    let mut i = 0usize;
    while i < 8 {
        init[(4 + i) & 15] = le32(key, i);
        i = i.saturating_add(1);
    }
    init[12] = counter;
    init[13] = le32(nonce, 0); init[14] = le32(nonce, 1); init[15] = le32(nonce, 2);
    let mut s = init;
    let mut r = 0usize;
    while r < 10 {
        qr(&mut s, 0, 4, 8, 12); qr(&mut s, 1, 5, 9, 13); qr(&mut s, 2, 6, 10, 14); qr(&mut s, 3, 7, 11, 15);
        qr(&mut s, 0, 5, 10, 15); qr(&mut s, 1, 6, 11, 12); qr(&mut s, 2, 7, 8, 13); qr(&mut s, 3, 4, 9, 14);
        r = r.saturating_add(1);
    }
    let mut out = Vec::new();
    let mut k = 0usize;
    while k < 16 {
        out.extend_from_slice(&s[k & 15].wrapping_add(init[k & 15]).to_le_bytes());
        k = k.saturating_add(1);
    }
    out
}

/// `data` XOR the keystream that starts at block `counter` (RFC 8439 2.4).
#[never_panics]
pub fn xor(key: &[u8], counter: u32, nonce: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut ctr = counter;
    for chunk in data.chunks(64) {
        let ks = block(key, ctr, nonce);
        for (x, k) in chunk.iter().zip(ks.iter()) {
            out.push(x ^ k);
        }
        ctr = ctr.wrapping_add(1);
    }
    out
}
```

Indexing with `& 15` into a `[u32; 16]` is in bounds by construction. If the prover rejects it, Task 4 switches to `get`/`get_mut`.

Add `mod chacha;` to `src/main.rt`, and add `chacha` after `sha2` in `tests/run.sh`.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh chacha && bash tests/run.sh`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/chacha.rt tests/chacha_test.rs src/main.rt tests/run.sh
git commit -m "chacha: ChaCha20 (RFC 8439)"
```

---

### Task 2: Poly1305

**Files:**
- Modify: `src/chacha.rt` (append)
- Modify: `tests/chacha_test.rs` (append)

**Interfaces:**
- Produces: `pub fn poly1305(key: &[u8], msg: &[u8]) -> Vec<u8>` (16-byte tag; `key` is 32 bytes: `r` then `s`; missing bytes read as 0)

- [ ] **Step 1: Write the failing tests** (append):

```rust
#[test]
fn poly1305_vectors() {
    let k = unhex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b");
    assert_eq!(hex(&chacha::poly1305(&k, b"Cryptographic Forum Research Group")), "a8061dc1305136c6c22b8baf0c0127a9");
    assert_eq!(hex(&chacha::poly1305(&k, b"")), "0103808afb0db2fd4abff6af4149f51b");
    assert_eq!(hex(&chacha::poly1305(&[0xffu8; 32], &[0xffu8; 100])), "b99c030d7ce939bb6607393e68656f22");
}

#[test]
fn poly1305_carry_edges() {
    // Expected values from Python (see the plan's helper): Poly1305.generate_tag(key, msg).hex()
    for (key, msg, want) in POLY_EDGES {
        assert_eq!(hex(&chacha::poly1305(&unhex(key), &unhex(msg))), *want, "key={key} msg={msg}");
    }
}
```

Generate `POLY_EDGES: &[(&str, &str, &str)]` with Python and paste it above the test. Use these 8 (key, msg) inputs:
1. key `ff` x 32, msg empty
2. key `ff` x 32, msg `ff` x 15
3. key `ff` x 32, msg `ff` x 16
4. key `ff` x 32, msg `ff` x 17
5. key `ff` x 32, msg `ff` x 1000
6. key `00` x 16 + `ff` x 16, msg `ff` x 64
7. key `01` + `00` x 15 + `00` x 16, msg `ff` x 32
8. key `02` + `00` x 15 + `00` x 16, msg `ff` x 16 then `00` x 16

These reach the 2^130 - 5 boundary, where carry bugs show.

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh chacha`
Expected: FAIL; `poly1305` is not found.

- [ ] **Step 3: Implement `poly1305`**, poly1305-donna 32-bit style:
  - Clamp `r` (RFC 8439 2.5): `r &= 0x0ffffffc0ffffffc0ffffffc0fffffff`. Split it into five 26-bit limbs r0..r4 from the little-endian words: `r0 = le32(0) & 0x3ffffff`, `r1 = (le32(3 bytes in) >> 2) & 0x3ffff03`, and so on, using the standard donna masks `0x3ffffff, 0x3ffff03, 0x3ffc0ff, 0x3f03fff, 0x00fffff`. Precompute `s1..s4 = r1..r4 * 5`.
  - For each 16-byte block, with the last one zero-padded, add the block to h as five 26-bit limbs, with the high bit `1 << 24` added to limb 4 (the 2^128 bit). A partial final block instead puts a `0x01` byte right after its data, then zero-pads, and adds no high bit.
  - Multiply: `d0 = h0*r0 + h1*s4 + h2*s3 + h3*s2 + h4*s1`, and so on for d1..d4, all `u64` with `wrapping_*`. Then carry-propagate 26 bits at a time, folding the carry out of limb 4 back into limb 0 times 5.
  - Final: a full carry; compute `g = h + 5 - 2^130` limb-wise; select h or g with a mask derived from g's top bit (no `if` on secret data); pack to 128 bits; add `s` (bytes 16..32 of the key) mod 2^128 with carries; write 16 bytes little-endian.
  - Mark every function `#[never_panics]`.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh chacha && bash tests/run.sh`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/chacha.rt tests/chacha_test.rs
git commit -m "chacha: Poly1305 (RFC 8439)"
```

---

### Task 3: AEAD `seal` and `open`

**Files:**
- Modify: `src/chacha.rt` (append)
- Modify: `tests/chacha_test.rs` (append)

**Interfaces:**
- Consumes: `block`, `xor`, `poly1305`.
- Produces:
  - `pub fn seal(key: &[u8], nonce: &[u8], aad: &[u8], plaintext: &[u8]) -> Vec<u8>` (ciphertext || 16-byte tag; empty when key != 32 or nonce != 12 bytes)
  - `pub fn open(key: &[u8], nonce: &[u8], aad: &[u8], sealed: &[u8]) -> Option<Vec<u8>>` (None on bad lengths, `sealed` shorter than 16, or tag mismatch)

- [ ] **Step 1: Write the failing tests** (append):

```rust
const AEAD: &str = "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691";

fn aead_inputs() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    ((0x80u8..0xa0).collect(), unhex("070000004041424344454647"), unhex("50515253c0c1c2c3c4c5c6c7"))
}

#[test]
fn aead_rfc8439_2_8_2() {
    let (k, n, aad) = aead_inputs();
    let sealed = chacha::seal(&k, &n, &aad, SUNSCREEN);
    assert_eq!(hex(&sealed), AEAD);
    assert_eq!(chacha::open(&k, &n, &aad, &sealed).as_deref(), Some(SUNSCREEN));
}

#[test]
fn aead_rejects_any_change() {
    let (k, n, aad) = aead_inputs();
    let sealed = unhex(AEAD);
    for i in [0, 50, sealed.len() - 17, sealed.len() - 16, sealed.len() - 1] {
        let mut bad = sealed.clone();
        bad[i] ^= 1;
        assert_eq!(chacha::open(&k, &n, &aad, &bad), None, "byte {i}");
    }
    let mut aad2 = aad.clone();
    aad2[0] ^= 1;
    assert_eq!(chacha::open(&k, &n, &aad2, &sealed), None);
    assert_eq!(chacha::open(&k, &n, &aad, &sealed[..15]), None);
}

#[test]
fn aead_bad_lengths_and_empty() {
    let (k, n, aad) = aead_inputs();
    assert!(chacha::seal(&k[..31], &n, &aad, b"x").is_empty());
    assert!(chacha::seal(&k, &n[..11], &aad, b"x").is_empty());
    assert_eq!(chacha::open(&k[..31], &n, &aad, &unhex(AEAD)), None);
    let e = chacha::seal(&k, &n, b"", b"");
    assert_eq!(e.len(), 16);
    assert_eq!(chacha::open(&k, &n, b"", &e), Some(Vec::new()));
    assert_eq!(hex(&e), PY_EMPTY_TAG);
}
```

Compute `PY_EMPTY_TAG` (`const &str`) with Python: `ChaCha20Poly1305(bytes(range(0x80,0xa0))).encrypt(bytes.fromhex('070000004041424344454647'), b'', b'').hex()`.

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh chacha`
Expected: FAIL; `seal` is not found.

- [ ] **Step 3: Implement** (RFC 8439 2.6 and 2.8):
  - Check lengths first.
  - The one-time Poly1305 key is the first 32 bytes of `block(key, 0, nonce)`.
  - The ciphertext is `xor(key, 1, nonce, plaintext)`.
  - The MAC input is `aad`, zero-padded to 16, then the ciphertext, zero-padded to 16, then `(aad.len() as u64).to_le_bytes()` and `(ct.len() as u64).to_le_bytes()`. Build it with a small `mac_data` helper so `seal` and `open` share it.
  - `open` computes the tag over the received ciphertext and compares it with a constant-time helper `fn ct_eq(a: &[u8], b: &[u8]) -> bool` (equal lengths, OR of XORs, one decision at the end). Only if the tags match does it decrypt.
  - Mark every function `#[never_panics]`.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh chacha && bash tests/run.sh`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/chacha.rt tests/chacha_test.rs
git commit -m "chacha: ChaCha20-Poly1305 AEAD seal and open"
```

---

### Task 4: Prove, check the build, update the README

**Files:**
- Modify: `src/chacha.rt` (only if the prover rejects a shape)
- Modify: `README.md`

- [ ] **Step 1: Prove on OMEN**

```bash
rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/prove.sh chacha 2>&1 | tail -20'
```

Expected: `Build completed successfully`. If a goal fails, change the function's shape and keep its logic: `get`/`get_mut` instead of `s[x & 15]`, a helper instead of a closure, explicit `wrapping_*`. Re-run `bash tests/run.sh chacha` after each change.

- [ ] **Step 2: Negative control.** In the OMEN copy only, add an unguarded index such as `let _ = key[40];` to `block`, re-run `boot/prove.sh chacha`, and expect a FAIL. Then restore the file with rsync.

- [ ] **Step 3: Whole-crate build**

```bash
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/build-rattle.sh 2>&1 | tail -3'
```

Expected: the build succeeds.

- [ ] **Step 4: README by hand.** Do not run `boot/proof-status.sh` on the laptop; it has no proof results and rewrites proven rows wrongly.
  - Add a proof-table row after the `src/sha2.rt` row, in the same format. The first cell is "`src/chacha.rt`: ChaCha20-Poly1305 AEAD (RFC 8439)" (the module's first `//!` line, cut at the first ':', trailing '.' stripped). The second cell is "**Proven never to panic**: all N functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh chacha`."
  - Raise the fully proven module count from 8 to 9 everywhere it appears, and add ChaCha20-Poly1305 to the module list on the line that names SHA-2.
  - Raise the "Other" count only if it counts every `src/*.rt` file. Check what it counts first.
  - Make no claim beyond "proven never to panic, tested against RFC 8439 vectors".

- [ ] **Step 5: Run everything and commit**

Run: `bash tests/run.sh`
Expected: all PASS.

```bash
git add src/chacha.rt README.md
git commit -m "chacha: proven never to panic; README row"
```
