# TLS Stage 3c: TLS 1.3 over Real Sockets Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `net::fetch` handles `https://` natively with the proven `tls13.rt` client, so `ais net get https://…` works. Model calls in `link.rt` stay on curl until stage 5.

**Architecture:**
- A new pure module `src/tls.rt` (proven `#[never_panics]`) sits between the socket loop and `tls13.rt`:
  - the clock floor
  - the SNI host check
  - splitting 96 random bytes into the client random, session id and X25519 key
  - sending the HTTP request once the handshake completes
  - one-line error text
- Stage 4 adds the TLS 1.2 choice in `tls.rt`.
- `src/net.rt` keeps the only socket loop. `fetch` gains a TLS path: read the roots, get randomness, start a `tls::Session`, then write `output()` and `feed()` what is read. TCP EOF before close_notify is a truncation error.
- A new C import `rsh_getrandom` fills a buffer completely or fails. C imports go from 29 to 30.
- `boot/roots-der.sh` converts the host's CA bundle into `/etc/ais/roots.der` (concatenated DER). `boot/build-initramfs.sh` always ships it.

**Tech Stack:** Rattle (`.rt`, a Rust dialect), rustc host tests (`tests/run.sh`), the rustc stand-in `sys` (`standin/sys_rustc.rs`) for scratch live tests, Rattle proofs on OMEN (`boot/prove.sh`), and `openssl s_server` (OpenSSL 4.1.1 on the laptop).

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md`:
- module table: "`c/rsh_sys.c`, `src/sys.rt` | C imports | … `getrandom`"; "`src/tls.rt` | I/O | socket loop, version choice, timeouts"; "`link.rt` / `net.rt` | I/O | `fetch(url, ...)`: DNS with our module, then connect, send and read"
- trust: "a `boot/` script converts the Mozilla root bundle … into `/etc/ais/roots.der` in the image. The roots are parsed once at boot."; "the client refuses to connect until SNTP has set the clock, and says why. There is no bypass."; "the native path puts the API key straight into the request bytes in memory. There is no temp file, and the key is never printed."
- errors: "Every failure returns a clear one-line reason: DNS, connect timeout, TLS alert name, certificate reason (expired, hostname mismatch, unknown root), or HTTP status."
- stages: "curl stays the fallback until stage 5."

**Spec deviations (controller rulings):**
- `tls.rt` is pure and proven, and `net.rt` keeps the socket loop. The spec lists `tls.rt` as I/O. Splitting it this way keeps the one existing loop (no parallel system) and lets the version choice be proven.
- Roots are parsed on every `https://` call, not once at boot. Parsing about 140 certificates takes milliseconds next to a model call that takes seconds. Rattle has no safe global cache. The code carries a `shortcut:` comment.
- C imports go from 29 to 30, not 28 to 33. Stage 1 reused the existing TCP imports.

## Global Constraints

- `src/tls.rt` is pure: no I/O, `std::fs`, `sys::` or C imports. It uses only `crate::tls13` and `crate::x509`. Every function carries `#[never_panics]` once `boot/prove.sh tls tls13 x509 p256 rsa bignum sha2 aesgcm chacha x25519` proves it.
- These rules come from the stage 3b final review and bind `net.rt`:
  1. getrandom reads exactly 96 bytes, loops on short reads and EINTR, and fails closed with no fallback.
  2. Write `output()` after start, after every `feed`, after an error (best effort, for the alert) and after `close()`.
  3. Writes loop until every byte is sent. A write error is fatal.
  4. A `feed` error is fatal, and a half-received response is discarded.
  5. TCP EOF before close_notify is an error (`tls::CUT`). The one exception: HTTP framing (Content-Length or chunked) already showed the response complete. A read-until-close body counts as complete only after close_notify.
  6. Stop reading on close_notify, on an error, when the response is complete, at the deadline, or at EOF. Then `close()`, write the output and close the socket.
  7. Keep the existing per-read timeout (`READ_MS`) and absolute deadline (`TOTAL_MS`).
  8. Never send app data before Connected. `tls::Session` enforces this.
  9. An empty or missing roots file is a hard error that names the path.
  10. Clock gate: if the clock is unset, try `sync_clock()` once. Then refuse when `now < tls::TIME_FLOOR`.
  11. The SNI host is lowercase with no trailing dot. An IP literal is refused.
