# TLS Stage 2h: RSA PKCS#1 v1.5 and PSS Verification Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A proven, pure `src/rsa.rt` that verifies RSA signatures, both RSASSA-PKCS1-v1_5 and RSASSA-PSS (RFC 8017), with SHA-256, SHA-384 or SHA-512 and 2048-4096-bit moduli. These are needed for TLS `CertificateVerify` (`rsa_pss_rsae_*`), `ServerKeyExchange`, and X.509 certificate signatures (`sha*WithRSAEncryption`).

**Architecture:**
- Uses `crate::bignum::Mont::pow` for `s^e mod n` and `crate::sha2` for MGF1 and the PSS `M'` hash.
- PKCS#1 v1.5 verification builds the expected encoded message and compares it byte for byte. There is no ASN.1 parsing of the decrypted block (RFC 8017 8.2.2, step 3 onwards, using the "encode and compare" method).
- PSS follows EMSA-PSS-VERIFY (RFC 8017 9.1.2) step by step.
- Verification only: all inputs are public, so the code is variable time.
- The caller passes the message digest, not the message, as in `p256.rt`.

**Tech Stack:** Rattle (`.rt`, a Rust dialect), rustc host tests (`tests/run.sh`), Rattle proofs on OMEN (`boot/prove.sh`). Test vectors come from Wycheproof (C2SP/wycheproof, Apache-2.0) and from Python `cryptography` 50.0.2.

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md`:
- module table: "`src/rsa.rt` | pure | RSA PKCS#1 v1.5 and PSS, verification only, 2048 to 4096 bits"
- testing: "Wycheproof (ECDSA, RSA, AES-GCM)"

## Global Constraints

- `src/rsa.rt` is pure. No I/O, no `std::fs`, no `sys::`, no C imports. It may use `crate::bignum` and `crate::sha2`. The C import count stays 29.
- Every function carries `#[never_panics]` once `boot/prove.sh rsa bignum sha2` proves it. A function that cannot be proven stays unmarked, and the commit message says why.
- Both `verify_*` functions return `true` only for a valid signature, and never panic on any input.
  - Every Wycheproof `valid` case must return true. Every `invalid` case must return false.
  - `acceptable` cases (3 of them, all flagged `MissingNull`) may return either. Encode-and-compare rejects them, which is fine.
- Key and input checks, all of which must be in the code:
  - The modulus `n` is big-endian. Leading zero bytes are ignored. Its bit length must be 2048 to 4096 inclusive, and n must be odd.
  - Let `k` be n's byte length after stripping leading zeros. The signature must be exactly `k` bytes long (RFC 8017 8.2.2 step 1, 8.1.2 step 1), and its value must be less than n.
  - The exponent `e` must be odd, at least 3, and less than n.
  - The digest length must equal the hash's output length (32, 48 or 64 bytes).
- PKCS#1 v1.5 encoded message: `EM = 00 01 FF..FF 00 || DigestInfo-prefix || digest`, exactly `k` bytes, with at least 8 bytes of `FF`. The DigestInfo prefixes below were checked against real signatures from Python `cryptography`:

```text
SHA-256 3031300d060960864801650304020105000420
SHA-384 3041300d060960864801650304020205000430
SHA-512 3051300d060960864801650304020305000440
```

- PSS (RFC 8017 9.1.2), with modBits = bit length of n, emBits = modBits - 1, emLen = ceil(emBits / 8), hLen = digest length and sLen = `salt_len`:
  1. `m = s^e mod n`. If m needs more than emLen bytes, fail. Otherwise EM = m as exactly emLen bytes, big-endian. When emLen = k - 1, the top byte of the k-byte value must be 0.
  2. If emLen < hLen + sLen + 2, fail.
  3. If the last byte of EM is not `0xbc`, fail.
  4. `maskedDB` = the first emLen - hLen - 1 bytes, and `H` = the next hLen bytes.
  5. If the top `8*emLen - emBits` bits of `maskedDB[0]` are not zero, fail.
  6. `dbMask = MGF1(H, emLen - hLen - 1)`, where MGF1 hashes `seed || counter` (counter as 4 bytes, big-endian, from 0) and concatenates the results. `DB = maskedDB XOR dbMask`. Clear the top `8*emLen - emBits` bits of `DB[0]`.
  7. The first `emLen - hLen - sLen - 2` bytes of DB must be zero, and the next byte must be `0x01`. Otherwise fail.
  8. `salt` = the last sLen bytes of DB. `H' = Hash(00*8 || digest || salt)`. Succeed only if `H == H'`.
  - MGF1 uses the same hash as the signature. TLS 1.3 requires this; other combinations are not supported.
- Rattle-dialect limits:
  - write constructors as `pub fn default()`
  - collect `Result`s with loops, never `collect::<Result<..>>()`
  - no `std::mem::take`
  - no explicit lifetimes
  - put `#[derive(Drop)]` on structs and enums that hold `String` or `Vec`
  - in proven functions, use `get()`/`get_mut()` instead of indexing, and `wrapping_*`, checked or saturating arithmetic
  - mask before narrowing casts and before shift amounts
- Every commit keeps `bash tests/run.sh` passing. The last task also checks that `boot/build-rattle.sh` still builds on OMEN.

---

### Task 1: `src/rsa.rt`

**Files:**
- Create: `src/rsa.rt`
- Create: `tests/rsa_test.rs`
- Create: `tests/data/rsa_wycheproof.txt`. The controller has already prepared it at `/tmp/claude-1000/s/724976697486/scratchpad/wp/rsa_wycheproof.txt`; copy it in unchanged. It has 3 header lines, 28 key lines and 1434 cases.
- Modify: `src/main.rt`: add `mod rsa;` in alphabetical order.
- Modify: `tests/run.sh` line 10: add `rsa` to `names`, right after `p256`.

