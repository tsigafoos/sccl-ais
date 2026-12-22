# TLS Stage 2a: SHA-2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A proven, pure `src/sha2.rt` with incremental SHA-256, SHA-384 and SHA-512, which later TLS stages use for transcript hashes, HMAC and HKDF.

**Architecture:** One module holds the three hashes as small streaming structs: `update` takes bytes, and `finish` returns the digest without consuming the state, because TLS needs "the hash so far" many times. `src/seal.rt` already has a one-shot SHA-256. It is replaced by a thin wrapper over `sha2`, so the project keeps one SHA-256.

**Tech Stack:** Rattle (`.rt`, a Rust dialect), rustc host tests (`tests/run.sh`), Rattle proofs on OMEN (`boot/prove.sh`).

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md` (Stages, item 2: "SHA-2" is the first crypto PR; HMAC and HKDF are the next PR, not this one).

## Global Constraints

- `src/sha2.rt` is pure: no I/O, no `std::fs`, no `sys::`, no C imports. The C import count stays 29.
- Every function in `src/sha2.rt` carries `#[never_panics]` once `boot/prove.sh sha2` proves it. A function that can't be proven stays unmarked, and the commit message says why.
- Hash outputs must match FIPS 180-4. Check every expected value in a test against the host's `sha256sum`, `sha384sum` or `sha512sum` before trusting it.
- The vault seal format and its hashes do not change: every existing test in `tests/seal_test.rs` passes unchanged.
- No secret-indexed table lookups (spec Non-goals). SHA-2 indexes only by round number, which is public.
- Rattle-dialect limits:
  - write constructors as `pub fn default()` (other named constructors such as `pub fn sha384()` are fine), not `#[derive(Default)]`
  - collect `Result`s with loops, never `collect::<Result<..>>()`
  - no `std::mem::take`, and no explicit lifetimes
  - put `#[derive(Drop)]` on structs and enums that hold `String` or `Vec`
  - in proven functions, use `get()` instead of indexing, and use `wrapping_*`, checked or saturating arithmetic
- Every commit keeps `bash tests/run.sh` passing. The last task also checks that `boot/build-rattle.sh` still builds on OMEN.

---

### Task 1: SHA-256 in `src/sha2.rt`; seal.rt uses it

**Files:**
- Create: `src/sha2.rt`
- Create: `tests/sha2_test.rs`
- Modify: `src/seal.rt` (lines 3-72: the `K` table and `sha256` body)
- Modify: `tests/seal_test.rs` (add the `sha2` module at the top)
- Modify: `src/main.rt` (add `mod sha2;` in alphabetical order, after `mod seal;`)
- Modify: `tests/run.sh` line 10 (add `sha2` to `names`, right after `http`)

**Interfaces:**
- Produces:
  - `pub struct Sha256` (`#[derive(Clone, Drop)]`) with `pub fn default() -> Sha256`, `pub fn update(&mut self, data: &[u8])`, `pub fn finish(&self) -> Vec<u8>` (32 bytes; the state stays usable)
  - `pub fn sha256(data: &[u8]) -> Vec<u8>`
  - `seal::sha256(data: &[u8]) -> [u8; 32]` keeps its signature and output

- [ ] **Step 1: Write the failing tests** in `tests/sha2_test.rs`:

```rust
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
```

Before relying on the vectors, confirm them on the host, for example `printf abc | sha256sum` and `head -c 1000000 /dev/zero | tr '\0' a | sha256sum`.

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh sha2`
Expected: FAIL; the compiler can't find `src/sha2.rt`.

- [ ] **Step 3: Write `src/sha2.rt` (SHA-256 part)**

Move the `K` table from `src/seal.rt` here as `K256` (values unchanged). Write the code to this shape:

```rust
//! SHA-256, SHA-384 and SHA-512 (FIPS 180-4). Pure: no I/O.
//! Streaming: `update` takes bytes, `finish` returns the digest and leaves the state usable,
//! so TLS can hash a transcript and read "the hash so far" at any point.

const K256: [u32; 64] = [ /* the 64 values from src/seal.rt, unchanged */ ];
const H256: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

#[derive(Clone, Drop)]
pub struct Sha256 {
    h: Vec<u32>,   // always 8 words
    buf: Vec<u8>,  // fewer than 64 bytes not yet hashed
    len: u64,      // total bytes taken
}

#[never_panics]
fn w32(v: &[u32], i: usize) -> u32 {
    *v.get(i).unwrap_or(&0)
}

