# TLS Stage 3b: TLS 1.3 Client State Machine Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A proven, pure `src/tls13.rt` TLS 1.3 client (RFC 8446). It takes received bytes and returns the bytes to send. It covers SNI, X25519, the three mandatory AEAD suites, server authentication through `x509.rt`, the record layer, alerts and close_notify.

**Architecture:**
- Low-level pure functions carry the cryptography: HKDF-Expand-Label, the key schedule, traffic keys, per-record nonces, record seal/open, and Finished. RFC 8448 values test them directly.
- A `Client` struct holds the handshake state. The caller feeds it received bytes with `recv` and drains `take_output()` (bytes to send) and `take_app_data()` (decrypted application data).
- The client never does I/O and never makes randomness. The caller supplies the client random, the legacy session id and the X25519 private key; stage 3c wires in `getrandom` and sockets.
- This stage offers TLS 1.3 only. If the server picks TLS 1.2, the client fails with a clear error (stage 4 adds 1.2). A HelloRetryRequest aborts with an error that names it.

**Tech Stack:** Rattle (`.rt`, a Rust dialect), rustc host tests (`tests/run.sh`), Rattle proofs on OMEN (`boot/prove.sh`), RFC 8448, `openssl s_server` (OpenSSL 4.1.1 on the laptop) for live tests, Python `cryptography` 50.0.2 for extra vectors and the test PKI.

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md`:
- module table: "`src/tls13.rt` | pure | TLS 1.3: SNI, X25519, `TLS_AES_128_GCM_SHA256`, `TLS_AES_256_GCM_SHA384`, `TLS_CHACHA20_POLY1305_SHA256`, record layer, alerts, close_notify"
- architecture: "The TLS state machines take received bytes and return the bytes to send plus the next state, so tests can replay recorded traces"
- errors: "TLS alert name"; "A HelloRetryRequest aborts with an error that names it"
- testing: "The RFC 8448 trace and recorded handshakes"
- non-goals: resumption, 0-RTT, client certificates, HelloRetryRequest

## Global Constraints

**Purity and proof**
- `src/tls13.rt` is pure: no I/O, no `std::fs`, no `sys::`, no C imports. It may use `crate::sha2`, `crate::aesgcm`, `crate::chacha`, `crate::x25519` and `crate::x509`. The C import count stays 29.
- Every function carries `#[never_panics]` once `boot/prove.sh tls13 x509 p256 rsa bignum sha2 aesgcm chacha x25519` proves it. A function that cannot be proven stays unmarked, and the commit message says why.
- No input may panic. Bad input sets an error, queues an alert where RFC 8446 requires one, and moves the client to a terminal `Failed` state. After that, every call is a no-op that returns the same error.

**ClientHello** (exact contents, in this order)
- `legacy_version` 0x0303, then a 32-byte random, then a 32-byte legacy_session_id (middlebox compatibility mode, RFC 8446 D.4).
- Cipher suites 0x1301, 0x1302, 0x1303. Compression methods `[0]`.
- Extensions, in this order:
  - server_name (0): one host_name.
  - supported_groups (10): x25519 (0x001d) only.
  - signature_algorithms (13): 0x0403, 0x0503, 0x0804, 0x0805, 0x0806, 0x0401, 0x0501, 0x0601. The rsa_pkcs1 entries are only for certificate signatures.
  - supported_versions (43): 0x0304.
  - key_share (51): x25519, 32 bytes.
- The record header uses legacy_record_version 0x0301.

**ServerHello checks** (each failure gives the alert shown)
- The random equals the HelloRetryRequest value `cf21ad74e59a6111be1d8c021e65b891c2a211167abb8c5e079e09e2c8a8339c`: Error::HelloRetryRequest. Send no alert, since this is a non-goal and not the server's fault.
- supported_versions is missing or not 0x0304: Error::ProtocolVersion, alert protocol_version (70).
- legacy_session_id_echo differs from what was sent: illegal_parameter (47).
- The cipher suite was not offered, or compression is not 0: illegal_parameter.
- The key_share group is not x25519 or its length is not 32: illegal_parameter.
- The X25519 shared secret is all zero (`x25519::shared` returns None): illegal_parameter.
- The extension set must be exactly supported_versions plus key_share. A pre_shared_key extension, or any other, gives unsupported_extension (110). Duplicate extensions give illegal_parameter.

