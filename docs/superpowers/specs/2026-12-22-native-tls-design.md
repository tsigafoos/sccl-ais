# Native TLS: replace curl with HTTP and TLS written in Rattle

Date: 2026-12-22. Status: approved design, not started.

## Goal

AIS makes every model call through curl (`src/link.rt`). This design replaces curl with a TCP client, an HTTP/1.1 client, and a general-purpose TLS 1.2 and 1.3 client, all written in Rattle. curl is then removed from the image.

Success means all of the following:
- Every provider works over the native path on a Surface Pro 7.
- curl is gone from the image.
- Every new pure module passes `boot/prove.sh` with `#[never_panics]`.
- `tests/run.sh` passes, and `boot/build-rattle.sh` builds.

## Non-goals

- Revocation checking (OCSP, CRL).
- Session resumption, 0-RTT, client certificates and TLS HelloRetryRequest.
- In TLS 1.2: RSA key exchange, CBC, renegotiation, compression and session tickets.
- A side-channel audit. The code avoids table lookups indexed by secret values, but the README must say it is not audited.
- Proving correctness. Never-panic is proven; correct results are only tested against vectors.

## Architecture

Pure modules (no I/O, aimed at `#[never_panics]`) do the work. Thin I/O modules move bytes. The TLS state machines take received bytes and return the bytes to send plus the next state, so tests can replay recorded traces.

| Module | Kind | Role |
|---|---|---|
| `c/rsh_sys.c`, `src/sys.rt` | C imports | `tcp_connect(ip, port, ms)`, `sock_send`, `sock_recv(fd, buf, ms)`, `getrandom`. Axioms go from 28 to 33. |
| `src/http.rt` | pure | `request(...) -> Vec<u8>`, `parse_response` (Content-Length, chunked) |
| `src/sha2.rt` | pure | SHA-256, SHA-384 and SHA-512, plus HMAC and HKDF |
| `src/chacha.rt` | pure | ChaCha20-Poly1305 |
| `src/x25519.rt` | pure | X25519, no secret-indexed tables |
| `src/aesgcm.rt` | pure | AES-128 and AES-256 in GCM mode, bitsliced or fixed-schedule |
| `src/bignum.rt` | pure | fixed-width modular arithmetic |
| `src/p256.rt` | pure | ECDSA P-256 and P-384, verification only |
| `src/rsa.rt` | pure | RSA PKCS#1 v1.5 and PSS, verification only, 2048 to 4096 bits |
| `src/x509.rt` | pure | DER parsing, chain building, signature checks, validity dates, SAN hostname matching (single-label wildcard), BasicConstraints, KeyUsage, path length |
| `src/tls13.rt` | pure | TLS 1.3: SNI, X25519, `TLS_AES_128_GCM_SHA256`, `TLS_AES_256_GCM_SHA384`, `TLS_CHACHA20_POLY1305_SHA256`, record layer, alerts, close_notify |
| `src/tls12.rt` | pure | TLS 1.2: ECDHE-ECDSA and ECDHE-RSA with AES-GCM or ChaCha20-Poly1305, extended master secret (RFC 7627), empty renegotiation info |
| `src/tls.rt` | I/O | socket loop, version choice, timeouts |
| `link.rt` / `net.rt` | I/O | `fetch(url, ...)`: DNS with our module, then connect, send and read |

## Data flow

`link.rt` calls `fetch`. `fetch` resolves the host with `dns.rt`, then calls `tcp_connect`.

- For `https://`, the bytes go through `tls.rt`. The ClientHello offers TLS 1.3 and 1.2.
- If the server picks TLS 1.2, `tls12.rt` takes over. The RFC 8446 sentinel bytes in the server random detect downgrades.
- `http.rt` builds the request and parses the response.
- `link.rt` returns the same status, body and error strings that `split_curl` produces today.

## Trust and keys

- **Roots:** a `boot/` script converts the Mozilla root bundle (curl's `cacert.pem`) into `/etc/ais/roots.der` in the image. The roots are parsed once at boot.
- **Clock:** the client refuses to connect until SNTP has set the clock, and says why. There is no bypass.
- **Keys:** the native path puts the API key straight into the request bytes in memory. There is no temp file, and the key is never printed.

## Errors

- Every failure returns a clear one-line reason: DNS, connect timeout, TLS alert name, certificate reason (expired, hostname mismatch, unknown root), or HTTP status.
- A HelloRetryRequest aborts with an error that names it.

## Stages

Each stage lands as its own PR or PRs. curl stays the fallback until stage 5.

1. **TCP and HTTP/1.1.** The C imports and `http.rt`. Native plain HTTP to Ollama over Tailscale; `https://` still uses curl.
2. **Crypto primitives,** one PR each, in this order: SHA-2, then HMAC and HKDF, then ChaCha20-Poly1305, then X25519, then AES-GCM, then bignum, then P-256, then RSA.
3. **TLS 1.3 and X.509.**
4. **TLS 1.2.**
5. **Switch-over.** `link.rt` uses the native client, and `ais link --curl` keeps curl as a fallback for one release. curl is removed after a Surface run with every provider passes.

## Testing

| Area | Tests |
|---|---|
| HTTP | Chunked bodies, split reads, malformed headers; QEMU against a local `python3 -m http.server` |
| Crypto | NIST CAVP (SHA, AES), RFC 7748 (X25519), RFC 8439 (ChaCha20-Poly1305), Wycheproof (ECDSA, RSA, AES-GCM) |
| TLS | The RFC 8448 trace and recorded handshakes, for both versions |
| X.509 | Wycheproof and BetterTLS |
| Live | QEMU against a TLS 1.2-only test server and api.anthropic.com; then the Surface run with every provider |
| Proofs | `boot/prove.sh` for each pure module; `boot/proof-status.sh` updates the README |

## README changes

- A new proof-table row for each module.
- The "Not Rattle" list drops curl.
- The C-import count goes from 28 to 33.
- A note that the crypto is not side-channel audited and that there is no revocation checking.