/// Hashes one 64-byte block into `h`. A shorter slice is never passed.
#[never_panics]
fn block256(h: &mut Vec<u32>, block: &[u8]) {
    let mut w: Vec<u32> = Vec::new();
    let mut i = 0usize;
    while i < 64 {
        if i < 16 {
            let j = i.saturating_mul(4);
            let b = |k: usize| *block.get(j.saturating_add(k)).unwrap_or(&0) as u32;
            w.push((b(0) << 24) | (b(1) << 16) | (b(2) << 8) | b(3));
        } else {
            let x = w32(&w, i.wrapping_sub(15));
            let y = w32(&w, i.wrapping_sub(2));
            let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            w.push(w32(&w, i.wrapping_sub(16)).wrapping_add(s0).wrapping_add(w32(&w, i.wrapping_sub(7))).wrapping_add(s1));
        }
        i = i.saturating_add(1);
    }
    let (mut a, mut b, mut c, mut d) = (w32(h, 0), w32(h, 1), w32(h, 2), w32(h, 3));
    let (mut e, mut f, mut g, mut hh) = (w32(h, 4), w32(h, 5), w32(h, 6), w32(h, 7));
    let mut i = 0usize;
    while i < 64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(*K256.get(i).unwrap_or(&0)).wrapping_add(w32(&w, i));
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        hh = g; g = f; f = e; e = d.wrapping_add(t1);
        d = c; c = b; b = a; a = t1.wrapping_add(t2);
        i = i.saturating_add(1);
    }
    let add = [a, b, c, d, e, f, g, hh];
    let mut k = 0usize;
    while k < 8 {
        if let Some(x) = h.get_mut(k) {
            *x = x.wrapping_add(*add.get(k).unwrap_or(&0));
        }
        k = k.saturating_add(1);
    }
}

impl Sha256 {
    #[never_panics]
    pub fn default() -> Sha256 {
        Sha256 { h: H256.to_vec(), buf: Vec::new(), len: 0 }
    }

    #[never_panics]
    pub fn update(&mut self, data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        self.buf.extend_from_slice(data);
        let full = self.buf.len() / 64 * 64;
        let mut i = 0usize;
        while i < full {
            if let Some(b) = self.buf.get(i..i.saturating_add(64)) {
                block256(&mut self.h, b);
            }
            i = i.saturating_add(64);
        }
        self.buf = self.buf.get(full..).unwrap_or(&[]).to_vec();
    }

    /// The digest of everything taken so far (32 bytes). The state is unchanged.
    #[never_panics]
    pub fn finish(&self) -> Vec<u8> {
        let mut s = self.clone();
        let bits = self.len.wrapping_mul(8);
        let mut pad = vec![0x80u8];
        while (s.buf.len().saturating_add(pad.len())) % 64 != 56 {
            pad.push(0);
        }
        pad.extend_from_slice(&bits.to_be_bytes());
        s.update(&pad);
        let mut out = Vec::new();
        for x in &s.h {
            out.extend_from_slice(&x.to_be_bytes());
        }
        out
    }
}

/// SHA-256 of `data`.
#[never_panics]
pub fn sha256(data: &[u8]) -> Vec<u8> {
    let mut s = Sha256::default();
    s.update(data);
    s.finish()
}
```

The `#[never_panics]` marks go on now; `tests/run.sh` strips them. Task 3 proves them. If the prover rejects a shape (the closure in `block256`, the `[a, b, ...]` array), Task 3 rewrites it; keep the logic.

`finish` calls `update` on a clone, so `s.len` also grows by the padding. That is harmless: `s` is thrown away.

- [ ] **Step 4: Point `src/seal.rt` at it.** Delete the `K` table and the whole body of `seal::sha256`. Keep the signature and doc comment:

```rust
/// SHA-256 of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let v = crate::sha2::sha256(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(&v);
    out
}
```

The host test compiles `seal.rt` as a child of the test crate, so `crate::sha2` must exist there. At the top of `tests/seal_test.rs`, add:

```rust
#[path = "../src/sha2.rt"]
mod sha2;
```

Add `mod sha2;` to `src/main.rt` after `mod seal;`. Add `sha2` to `names` in `tests/run.sh`, right after `http`.

- [ ] **Step 5: Run the tests**

Run: `bash tests/run.sh sha2 && bash tests/run.sh seal && bash tests/run.sh`
Expected: all PASS, and the old seal vectors (`sha256_empty`, `sha256_abc`, `sha256_448_bits`, `seal_round_trip` and the rest) are unchanged and passing.

- [ ] **Step 6: Commit**

```bash
git add src/sha2.rt tests/sha2_test.rs src/seal.rt tests/seal_test.rs src/main.rt tests/run.sh
git commit -m "sha2: streaming SHA-256; seal.rt uses it"
```

---

### Task 2: SHA-512 and SHA-384

**Files:**
- Modify: `src/sha2.rt`
- Modify: `tests/sha2_test.rs`