- Errors never quote `headers` or the request bytes, because they carry the API key. No `Debug` derive on any struct that holds the request.
- `link.rt` does not change. Model calls over `https://` still use curl until stage 5.
- Never run `boot/proof-status.sh` on the laptop. Edit README rows by hand.
- Commits end with:
  ```
  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  Claude-Session: https://claude.ai/code/session_01KtoU4deGtxQUkdaSi7u9SF
  ```

---

### Task 1: `src/tls.rt`, the pure session adapter

**Files:**
- Create: `src/tls.rt`
- Modify: `src/main.rt` (add `mod tls;` next to `mod tls13;`)
- Create: `tests/tls_test.rs`
- Modify: `tests/run.sh:10` (add `tls` after `tls13` in `names`)

**Interfaces:**
- Consumes: `tls13::Client::{new, recv, send, close, take_output, take_app_data, state}`, `tls13::State`, `tls13::Error::name(self) -> &'static str`, `x509::Cert`
- Produces:
  - `pub const TIME_FLOOR: i64`
  - `pub const CUT: &str`
  - `pub fn sni_host(host: &str) -> Result<String, String>`
  - `pub fn start(host: &str, random: &[u8], now: i64, request: Vec<u8>) -> Result<Session, String>`
  - `Session::output(&mut self) -> Vec<u8>`
  - `Session::feed(&mut self, data: &[u8], roots: &[Cert]) -> Result<Vec<u8>, String>`
  - `Session::closed(&self) -> bool`
  - `Session::close(&mut self)`

- [ ] **Step 1: Write the failing tests** in `tests/tls_test.rs`

The module headers follow `tests/tls13_test.rs`. Copy its `#[path]` mod lines and add `#[path = "../src/tls.rt"] mod tls;`. Reuse the `unhex` and `roots()` helpers by copying them; they are small. The trace is `tests/data/tls/trace_ec_aes128.txt`, recorded with `REQUEST = b"GET / HTTP/1.0\r\n\r\n"`.

```rust
#[test]
fn sni_host_rules() {
    assert_eq!(tls::sni_host("API.Anthropic.com.").unwrap(), "api.anthropic.com");
    assert_eq!(tls::sni_host("localhost").unwrap(), "localhost");
    assert!(tls::sni_host("").is_err());
    assert!(tls::sni_host(".").is_err());
    assert!(tls::sni_host("100.125.182.76").is_err());
    assert!(tls::sni_host("::1").is_err());
}

#[test]
fn start_refuses_low_clock_and_short_randomness() {
    let r = [7u8; 96];
    let e = tls::start("example.com", &r, tls::TIME_FLOOR - 1, b"x".to_vec()).err().unwrap();
    assert!(e.contains("clock"), "{e}");
    let e = tls::start("example.com", &r[..95], tls::TIME_FLOOR, b"x".to_vec()).err().unwrap();
    assert!(e.contains("random"), "{e}");
    let e = tls::start("example.com", &[0u8; 96], tls::TIME_FLOOR, b"x".to_vec()).err().unwrap();
    assert!(e.contains("random"), "{e}"); // all-zero X25519 key is refused by tls13 as well
    let mut s = tls::start("example.com", &r, tls::TIME_FLOOR, b"x".to_vec()).unwrap();
    let hello = s.output();
    assert_eq!(hello.get(0), Some(&22u8)); // a handshake record: the ClientHello
}

/// The recorded session replayed through Session: identical client bytes, the request sent
/// automatically on Connected, the exact response, then closed().
#[test]
fn trace_through_session() {
    // header fields: host, random, session_id, private, now; lines "c HEX" / "s HEX" / "r HEX"
    // random96 = random || session_id || private
    // for each line: 's' -> app.extend(s.feed(b, &roots).unwrap()); then if output() is non-empty
    //   it must equal the next 'c' line; the first 'c' line is the ClientHello from start().
    // At the end: app == the 'r' bytes, s.closed() is true, and s.close(); s.output() equals
    //   the final 'c' line (close_notify), if the recording has one.
}

/// TCP EOF before close_notify: closed() is false, so net.rt reports tls::CUT.
#[test]
fn cut_before_close_is_not_closed() {
    // Replay the trace up to and including the first 's' line that yields app data,
    // then stop. Assert !s.closed().
}

/// A bad server byte gives a one-line error from tls13::Error::name, not a panic.
#[test]
fn bad_server_bytes_give_named_error() {
    let mut s = tls::start("example.com", &[7u8; 96], tls::TIME_FLOOR, b"x".to_vec()).unwrap();
    let _ = s.output();
    let e = s.feed(&[21, 3, 3, 0, 2, 2, 40], &[]).err().unwrap(); // plaintext fatal alert 40
    assert!(e.contains("handshake_failure"), "{e}");
    let _ = s.output(); // the alert, if any; must not panic
    assert!(s.feed(&[1, 2, 3], &[]).is_err());
}
```