**Encrypted flight checks**
- EncryptedExtensions may contain only server_name (empty), supported_groups and max_fragment_length (ignored). An extension that was never offered gives unsupported_extension. In practice: accept 0, 10 and 1; reject everything else.
- A CertificateRequest from the server: Error::ClientCertRequested, alert certificate_required (116). Client certificates are a non-goal.
- Certificate: the context must be empty, with one or more entries. Entry extensions are skipped. Pass the DER list, leaf first, to `x509::verify_chain(chain, roots, host, now)`.
  - The certificate errors map to these alerts:
    - Expired or NotYetValid: certificate_expired (45)
    - UnknownIssuer: unknown_ca (48)
    - UnsupportedAlgorithm or UnknownCriticalExtension: unsupported_certificate (43)
    - BadSignature: decrypt_error (51)
    - anything else: bad_certificate (42)
  - The client's own error keeps the x509 reason as `Error::Certificate(x509::Error)`.
- CertificateVerify: the scheme must pair with the leaf key.
  - 0x0403 requires `Ec(P256, _)`, giving `SigAlg::EcdsaSha256`.
  - 0x0503 requires `Ec(P384, _)`, giving `SigAlg::EcdsaSha384`.
  - 0x0804, 0x0805 and 0x0806 require `Rsa`, giving `RsaPssSha256`, `RsaPssSha384` and `RsaPssSha512`.
  - Anything else, rsa_pkcs1 included: illegal_parameter.
  - The signed content is 64 bytes of 0x20, then `"TLS 1.3, server CertificateVerify"`, then 0x00, then the transcript hash through Certificate. Verify it with `x509::verify_signed`. A failure gives decrypt_error.
- Finished: `verify_data = HMAC(finished_key, transcript hash through CertificateVerify)`. The comparison runs in constant time (OR all differences, decide once). A failure gives decrypt_error.
- Handshake messages must arrive in this order: SH, EE, Certificate, CV, Finished. Anything else gives unexpected_message (10).
- A handshake message may span records, and one record may carry several messages. Handshake data must not be mixed with a key change: when a key changes, any leftover handshake bytes in the current record give unexpected_message.

**Record layer**
- Plaintext records are allowed only before ServerHello is processed (the ServerHello itself, or an alert). After that, every record except ChangeCipherSpec must be type 23 (application_data), carrying TLSInnerPlaintext.
- ChangeCipherSpec: from the server, accept and drop one record with body exactly `01`, only between ServerHello and server Finished. Anything else gives unexpected_message. The client sends one CCS record (`14 03 03 00 01 01`) just before its encrypted Finished.
- The ciphertext limit is 2^14 + 256 bytes and the plaintext limit 2^14 bytes. Larger records give record_overflow (22).
- AEAD failure gives bad_record_mac (20).
- Inner plaintext: strip trailing zero padding. A record that is all zeros gives unexpected_message.
- Nonce: the IV XOR the 64-bit sequence number, big-endian and left-padded. Sequence numbers start at 0 for each key and increase by one per record.
- The AAD is the 5-byte record header.
- The client sends records of at most 2^14 bytes of plaintext, with no padding.

**After the handshake**
- Application data is queued for `take_app_data()`.
- NewSessionTicket is parsed for length and ignored.
- KeyUpdate (RFC 8446 4.6.3): update the read key. If `update_requested` is set, queue a KeyUpdate(update_not_requested) under the old write key, then update the write key. Any value other than 0 or 1 gives illegal_parameter.
- Other handshake messages give unexpected_message.

**Alerts**
- close_notify (0) from the server moves the client to `Closed`; later data is ignored.
- Any other alert moves it to Failed with `Error::Alert(description)`.
- `close()` queues an encrypted close_notify.
- Alerts the client sends are level 2 (fatal), except close_notify (level 1). They are encrypted under the current write key if there is one, otherwise sent in plaintext.

**Errors and Rattle limits**
- `Error::name()` gives one line for each variant. Alerts use the RFC 8446 names, such as "TLS alert: handshake_failure". HelloRetryRequest gives "server sent HelloRetryRequest (not supported)", and Certificate errors use x509's name.
- Rattle-dialect limits:
  - write constructors as `pub fn default()` or as named constructors
  - collect `Result`s with loops, never `collect::<Result<..>>()`
  - no `std::mem::take`
  - no explicit lifetimes except `&'static str`
  - put `#[derive(Drop)]` on structs and enums that hold `String` or `Vec`
  - in proven functions, use `get()`/`get_mut()` instead of indexing, and `wrapping_*`, checked or saturating arithmetic
  - mask before narrowing casts and before shift amounts
  - no `==` on enums that hold data (the derived `PartialEq` does not prove); use `match` or `if let`