**Interfaces:**
- Consumes: the `Sha256` pattern from Task 1 (same shape, 64-bit words).
- Produces:
  - `pub struct Sha512` (`#[derive(Clone, Drop)]`) with `pub fn default() -> Sha512` (SHA-512), `pub fn sha384() -> Sha512` (SHA-384 initial values, 48-byte output), `pub fn update(&mut self, data: &[u8])`, `pub fn finish(&self) -> Vec<u8>` (64 bytes, or 48 for SHA-384)
  - `pub fn sha512(data: &[u8]) -> Vec<u8>` and `pub fn sha384(data: &[u8]) -> Vec<u8>`

- [ ] **Step 1: Write the failing tests** (append to `tests/sha2_test.rs`):

```rust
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
```

Confirm the vectors on the host first, for example `printf abc | sha512sum` and `printf abc | sha384sum`.

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh sha2`
Expected: FAIL; `sha512` is not found.

- [ ] **Step 3: Implement.** Mirror `Sha256` exactly, with these differences (FIPS 180-4 sections 5.3.4, 5.3.5, 6.4):
  - `u64` words, 128-byte blocks, 80 rounds, `K512: [u64; 80]`
  - Σ0 = rotr 28 ^ 34 ^ 39; Σ1 = rotr 14 ^ 18 ^ 41; σ0 = rotr 1 ^ rotr 8 ^ shr 7; σ1 = rotr 19 ^ rotr 61 ^ shr 6
  - padding to 112 mod 128, then a 128-bit big-endian bit length: the high 8 bytes are `(len >> 61).to_be_bytes()`, the low 8 bytes `len.wrapping_mul(8).to_be_bytes()`
  - a field `out: usize` (64 or 48); `finish` truncates to it
  - SHA-512 IV: `6a09e667f3bcc908 bb67ae8584caa73b 3c6ef372fe94f82b a54ff53a5f1d36f1 510e527fade682d1 9b05688c2b3e6c1f 1f83d9abfb41bd6b 5be0cd19137e2179`
  - SHA-384 IV: `cbbb9d5dc1059ed8 629a292a367cd507 9159015a3070dd17 152fecd8f70e5939 67332667ffc00b31 8eb44a8768581511 db0c2e0d64f98fa7 47b5481dbefa4fa4`
  - `K512`: copy the 80 constants from FIPS 180-4 section 4.2.3. If you have no trusted copy, generate them: for each of the first 80 primes, take the first 64 bits of the fractional part of its cube root, using Python's `decimal` with `getcontext().prec = 60`. Print them as `0x%016x`. The vectors above catch any wrong constant.
  - Mark every new function `#[never_panics]`, as in Task 1.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh sha2 && bash tests/run.sh`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/sha2.rt tests/sha2_test.rs
git commit -m "sha2: SHA-512 and SHA-384"
```

---

### Task 3: Prove `sha2.rt`, check the build, update the README

**Files:**
- Modify: `src/sha2.rt` (only if the prover rejects a shape)
- Modify: `README.md`

- [ ] **Step 1: Prove `sha2.rt` on OMEN**

```bash
rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/prove.sh sha2 2>&1 | tail -20'
```

Expected: `Build completed successfully`. If a goal fails, rewrite that function's shape and keep its logic. For example, replace the closure in `block256` with a helper `fn be32(b: &[u8], j: usize) -> u32`, or replace the `[a, b, ...]` array with eight `get_mut` lines. Re-run `bash tests/run.sh sha2` after each change. A function that still won't prove stays unmarked, and the commit says why.

- [ ] **Step 2: Negative control.** In the OMEN copy only, change one `get(` in `src/sha2.rt` to direct indexing (for example `w32` to `v[i]`) and re-run `boot/prove.sh sha2`. Expected: it FAILS. Restore the file with rsync. This shows the prover is checking the module.

- [ ] **Step 3: Whole-crate build on OMEN**

```bash
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/build-rattle.sh 2>&1 | tail -3'
```

Expected: the build succeeds.

- [ ] **Step 4: README.** Run `boot/proof-status.sh` on OMEN and copy `README.md` back with `scp -i ~/.ssh/id_ed25519_gliff`. It adds the `src/sha2.rt` proof row and fixes the counts. Check the diff by hand:
  - The new row reads like the `http.rt` row: "**Proven never to panic**: all N functions are `#[never_panics]` ... Check it: `boot/prove.sh sha2`."
  - The fully-proven module count goes from 7 to 8 wherever the README states it.
  - No claim beyond "proven never to panic, tested against FIPS 180-4 vectors". Correctness is tested, not proven.

- [ ] **Step 5: Run everything and commit**

Run: `bash tests/run.sh`
Expected: all PASS.

```bash
git add src/sha2.rt README.md
git commit -m "sha2: proven never to panic; README row"
```