Write `trace_through_session` and `cut_before_close_is_not_closed` in full, following the comments. The parsing is in `tls13_test.rs::trace_replay`; adapt it.

- [ ] **Step 2: Run, verify it fails**

Run: `bash tests/run.sh tls`
Expected: compile error, `src/tls.rt` not found.

- [ ] **Step 3: Write `src/tls.rt`**

```rust
//! The layer between net.rt's socket loop and tls13.rt. It holds the clock floor and
//! the SNI host check, splits the randomness, sends the request once the handshake is
//! done, and gives one-line errors. Pure: no I/O. Stage 4 adds the TLS 1.2 choice here.

use crate::tls13::{Client, State};
use crate::x509::Cert;

/// Certificates are never checked before 2026-12-22 00:00 UTC. SNTP is unauthenticated:
/// this floor stops a spoofed clock from reviving certificates that expired before this
/// code was written. Raise it at each release.
pub const TIME_FLOOR: i64 = 1_797_897_600;

/// The error when TCP ends before the server's close_notify.
pub const CUT: &str = "the connection was cut before the TLS close (the answer may be truncated)";

/// One https:// exchange. Holds the request (it carries the API key) until the handshake is done.
#[derive(Drop)]
pub struct Session {
    client: Client,
    request: Vec<u8>,
    sent: bool,
}

/// The SNI name for `host`: lowercase, one trailing dot dropped. Err for an empty name or
/// an IP literal (SNI forbids them, and x509 matches DNS names only).
#[never_panics]
pub fn sni_host(host: &str) -> Result<String, String> {
    let h = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    if h.is_empty() {
        return Err("https:// needs a host name".to_string());
    }
    if h.contains(':') || h.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return Err(format!("https:// needs a host name, not an IP address ({h})"));
    }
    Ok(h)
}

/// Starts a handshake. `random`: 96 bytes from getrandom (client random, session id,
/// X25519 key, 32 each). `now`: Unix seconds. Err when the clock is below TIME_FLOOR, the
/// randomness is not 96 bytes or gives an all-zero key, or the host is not a DNS name.
#[never_panics]
pub fn start(host: &str, random: &[u8], now: i64, request: Vec<u8>) -> Result<Session, String> {
    if now < TIME_FLOOR {
        return Err("the clock is not set (no time server answered): run `ais net time`, then try again".to_string());
    }
    let h = sni_host(host)?;
    if random.len() != 96 {
        return Err("no randomness from the kernel".to_string());
    }
    let (r, s, k) = match (random.get(0..32), random.get(32..64), random.get(64..96)) {
        (Some(r), Some(s), Some(k)) => (r, s, k),
        _ => return Err("no randomness from the kernel".to_string()),
    };
    let client = Client::new(&h, r, s, k, now);
    if client.state() == State::Failed {
        return Err("bad randomness from the kernel".to_string());
    }
    Ok(Session { client, request, sent: false })
}

impl Session {
    /// Bytes to write to the socket now: ClientHello, Finished, the request, alerts, close_notify.
    #[never_panics]
    pub fn output(&mut self) -> Vec<u8> {
        self.client.take_output()
    }

    /// Takes bytes read from the socket; gives decrypted response bytes. Sends the request
    /// as soon as the handshake completes. Err is fatal: write output() once more (the
    /// alert), then close the socket.
    #[never_panics]
    pub fn feed(&mut self, data: &[u8], roots: &[Cert]) -> Result<Vec<u8>, String> {
        if let Err(e) = self.client.recv(data, roots) {
            return Err(e.name().to_string());
        }
        if !self.sent && self.client.state() == State::Connected {
            self.sent = true;
            let r = self.client.send(&self.request);
            self.request.clear();
            if let Err(e) = r {
                return Err(e.name().to_string());
            }
        }
        Ok(self.client.take_app_data())
    }

    /// True once the server sent close_notify: nothing more will come.
    #[never_panics]
    pub fn closed(&self) -> bool {
        self.client.state() == State::Closed
    }

    /// Queues our close_notify; write output() after.
    #[never_panics]
    pub fn close(&mut self) {
        self.client.close();
    }
}
```

