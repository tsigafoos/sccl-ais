# TLS Stage 2f: Big-Number Arithmetic Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A proven, pure `src/bignum.rt` with the modular arithmetic that P-256/P-384 ECDSA and RSA signature verification need: Montgomery multiplication, modular exponentiation, and inversion modulo a prime, for moduli up to 4096 bits.

**Architecture:** Numbers are little-endian `Vec<u32>` limbs with `u64` intermediates. A `Mont` context holds an odd modulus `n`, `n0inv = -n^-1 mod 2^32` and `R^2 mod n`. Every result is fully reduced and exactly `n.len()` limbs long. The module serves **signature verification only**: every input it sees is public (certificates, signatures, server keys), so it is not constant time and says so. Nothing secret may ever go through it.

**Tech Stack:** Rattle (`.rt`, a Rust dialect), rustc host tests (`tests/run.sh`), Rattle proofs on OMEN (`boot/prove.sh`). Expected values come from Python's built-in `pow`.

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md` (Stages, item 2: "then bignum"; module table: "`src/bignum.rt` | pure | fixed-width modular arithmetic"; P-256 and RSA are "verification only").

## Global Constraints

- `src/bignum.rt` is pure: no I/O, no `std::fs`, no `sys::`, no C imports. The C import count stays 29.
- Every function carries `#[never_panics]` once `boot/prove.sh bignum` proves it. A function that can't be proven stays unmarked, and the commit message says why.
- Public data only: the module doc says it is variable time and for verification only.
- Never panic on any input. An even or zero modulus makes `Mont::new` return `None`. An operand longer than the modulus, or not below it, is reduced first or rejected as each function's doc says. Limb counts are capped at 128 (4096 bits); larger inputs give `None`.
- Rattle-dialect limits:
  - write constructors as `pub fn default()`; named constructors like `Mont::new` are fine
  - collect `Result`s with loops, never `collect::<Result<..>>()`
  - no `std::mem::take`, and no explicit lifetimes
  - put `#[derive(Drop)]` on structs and enums that hold `String` or `Vec`
  - in proven functions, use `get()`/`get_mut()` instead of indexing, and use `wrapping_*`, checked or saturating arithmetic
  - mask before narrowing casts, for example `(x & 0xffff_ffff) as u32`
- Every commit keeps `bash tests/run.sh` passing. The last task also checks that `boot/build-rattle.sh` still builds on OMEN.

---

### Task 1: `src/bignum.rt`

**Files:**
- Create: `src/bignum.rt`
- Create: `tests/bignum_test.rs`
- Modify: `src/main.rt` (add `mod bignum;` in alphabetical order, after `mod ais;`)
- Modify: `tests/run.sh` line 10 (add `bignum` to `names`, right after `aesgcm`)