- Every commit keeps `bash tests/run.sh` passing. The last task also checks that `boot/build-rattle.sh` still builds on OMEN.

## Test data (prepared by the controller)

`/tmp/claude-1000/s/724976697486/scratchpad/rfc/rfc8448_s3.txt` holds 108 values from RFC 8448 section 3, one per line as `<step> | <field> | <hex>`. Examples:
- `server: derive secret "tls13 c hs traffic" | expanded | …`
- `server: send handshake record | complete record | …`

Some steps repeat; the second "server: send handshake record" is the encrypted flight. Python has already checked three of the values: the X25519 shared secret, the early secret and the handshake secret.

The RFC 8448 server certificate is RSA-1024, has no SAN, and expired on 2026-07-30. A replay with real verification therefore stops at Certificate with a certificate error, and that result is expected.

---

### Task 1: Key schedule and record protection

**Files:**
- Create: `src/tls13.rt` (the low-level part only)
- Create: `tests/tls13_test.rs`
- Create: `tests/data/rfc8448_s3.txt` (copy it unchanged)
- Modify: `src/main.rt`: add `mod tls13;` in byte order.
- Modify: `tests/run.sh` line 10: add `tls13` to `names` right after `x509`.

**Interfaces:**
- Consumes:
  - `crate::sha2::{Alg, Sha256, Sha512, hmac, hkdf_extract, hkdf_expand, len}`
  - `crate::aesgcm::{seal, open}` (16- or 32-byte key, 12-byte nonce)
  - `crate::chacha::{seal, open}`
- Produces (all `pub`):

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Suite { Aes128GcmSha256, Aes256GcmSha384, Chacha20Poly1305Sha256 }
impl Suite {
    pub fn from_id(id: u16) -> Option<Suite>;   // 0x1301, 0x1302, 0x1303
    pub fn alg(self) -> Alg;                     // Sha256 / Sha384 / Sha256
    pub fn key_len(self) -> usize;               // 16 / 32 / 32
}
pub fn expand_label(alg: Alg, secret: &[u8], label: &[u8], context: &[u8], n: usize) -> Vec<u8>   // label without the "tls13 " prefix
pub fn derive_secret(alg: Alg, secret: &[u8], label: &[u8], transcript_hash: &[u8]) -> Vec<u8>
pub fn early_secret(alg: Alg) -> Vec<u8>                                    // HKDF-Extract(0, 0) with no PSK
pub fn handshake_secret(alg: Alg, early: &[u8], shared: &[u8]) -> Vec<u8>   // Extract(Derive-Secret(early,"derived",""), shared)
pub fn master_secret(alg: Alg, handshake: &[u8]) -> Vec<u8>                 // Extract(Derive-Secret(hs,"derived",""), 0)
pub fn next_secret(alg: Alg, secret: &[u8]) -> Vec<u8>                      // "traffic upd"
pub fn finished_verify_data(alg: Alg, base_secret: &[u8], transcript_hash: &[u8]) -> Vec<u8>
#[derive(Clone, Debug, Drop)]
pub struct Keys { pub suite: Suite, pub key: Vec<u8>, pub iv: Vec<u8>, pub seq: u64 }
impl Keys {
    pub fn new(suite: Suite, secret: &[u8]) -> Keys;      // key = expand_label(secret,"key","",key_len), iv = expand_label(secret,"iv","",12), seq 0
    pub fn seal(&mut self, content_type: u8, plaintext: &[u8]) -> Vec<u8>;   // full record: 17 03 03 len || AEAD; seq += 1
    pub fn open(&mut self, record: &[u8]) -> Option<(u8, Vec<u8>)>;          // full record incl. header; strips padding; seq += 1 on success
}
#[derive(Clone, Debug, Drop)]
pub struct Transcript { /* SHA-256 and SHA-384 run side by side until the suite is known */ }
impl Transcript {
    pub fn default() -> Transcript;
    pub fn update(&mut self, msg: &[u8]);
    pub fn hash(&self, alg: Alg) -> Vec<u8>;
}
```

- [ ] **Step 1: Write the failing tests** in `tests/tls13_test.rs`:
  - Declare `mod sha2; mod aesgcm; mod chacha; mod x25519; mod bignum; mod p256; mod rsa; mod x509; mod tls13;` with `#[path]`.
  - Write a helper `rfc(step, field, nth) -> Vec<u8>` that reads `data/rfc8448_s3.txt`.
  - **`rfc8448_schedule`:**
    - the early secret
    - the handshake secret, built from the IKM; also check that `x25519::shared(client private, server public)` gives that IKM
    - the c/s hs traffic secrets, using the hash `Transcript` gives over ClientHello and ServerHello (check that this equals the RFC "hash" field)
    - the master secret
    - the c/s ap traffic secrets, using the transcript through server Finished
    - the server and client finished values
    - the `expand_label` "key"/"iv" outputs for every "derive ... traffic keys" step

    All must equal the RFC values byte for byte.
  - **`rfc8448_records`:**
    - `Keys::new(Aes128GcmSha256, server hs traffic secret).open(the second server "complete record")` returns content type 22 and a plaintext equal to EE ‖ Certificate ‖ CertificateVerify ‖ Finished from the RFC.
    - `Keys::new(client hs secret).seal(22, client Finished)` equals the client's "complete record".
    - The application data records and both alert records in section 3 open (or seal) to match. Sequence numbers count per key, as in the RFC.
  - **`other_suites`:** for Aes256GcmSha384 and Chacha20Poly1305Sha256, compare `expand_label`, `Keys::new` and `seal` against vectors computed in the test-writing step with Python `cryptography`:
    - `HKDFExpand` with the TLS 1.3 HkdfLabel built by hand
    - `AESGCM` and `ChaCha20Poly1305` with the XOR nonce
    - the same secret and plaintext, at sequence numbers 0, 1 and 2^32+5

    Paste the results as consts.
  - **`records_reject`:** each of these gives `None` from `open`:
    - a flipped ciphertext bit
    - the wrong outer type
    - a ciphertext over 2^14+256 bytes
    - a plaintext that is all zeros after decryption
    - a record shorter than the tag
  - **`fuzz`:** random byte strings, 0 to 300 bytes, given to `Keys::open` must never panic.

