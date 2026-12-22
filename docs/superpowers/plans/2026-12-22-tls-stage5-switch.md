# TLS Stage 5: Switch Model Calls to the Native Client — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Model calls in `link.rt` use the native HTTP and TLS client for `https://` by default. `ais link curl` keeps curl as a fallback for one release. curl is removed in a later PR, after Tim's Surface run with every provider passes.

**Architecture:**
- `link::call` sends every endpoint through `net::fetch`. The old curl branch remains, chosen only when ais.conf has `link_transport = curl`.
- Before any key goes native, a repeatable host test drives `net::fetch_with`'s TLS loop through a stateful `sys` stub. It replays the recorded TLS 1.3 and TLS 1.2 sessions, plus the truncation and alert paths.
- `net::resolve("localhost")` answers 127.0.0.1 without DNS, as /etc/hosts would. The test needs this, and so does a real `http://localhost` endpoint.

**Tech Stack:** Rattle (`.rt`), rustc host tests (`tests/run.sh`), the rustc stand-in for live checks, and OMEN `boot/build-rattle.sh`.

**Spec:** `docs/superpowers/specs/2026-12-22-native-tls-design.md`:
- stage 5: "`link.rt` uses the native client, and `ais link --curl` keeps curl as a fallback for one release. curl is removed after a Surface run with every provider passes."
- data flow: "`link.rt` returns the same status, body and error strings that `split_curl` produces today."
- trust: "the native path puts the API key straight into the request bytes in memory. There is no temp file, and the key is never printed."

**Spec deviations (controller rulings):**
- The fallback switch is `ais link curl` / `ais link native`, saved as `link_transport` in ais.conf. The spec wrote it as `ais link --curl`, but ais subcommands are words, and the choice must survive a reboot.
- Key bytes are not wiped from memory. This stays deferred project-wide: safe Rattle has no volatile write, so zeroing could be optimised away, and claiming it would be untrue. The native path already removes curl's temp files.
- Removing curl is not part of this plan. It needs Tim's Surface pass first, then comes as its own small PR.

## Global Constraints

- Errors never include the headers, the key or the request body.
- `link::call` keeps its signature and its status/body/error contract: status 0 never comes back as Ok; errors start "no answer from {endpoint}: ".
- The native path is the default. curl runs only when `link_transport` is `curl`.
- No pure module changes. `tls`, `tls12`, `tls13`, `x509`, `http` and `dns` stay byte for byte as they are, so no re-proof is needed.
- `boot/build-rattle.sh` on OMEN must build (sync to `sccl-ais-proof` only).
- Never run `boot/proof-status.sh` on the laptop. Edit the README by hand.
- Commits end with:
  ```
  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  Claude-Session: https://claude.ai/code/session_01KtoU4deGtxQUkdaSi7u9SF
  ```

---

### Task 1: The fetch_with TLS-loop test (both versions)

**Files:**
- Modify: `src/net.rt` (`resolve`: "localhost" gives `[127,0,0,1]` before DNS)
- Modify: `tests/net_test.rs` (the stateful `sys` stub and the new tests)

**Interfaces:**
- Consumes: `net::fetch_with(method, url, headers, body, roots_path)`, `tls::{TIME_FLOOR, CUT}`, and the traces `tests/data/tls/trace_ec_aes128.txt` (TLS 1.3) and `tests/data/tls/trace12_ecdsa_chacha.txt` (TLS 1.2). Both have header lines `host random session_id private now`, then `c HEX` / `s HEX` / `r HEX`. The roots file is `tests/data/tls/root.der`.
- Produces: nothing new for other tasks.

- [ ] **Step 1: The stub.** Replace the fixed-return `mod sys` in `tests/net_test.rs` with a thread-local script:
  - `random(n)` gives the queued bytes: the trace's random ‖ session_id ‖ private, 96 bytes.
  - `tcp_connect(ip, port, ms)` records `(ip, port)` and returns fd 7.
  - `tcp_write(7, data)` appends to a written log and returns 0.
  - `tcp_recv(7, ms)` pops the next queued result: `Ok(bytes)`, `Ok(vec![])` for EOF, or `Err(code)`. When the queue is empty it gives `Ok(vec![])`.
  - `close(7)` records that it was closed.
  - `udp_*` behave as today, failing so no DNS is used.

  Keep any other functions net.rt needs as they are today.

- [ ] **Step 2: Failing tests:**
  - `localhost_resolves_without_dns`: `net::resolve("localhost") == Ok(vec![[127,0,0,1]])`, and the same for "LOCALHOST".
  - `https_tls13_trace`:
    - Queue the TLS 1.3 trace's random. Queue every `s` line as one `tcp_recv` result each, then EOF.
    - Call `fetch_with("GET", "https://localhost:4433/", "", None, <root.der path>)`. Write root.der's bytes to a temp file if the path must be absolute.
    - Expect `Ok((200, body))`, where body equals the trace's `r` bytes after the HTTP headers. Check how `http::parse_response` splits them.
    - The first written chunk must equal the trace's first `c` line, the ClientHello.
    - `close(7)` was called, and a close_notify was written last. The close_notify is encrypted; assert that a record of type 23 was written after the response was read.
    - The request bytes differ from the trace, because `http::request` adds headers. That is fine: the server records do not depend on our application data.
    - The real clock is used. The test certificates are valid from 2026 to 2126, and `now_secs() >= tls::TIME_FLOOR` holds.
  - `https_tls12_trace`: the same with the TLS 1.2 trace. Also feed the server's first flight split across two `tcp_recv` results at an odd byte offset inside the ServerHello record, so the handoff happens mid-chunk.
  - `https_cut_before_close`: the TLS 1.3 trace with the last `s` chunk dropped, the one holding close_notify. If the response tail shares a chunk with close_notify, split it at the record boundary. Expect `Err` containing `tls::CUT`.
  - `https_bad_record`: flip one byte in the last application-data record. Expect `Err` starting "TLS with localhost: " and naming the record failure, a written alert record, and `close(7)` called.
  - `https_tls12_cut` and `https_tls12_bad_record`: the same two cases on the TLS 1.2 trace.
  - `http_plain_unchanged`: `http://localhost:8080/x`. Queue one `Ok(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi")`. Expect `Ok((200, b"hi"))`, with the first write being the exact `http::request` bytes and no randomness used.