**Interfaces:**
- Consumes:
  - `crate::bignum::{from_be, to_be, cmp, is_zero, Mont}` (`Mont::new(n) -> Option<Mont>`, `Mont::pow(&self, base, exp) -> Vec<u32>`, `to_be(a, len) -> Vec<u8>`)
  - `crate::sha2::{sha256, sha384, sha512}` (`&[u8] -> Vec<u8>`)
- Produces (all `pub`):
  - `#[derive(Clone, Copy, Debug, PartialEq)] enum Hash { Sha256, Sha384, Sha512 }`
  - `fn verify_pkcs1(n: &[u8], e: &[u8], hash: Hash, digest: &[u8], sig: &[u8]) -> bool`
  - `fn verify_pss(n: &[u8], e: &[u8], hash: Hash, digest: &[u8], sig: &[u8], salt_len: usize) -> bool`

- [ ] **Step 1: Write the failing tests** in `tests/rsa_test.rs`:

```rust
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
```

Also write `python_signed()`. Make one 3072-bit key with Python `cryptography` (`rsa.generate_private_key(65537, 3072)`) and paste n and e as hex consts. With it, sign `b"ais"` six ways:
- PKCS1v15 with SHA-256, SHA-384 and SHA-512
- PSS with MGF1 on the same hash and `salt_length` equal to the digest length, for SHA-256, SHA-384 and SHA-512

Paste the signatures as consts. Each must verify. Flipping one bit of the digest, or of the last signature byte, must make it fail. A PKCS#1 signature checked with `verify_pss` must fail, and a PSS signature checked with `verify_pkcs1` must fail.

Also write `edges()`, where every case must return false:
- a modulus of 2047 bits and one of 4097 bits (any odd value of that size)
- an even modulus
- e = 1, e = 2, e = 65536, and e = n
- a signature of length k-1 or k+1 (take a valid signature and drop or add a byte)
- a signature equal to n, and one equal to n+1 in k bytes where that fits
- a digest of the wrong length (31 bytes for SHA-256)
- `salt_len` so large that emLen < hLen + sLen + 2
- no panic on random bytes, 0 to 600 long, in every argument (use a fixed-seed xorshift), plus `salt_len` of `usize::MAX`

- [ ] **Step 2: Run the tests and make sure they fail**

Run: `bash tests/run.sh rsa`
Expected: FAIL, because `src/rsa.rt` cannot be found.

- [ ] **Step 3: Implement**
  - The first `//!` line must be exactly `//! RSA signature verification: PKCS#1 v1.5 and PSS (RFC 8017).` and the second exactly `//! Pure: no I/O. Variable time: verification of public values only.`
  - Split the work into small private helpers that share the checks above:
    - one to strip zeros and find the bit length
    - one for the shared key/signature checks and `s^e mod n` to `k` bytes
    - one for the PKCS#1 EM builder
    - one for MGF1
    - one to dispatch `Hash` to sha2 and give its length
  - Each helper does one job.
  - Every function gets `#[never_panics]`.
  - All cases must pass. If a Wycheproof case still fails after you have fixed every real bug, stop and report NEEDS_CONTEXT with the case ids. Never weaken the test.

Add `mod rsa;` to `src/main.rt`, and add `rsa` after `p256` in `tests/run.sh`.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh rsa && bash tests/run.sh`
Expected: all PASS. Report how long `bash tests/run.sh rsa` takes and how long the whole run takes.

If `bash tests/run.sh rsa` takes more than 60 s, change the `rustc` line in `tests/run.sh` to add `-C opt-level=1 -C debug-assertions=on -C overflow-checks=on`. Overflow and debug checks stay on, so the tests are just as strict. Then report both timings again, before and after. Do not drop any cases.

- [ ] **Step 5: Commit**

```bash
git add src/rsa.rt tests/rsa_test.rs tests/data/rsa_wycheproof.txt src/main.rt tests/run.sh
git commit -m "rsa: PKCS#1 v1.5 and PSS verification, Wycheproof-tested"
```

---

### Task 2: Prove it, check the build, and update the README

**Files:**
- Modify: `src/rsa.rt`, only if the prover rejects a shape
- Modify: `README.md`

- [ ] **Step 1: Prove on OMEN.** `rsa` uses `bignum` and `sha2`, so name all three:

```bash
rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/prove.sh rsa bignum sha2 2>&1 | tail -20'
```

Expected: `Build completed successfully`. If a goal fails, change the function's shape but keep its logic, then re-run `bash tests/run.sh rsa`.

- [ ] **Step 2: Negative control.** In the OMEN copy only, add an unguarded index such as `let _ = sig[5000];` to `verify_pkcs1`. Re-run and expect a FAIL. Then restore the file with rsync and re-prove.

- [ ] **Step 3: Whole-crate build**

```bash
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/build-rattle.sh 2>&1 | tail -3'
```

Expected: the build succeeds.

- [ ] **Step 4: Edit the README by hand.** Do not run `boot/proof-status.sh` on the laptop.
  - Add a row in file order, in the same format as the others, with "Tested against Wycheproof (1434 cases) and Python-made signatures. Variable time: verifies public values only."
  - Raise the fully-proven count from 13 to 14 everywhere.
  - Add RSA PKCS#1 v1.5/PSS to the module list.
  - Add `rsa.rt` to the "variable time, public values only" note next to `bignum.rt` and `p256.rt`.

- [ ] **Step 5: Run everything and commit**

Run: `bash tests/run.sh`
Expected: all PASS.

```bash
git add src/rsa.rt README.md
git commit -m "rsa: proven never to panic; README row"
```