**Interfaces:**
- Produces (all `pub`):
  - `fn from_be(b: &[u8]) -> Vec<u32>` (leading zero bytes allowed; result trimmed of high zero limbs; empty input gives an empty Vec, which means zero)
  - `fn to_be(a: &[u32], len: usize) -> Vec<u8>` (exactly `len` bytes, big-endian; high limbs that don't fit are dropped, and callers make sure they are zero)
  - `fn cmp(a: &[u32], b: &[u32]) -> core::cmp::Ordering` (by value, ignoring high zero limbs)
  - `fn is_zero(a: &[u32]) -> bool`
  - `#[derive(Clone, Debug, Drop)] pub struct Mont { pub n: Vec<u32>, n0inv: u32, rr: Vec<u32> }`
  - `fn Mont::new(n: &[u32]) -> Option<Mont>` (None for an even modulus, zero, 1, or more than 128 limbs; `n` is trimmed first)
  - `fn Mont::reduce(&self, a: &[u32]) -> Vec<u32>` (`a mod n` for any `a` up to 2 * 128 limbs; longer `a` returns zero, and the doc says so)
  - `fn Mont::mul(&self, a: &[u32], b: &[u32]) -> Vec<u32>` (`a*b mod n`; inputs are reduced first)
  - `fn Mont::add(&self, a, b)`, `fn Mont::sub(&self, a, b)` (mod n; inputs reduced first)
  - `fn Mont::pow(&self, base: &[u32], exp: &[u32]) -> Vec<u32>` (`base^exp mod n`, left-to-right square-and-multiply in Montgomery form; `exp` is zero gives 1 mod n)
  - `fn Mont::inv_prime(&self, a: &[u32]) -> Vec<u32>` (`a^(n-2) mod n`; valid only for a prime `n`, and the doc says so; `a = 0` gives 0)

- [ ] **Step 1: Write the failing tests** in `tests/bignum_test.rs`. Generate the vector table with Python (fixed seed) and paste it as a `const` array, so the test does not need Python at run time:

```python
# run once; paste the printed Rust into the test file
import random
random.seed(20261222)
P256 = 2**256 - 2**224 + 2**192 + 2**96 - 1
N256 = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551
P384 = 2**384 - 2**128 - 2**96 + 2**32 - 1
def odd(bits): return random.getrandbits(bits) | (1 << (bits - 1)) | 1
mods = [P256, N256, P384, odd(2048), odd(3072), odd(4096), 3, 2**32 + 15]
rows = []
for n in mods:
    for _ in range(4):
        a = random.randrange(n); b = random.randrange(n); e = random.getrandbits(min(n.bit_length(), 64) if random.random() < 0.5 else n.bit_length())
        big = random.getrandbits(2 * n.bit_length())
        rows.append((n, a, b, e, big, a * b % n, (a + b) % n, (a - b) % n, pow(a, e, n), big % n))
h = lambda x: format(x, 'x')
print("const ROWS: &[[&str; 10]] = &[")
for r in rows: print("    [" + ", ".join('"%s"' % h(x) for x in r) + "],")
print("];")
# prime moduli only, for inv_prime:
for n in (P256, N256, P384):
    a = random.randrange(1, n); print('("%s", "%s", "%s"),' % (h(n), h(a), h(pow(a, -1, n))))
```

Tests to write:
- `vectors()`: for each row, parse the hex fields into limbs, build `Mont::new(n)`, and check `mul`, `add`, `sub`, `pow` and `reduce(big)` against the expected values. Parse with a test-local `hex_to_limbs` that goes through `from_be`; pad odd-length hex with a leading `0`.
- `inverse()`: for the three prime rows, `inv_prime(a)` equals the expected value, and `mul(a, inv) == 1`.
- `rsa_shape()`: with the 2048-bit row's `n`, `pow(a, [65537])` equals Python's `pow(a, 65537, n)`. Add that row to the Python output too.
- `edges()`:
  - `Mont::new` gives None for `[]`, `[0]`, `[1]`, `[2]`, an even 2048-bit value, and a 129-limb value.
  - `pow(x, [])` is 1.
  - `pow(0, e)` is 0 for `e > 0`.
  - `reduce` of a 257-limb value is zero, as the doc says.
  - `to_be(from_be(b), b.len()) == b` for a few byte strings, including leading zeros.
  - `cmp` ignores high zero limbs.
  - `from_be(&[])` and `from_be(&[0, 0])` are both zero (`is_zero`).

- [ ] **Step 2: Run it to make sure it fails**

Run: `bash tests/run.sh bignum`
Expected: FAIL; the compiler can't find `src/bignum.rt`.

- [ ] **Step 3: Implement.**
  - The first `//!` line is exactly `//! Modular big-number arithmetic for signature verification.` and the second is `//! Pure: no I/O. Variable time: for public values only (certificates, signatures, server keys); never pass secrets.`
  - `n0inv` by Newton iteration on `u32`: `x = 1; repeat 5 times: x = x * (2 - n0 * x)` (wrapping), then negate.
  - `rr = R^2 mod n` with `R = 2^(32k)`: start from 1 and double it `2*32*k` times mod n, using shift-left-by-one then a conditional subtract. That is simple, provable and O(k^2 * bits), which is fine at setup.
  - `mont_mul(a, b)` is CIOS (coarsely integrated operand scanning) over `k` limbs with a `k+2`-limb accumulator, then one conditional subtraction of `n`. Inputs must be `k` limbs and below n; pad to `k` limbs internally.
  - `reduce(a)`: split `a` into `k`-limb chunks from the top and fold them with Horner's rule in Montgomery form, multiplying by `R mod n` (computed once) for each step. Simpler is fine too: binary long reduction, one bit at a time with shift and conditional subtract. Pick whichever proves; correctness is what the tests check.
  - `mul(a, b) = from_mont(mont_mul(to_mont(a), to_mont(b)))`, where `to_mont(x) = mont_mul(x, rr)` and `from_mont(x) = mont_mul(x, 1)`. Optimising that is not needed.
  - `add` and `sub`: limb-wise with carry or borrow, then one conditional subtract or add of `n`.
  - `pow`: scan the exponent's bits from the most significant non-zero bit, in Montgomery form.
  - `inv_prime(a) = pow(a, n - 2)`.
  - Every loop is bounded by limb counts (at most 256) or bit counts (at most 8192).
  - Mark every function `#[never_panics]`.

Add `mod bignum;` to `src/main.rt`, and add `bignum` after `aesgcm` in `tests/run.sh`.

- [ ] **Step 4: Run the tests**

Run: `bash tests/run.sh bignum && bash tests/run.sh`
Expected: all PASS. Also time `bash tests/run.sh bignum`, which is a debug build; if a 4096-bit `pow` makes it take over about 30 s, tell the controller in the report instead of weakening the test.

- [ ] **Step 5: Commit**

```bash
git add src/bignum.rt tests/bignum_test.rs src/main.rt tests/run.sh
git commit -m "bignum: Montgomery modular arithmetic for signature verification"
```

---

### Task 2: Prove, check the build, update the README

**Files:**
- Modify: `src/bignum.rt` (only if the prover rejects a shape)
- Modify: `README.md`

- [ ] **Step 1: Prove on OMEN**

```bash
rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/prove.sh bignum 2>&1 | tail -20'
```

Expected: `Build completed successfully`. If a goal fails, change the function's shape and keep its logic. Earlier modules needed masks before narrowing casts and before shift amounts (`s & 31`). Re-run `bash tests/run.sh bignum` after each change.

- [ ] **Step 2: Negative control.** In the OMEN copy only, add an unguarded index such as `let _ = n[200];` to `Mont::new`, re-run, and expect a FAIL. Then restore the file with rsync.

- [ ] **Step 3: Whole-crate build**

```bash
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/build-rattle.sh 2>&1 | tail -3'
```

Expected: the build succeeds.

- [ ] **Step 4: README by hand.** Do not run `boot/proof-status.sh` on the laptop.
  - Add a row in file order (`bignum` sorts after `aesgcm`), in the same format. Its first cell is "`src/bignum.rt`: Modular big-number arithmetic for signature verification", and its second cell ends "Tested against Python's `pow`. Variable time: used only on public values."
  - Raise the fully proven count from 11 to 12 everywhere, and add the module to the module list line.
  - Do not add it to the side-channel sentence's list of constant-time modules. Instead, append to that sentence: "`bignum.rt` is variable time and handles only public values."

- [ ] **Step 5: Run everything and commit**

Run: `bash tests/run.sh`
Expected: all PASS.

```bash
git add src/bignum.rt README.md
git commit -m "bignum: proven never to panic; README row"
```