- [ ] **Step 2: Run the tests and check they fail**

Run: `bash tests/run.sh tls13`
Expected: FAIL, because `src/tls13.rt` is not found.

- [ ] **Step 3: Implement the functions.** The first `//!` line is exactly `//! TLS 1.3 client (RFC 8446): key schedule, record layer, handshake state machine.` and the second is `//! Pure: no I/O; the caller supplies randomness, the clock and the root store.` Every function gets `#[never_panics]`. Add `mod tls13;` to `src/main.rt` and `tls13` to `tests/run.sh`.

- [ ] **Step 4: Run the tests and check they pass**

Run: `bash tests/run.sh tls13 && bash tests/run.sh`
Expected: all PASS.

- [ ] **Step 5: Commit**

```bash
git add src/tls13.rt tests/tls13_test.rs tests/data/rfc8448_s3.txt src/main.rt tests/run.sh
git commit -m "tls13: key schedule and record protection, RFC 8448 vectors"
```

---

### Task 2: Handshake messages and the `Client` state machine

**Files:**
- Modify: `src/tls13.rt`
- Modify: `tests/tls13_test.rs`

**Interfaces:**
- Consumes: Task 1's API, `crate::x25519::{public_key, shared}`, and `crate::x509::{Cert, PublicKey, SigAlg, verify_chain, verify_signed, Error as CertError}`.
- Produces (all `pub`):

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error { HelloRetryRequest, ProtocolVersion, Alert(u8), Certificate(crate::x509::Error), ClientCertRequested, Decode, Unexpected, BadRecordMac, RecordOverflow, IllegalParameter, UnsupportedExtension, DecryptError, Closed }
impl Error { pub fn name(self) -> &'static str }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State { WaitServerHello, WaitEncryptedExtensions, WaitCertificate, WaitCertificateVerify, WaitFinished, Connected, Closed, Failed }
pub struct Client { /* private fields */ }
impl Client {
    pub fn new(host: &str, random: &[u8], session_id: &[u8], x25519_private: &[u8], now: i64) -> Client; // queues the ClientHello record
    pub fn with_hello(hello_msg: &[u8], x25519_private: &[u8], host: &str, now: i64) -> Client;   // test/replay: send this exact ClientHello handshake message
    pub fn recv(&mut self, data: &[u8], roots: &[crate::x509::Cert]) -> Result<(), Error>;  // any split of the byte stream
    pub fn send(&mut self, app_data: &[u8]) -> Result<(), Error>;   // Connected only
    pub fn close(&mut self);
    pub fn take_output(&mut self) -> Vec<u8>;
    pub fn take_app_data(&mut self) -> Vec<u8>;
    pub fn state(&self) -> State;
    pub fn suite(&self) -> Option<Suite>;
}
pub fn client_hello(host: &str, random: &[u8], session_id: &[u8], x25519_public: &[u8]) -> Vec<u8>;  // handshake message (type 1 + len + body)
```

- [ ] **Step 1: Write the failing tests:**
  - **`hello_bytes`:**
    - `client_hello("example.com", [1;32], [2;32], pub)` has exactly the structure in Global Constraints. Parse it in the test, check every field, and check the total length.
    - `Client::new(...).take_output()` is a 0x16 0x0301 record that wraps that message.
  - **`rfc8448_replay`:**
    - Build `Client::with_hello(RFC ClientHello, RFC client private key, "server", now = 1500000000)`.
    - Feed it the RFC server's plaintext ServerHello record. Its state becomes WaitEncryptedExtensions with suite 0x1301.
    - Then feed it the encrypted flight record. It must fail with `Error::Certificate(_)`, and the queued output must be one encrypted alert record. Use an empty root store, which gives UnknownIssuer and so alert unknown_ca. Decrypt the alert with the client hs keys from Task 1 and check that it equals `[2, 48]`.
    - Feed the same bytes split into 1-byte chunks: the result is identical.
  - **`synthetic_server`:** a test-only server built in the test file from Task 1's pub functions. It sends ServerHello, EE, Certificate (a test PKI leaf), CV and Finished, using the committed test PKI from Task 3. If you write this task before Task 3, generate a minimal PKI with Python now (an EC P-256 root and a leaf for `localhost`, valid 2026-01-01 to 2126-01-01) and commit it as `tests/data/tls/`. Task 3 then reuses it.
    - Full handshake to Connected for each suite.
    - Application data both ways.
    - A KeyUpdate with update_requested set gives a client KeyUpdate under the old key, and later records under the new keys decrypt.
    - A NewSessionTicket is ignored.
    - close_notify gives Closed.
  - **`server_misbehaves`:** one case per check in Global Constraints, each giving the exact `Error` and the exact alert bytes queued:
    - an HRR random
    - the TLS 1.2 version
    - a wrong session id echo
    - a cipher that was not offered
    - a key_share group other than x25519
    - a bad key_share length
    - an all-zero X25519 peer key
    - a pre_shared_key extension
    - an unknown EE extension
    - a CertificateRequest
    - messages out of order
    - a CV with a P-256 key under scheme 0x0503
    - a CV with rsa_pkcs1
    - a bad CV signature
    - a bad Finished
    - a CCS after Finished
    - a second CCS
    - a plaintext handshake record after ServerHello
    - a record over the limit
    - handshake bytes left over at a key change
    - a fatal alert received
  - **`fuzz`:** random mutations of the synthetic server flight, 2000 rounds with a fixed seed, never panic. The state ends Failed or Connected; when Connected, the mutation must have hit only ignored bytes.

- [ ] **Step 2: Run the tests and check they fail**

Run: `bash tests/run.sh tls13`
Expected: the new tests fail.

- [ ] **Step 3: Implement** the message encoders and parsers and the state machine, following the Global Constraints exactly. Use one `fail(err, alert)` helper that queues the alert (encrypted or plain), sets Failed and stores the error. Every function gets `#[never_panics]`.

- [ ] **Step 4: Run the tests and check they pass**

Run: `bash tests/run.sh tls13 && bash tests/run.sh`
Expected: all PASS. Report how long `bash tests/run.sh tls13` takes.

- [ ] **Step 5: Commit**

```bash
git add src/tls13.rt tests/tls13_test.rs tests/data/tls
git commit -m "tls13: client handshake state machine, RFC 8448 replay, synthetic-server tests"
```

---

### Task 3: Live tests against OpenSSL, and a recorded trace

**Files:**
- Create: `tests/data/tls/` (a test PKI, generated once by `tests/data/tls/gen_pki.py`; all of it committed):
  - `root.der`, an EC P-256 root
  - `leaf_ec.pem` and `leaf_ec.key`, P-256, SAN `localhost`
  - `leaf_rsa.pem` and `leaf_rsa.key`, RSA-2048, SAN `localhost`
  - `chain_ec.pem` and `chain_rsa.pem`, each the leaf followed by an intermediate
  - all valid from 2026-01-01 to 2126-01-01
  - These are test-only keys. Say so in a `README` line in that folder.
- Modify: `tests/tls13_test.rs`
- Create: `tests/data/tls/trace_ec_aes128.txt` (a recorded session)

**Interfaces:**
- Consumes: the `Client` API from Task 2.

- [ ] **Step 1: Generate the test PKI** with `python3 -I tests/data/tls/gen_pki.py`. Check it with `openssl verify -CAfile <(openssl x509 -inform der -in root.der) -untrusted intermediate leaf`.

- [ ] **Step 2: Write `live_openssl`.** It is skipped, with a printed note, when `openssl` is not on PATH. For each suite, crossed with the EC and RSA chains:
  - Start `openssl s_server -accept 127.0.0.1:<free port> -cert <leaf> -key <key> -cert_chain <chain> -tls1_3 -ciphersuites <suite> -www -quiet`. Wait for the port to accept.
  - Drive `Client::new("localhost", random, sid, priv, now)` over `std::net::TcpStream`, using the root from `root.der`.
  - Reach Connected, send `GET / HTTP/1.0\r\n\r\n`, and read until EOF or close_notify. The response must start with `HTTP/1.0 200 ok`.
  - Kill the server.