- [ ] **Step 3:** Run `bash tests/run.sh net`. It should fail.

- [ ] **Step 4: Implement** the `resolve` change: if `host.eq_ignore_ascii_case("localhost")`, return `Ok(vec![[127,0,0,1]])` before the nameserver lookup. One line plus a one-line comment.

- [ ] **Step 5:** Run `bash tests/run.sh net`, then the full suite. All must pass. If a test exposes a real net.rt bug, stop and report it with the failing case. Do not change `src/net.rt` beyond Step 4 without reporting.

- [ ] **Step 6: Commit** "net: localhost without DNS; repeatable TLS 1.3/1.2 fetch loop tests".

---

### Task 2: link.rt goes native, with a curl fallback

**Files:**
- Modify: `src/link.rt` (`Link` gains `curl: bool` from conf, and `call` routes on it)
- Modify: `src/ais.rt` (`ais link curl`, `ais link native`, and a Transport line in `ais link status`)
- Modify: `src/policy.rt` only if new subcommands need an explicit class (check how `ais link` subcommands are classed; the fallback switch is Controller-only)
- Modify: `tests/link_test.rs` (the `from_conf` transport field)
- Modify: `README.md`

**Interfaces:**
- `link::Link { p, endpoint, model, key, curl: bool }`. `from_conf` sets `curl = conf["link_transport"] == "curl"`.
- `link::call(link, path, body) -> Result<(u16, String), String>`, unchanged.

- [ ] **Step 1: Failing tests** in `tests/link_test.rs`: `from_conf` with `link_transport = curl` gives `curl == true`; missing or `native` gives false.

- [ ] **Step 2: Implement:**
  - `call`:
    ```rust
    if !link.curl {
        let url = format!("{}{path}", link.endpoint);
        let method = if body.is_some() { "POST" } else { "GET" };
        let (code, bytes) = net::fetch(method, &url, &headers, body.map(|b| b.as_bytes()))
            .map_err(|e| format!("no answer from {}: {e}", link.endpoint))?;
        return Ok((code, String::from_utf8_lossy(&bytes).into_owned()));
    }
    ```
    This replaces the `starts_with("http://")` branch. The curl branch stays as it is, except that its clock-sync trigger becomes `net::now_secs() < tls::TIME_FLOOR as u64`, in both places.
  - `ais link curl`: `set_conf("link_transport", "curl")`, then print "Model calls now go through curl (fallback). Back to native: ais link native". If curl is not in the image, refuse with the existing "curl is not in this image" text.
  - `ais link native`: `set_conf("link_transport", "")`, then print "Model calls now use the native client (TLS 1.3/1.2)."
  - `ais link status`: add `Transport  : native` or `Transport  : curl (fallback)`.
  - Any help or usage list of `ais link` subcommands gains `curl` and `native`.

- [ ] **Step 3: README:** model calls over HTTPS use the native client, and `ais link curl` switches to curl as a one-release fallback (an image built with `--curl`). The "Not Rattle" list keeps curl until it is removed. Remove or replace every sentence saying model calls over HTTPS go through curl.

- [ ] **Step 4: Verify:**
  - `bash tests/run.sh link`, then the full suite.
  - Live stand-in, scratchpad `/tmp/claude-1000/s/724976697486/scratchpad/` (rebuild a stand-in from HEAD as in stage 4's `live5`):
    - `link::call` with a `Link` for anthropic and no key: `GET /v1/models` gives `Ok((401, body))`, and `agent::http_error(401, &body)` gives the usual unauthorised text.
    - The same for openai: `GET https://api.openai.com/v1/models` gives 401.
    - With `curl: true`, the old path is used if `/usr/bin/curl` exists on the laptop.

    No real keys anywhere: `key: None`.
  - OMEN whole-crate build:
    ```bash
    rsync -a --exclude .git --exclude out --exclude .superpowers -e "ssh -i $HOME/.ssh/id_ed25519_gliff" ./ tim@100.125.182.76:Work/rattle_sample/sccl-ais-proof/
    ssh -i ~/.ssh/id_ed25519_gliff tim@100.125.182.76 'cd Work/rattle_sample/sccl-ais-proof && PATH=~/Work/rattle_sample/gnubin:~/.local/bin:$PATH bash boot/build-rattle.sh 2>&1 | tail -5'
    ```
    Expected: it builds.

- [ ] **Step 5: Commit** "link: model calls use the native client; ais link curl|native fallback".

- [ ] **Step 6: Surface run** (Tim; the controller builds the image after merge). For every provider Tim uses: `ais link setup` or `pair`, then `ais link verify`, then `ais ask say hi in five words`. Also `ais link status`, which shows `Transport : native`. Then the guard: `ais net get https://api.anthropic.com/v1/models` and the same for api.openai.com, generativelanguage.googleapis.com and openrouter.ai, each giving HTTP 401 or 400 and no HelloRetryRequest error. Once everything passes, a separate PR removes curl.