The error strings in `start` must contain "clock" and "random", as the tests check. If `State` lacks `PartialEq`, use `matches!(…, State::Failed)`. Do not change `tls13.rt`.

- [ ] **Step 4: Run tests**

Run: `bash tests/run.sh tls`, then `bash tests/run.sh`.
Expected: `tls` passes 5 tests, and all 31 suites pass.

- [ ] **Step 5: Commit**

```bash
git add src/tls.rt src/main.rt tests/tls_test.rs tests/run.sh
git commit -m "tls: session adapter (clock floor, SNI host, request on connect)"
```

---

### Task 2: getrandom, the `fetch` TLS path, roots.der, `ais net get`

**Files:**
- Modify: `c/rsh_sys.c` (add `rsh_getrandom`)
- Modify: `src/sys.rt` (import plus `pub fn random(n: usize) -> Option<Vec<u8>>`)
- Modify: `standin/sys_rustc.rs` (the same pair)
- Modify: `src/net.rt` (`ROOTS`, `fetch` → `fetch_with`, the TLS path)
- Modify: `src/ais.rt` (`ais net get URL`, next to `Some("resolve")`)
- Create: `boot/roots-der.sh`
- Modify: `boot/build-initramfs.sh` (always ship `/etc/ais/roots.der`)
- Modify: `README.md` (C imports 29 → 30 at the two places that say 29; `ais net get URL` next to `ais net resolve HOST`; model calls over https:// still use curl until stage 5)

**Interfaces:**
- Consumes: Task 1's `tls::{start, Session, CUT, TIME_FLOOR}`, `x509::parse_roots(&[u8]) -> Vec<Cert>`, and the existing `net::{clock_unset, sync_clock, now_secs, resolve, errno_text}`, `sys::{tcp_connect, tcp_write, tcp_recv, close}` and `http::{parse_url, request, parse_response, Parse}`
- Produces:
  - `sys::random(n) -> Option<Vec<u8>>`
  - `net::ROOTS: &str = "/etc/ais/roots.der"`
  - `net::fetch_with(method, url, headers, body, roots_path: &str)`
  - `fetch` itself is unchanged in signature: it calls `fetch_with(…, ROOTS)`.

- [ ] **Step 1: C import** in `c/rsh_sys.c`, next to the TCP functions (add `#include <sys/random.h>` if missing):

```c
/* Fills buf completely from the kernel's CSPRNG (blocks until it is seeded).
   Gives 0, or -errno. Never returns a partial fill. */
int32_t rsh_getrandom(uint8_t *buf, size_t len) {
  size_t got = 0;
  while (got < len) {
    ssize_t n = getrandom(buf + got, len - got, 0);
    if (n < 0) {
      if (errno == EINTR) continue;
      return -errno;
    }
    got += (size_t)n;
  }
  return 0;
}
```

`src/sys.rt`: in the extern block, follow the existing pattern (`#[unconfined]` only where the neighbours use it for this kind of call; `rsh_tcp_read`'s declaration is the model):

```rust
    safe fn rsh_getrandom(buf: &mut [u8]) -> i32;
```
```rust
/// `n` bytes from the kernel's CSPRNG, or None. Never a partial or zero-filled buffer.
pub fn random(n: usize) -> Option<Vec<u8>> {
    let mut b = vec![0u8; n];
    if rsh_getrandom(&mut b) == 0 { Some(b) } else { None }
}
```

`standin/sys_rustc.rs`: add `fn rsh_getrandom(b: *mut u8, bl: usize) -> i32;` to the extern block and the same `random` using `b.as_mut_ptr(), b.len()`.

- [ ] **Step 2: `src/net.rt` TLS path**

Rename the body of `fetch` to `pub fn fetch_with(method: &str, url: &str, headers: &str, body: Option<&[u8]>, roots_path: &str)`. `fetch` calls it with `ROOTS`. Add:

```rust
/// Root certificates for https:// (concatenated DER), written by boot/roots-der.sh.
pub const ROOTS: &str = "/etc/ais/roots.der";
```

The changes inside `fetch_with`, in order:
1. Drop the `if u.https { return Err(...) }` refusal.
2. After building `req` (keep the empty check), for https:
   ```rust
   let mut roots = Vec::new();
   let mut tls: Option<tls::Session> = None;
   if u.https {
       if clock_unset() {
           let _ = sync_clock();
       }
       // shortcut: roots parsed per call (ms) instead of once at boot; cache if calls get frequent.
       roots = x509::parse_roots(&fs::read(roots_path).unwrap_or_default());
       if roots.is_empty() {
           return Err(format!("no root certificates in {roots_path}"));
       }
       let random = sys::random(96).ok_or("no randomness from the kernel (getrandom failed)")?;
       tls = Some(tls::start(&u.host, &random, now_secs() as i64, req.clone())
           .map_err(|e| format!("TLS with {}: {e}", u.host))?);
   }
   ```
   (Use `std::fs` and `crate::{tls, x509}` imports the way `net.rt` already imports modules. If `req` is only needed by the plain path after this, move it instead of cloning.)
3. After connecting, the first write is `s.output()` for TLS, else `req`. Keep the existing write-error handling.
4. In the read loop, replace the `Ok(b)` arm handling with this:
   - Plain: as today, `buf.extend_from_slice(&got)` and `eof = got.is_empty()`.
   - TLS, on an empty read (TCP EOF): if `!s.closed()`, break with `Err(format!("{}:{}: {}", u.host, u.port, tls::CUT))`.
   - TLS, otherwise: `match s.feed(&got, &roots)`.
     - On `Err(e)`: write `s.output()` best effort, then break with `Err(format!("TLS with {}: {e}", u.host))`.
     - On `Ok(data)`: write `s.output()` if it is non-empty; a write error breaks with the existing send-error text. Then `buf.extend_from_slice(&data)` and `eof = s.closed()`.
   - Then the existing `http::parse_response(&buf, eof)` match, unchanged.
5. Where the loop's result is returned, and before `sys::close(fd)`: if TLS, call `s.close()` and write `s.output()` best effort.

Keep every existing error string and the `-110` timeout handling. Errors never include `headers` or `req`.

- [ ] **Step 3: `ais net get URL`** in `src/ais.rt` `net_cmd`, after `Some("resolve")`:

```rust
        Some("get") => {
            let url = args.get(2).ok_or("usage: ais net get URL")?;
            let (code, body) = net::fetch("GET", url, "", None)?;
            println!("HTTP {code}, {} bytes", body.len());
            let text = String::from_utf8_lossy(&body);
            println!("{}", text.chars().take(2000).collect::<String>());
        }
```

Add `get` wherever `ais net` subcommands are listed for help, if such a list exists (grep `"resolve"` and `net resolve` in `src/`).

- [ ] **Step 4: `boot/roots-der.sh`**

```bash
#!/usr/bin/env bash
# Converts a PEM CA bundle (e.g. /etc/ssl/certs/ca-certificates.crt) into concatenated
# DER, the format x509::parse_roots reads (/etc/ais/roots.der in the image).
#   boot/roots-der.sh BUNDLE OUT
set -euo pipefail
[[ $# -eq 2 ]] || { echo "usage: $0 BUNDLE OUT" >&2; exit 2; }
awk '/-----BEGIN CERTIFICATE-----/{b="";next} /-----END CERTIFICATE-----/{print b;next} {b=b $0}' "$1" |
  while read -r l; do printf '%s' "$l" | base64 -d; done > "$2"
[[ -s $2 ]] || { echo "no certificates in $1" >&2; exit 1; }
```

In `boot/build-initramfs.sh`, split the bundle search out of `ship_ca` into `ca_bundle()`. It echoes the first existing path from the same list and exits 1 with the same message when none exists. `ship_ca` uses it. Then, unconditionally (not only with `--curl`), after the base directories are made:

```bash
mkdir -p "$root/etc/ais"
bash "$here/boot/roots-der.sh" "$(ca_bundle)" "$root/etc/ais/roots.der"
```

- [ ] **Step 5: Verify**

1. `bash tests/run.sh`: all suites pass (no net or tls test changes needed).
2. Roots check in the scratchpad:
   - Run `bash boot/roots-der.sh /etc/ssl/certs/ca-certificates.crt "$S/roots.der"`, with `$S` the scratchpad.
   - Compare `grep -c 'BEGIN CERTIFICATE' /etc/ssl/certs/ca-certificates.crt` with the number of certs `x509::parse_roots` returns. All but the P-521 roots (and any other unsupported algorithm) should parse; report both numbers.
3. Live stand-in test, following stage 1's method:
   - Write a scratch rustc binary in the scratchpad. It compiles the needed `src/*.rt` (attributes stripped as `tests/run.sh` does) with `standin/sys_rustc.rs` as `sys`, and links `c/rsh_sys.c` (compile it with `cc -c`).
   - Call `net::fetch_with` for each case below and report the exact output:
     - `GET https://api.anthropic.com/v1/models` with `$S/roots.der`: expect `Ok((401, …))` with a JSON error body.
     - `GET https://www.google.com/` with `$S/roots.der`: expect `Ok((200, …))` or a 3xx.
     - `openssl s_server -www` on 127.0.0.1 with `tests/data/tls/leaf_ec.pem`/`.key` and `-cert_chain tests/data/tls/intermediate.pem` (as in `tls13_test.rs`). Use `tests/data/tls/root.der` as the roots file and `https://localhost:PORT/`. Expect `Ok((200, …))`.
     - The same server with roots `$S/roots.der`: expect `Err` containing `unknown root`.
     - A missing roots path: expect `Err("no root certificates in …")`.
     - `https://127.0.0.1:PORT/`: expect `Err` naming the IP address.
     - Two `sys::random(96)` calls: 96 bytes each, different, not all zero.
4. `boot/build-rattle.sh` on OMEN. Sync first, then build:

   ```bash
   rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
   ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && PATH=~/Work/rattle_sample/gnubin:~/.local/bin:$PATH bash boot/build-rattle.sh 2>&1 | tail -5'
   ```
   Expected: it builds. Rattle may reject a construct in `net.rt` or `ais.rt` that rustc accepted; if so, rewrite it the way the neighbouring code does.

- [ ] **Step 6: Commit**

```bash
git add c/rsh_sys.c src/sys.rt standin/sys_rustc.rs src/net.rt src/ais.rt boot/roots-der.sh boot/build-initramfs.sh README.md
git commit -m "net: native https:// via tls13 (getrandom, roots.der, clock floor, ais net get)"
```

---

### Task 3: Prove `tls.rt`, README row

**Files:**
- Modify: `src/tls.rt` (reshape only if the prover rejects something; logic unchanged)
- Modify: `README.md` (proof-table row and counts, by hand)

- [ ] **Step 1: Prove on OMEN**

```bash
rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && PATH=~/Work/rattle_sample/gnubin:~/.local/bin:$PATH bash boot/prove.sh tls tls13 x509 p256 rsa bignum sha2 aesgcm chacha x25519 2>&1 | tail -20'
```
Expected: `Build completed successfully`. On a failing goal, reshape without changing results. Likely spots are the tuple match on three `Option`s in `start` (use nested `if let`) and the closure in `sni_host` (use a loop). Run `bash tests/run.sh tls` after each change.

- [ ] **Step 2: Negative control**

In the OMEN copy only, add `let _ = data[1000000];` at the top of `Session::feed`. Prove: it must fail. Restore with the rsync above, then prove again: it must pass.

- [ ] **Step 3: Whole crate**

Run `boot/build-rattle.sh` on OMEN, as in Task 2 Step 5. Expected: it builds.

- [ ] **Step 4: README by hand**
- Add a `tls` row to the proof table next to `tls13`, in the same format. Use the prove command from Step 1 and N of N functions marked (count `#[never_panics]` in `src/tls.rt`). Test sentence: "Recorded TLS 1.3 session replayed through it; clock floor, host and randomness checks."
- Raise the fully-proven module count by one, from 16 to 17, everywhere it appears, and add the module to the list.
- Check whether the "Other (N modules)" count changes; a new file changes it only if `proof-status.sh` would count it there.

- [ ] **Step 5: Commit**

```bash
git add src/tls.rt README.md
git commit -m "tls: proven never to panic; README row"
```

- [ ] **Step 6: Hand off for a Surface check** (the controller builds the image after merge)

Surface: `ais net up`, then `ais net get https://api.anthropic.com/v1/models`. Expect `HTTP 401, … bytes` and a JSON `authentication_error`. `ais link verify` keeps working over curl.