  Then the negative cases:
  - host `example.com` gives `Certificate(HostnameMismatch)`, and the server sees the alert
  - a server with `-groups P-256` gives `HelloRetryRequest`
  - a server with `-tls1_2` gives `ProtocolVersion`, or the alert the server sends

  The client inputs are fixed bytes; the test calls no randomness.

- [ ] **Step 3: Record a trace.** In the EC/AES-128 live run, log every chunk the client received and every chunk it sent to `trace_ec_aes128.txt`, in time order. Each line is `c <hex>` or `s <hex>`, and the header records the client inputs and `now`. Then add a test, `trace_replay`, that replays the server lines into a fresh `Client` built with the same inputs. Each `c` line must match the client's output exactly, and the decrypted HTTP response must match. This test needs no openssl.

- [ ] **Step 4: Run the tests and check they pass**

Run: `bash tests/run.sh tls13 && bash tests/run.sh`
Expected: all PASS, live tests included. Report the timings.

- [ ] **Step 5: Commit**

```bash
git add tests/data/tls tests/tls13_test.rs
git commit -m "tls13: live OpenSSL tests (3 suites x EC/RSA), recorded trace replay"
```

---

### Task 4: Prove it, check the build, update the README

**Files:**
- Modify: `src/tls13.rt` (only if the prover rejects a shape)
- Modify: `README.md`

- [ ] **Step 1: Prove on OMEN.**

```bash
rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/prove.sh tls13 x509 p256 rsa bignum sha2 aesgcm chacha x25519 2>&1 | tail -20'
```

Expected: `Build completed successfully`. If a goal fails, reshape the function but keep its logic, then re-run `bash tests/run.sh tls13`.

- [ ] **Step 2: Negative control.** In the OMEN copy only, add `let _ = data[1000000];` to `Client::recv`. Re-run and expect FAIL. Then restore the file with rsync and prove again.

- [ ] **Step 3: Whole-crate build**

```bash
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && bash boot/build-rattle.sh 2>&1 | tail -3'
```

Expected: success.

- [ ] **Step 4: Update the README by hand.** Do not run `boot/proof-status.sh` on the laptop.
  - Add a row, in file order and in the same format as the others: "... Tested against the RFC 8448 trace, a synthetic server, live OpenSSL (all three suites, EC and RSA certificates) and a recorded trace."
  - Raise the fully proven count from 15 to 16 everywhere.
  - Add "TLS 1.3 client" to the module list.

- [ ] **Step 5: Run everything and commit**

Run: `bash tests/run.sh`
Expected: all PASS.

```bash
git add src/tls13.rt README.md
git commit -m "tls13: proven never to panic; README row"
```
