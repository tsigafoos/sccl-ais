# AIS: Agent in Shell

**An operating system whose only program is a shell, with a Claude agent living inside it.**

AIS boots from a USB stick straight into `rsh`, a shell written in [Rattle](https://github.com/anthropics/rattle),
running as PID 1. There is no distro, no systemd and no desktop: a Linux LTS kernel, the shell, and a handful of
tools. On first boot a spy-themed wizard sets up the Controller (you), an access code, and an Agent with a codename.
From then on the Agent works for you inside the shell:

```
al@sccl:/# ais ask make me a list of 10 fruits
```

What makes it different:

- **The discretion gate.** Every action the Agent takes goes through one gate in the shell's dispatcher. Looking
  is allowed, changes are journaled and undoable, anything irreversible waits for your y/N, and everything is written
  to a paper trail. The Agent cannot run a command the gate has not seen.
- **A sealed vault.** Settings, Wi-Fi passwords, the API key and the Agent's memory live in a LUKS2 partition that
  your access code unlocks at boot. Three wrong codes power the machine off.
- **Bare metal.** Tested on a Surface Pro 7: Wi-Fi (its own DHCP, DNS and SNTP code in Rattle), Tailscale, and the
  Claude API, all from the stick.
- **Skills.** 28 standard skills the Agent reads on demand, and `ais skills install` for your own.

**Status: compiled with Rattle; 48 modules fully proven never to panic, 3 more partly (JSON: 13 of 17 functions; query: 27 of 32; records: 12 of 13).** The whole shell and AIS (every `src/*.rt`
file) compile with the real Rattle compiler (`boot/build-rattle.sh`) and boot as PID 1, in QEMU and on a Surface
Pro 7. The network and data modules (SNTP, DNS, DHCP, QR, providers, decimal arithmetic, HTTP, SHA-2 with HMAC and HKDF, AES-GCM, ChaCha20-Poly1305, X25519, big-number arithmetic, ECDSA P-256/P-384, RSA PKCS#1 v1.5/PSS, X.509 certificate verification, TLS 1.3 client, TLS 1.2 client, TLS session adapter, console mouse, aisui's PSF fonts, framebuffer drawing, themes and pixel compositor, the login page, first-boot setup's screens and checks, aisui's setup pages, aisui's request set to PID 1, aisui's Terminal emulator, editor buffer, table editor grid, station layout, keys and status text, station instrument manifests, Agent role manifests and their narrowing of the gate, the gate's verdict types, prompt line lexer, table join, table diff, source refs, lineage records, the browser lock file, command, restart and age policy and its memory checks, and the installed base's install plan and disk checks, drift report, snapshot boot entries and session restart policy) are proven never to panic, and 3 more
partly (JSON: 13 of 17 functions; query: 27 of 32; records: 12 of 13); see the proof table below. Rattle's verdict is honest about the rest: "No theorem covers the
executable." The other modules, then a whole-program theorem, are the next piece of work.

**Not shipped yet: an installed Arch base.** AIS is moving from this USB image to an Arch Linux system installed on
the disk (spec `docs/superpowers/specs/2026-12-27-traditional-base-design.md`). Its first part (an installer ISO,
`ais install`, `ais drift`, snapshot boot entries) exists and passes its tests in QEMU only; it has not been installed
on a real machine. Everything else on this page describes the USB image.

What is not Rattle: two small C files, compiled into every rsh: `c/rsh_sys.c` for the system calls Rattle leaves
out on purpose (fork, execve, mount, sockets), and `c/ais_wl.c`, aisui's Wayland client on the installed base (it
parses what the compositor sends: configure, keys, pointer); the verdict lists their 95 imports as axioms; the Linux kernel; and the outside tools the image
carries (wpa_supplicant, tailscaled, cryptsetup). The browser (Chromium, cage, seatd, mesa and their Arch
libraries, in a squashfs on the boot partition) is not Rattle and is not proven. A rustc stand-in build (`boot/build-standin.sh`)
is kept for fast development without the Rattle toolchain.

**How it was built.** The author directed the design and tested every piece on real hardware; much of
the code was written with Claude (Claude Code).

**Providers.** Claude (Anthropic) by default, plus OpenAI, Grok (xAI), Ollama on your own machine, Ollama Cloud,
or any OpenAI-compatible endpoint. Keys are typed on your phone through a one-time QR page and sealed in the vault.

Details of each piece follow. The original rsh notes are below.

---

## rsh: a Rattle shell that boots on Linux

A stock Linux kernel boots straight into `rsh`, a shell written in Rattle, running as PID 1. There's no other init and no other userland. It runs in QEMU and from a UEFI USB stick.

```
rsh: a Rattle shell running as PID 1. Try 'hello', 'help', or 'exit' to power off.
rsh:/# hello
Hello, world! (from Rattle, PID 1)
rsh:/# mem
total 457 MiB, used 32 MiB, free 430 MiB, available 425 MiB
rsh:/# ps
   PID  S    RSS kB  NAME
     1  R      1024  init
rsh:/# exit
[   24.57] reboot: Power down
```

## The installed base (not shipped, tested in QEMU only)

T1 and T2 of the installed-base work (spec `docs/superpowers/specs/2026-12-27-traditional-base-design.md`) give an
Arch Linux system on the disk instead of the USB image:

- `ais install` (from the installer ISO): partitions the disk, LUKS2 + btrfs, installs the packages.
- Snapshots with boot entries (`ais snapboot`, Limine) and `ais drift`, which reports packages and units that differ from what is declared.
- A session: greetd starts niri, which runs `aisui` as a Wayland client (`ais session`, `ais ui`).
- A crash fallback: after aisui crashes 3 times in a minute, a Terminal window (rsh) opens instead; Super+A tries aisui again (`src/session.rt`).
- A lock, and a `rsh` rescue console on tty2 (Ctrl+Alt+F2).

All of this passes its tests in QEMU. It has not been installed on a real machine, and the agent daemon, approvals
(`ais approve`) and the rest of the spec come later (T3 and on). Nothing here is shipped.

Known in T3: when the Agent asks `aisd` to join a Wi-Fi network, the approval shows `wifi-join SSID ***`. The model
chooses both the SSID and the passphrase; the Controller approves by the network's name alone.

## Status

- **Compiled with Rattle:** `boot/build-rattle.sh` builds the whole crate with the real Rattle compiler (needs `const_eval = True`). The binary boots as PID 1 in QEMU and on a Surface Pro 7: wizard, sealed vault, network, clock, QR pairing and `ais ask` (model calls over the native TLS client) all pass.
- **Partly proven:** 48 modules fully proven never to panic, 3 more partly (JSON: 13 of 17 functions; query: 27 of 32; records: 12 of 13) (`boot/proof-status.sh` lists them); the verdict still says no theorem covers the executable.
- **Stand-in:** the same source also builds with rustc (`boot/build-standin.sh`) for fast iteration.

## Commands

| Group | Commands |
|---|---|
| Files | `hello` `echo` `ls [-1 \| -c N \| --json] [dir]` (columns fit the screen) `find [dir] [-name GLOB] [-type f\|d\|l] [--json]` `cd [dir]` `pwd` `mkdir` `touch` `cp` `mv` |
| Changes | `mkdir` `touch` `cp` `mv` `write PATH TEXT` and `edit FILE` (below) are journaled; `plan CMD` dry-runs one, `undo` reverts the last, `undo --list` shows the journal. With the vault set up the journal and backups are in /vault/.undo and survive a reboot (else /tmp/.rsh-undo, until power off); only the last 50 commands are kept, older backups are deleted. The undo store counts as a secret however its path is spelt (`.`, `..`, relative, symlinks): `cat` refuses it (as it does anything but a regular file: a terminal, FIFO or device) and no Agent action may name it. The Agent's `undo` is refused when the newest entry touches a secret, and its `undo --list` when any entry does. The Agent undoes only changes it made itself since its shell started (each entry has its own id, so the same command typed later by the Controller is not the Agent's). A file is never replaced in place: the old one is kept for `undo`, the new one is written whole to a temp file beside it (`NAME.PID.rsh-tmp`) and synced, the entry is journaled, and only then is it renamed over the target. So a change stopped at any step (a closed window, a power cut) leaves the old file or the new one, whole, and the next change, or the next boot, removes the temp file and corrects the journal. Host tests stop `cp`, `write` and `mv` (also between file systems) between those steps; a real power cut was not tested. `cp` over an existing file keeps that file's mode, `mv` between file systems takes regular files only, and `undo` of a `mv` whose old name is in use again keeps that newer file beside it (`NAME.kept`, `NAME.kept-2`, ..), says so, and goes on. `cat` takes one file and no options. All shells (PID 1, aisui, Terminal windows) share the journal: one takes a lock for a whole change or undo, and another that can't get it in 2 s says so and changes nothing (a long `cp` holds it). Journaled paths must be absolute with no `..`, and backups must be numbered files in the store, or the line is skipped |
| System | `uptime` `mem` `ps [-a] [--json]` `health [--json]` (read from /proc and statfs) `kill [-9] PID` |
| Screen | `ui [off]` starts aisui, the station in pixels (below); `ais theme [NAME]` |
| For agents | `schema [CMD]`: each builtin's usage, output shape and effects as JSON |
| Memory | `remember KEY VALUE..`, `recall [KEY] [--json]`, `forget KEY` (kept in /vault/memory.conf once the vault is set up, else in /tmp until power off; the file is read again under a lock for each command, so every running shell sees the same notes, and notes that can't be read are never written over) |
| History | `why [PATH] [--json]`: which rsh command created or changed a path, and when (UTC) |
| Triggers | `watch mem\|load\|disk PATH > N[%] -> CMD..`, `watch file PATH -> CMD..`, `watch --list`, `watch --stop N` (checks every 2 s on its own thread; fires when the condition turns true) |
| Shell | `help`, `exit` (powers off as PID 1), `reboot`, `poweroff` (PID 1; a Terminal window asks PID 1) |
| Other words | run a program from /bin, /sbin, /usr/bin, /usr/sbin; `$?`-style status shows in the prompt |

`next/main.rt` is a fuller version, parked: quotes, pipes, `<` `>` `>>`, `cat` `rm` `rmdir` `uname` `history` `reboot`. It also passed the QEMU test.

## What Rattle proves, and what it doesn't

<!-- proof-status:start -->
| Part | Status |
|---|---|
| `src/decimal.rt`: Exact decimal numbers | **Proven never to panic**: all 16 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh decimal`. |
| `src/dhcp.rt`: DHCP (RFC 2131), client side | **Proven never to panic**: all 9 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh dhcp`. |
| `src/dns.rt`: DNS (RFC 1035) stub resolver | **Proven never to panic**: all 4 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh dns`. |
| `src/http.rt`: HTTP/1.1 client bytes | **Proven never to panic**: all 13 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh http`. |
| `src/json.rt`: JSON for the Intelligence Link | **Proven memory safe; 13 of 17 functions proven never to panic.** Every index is in bounds and nothing overflows; the other 4 have no no-panic contract yet. Check it: `boot/prove.sh json`. |
| `src/editor.rt`: Full-screen editor: text buffer, cursor, scroll, selection, word wrap, find and key decoding | **Proven never to panic**: all 53 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh editor`. |
| `src/grid.rt`: Table editor for `edit FILE.csv`: cells, cursor, scroll, row and column insert/delete, rename, render | **Proven never to panic**: all 23 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh grid` (it brings `editor.rt` for the key type). |
| `src/station.rt`: The station's layout, keys (a Terminal window's too), scrollback and status text | **Proven never to panic**: all 63 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh station` (it brings `editor.rt` for the key type, `tile.rt` for the tiling and `instrument.rt` for instrument names). |
| `src/tile.rt`: The tiling: a tree of rows and columns with shares; split, close, resize, swap, neighbours, borders and its text form | **Proven never to panic**: all 41 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh tile`. |
| `src/instrument.rt`: Instruments | **Proven never to panic**: all 9 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh instrument`. |
| `src/role.rt`: Agent roles | **Proven never to panic**: all 27 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh role verdict`. |
| `src/verdict.rt`: The gate's verdicts (`Class`, `Disposition`) | **Proven never to panic**: its one function is `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh verdict`. |
| `src/join.rt`: `ais join` | **Proven never to panic**: all 10 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh join`. |
| `src/sources.rt`: `ais sources` names, `NAME@rev` and index lines | **Proven never to panic**: all 17 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh sources`. |
| `src/lineage.rt`: `ais trace` lineage records, lookups and receipt lines | **Proven never to panic**: all 20 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh lineage`. |
| `src/diff.rt`: `ais diff` | **Proven never to panic**: all 5 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh diff decimal join`. |
| `src/lex.rt`: Prompt line lexer: quoted words, `|` and `#` comments, pipe stages | **Proven never to panic**: all 4 functions are `#[never_panics]`, so nothing overflows or panics on any input line. Check it: `boot/prove.sh lex`. |
| `src/mouse.rt`: Console mouse: evdev events to pointer, selection, paste and wheel | **Proven never to panic**: all 14 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh mouse`. |
| `src/psf.rt`: PSF2 bitmap fonts (aisui's Terminus) | **Proven never to panic**: all 7 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh psf`. |
| `src/fb.rt`: aisui's back buffer: fills, glyphs, lines, pointer, damage, all clipped | **Proven never to panic**: all 25 functions are `#[never_panics]`, so every pixel write is in bounds and nothing overflows. Check it: `boot/prove.sh fb`. |
| `src/theme.rt`: aisui's colours: built-in themes, theme.conf and its contrast rule | **Proven never to panic**: all 8 functions are `#[never_panics]` (with the boot partition's theme name). Check it: `boot/prove.sh theme`. |
| `src/ui.rt`: aisui's compositor: the station's panels as pixels, whole or by changed rows; Terminal windows' cells in colour | **Proven never to panic**: all 24 functions are `#[never_panics]`. Check it: `boot/prove.sh ui` (it brings station, editor, instrument, fb, psf, theme and vt). |
| `src/login.rt`: the login page: the access-code field, PID 1's messages to the drawing process, the picture | **Proven never to panic**: all 16 functions are `#[never_panics]`. Check it: `boot/prove.sh login` (it brings ui and what ui uses). |
| `src/setup.rt`: first-boot setup's screens and fields and every answer's check, shared by the text wizard and aisui's setup pages | **Proven never to panic**: all 19 functions are `#[never_panics]`. Check it: `boot/prove.sh setup` (it brings provider). |
| `src/setup_ui.rt`: aisui's setup pages: Guided and Form, keys, PID 1's messages to the drawing process (secrets as dots), the picture | **Proven never to panic**: all 32 functions are `#[never_panics]`. Check it: `boot/prove.sh setup_ui` (it brings setup, editor, ui and what ui uses). |
| `src/req.rt`: what a Terminal window may ask PID 1 (reboot, power off, network up/down, Tailscale up) | **Proven never to panic**: all 9 functions are `#[never_panics]`. Check it: `boot/prove.sh req`. |
| `src/install.rt`: the installed base's `ais install` plan (not shipped): disk checks, serial confirmation, the steps | **Proven never to panic**: all 26 functions are `#[never_panics]`. Check it: `boot/prove.sh install`. |
| `src/drift.rt`: `ais drift` on the installed base (not shipped): declared packages and units against the system | **Proven never to panic**: all 6 functions are `#[never_panics]`. Check it: `boot/prove.sh drift`. |
| `src/snapboot.rt`: Limine boot entries for snapper snapshots on the installed base (not shipped) | **Proven never to panic**: all 11 functions are `#[never_panics]`. Check it: `boot/prove.sh snapboot`. |
| `src/session.rt`: the installed base's session restart and crash-fallback policy, the base command list and the console check for `Approve?` (not shipped) | **Proven never to panic**: all 3 functions are `#[never_panics]`. Check it: `boot/prove.sh session`. |
| `src/vt.rt`: aisui's Terminal emulator (an xterm subset): bytes in, a screen of cells, scrollback and fixed replies out | **Proven never to panic**: all 52 functions are `#[never_panics]`. Check it: `boot/prove.sh vt`. |
| `src/p256.rt`: ECDSA signature verification on P-256 and P-384 (FIPS 186-5) | **Proven never to panic**: all 14 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh p256 bignum`. Tested against Wycheproof (988 cases) and Python-made signatures. Variable time: verifies public values only. |
| `src/provider.rt`: Intelligence providers | **Proven never to panic**: all 12 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh provider`. |
| `src/qr.rt`: QR codes (ISO/IEC 18004) | **Proven never to panic**: all 28 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh qr`. |
| `src/records.rt`: Records | **Proven memory safe; 12 of 13 functions proven never to panic.** Every index is in bounds and nothing overflows; the other 1 has no no-panic contract yet. Check it: `boot/prove.sh records json`. |
| `src/query.rt`: `ais query` | **Proven memory safe; 27 of 32 functions proven never to panic.** Every index is in bounds and nothing overflows; the other 5 have no no-panic contract yet. Check it: `boot/prove.sh query decimal`. |
| `src/rsa.rt`: RSA signature verification | **Proven never to panic**: all 9 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh rsa bignum sha2`. Tested against Wycheproof (1434 cases) and Python-made signatures. Variable time: verifies public values only. |
| `src/sha2.rt`: SHA-256, SHA-384 and SHA-512 (FIPS 180-4), plus HMAC (RFC 2104) and HKDF (RFC 5869) over SHA-256 and SHA-384 | **Proven never to panic**: all 21 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Tested against the RFC 4231 and RFC 5869 vectors. Check it: `boot/prove.sh sha2`. |
| `src/aesgcm.rt`: AES-128 and AES-256 in GCM mode (NIST SP 800-38D) | **Proven never to panic**: all 20 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Tested against FIPS-197 and the McGrew-Viega GCM vectors. Check it: `boot/prove.sh aesgcm`. |
| `src/bignum.rt`: Modular big-number arithmetic for signature verification | **Proven never to panic**: all 23 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh bignum`. Tested against Python's `pow`. Variable time: used only on public values. |
| `src/chacha.rt`: ChaCha20-Poly1305 AEAD (RFC 8439) | **Proven never to panic**: all 12 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Tested against the RFC 8439 vectors. Check it: `boot/prove.sh chacha`. |
| `src/x25519.rt`: X25519 Diffie-Hellman (RFC 7748) | **Proven never to panic**: all 13 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Tested against the RFC 7748 vectors. Check it: `boot/prove.sh x25519`. |
| `src/sntp.rt`: SNTP (RFC 4330) | **Proven never to panic**: all 3 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh sntp`. |
| `src/tls13.rt`: TLS 1.3 client (RFC 8446) | **Proven never to panic**: all 67 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh tls13 x509 p256 rsa bignum sha2 aesgcm chacha x25519`. Tested against the RFC 8448 trace, a synthetic server, live OpenSSL (all three suites, EC and RSA certificates) and a recorded trace. |
| `src/tls12.rt`: TLS 1.2 client (RFC 5246, ECDHE with AES-GCM or ChaCha20-Poly1305, extended master secret required) | **Proven never to panic**: all 41 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh tls tls12 tls13 x509 p256 rsa bignum sha2 aesgcm chacha x25519`. Tested against PRF vectors, a synthetic server (every refusal with its alert), live OpenSSL (all six suites) and a recorded trace. |
| `src/tls.rt`: TLS session adapter between `net.rt` and `tls13.rt`/`tls12.rt` | **Proven never to panic**: all 10 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh tls tls12 tls13 x509 p256 rsa bignum sha2 aesgcm chacha x25519`. Recorded TLS 1.3 session replayed through it; picks TLS 1.3 or 1.2 from the ServerHello; clock floor, host and randomness checks; a streaming mode for mail (several writes on one session). |
| `src/x509.rt`: X.509 certificate parsing and TLS chain verification (RFC 5280) | **Proven never to panic**: all 35 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh x509 p256 rsa bignum sha2`. Tested against Python `cryptography`'s verifier on a generated PKI and on the real chains of the four providers. No revocation checking. |
| `src/mime.rt`: Mail messages (RFC 5322 + MIME) | **Proven never to panic**: all 29 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh mime`. |
| `src/imap.rt`: IMAP4rev1 client bytes (RFC 3501) | **Proven never to panic**: all 8 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh imap`. |
| `src/smtp.rt`: SMTP client bytes (RFC 5321) and the outgoing message (RFC 5322, MIME) | **Proven never to panic**: all 15 functions are `#[never_panics]`, so every index is in bounds and nothing overflows. Check it: `boot/prove.sh smtp`. |
| `src/browser.rt`: the browser's lock file, `ais browser` commands, restart policy and status text | **Proven never to panic**: all 31 functions are `#[never_panics]` (the lock, its age warning, Chromium's flags and scale, the log's tail, the renderer line, the memory and vault-space checks), so every index is in bounds and nothing overflows. Check it: `boot/prove.sh browser`. |
| Other `src/*.rt` (35 modules): the shell, AIS, network, vault, the browser supervisor and jail (`browser_io.rt`) | **Compiled by Rattle, not yet proven.** The verdict says no theorem covers the executable. |
| `src/sys.rt`: 95 C imports | **Axioms.** The verdict prints them as assumptions. |
| `c/rsh_sys.c`: fork, execve, wait4, mount, sockets, clock, reboot, evdev, console selection, framebuffer mapping, VT ioctls, pseudo-terminals, the request channel's socket pair and descriptor passing | **Trusted, not proved.** Rattle's logic models one process running one program, so fork, execve and wait4 are left out on purpose (`logic/linux/calls/src/Calls.antt`), and std has no `Command`. |
| `c/ais_wl.c`: aisui's Wayland client (raw wire protocol, no libwayland): it parses the compositor's messages (configure, keys, pointer, globals), so a compositor bug or a hostile compositor reaches C here; event sizes and strings are bounds-checked | **Trusted, not proved.** Compiled into every rsh; used only under a Wayland compositor (the installed base's niri). Host tests: `tests/wl/run.sh` (a fake compositor). |
| Kernel, wpa_supplicant, tailscaled, cryptsetup | Outside Rattle. |
| Browser bundle: Chromium, seatd, cage (wlroots), mesa and the other Arch packages in `boot/browser/packages-m2.lock` (M1's test bundle with foot: `packages-m1.lock`) | Outside Rattle, not proven. Chromium also runs its own sandbox (user namespaces, seccomp-BPF). Jailed on tty3 (`rsh_jail_spawn`): own mount, PID, IPC and UTS namespaces (network shared); the squashfs as `/` by pivot_root; `nodev` `/dev` with only the device nodes PID 1 binds in; `/sys` = read-only `devices`, `class` and `dev` only; no_new_privs for all. cage and Chromium (or foot) run as uid 1100, in cgroup `browser` (2 GiB memory, 512 tasks). seatd runs as root with only `CAP_SYS_TTY_CONFIG` and `CAP_CHOWN` and a pid-only `/proc`. Checked in QEMU, not on the Surface. |
<!-- proof-status:end -->

Wycheproof test vectors: C2SP/wycheproof, Apache-2.0.

AES is a port of BearSSL's constant-time `aes_ct` (MIT, Thomas Pornin).

No module's results are specified yet: "never panics" is the whole claim. `boot/proof-status.sh` regenerates the rows above. The crypto modules (SHA-2, HMAC, HKDF, AES-GCM, ChaCha20-Poly1305, X25519) avoid secret-dependent branches and table lookups, but they are not side-channel audited, and correctness is tested against published vectors, not proven. `bignum.rt`, `p256.rt`, `rsa.rt` and `x509.rt` are variable time and handle only public values.

Next steps up the proof ladder: mark the parser and /proc readers `#[never_panics]` (no crash on any input), then `#[total]` for the parser, then a spec for `lex` and `parse` (for example, words round-trip).

## Layout

```
BUILD.bazel             rattle_binary rsh + cc_library for the C
src/main.rt             the shell (Rust dialect)
src/sys.rt              the 95 C imports, as axioms
src/login.rt            the login page: the code field, the messages, the picture (proven)
src/login_io.rt         PID 1's side of the login page; the drawing process it shares with setup
src/setup.rt            first-boot setup's screens, fields and checks, shared by both wizards (proven)
src/setup_ui.rt         aisui's setup pages: Guided and Form, the messages, the picture (proven)
src/setup_io.rt         PID 1's side of aisui's setup pages
src/req.rt              the closed set of requests a Terminal window sends PID 1 (proven)
src/vt.rt               aisui's Terminal emulator (proven)
src/files.rt            lock between shells, regular-file reads
src/notes.rt            remember's notes
src/records.rt          JSON/JSONL records to a table (partly proven)
src/browser.rt          the browser's lock file, commands, restart policy, status (proven)
src/browser_io.rt       PID 1's browser supervisor: install, squashfs mount, jail, seatd and cage on tty3
c/rsh_sys.c             raw syscalls: run a program, PID 1 setup, reap, power off
c/ais_wl.c              aisui's Wayland client (raw wire protocol)
next/main.rt            fuller shell, parked
boot/build-initramfs.sh rsh as /init in a cpio.gz [--busybox] [--modules KVER]
boot/run-qemu.sh        boot kernel + initramfs on this terminal
boot/make-usb-image.sh  one UEFI file (kernel + initramfs + cmdline) on a 1 GiB FAT partition [--browser SQFS]
boot/build-browser.sh   the browser bundle: pinned Arch packages to a squashfs (--m2 Chromium, --m1 test), or relock them
boot/run-qemu-uefi.sh   boot that image in QEMU with OVMF, like a real PC
boot/build-standin.sh   build rsh with rustc instead of Rattle, to test now
boot/build-rattle.sh    build rsh with the real Rattle compiler (on the Rattle build box)
boot/prove.sh MODULE    prove one pure module (e.g. sntp) with the real Rattle compiler
boot/proof-status.sh    prove every #[never_panics] module and regenerate the README proof table
standin/                the tested stand-in build: initramfs + USB image (not Rattle-compiled)
```

## As PID 1

- `rsh_init` mounts /proc, /sys, /dev (devtmpfs) and /tmp (tmpfs), then makes the console its controlling terminal, so Ctrl-C kills the running child and the kernel shields PID 1 itself.
- `exit` powers off, since PID 1 exiting panics the kernel. Ctrl-D only prints a hint.
- Orphans are reaped at each prompt.
- Children get a fixed environment: `PATH=/bin:/sbin:/usr/bin:/usr/sbin`, `HOME=/root`, `TERM=linux`.

## Build and boot (on an x86-64 Linux box with Rattle built)

```sh
sudo apt install qemu-system-x86 cpio ovmf systemd-ukify systemd-boot-efi gdisk mtools dosfstools busybox-static

# 1. Build with the real Rattle compiler (writes out/rsh-rattle)
boot/build-rattle.sh

# 2. Kernel: Ubuntu's own works. It's root-only, so copy it.
sudo cp /boot/vmlinuz-$(uname -r) out/vmlinuz && sudo chown $USER out/vmlinuz

# 3. QEMU on this terminal
boot/build-initramfs.sh out/rsh-rattle out/initramfs.cpio.gz --net-tools
boot/run-qemu.sh out/vmlinuz out/initramfs.cpio.gz           # Ctrl-A X quits
```

Add `--busybox` to get grep, vi and the rest as programs to run. Leave it out for an all-Rattle userland.

To test today without Rattle, use `boot/build-standin.sh` in step 1, or boot `standin/rsh-usb-standin.img` directly with `boot/run-qemu-uefi.sh`.

With Rattle bootstrapped on an x86-64 build box, `boot/build-rattle.sh` builds the real binary (out/rsh-rattle). It boots as PID 1 and passes the same QEMU steps as the stand-in: wizard, sealed vault, network, clock, QR pairing and `ais ask`. It compiles but is not yet proven.

## AIS kernel

`boot/build-kernel.sh` (on the build box) builds a pinned LTS kernel (6.18 series) from kernel.org, checksum-verified,
x86_64_defconfig + `boot/kernel/ais.config` with every driver AIS needs built in: keyboard, USB storage,
NVMe/SATA/virtio, ext4/vfat, framebuffer + TER16x32, dm-crypt, wired NICs. No modules, so build the initramfs
without `--modules` and pass `out/kernel/vmlinuz-ais` to make-usb-image.sh.

## Sealed vault

First boot screen 04b offers to seal the vault with the access code: LUKS2 (aes-xts, argon2id) via
`cryptsetup`, optionally growing the AIS-VAULT partition to the end of the device first. Build the initramfs with
`--vault-tools` so the image carries `cryptsetup`, `mke2fs` and `sgdisk` (taken from the build host; on Arch:
`pacman -S cryptsetup e2fsprogs gptfdisk`). Without them, 04b is skipped and the vault stays plain.
At boot one prompt both unlocks the vault and logs in; three wrong codes power off. `ais reset` re-keys the vault
when the code changes. There is no recovery: a forgotten code means a lost vault. Spec:
docs/specs/2026-12-20-ais-sealed-vault-design.md.

## Network

`ais net` shows interfaces, address, route and DNS. `ais net up [IF]` gets a DHCP lease; `ais net down` takes every hardware interface down; `ais net scan` and
`ais net join` (numbered pick list, password typed hidden) do Wi-Fi; `ais net forget NAME`; `ais net resolve HOST`; `ais net get URL` (an http:// or https:// GET, native TLS 1.3 or 1.2, roots from `/etc/ais/roots.der`). TLS 1.2 uses X25519 key exchange only and requires the extended master secret, so TLS 1.2 servers without them are refused.
After every lease the clock is set by SNTP (time.cloudflare.com, time.google.com, pool.ntp.org, then the
gateway); `ais net time` does it by hand. Machines whose hardware clock the kernel can't read (Surface Pro 7)
would otherwise boot in 1970, and TLS (the Claude link) would refuse every certificate.
DHCP and DNS are AIS's own code (src/dhcp.rt, src/dns.rt); Wi-Fi login is wpa_supplicant. Saved Wi-Fi networks
live in `/vault/net/wifi.conf`, so they are sealed with the vault. At boot AIS leases on a wired link with a cable
in, else joins a saved Wi-Fi network. Build the image with `--net-tools` (wpa_supplicant) and the machine's Wi-Fi
firmware, e.g. for a Surface Pro 7 (Intel AX201):

```sh
boot/build-initramfs.sh out/rsh-standin out/net.cpio.gz --vault-tools --net-tools \
  --firmware /usr/lib/firmware/iwlwifi-Qu-c0-hr-b0-77.ucode.zst \
  --firmware /usr/lib/firmware/regulatory.db --firmware /usr/lib/firmware/regulatory.db.p7s
```

Tailscale: build with `--tailscale` (ships the host's tailscaled/tailscale and CA bundle). `ais net tailscale up`
prints a login link and QR code; approve it from a signed-in device. The machine key lives in `/vault/tailscale`
(sealed with the vault), so later boots reconnect on their own (after the login page, in the background: aisui
does not wait for it). `ais net tailscale` shows status; also `ip`,
`ping HOST`, `down`, `logout`. AIS keeps its own DNS (`--accept-dns=false`) and has no firewall (`--netfilter-mode=off`).

QEMU gets a virtio NIC on user networking (`QEMU_NIC` overrides). Spec: docs/specs/2026-12-21-ais-network-design.md.

## Mail

Email over AIS's own TLS client (`src/mailnet.rt`): IMAP on port 993 (implicit TLS) to read, SMTP on port 587
with STARTTLS to send. There is no plaintext login: a server that does not offer STARTTLS is refused, and so is
one that sends anything between its STARTTLS answer and the TLS handshake. Certificates are checked as for
`ais net get` (`/etc/ais/roots.der`, host name, clock floor).

- `ais mail setup` asks for the server and your address at the console, then the password on the phone page
  (QR code, like `ais secret add`; `--tailscale` serves it on the tailnet). The password is sealed in the vault
  as secret `mail` and never shown; then a test login says `mail: logged in to HOST as USER; INBOX has N messages`.
  The settings are `mail_host`, `mail_user`, `mail_imap_port` (993) and `mail_smtp_port` (587) in ais.conf.
- `ais mail` lists the newest 20 messages in INBOX, newest first: `N  DATE  FROM  SUBJECT`. N is the message's
  sequence number; it changes when the mailbox does. INBOX is opened read-only (EXAMINE, BODY.PEEK), so reading
  never marks a message seen.
- `ais mail read N` shows From, To, Date and Subject, the text (the text/plain part, else the HTML with its tags
  removed), wrapped to the screen, then `attachments:` lines `K  NAME  SIZE  TYPE`. A message over 16 MiB is refused.
  Only the first 256 KiB of the text is shown, with a line saying how much more there is.
- `ais mail save N K [PATH] [--replace]` writes attachment K like `write` (journaled: `undo` reverts it), never onto
  a secret path.
- `ais mail send TO` asks `Subject:`, opens the editor for the body (^S done, ^Q cancels, asking first once something is typed; an empty body is not
  sent), shows the message and asks `Send? (yes/no)`. It goes out as plain UTF-8 text (quoted-printable), and a
  line goes to receipts.log (recipient, Message-ID, size, sha256; never the body). `--subject TEXT --body TEXT`
  gives both without asking (everything after `--body` is the body; `--subject` or `--body` twice is an error);
  that is how the Agent sends, after Control approves the command, which shows To, Subject and Body on lines of
  their own. Such a line is not kept in `/vault/history`.

For the Agent: `ais mail` and `ais mail read N` are reads, and what they print reaches the model between
`[untrusted email follows NONCE]` and `[end of untrusted email NONCE]` (a fresh random NONCE each time; the output
is clipped inside them, and in a mail that looks like a marker every bracket becomes a parenthesis);
`ais mail save` is classed like `write`;
`ais mail send` is irreversible (Control approves); `ais mail setup` is refused. The station's Terminal refuses
`ais mail setup` and an `ais mail send` without `--body`; `ais mail send TO --subject TEXT --body TEXT` runs there. The papertrail keeps `ais mail send TO` without the subject or body, also
inside another command (`ais discretion ais mail send ..`).
Message text from the server is untrusted: control characters, and zero-width and bidi format characters, show as
`?`. A server's answer is held to limits (64 KiB lines, 17 MiB a response, 1,000 untagged responses a command,
100 lines and 64 KiB an SMTP reply); past one the command fails with `server sent too much`. The list fetches at
most 8 KiB of each message's headers, and a message the server gives nothing for shows as `(unreadable)`.
A password with 8-bit or control characters is sent as an IMAP literal: `{n+}` when the server lists LITERAL+,
else `{n}`, waiting for the server's `+` before the rest.

The parsers are proven never to panic (`mime.rt`, `imap.rt`, `smtp.rt`, table above) and tested on the host,
the protocol steps against scripted servers (`tests/mailnet_test.rs`). `AIS_MAIL_PROBE=1 bash tests/run.sh mailnet`
checks a real server from the build host without logging in: TLS handshake and CAPABILITY on 993, EHLO and
STARTTLS on 587 (mail.2gooddogs.com). **Not yet run on hardware:** no login, read or send has been tried from
the booted image.

## Intelligence Link (Claude, OpenAI, Grok, Ollama, custom)

The Agent thinks with a model from one of six providers: Anthropic (Claude, the default), OpenAI, xAI (Grok), Ollama on
your own machine (no key; e.g. over Tailscale), Ollama Cloud, or Custom: any OpenAI-compatible server (LM Studio,
llama.cpp, vLLM, OpenRouter). Anthropic speaks the Messages API; the rest speak chat/completions.

**Pair from your phone (no typing):** `ais link pair` shows a QR code. Scan it, pick the provider and paste the key on
the one-time page AIS serves itself; the key goes straight into the sealed vault, then you pick the model from the
provider's live list on the stick. The page lives at a random path, works once, closes after 5 minutes or 5 wrong
requests, and is plain HTTP on your local network: `ais link pair --tailscale` serves it on the tailnet (encrypted).

**Or a file:** the stick's boot partition ships a blank `ais-key.txt` with one line per provider
(`ANTHROPIC_API_KEY=` ...). Fill one in on any computer and boot; AIS seals the key in the vault and erases the file.
Any small `.txt` holding a bare key with a known prefix (sk-ant-, sk-, xai-) works too. For development,
`~/Documents/ais-key.txt` on the build machine is put on the image by `boot/run-qemu-uefi.sh` and `boot/write-stick.sh`.

Keys live only in the vault, one file per provider (`/vault/intel/PROVIDER.key`, 0600), never in `ais.conf` or the
image. `ais link` (status), `ais link setup` (at the keyboard), `ais link model` (pick again from the live list),
`ais link verify` (lists the provider's models, no tokens spent), `ais link import`, `ais link forget [PROVIDER]`.
The link counts as verified once the provider answers on it: a model list that has the chosen model (`ais link model`,
`ais link verify`) or an Agent's turn. A new provider, endpoint, key or model clears that, and so does a failed `ais link
verify`; `ais status` then says "(not verified)".

A claude.ai, ChatGPT or Grok chat subscription is not an API key, and those providers don't allow other apps to use
one. Anthropic's Max, Ultra and Team plans include monthly API credits you can claim in a Console account.

`ais ask WHAT YOU NEED` hands the request to the Agent. It has one tool, `act`: each command it proposes is shown with
its reason and goes through the same discretion gate as `ais act` (PROCEED runs, ESCALATE asks you y/N, the rest are
refused), and lands in the papertrail as `agent`. Output it reads goes back to the model, capped at 16 KB per action;
25 rounds of actions at most per request.

Model calls use the native client, written in Rattle: plain `http://` (Ollama on your network) and `https://`
(TLS 1.3 and 1.2, `src/tls.rt`) alike, so the key stays in memory. A native call can't be stopped with Ctrl-C; it gives
up after 600 s. Use an IP address or a full host name for http:// endpoints. An https:// endpoint must be a host name, not an IP address. Cloud providers need https://.

Requests
use `anthropic-version: 2026-10-21`, prompt caching on the system prompt and tool, and server-side fallback when a
model declines (Opus, Sonnet). The machine's clock must be right for TLS. Spec:
docs/specs/2026-12-21-ais-intelligence-link-design.md.

## Skills (Field Training)

28 standard-issue skills (`src/skills.rt`) are written to `/vault/skills/<name>/SKILL.md` at first boot; an existing
vault gets them with `ais skills --restock` (edited ones are left alone). Every `ais ask` briefing lists each skill's
one-line description; the Agent reads the full SKILL.md with `cat` when a job matches. Skills grant no power: their
steps still pass the discretion gate. Outside skills (same SKILL.md format as Claude's Agent Skills):
`ais skills install PATH`, or put folders under `skills/` on the stick's boot partition and run
`ais skills install --stick`. `ais skills remove NAME`. Installing and removing are Control's (the Agent is refused).
Catalog: docs/specs/2026-12-21-ais-skills-catalog.md.

## Bootable USB

Easiest: `boot/write-stick.sh [--fresh] [out/ais.img]` lists only USB disks, makes you type the device back,
unmounts, writes, syncs and checks the partitions. `--fresh` gives the stick an empty vault (wizard on first boot).

```sh
boot/build-initramfs.sh bazel-bin/shell/rsh out/usb.cpio.gz --modules $(uname -r)
boot/make-usb-image.sh out/vmlinuz out/usb.cpio.gz out/rsh-usb.img
boot/run-qemu-uefi.sh out/rsh-usb.img            # check it in a window first
```

`--modules` ships the keyboard drivers that Ubuntu builds as modules: `xhci-pci` (USB 3 ports), `usbhid` and `hid-generic` (USB keyboards), and `i2c-hid` (many laptops' built-in keyboards, if installed). `rsh_init` loads them at boot. The version must match the kernel you pass. Without `xhci-pci`, no USB keyboard works, not even QEMU's.

Writing the stick wipes it, so do this by hand and check the device name twice:

```sh
lsblk -o NAME,SIZE,MODEL,TRAN        # find the USB stick, e.g. sdX with TRAN=usb
sudo dd if=out/rsh-usb.img of=/dev/sdX bs=4M conv=fsync status=progress
```

On the target PC, turn off Secure Boot (the image isn't signed) and pick the USB stick in the boot menu. rsh talks on the screen. Kernel messages also go to the serial port.

## Prompt keys

Up/Down walk the command history (kept in `/vault/history`, 500 lines, across boots). Left/Right, Home/End,
Backspace/Delete, Ctrl-A/E (line start/end), Ctrl-U (clear to start), Ctrl-C (drop the line), Ctrl-D (end), Ctrl-L (draw the prompt and line again).
Access codes are read by their own prompts and never enter the history.

## Quoting

Words at the prompt can be quoted: `'a b'` and `"a b"` each make one word, with no escapes and no expansion, and
quoting can start mid-word (`a"b c"d` is `ab cd`). `''` is an empty word, `#` at the start of a word begins a
comment, and `|` outside quotes is a pipe (see Pipes). `<` and `>` are ordinary characters: there is no
redirection. Quotes, `#` and `|` are taken literally in `ais ask` / `ais act` prompts. This is `src/lex.rt`, proven never to panic.

## Pipes

`|` joins `ais inspect`, `ais transform`, `ais query`, `ais join` and `ais diff`, and nothing else, in-process (no fork):

    ais query suppliers.csv --where 'on_hand > 10' | ais query --select sku,on_hand | ais inspect

Only `ais query` feeds a pipe (inspect, transform, join and diff print their results): every stage but the last is a
query, and it always sends CSV. `--format csv` is put in, and any other `--format`, or `--json`, on a feeding
query is refused. The last stage keeps its own format, and only it may take `--out`. Each stage's output is
captured (at most 64 MiB) and becomes the next stage's `--stdin`. A later stage with no FILE gets `--stdin` put
in, and a later stage that names a FILE is refused. `ais diff` is the exception: its pipe slot is NEW, the FILE after OLD, so `ais diff old.csv --key k` gets `--stdin` after `old.csv`. Later stages name their source after the pipe's first FILE,
so a `transform --out` receipt says `from=pipe:suppliers.csv`; its source sha256 is that of the CSV the
previous stage sent, not of suppliers.csv. A later stage always reads that CSV as comma-delimited: no format
detection, no delimiter guessing, and `--input` other than `csv` is refused. Any other command in a pipe, a program included, gives
`pipes join ais data commands only`. The first stage that fails stops the chain: what it printed is shown, then `stage 2 (ais query): ...`.
`--stdin` outside a pipe gives `--stdin needs a pipe`. Query counts and notes go to stderr after the output,
never into the next stage. Private columns stay withheld: the first query sends `(withheld)`, so the real values
never enter the pipe. The Agent pipes the same way, with `|` as its own word (`ais act A | B`): each stage is
classed on its own, and the strictest disposition wins. The split and checks are `stages` in `src/lex.rt`, proven never to panic.

## Mouse

A touchpad, USB mouse or wireless dongle works at the prompt (the touchpad is tested on the Surface; USB mouse
and dongle support is there but not yet tested on the device): the kernel draws the pointer, left-drag selects text
on the screen, and a right or middle click (or a two-finger click on a touchpad) pastes it into the line. A pasted text with several lines runs each line,
as on any Linux console. rsh reads the pointer devices (evdev) and tells the console where (`TIOCLINUX`, as gpm
does). The mouse works only while rsh waits at the prompt, not while a program runs; what it sends meanwhile is thrown
away. A mouse plugged in later is found within about 2 s at the prompt. No wheel scrollback at the prompt (Linux has none on the console); in aisui the wheel scrolls the Agent panel and Terminal windows.
On a touchpad, two fingers moving up or down turn the wheel (a notch per sixteenth of the pad's height; fingers
down scroll forward, as a wheel turned toward you); one finger still moves the pointer.

Ctrl+Shift+V pastes; selecting copies (Ctrl+Shift+C also works). Plain Ctrl+C is unchanged: it drops the line at
the prompt and interrupts a running command. rsh binds the two keys in the console keymap at start; while a program
runs, they send it `ESC[27;6;99~` and `ESC[27;6;118~` (not ^C). The binding applies to all consoles until reboot, and
Ctrl+Shift+V at an `ais` or wizard line prompt types that escape text, so use it at the shell prompt.

## Editor

`edit FILE` opens a full-screen, nano-style editor on the console; a missing FILE starts empty and is created on save.
A FILE ending `.csv` (any case) opens in the table editor below; `edit --text FILE.csv` opens it as text.

| Key | Does |
|---|---|
| Arrows, Home/End, PgUp/PgDn | move (Up/Down keep the column) |
| Enter, Backspace, Delete, Tab | edit (Tab stores `\t`, shown to the next multiple of 4) |
| Ctrl+S | save: like `write`, journaled, so `undo` at the prompt brings the old file back (or removes a new one) |
| Ctrl+Q | quit; with unsaved changes it asks "Save changes? (y/n/Esc)" |
| Ctrl+F | find: type the text and Enter; the search wraps once |
| Alt+W | word wrap on or off (the title or status line shows `[wrap]`) |
| Mouse | click moves the cursor, drag selects (the console's highlight), right or middle click or Ctrl+Shift+V pastes |

With word wrap on, long lines go on in the next row at a space, and a word longer than a row is cut. Up, Down, Home,
End, PgUp, PgDn and the mouse work on the rows as seen, and a new size wraps again; the file is never changed. It is off at first.
Alt+W in the station's Nano is remembered in /vault/station.conf, and `edit` starts with that setting; in `edit` Alt+W
is for that session only.

Limits: regular text files up to 1 MiB, UTF-8 without NUL bytes; anything else (devices, FIFOs) is refused.
A save keeps the file's mode, and through a symlink it changes the target and leaves the link. No syntax colours, no undo
inside the editor (each save is one `undo` step at the prompt), and typing over a selection does not replace it.
Line endings stay as they were: CRLF files keep their `\r`; new lines get `\n`. A file without a final newline
is saved without one, and a new file is saved without a final newline unless you end it with Enter.
A save is atomic: the text goes to FILE.rsh-tmp beside FILE, is synced to disk and renamed over FILE, so a crash or a
full disk leaves the old file whole. The vault's secrets are refused,
as by `cat`. The Agent cannot use it (`ais act edit` is refused: it cannot type); it uses `write`. Raw mode turns
off ^S/^Q flow control, at the prompt too, so the keys reach the editor.

### Table editor

`edit FILE.csv` shows the cells as a grid with the header row fixed at the top. It edits structure and text
only: no formulas, types, sorting, find or formatting.

| Key | Does |
|---|---|
| Arrows, Home/End, PgUp/PgDn, Tab/Shift+Tab | move (Tab wraps to the next row) |
| Enter | edit the cell; Enter again commits it, Esc cancels (^S and ^Q keep the typed text) |
| Ctrl+N / Ctrl+D | insert a row below / delete the row (the only data row is emptied instead) |
| Ctrl+R / Ctrl+K | insert a column to the right / delete the column (never the last one) |
| Ctrl+E | rename the column (edits its header cell) |
| Ctrl+S, Ctrl+Q | save and quit, as in `edit` (quit asks once if unsaved) |

A column shows at most 24 chars, cut with `…`; the cell keeps its full text, and wide tables scroll sideways.
Control characters show as `?` and are stored unchanged. Limits: 1 MiB (bigger files are refused with a
pointer to `ais query`) and 1,000,000 cells (rows × widest row); ^N and ^R refuse to grow past that. A save
writes RFC 4180 CSV with the file's own delimiter (`,` `;` tab or `|`), quoting only cells that need it,
through the same journaled save as `edit`, so the file mode is kept and `undo` reverts it. A BOM is kept, and
CRLF line ends are kept when every record had them (else LF). Ragged rows are padded to the widest, a quoted
cell may hold line breaks, and blank lines and rows of empty cells are not saved (readers skip them). A stray
quote (a `"` inside a field, text after a closing quote, or a quote never closed) is refused: open such a file
with `edit --text`. The Agent cannot use it, as with `edit`.

## Station

The station is the Controller's full-screen workspace, drawn by aisui (see TUI below; the old text-mode `station`
command is gone): the Agent panel, Nano (a scratch buffer), Terminal windows and instrument panels (below), tiled as you like, with a status bar
(`ROLE: Controller`, then `AGENT ROLE: NAME` when the Agent has a role, the focused panel and the keys). The first run shows only the Agent panel; Ctrl+P opens the
others, each on the side of the active panel that you choose. At most 9 panels are open at once. Screens under 40x12 show `screen too small`.

| Key | Does |
|---|---|
| Alt+arrows | focus the panel on that side |
| Alt+Shift+arrows | swap the focused panel with the one on that side |
| Ctrl+O | focus the next open panel, in reading order |
| Ctrl+W | close the focused panel (the Agent panel stays); its space goes to its neighbours in proportion |
| Ctrl+P | the open menu: it lists `agent nano terminal` and every instrument that loads. Type a name and Enter, then an arrow for the side of the active panel it opens on (Enter = right, Esc cancels). `NAME left`, `right`, `up` or `down` skips the question. A panel already open is focused |
| Ctrl+X | maximize the focused panel, or restore |
| Ctrl+Right / Ctrl+Left | the focused panel grows to that side by 5% of the screen, taking the same amount from each column there |
| Ctrl+Up / Ctrl+Down | the same with rows, only among the rows that the focused panel is one of |
| Ctrl+Q | leave the UI (it asks first); with unsaved changes in Nano it then asks "Save Nano's changes? (y/n/Esc)" |
| PgUp / PgDn (Shift too), mouse wheel | Agent panel: scroll back / forward a page (the wheel: 3 rows, over the panel); the title says `[N rows back, more below: PgDn]` meanwhile. Left/Right/Home stay the input line's; End, typing, Backspace, Delete and Enter go back to the bottom |
| PgUp / PgDn (Shift too), mouse wheel | Terminal window: scroll back / forward. Plain PgUp/PgDn scroll only while the window's shell is at its prompt; while any program runs there (`edit`, `more`, a full-screen or readline program) they are the program's, and Shift+PgUp/PgDn scroll |

A panel is at least 16 columns by 3 rows inside. One at that size gives no more, and when nothing can be given the
status bar says so. An edge that comes within one step of another edge of the layout (a column border in another row,
say) lands exactly on it, so rows and columns even up; the next press leaves it again. A split that cannot fit is refused with a note. On a screen too small for the layout the focused
panel and those that fit are drawn, the others hidden. While a panel is maximized, sizes and places stay as they are.

Every other key goes to the focused panel. Nano is `edit`'s editor (same 1 MiB limit, Ctrl+S journaled save,
Ctrl+F find); in a scratch buffer Ctrl+S asks for a new file's name (an existing file is not overwritten).
Terminal windows are real terminals, each with its own rsh (see TUI below). When a panel asks `Approve? (yes/no)`
(the Agent panel, an instrument), only a typed `yes` approves. While the question
is open the report's Command, To and Subject stay pinned above it, wrapped report rows are indented under the
values, and nothing typed or pasted before it can answer it: a console paste still being typed is stopped,
queued mouse events and keys are dropped, then any input until 150 ms pass with none, and the mouse can't paste.
A panel too small to show the pinned lines and the question is not asked in ("make the panel bigger (Ctrl+X)");
the action is not carried out. In a panel, what would wait on the console is refused before the gate: `edit`,
`ais ask` (use the Agent panel), `exit`, `ais mail send` without `--body` (it asks for the subject and opens the
editor), and the commands that ask questions at the console or show a pairing page: `ais link setup|pair|model`,
`ais mail setup`, `ais net join`, `ais net tailscale up`, `ais secret add`, `ais reset` and `ais resume-ops`. Each panel keeps its last 2,000 lines and 1 MiB; control characters show as `?`;
long lines in the Agent panel wrap at the panel's width instead of being cut at its edge.

The Agent panel is `ais ask` in a panel: Enter sends the line (the first starts a conversation, later ones
answer the Agent), and the reply is added to the panel, with `[<agent name> is working]` in the input line
meanwhile. Ctrl+N starts a new conversation. The commands the Agent asks for run as in `ais ask`, through the
same gate under the current autonomy: what PROCEEDs (observe commands such as `ais mail`, `ais mail read N`,
`ls`, `cat`, `ais query`) runs at once; otherwise the approval report (Command, and To, Subject and Body for a
mail send) goes into the panel and `Approve? (yes/no)` is answered there; only `yes` runs it. Output goes into
the panel; mail the Agent reads reaches it between the untrusted markers, as at the prompt; each action is in
the papertrail as actor `agent`, and changes are journaled (`undo` reverts them). Secrets, `edit`
and `ais mail setup` stay refused to the Agent, and so does what a panel refuses (the Agent is told why).
The question works as above (pinned head, no paste can answer it). Errors (AIS not configured, the link down) go into the panel.
Each line sent is logged in the papertrail as `ais ask` is.

### Instruments

Any panel other than Agent, Nano and Terminal is an instrument. AIS has no interpreter, so an instrument is a
manifest, not code: it names commands rsh already has, and their policy class decides what they may do.

| Instrument | Shows | Refresh | Keys |
|---|---|---|---|
| `system` | `mem`, `uptime` (load) and `ais net status` | 5 s | |
| `explorer` | `ls -1` of the panel's folder (rsh's working folder when opened) | only on `r` | Enter opens a folder, or a file in Nano (not while Nano has unsaved changes); `u` goes up |
| `data` | `ais sources` | only on `r` | `o`: `ais sources show NAME` of the selected line |
| `mail` | `ais mail` | on `r` (a network fetch freezes the station while it runs) | `o`: `ais mail read N` of the selected line |
| `events` | `ais papertrail --last 20` and `ais receipts --last 5` | 10 s | |
| `assignments` | `ais mission list` (Reversible in the policy, so `r` asks `Approve?`) | only on `r` | |

Up, Down, PgUp, PgDn, Home and End select a line (marked `>`); `r` refreshes (unless the manifest gives `r` an
action). A key's output replaces the panel's until `r`, and the panel stops refreshing on its own until then.
Each command runs as the Terminal runs one (the same refusals, stdin /dev/null, at most 2 MiB written to a file,
1 MiB shown). Output is masked like mail (control and invisible characters show as `?`) and wrapped, and each
panel keeps its last 2,000 lines and 1 MiB (when older lines go, the first line says `(older lines dropped)`).
An instrument runs a command without asking only when it is Observe and starts with one of these, which read
and change nothing: `mem`, `uptime`, `ps`, `health`, `ls`, `cat`, `find`, `pwd`, `ais net status`, `ais mail`
(the list, and `read`, which leaves mail unread), `ais papertrail`, `ais receipts`, `ais sources`, `ais status`,
`ais sitrep`, `ais orient`, `ais instruments` (`instrument::QUIET`). Any other command (`cd`, `touch` and
`echo` included) never runs without Control's yes: its approval report goes into the panel, masked like mail,
and `Approve? (yes/no)` is asked there, as in the Agent panel, even where the autonomy setting would let it
proceed. Refreshing on its own runs only those quiet commands and never asks; it keeps the console as it is, so
keys typed meanwhile are not lost (other commands drop keys typed while they run, as in the Terminal), and it
does not run while operations are stood down. The station wakes every 2 s only while an instrument waits to
refresh. Commands Control runs from an instrument are logged in the papertrail as actor `controller`; refreshes
on their own are not.

Your own instruments go in `/vault/instruments/NAME.ais-instrument`, one manifest each:

```
name: inbox
version: 1
title: Mail
about: Newest mail in INBOX
run: ais mail
refresh: 60
key r: ais mail
key o: ais mail read {line:1}
```

`run` fills the panel (several `run` lines show one after the other); `refresh` is seconds (0: only on `r`;
2 to 86400; 30 when left out); `key X: COMMAND` runs COMMAND on the key X, with `{line:N}` replaced by the Nth
word of the selected line (not run if that word is missing or holds `;` `|` `&` `$` or a backquote). Manifests
are untrusted text and are parsed strictly: at most 16 KiB and 8 commands, no control or invisible characters
(those mail shows as `?`), a title of 1 to 64 and an about of at most 200 characters, `name` of
`a-z`, `0-9` and `-` (1 to 32) matching the file name and not a built-in's, `version: 1`, no shell syntax
(`;` `|` `&` `$` backquote) in commands, and an unknown key is an error naming the line. A symlink, a FIFO or
other non-regular file, and a file with more than one link are not read (checked on the opened file), and at
most 64 files are. A manifest that refreshes on its own a command that is not one of the quiet ones above is
refused at load.
`ais instruments` lists every instrument with where it is from (`built-in` or `vault`) and its title, or the
error that keeps it from loading. `src/instrument.rt` (the parser and `{line:N}`) is proven never to panic:
`boot/prove.sh instrument`.

### The saved layout

The layout is written to /vault/station.conf with an atomic write on leaving, and in aisui also when it has changed
and the keys rest, so a power cut keeps it; without the vault it is lost at power off. The file has the tree
(`layout=`, checked strictly, at most 9 panels), the maximized panel, Nano's file, the instruments and Nano's word
wrap. A file from before the tree (`split_x`, `split_y`, `open`) gives the layout it gave then, and is written in the
new form. A bad tree gives the first run's layout, never an error. aisui reopens the layout with an empty
scratch buffer in Nano. A saved Terminal window opens in its place with a new shell.
Instruments reopen and fill at once, running only their Observe commands; one that is gone or no
longer loads is not opened (the status bar says why). The explorer reopens in rsh's working folder.

A mission has its own layout, /vault/missions/ID/station.conf. It is saved when another mission is resumed, when the
mission ends, and when the station closes; `ais mission resume ID` brings it back. A new mission starts with the
layout as it is, and with no active mission the plain station's file is used. Terminal windows that are open go on in
the new layout, the focused one first, then the busy ones; one too many is closed only when nothing runs in it,
else it gets a place of its own. Nano keeps its text. The word wrap is one setting for all.
Both files are Control's: an Agent action or `undo` that would change one is refused, as for theme.conf.
An old station.conf with the text station's Terminal panel opens it as a Terminal window.

On the console, rsh binds Ctrl+arrows to xterm's `ESC[1;5A..D` (with Ctrl+Shift+C/V), and Ctrl+Shift+O, W, P, X, Q and Ctrl+Shift+arrows do what they do without Shift, in every panel and in `edit`; elsewhere in rsh they
move like plain arrows. Alt+arrows and Alt+Shift+arrows are bound the same way (`ESC[1;3A..D`, `ESC[1;4A..D`), so
Alt+Left and Alt+Right no longer change the virtual console; Ctrl+Alt+F1 and F2 do. The Agent cannot open the station (`ais act station` is refused: it cannot type).
`src/station.rt` (layout, keys, scrollback, status text) is pure and proven never to panic:
`boot/prove.sh station` (it brings `editor.rt` for the key type). `src/tile.rt` (the tree) is too: `boot/prove.sh tile`.

### Agent roles

The Agent can take on an operational role: `developer`, `author`, `accountant` and `it-support` are built in,
and yours go in `/vault/roles/NAME.ais-role`. The Controller stays the Controller; the role is the Agent's job.

```text
name: accountant
version: 1
title: Accountant
purpose: Books, invoices and reconciliations for the business
skills: bookkeeping, csv-cleanup
procedure: Always run ais diff before replacing a ledger file.
procedure: Never send mail outside @2gooddogs.com without asking.
max: reversible
paths: /vault/books, /vault/data
mail-to: @2gooddogs.com
exit: the reconciliation for the month is saved
```

What a role does:
- Its purpose, procedures (standing orders for the role, each at most 500 characters), exit and limits go in the
  Agent's briefing, and only the skills it lists are briefed (with no role, all of them).
- `max` (`observe` when left out, `reversible` or `overwrite`): anything above it is ESCALATE, whatever the
  autonomy in ais.conf. `irreversible` is refused in a manifest: an irreversible action is always asked.
- `paths`: a path argument outside these (resolved like `secret_path` resolves one: `..` and symlinks) is
  ESCALATE. `/vault/booksX` is not inside `/vault/books`. Commands that write somewhere their words don't
  name are checked at that place: `ais sources add NAME` at `/vault/sources/NAME`, `ais mission` and `ais
  debrief` at `/vault/missions`, `remember` and `forget` at `/vault/memory.conf`, `ais mail save N K` with no
  PATH at the working folder. A change whose target can't be told (`undo`, say) counts as outside.
- `mail-to`: `ais mail send` to an address that is not listed, and not at a listed `@domain`, is INVESTIGATE
  (refused).
- A pipe counts as its widest stage for `max`, and every stage's paths and sends are checked.

What a role cannot do: widen anything. The decision is the stricter of ais.conf (autonomy, escalation,
standdown) and the role; `role::narrow` only turns PROCEED into ESCALATE and ESCALATE into INVESTIGATE, and a
test checks every class, decision and role. A role cannot unlock a secret, lift standdown or make an
irreversible action run unasked. The Agent cannot change its role: `ais role use` and `ais role clear`, `ais
mission new .. --role` and resuming a mission that names a role are Unknown to it (INVESTIGATE), and writing
in `/vault/roles` or `/vault/missions` (a mission's `role` is taken on at resume) is Irreversible for it, so
always asked. Nor may it `undo` a change to a role, a mission or a path outside its role's paths. A role set in
ais.conf that no longer loads still limits: nothing above Observe runs unasked. The role limits the Agent only:
Control's own instrument actions are not narrowed by it.

Commands: `ais role` (the active role and its limits), `ais role list` (built-in and vault roles, with any
parse error), `ais role show NAME`, and, at a prompt only (PID 1's or a Terminal window's; a panel's `ais act` refuses them), `ais role use
NAME` and `ais role clear`. `ais mission new NAME --role NAME` names a role that `ais mission resume` offers:
it shows `role: OLD -> NEW` and asks `Switch role? (yes/no)`; only yes switches (in a panel, where nothing can answer, it is no).
The role shows on the station's status bar (`AGENT ROLE: NAME`), before the console prompt (`(accountant)
agent@sphere:/#`), in `ais status`, on the report of every action the gate weighs, and as `role=NAME` on every
papertrail entry the Agent writes.

A manifest is untrusted text and parsed strictly: at most 16 KiB, a name of 1 to 32 of `a-z0-9-` that matches
the file name and is not a built-in's, no control, format (Cf) or bidi characters, at most 32 skills and 64
paths, and an unknown key, a bad value or a key given twice (but `procedure`) is an error naming the line. Files
are read as instruments are: a symlink, a file with more than one link and anything but a regular file are
not. `src/role.rt` is proven never to panic: `boot/prove.sh role`.

### Standing orders (`ais orders`)

The main settings are the most the Agent may ever do; a role only narrows below them. `ais orders` shows them:

```text
Autonomy: Act and report (report)
Communication style: Dry wit (wit)
Escalation: Always confirm destructive actions (destructive)
```

`ais orders edit` asks screen 09 of the first-boot wizard (Standing Orders) again at the console, then rewrites
`autonomy`, `tone` and `escalation` in ais.conf and regenerates `/vault/orders.md`. Both writes are journaled:
`undo` puts them back. For ais.conf only those three keys are journaled: undo puts back their old values in
ais.conf as it is then, so a standdown, role, model or link setting made since stays as it is. Only the Controller changes them: the Agent's `ais orders edit` is Unknown (INVESTIGATE),
and a panel refuses it (it asks at the console).

## TUI (aisui)

With a framebuffer (`/dev/fb0`; the AIS kernel has `CONFIG_FB_DEVICE`), PID 1 starts **aisui** after boot: the
station drawn in pixels instead of text. It is the same program (`/bin/aisui` links to it), started as `aisui --ui`
in its own session on tty1, so a crash in it cannot take PID 1 down. PID 1's own prompt moves to tty2 (on a serial
console it stays where it is). A small middle process waits for aisui and ends with its status, so aisui is
collected the moment it ends even while PID 1 is busy (a dead aisui left uncollected would keep the kernel waiting
for it to allow a console switch); it then puts tty1 back to text mode, so the screen is never left frozen on
aisui's last frame. The middle ignores SIGTERM, SIGINT and SIGHUP, and aisui is killed if the middle is
(`PR_SET_PDEATHSIG`), so PID 1 never starts a second aisui beside a running one.

On first boot, before the station, setup is asked on aisui's pages: choose **Guided** (one screen at a time, the
default on Enter) or **Form** (every question on one page); the theme comes first and recolours the page as it moves
(see First-boot setup, below).

| Key or command | Does |
|---|---|
| Ctrl+P | open a panel: type `agent`, `nano`, `terminal` or an instrument's name, then an arrow for the side it splits the active panel on (Enter = right, Esc cancels); `NAME left`, `right`, `up` or `down` skips the question |
| Ctrl+arrows | resize: the active panel grows to that side, taking an even share from the panels there; with nothing on that side (the screen's edge) it shrinks instead |
| Alt+arrows | focus the panel on that side (Ctrl+O cycles) |
| Alt+Shift+arrows | swap the active panel with the one on that side |
| Alt+W | word wrap on or off in Nano and in `edit` |
| PgUp/PgDn, wheel | scroll the Agent panel back (End or typing returns to the bottom); PgUp/PgDn at the shell's prompt (Shift+PgUp/PgDn always) or the wheel in a Terminal window |
| Ctrl+Alt+F2 | the rescue console: PID 1's own prompt on tty2 (Ctrl+Alt+F1 goes back) |
| `ui` / `ui off` | at PID 1's prompt: start aisui / keep it from starting at boot |
| `ais theme` / `ais theme NAME` | show the theme / switch to `teal`, `amber` or `mono` (at a prompt) |
| `reboot`, `poweroff`, `ais net up`, `ais net down`, `ais net tailscale up` | typed in a Terminal window: PID 1 does it (below) |

- **Requests to PID 1:** these five lines, typed exactly so in a Terminal window, are routed to PID 1 over a socket
  pair PID 1 made when it started aisui, so what they start (the lease, tailscaled's sign-in) belongs to PID 1, not to
  the window. This is routing, not a security boundary: the window's shell runs as root, and other network commands
  typed there (`ais net up IF`, `join`, `forget`, `tailscale down`) still run in the window's shell itself. Only those
  five messages exist on the channel; any other is refused. Only a line Control types at the window's prompt is sent:
  `ais act ...` (the Agent's way to act) is refused for them in a window, aisui never sends, and no program run by
  aisui or a window holds the socket (close-on-exec). The Agent still needs Control's approval for `reboot` and
  `poweroff` (Irreversible) at PID 1's prompt, as for `exit`. PID 1 answers while its prompt waits: it reboots or
  powers off itself, and runs the network ones in a child of its own whose output is relayed to the asking window, so
  the lease and Tailscale's sign-in link and QR code show there (closing the window does not stop the child). The
  child writes to a pseudo-terminal the asking window's size (80x24 if that is unknown), so `tailscale up` draws its
  compact QR code; it has no controlling terminal, so nothing it leaves running is hung up when it ends.
  `ais net down` takes every hardware interface down; `ais net up` (or `ais net join`) brings one back. A request is
  not answered while PID 1's own prompt is running a command.
- **No framebuffer, no station:** on a machine where aisui cannot start (no `/dev/fb0`, or not 32 bits per pixel),
  there is no full-screen station: the text-mode `station` is gone. PID 1's plain prompt and `edit` are all there is.
- **Keys:** as in the station (Ctrl+P open, Alt+arrows and Ctrl+O focus, Alt+Shift+arrows swap, Ctrl+W close, Ctrl+X max, Ctrl+arrows size). Ctrl+Q asks
  "Leave the UI? (y/n)", and says so when windows are running something; y ends aisui and shows tty2 (unless PID 1 is on a serial console). Ctrl+Alt+F2 shows PID 1's prompt, Ctrl+Alt+F1 goes back
  (aisui wakes every quarter second while idle, also while a panel asks `Approve?`, and repaints then). Ctrl+C
  and Ctrl+\ stop the command a Terminal window runs, never aisui or the window's shell (both ignore them; the
  programs they start get them). `sleep N` (`/bin/sleep`, rsh again run as a program) is there to try it. The mouse does nothing while tty1 is
  not in front.
- **Supervision:** PID 1 restarts aisui after a crash (a signal or a non-zero status) unless that is the third in
  60 s; a restart does not change which console is in front. After Ctrl+Q, or the third crash, it prints `aisui
  stopped (status N); type ui to start it` on tty2 and brings tty2 to the front (the line being typed there is
  drawn again under the message). When aisui cannot start (the framebuffer is not 32 bits per pixel, no font) it
  ends with status 3, which is not retried: tty2 comes to the front at once.
  `ui` starts it again; `ui off` stops it starting at boot (`ui` turns that back on). `ui` is the Controller's: the
  Agent's `ui` is Unknown to the gate, and a station panel refuses it. `kill [-9] PID` (never PID 1: `kill:
  refusing PID 1`) is the same: Unknown to the gate and refused in a panel.
- **Look:** Terminus 4.49.1 bitmap fonts (`fonts/`, OFL, checksums in `fonts/README`) at 16, 24 or 32 px
  (`font_size` in ais.conf; by default 32 on a screen over 2000 pixels wide, else 24; a smaller one when the screen
  would have under 80 columns). Panels with a
  one-pixel border and a title bar (the focused one in `accent`), the row where `Approve?` is being answered in
  `approve` (chosen by where the question is, not by what a line says), a status bar with the
  clock, its own mouse pointer, and on first run (the Agent has said nothing yet) a large AIS with "Your station is
  ready." and "What would you like to accomplish?".
- **Themes:** `teal` (default), `amber`, `mono`. `ais theme` shows the theme in use; `ais theme NAME` sets `theme=NAME`
  in ais.conf, journaled (`undo` puts back the old theme, and only the theme key). It is Control's: the Agent may only look, and a station
  panel refuses it. The login page is drawn before the vault opens, so the theme's name (one word, not a secret)
  is also kept in `ais-theme.txt` at the top of each FAT partition of the stick (the boot partition, on a stick
  written by `write-stick.sh`): written by `ais theme NAME` and at every
  unlock when it differs from ais.conf (so after an `undo` or the first boot with this file it is right from the
  next boot). The login page and the text prompt (cyan for teal, yellow for amber, plain for mono) use it;
  anything but `teal`, `amber` or `mono`, or no file, means teal. theme.conf's colours are not copied there.
  `/vault/theme.conf` (`key=#rrggbb` lines for `bg panel title title_text text dim accent warn
  approve`, every key once, at most 4 KiB, a regular file) overrides the built-ins when it parses; otherwise the
  built-in is used and `ais theme` shows the error. theme.conf is Control's: as with ais.conf, any Agent action
  naming it (however spelt) is refused, `write`, `cp`, `mv` and `--out` included (also a `cp` or `mv` into
  `/vault`, by where it lands), and so is an Agent `undo` that would touch it; Control still writes it with `edit`. So no theme can hide text,
  `text`, `approve` and `title_text` must each differ in brightness (Rec. 601 luma, 0 to 255) from `bg`, `panel`
  and `title` by at least 64, and so must `bg` from `accent` (the focused title); the built-ins pass the same rule.
  theme.conf is checked as a regular file before it is opened (no-follow, non-blocking, so a FIFO cannot hang
  aisui) and again on the opened file. aisui picks up a change within a quarter second.
- **Mouse:** a drag selects text in one panel, Ctrl+Shift+C copies it to aisui's own clipboard, Ctrl+Shift+V or a
  two-finger click pastes it into the focused input (Nano, the Agent's line, or a Terminal window). A click focuses the
  panel under it. Dragging the border between two panels resizes just the two sides that meet there; the programs in
  Terminal windows get the new size at most every 33 ms meanwhile, and at the end. Paste is blocked while a question is open, so it never answers `Approve?`.
- **Terminal windows:** in aisui the Terminal is a real terminal: Ctrl+P `terminal` and an arrow (or `terminal down`) opens a
  window with its own `rsh` on a pseudo-terminal, at most 8 beside the Agent (the station holds 9 panels, and an
  open Nano or instrument takes one too). Each window's shell is a new process (`/bin/rsh`, `AIS_PTY=1`, not PID 1), the
  leader of its own session with the window as its controlling terminal; it has its own working folder, uses the
  same vault and papertrail, and logs what you type there as the Controller. The Agent never types into a Terminal
  window, and `station::refused` does not apply there: interactive commands (questions, `edit`, `ais net tailscale
  up`) run as at PID 1's prompt. A program a window's shell runs may write at most 2 MiB to one
  file (RLIMIT_FSIZE); the shell's own commands (`cp`, `write`, the papertrail) and daemons have no such limit.
  Keys go to the window as xterm's (arrows, Home/End, PgUp/PgDn, F1-F12, Delete, Ctrl+letters, Alt as an ESC
  prefix). Alt+arrows and Alt+Shift+arrows are always the station's. Ctrl+O, W, P, X, Q and Ctrl+arrows stay the station's, except while a full-screen program (the
  alternate screen, as `edit` uses) runs there: then they are the program's, and Ctrl+Shift+O, W, P, X, Q and
  Ctrl+Shift+arrows are the station's (the status bar says so). Ctrl+W asks first when anything runs in the window, a full-screen program or a command (rsh's own, such as a long `cp`, too), and Ctrl+Q says so in its question; a program that puts the terminal in raw mode without the alternate screen is not noticed. PgUp and PgDn at the shell's prompt, and Shift+PgUp and Shift+PgDn always, scroll back (the window's rsh marks its prompt with OSC 133;A and the start of each command with OSC 133;C; while a command runs, plain PgUp/PgDn go to it) (2,000
  lines or 1 MiB of memory per window). A paste goes to the window, between `ESC[200~` and `ESC[201~` when its program
  asks; at most 64 KiB waits for a program that doesn't read, and a longer paste is cut between characters.
  The window's size is sent with `TIOCSWINSZ` when it opens and whenever it changes. `exit` ends the
  window's shell, not aisui: the window shows `[process exited N]` and any key closes it; Ctrl+W closes a window
  (its shell and programs get SIGHUP). aisui collects ended shells with `waitpid(WNOHANG)` every frame.
  The emulator (`src/vt.rt`, proven never to panic) covers cursor movement, erase, insert and delete, scroll
  regions, the alternate screen, SGR colours (16 through the theme, 256 and 24-bit as given), bold, reverse, wrap
  and tabs; every character takes one cell. Unknown sequences are ignored; OSC, DCS, APC and PM strings (titles)
  are swallowed, up to 4 KiB; the only replies are DA1, DSR 5 and the cursor position, so nothing a program prints
  can type into the shell. Each frame reads at most 256 KiB, for about 8 ms, per window, so a flood cannot freeze
  aisui. While the Agent waits for its model, and while aisui runs a command itself, the windows pause: their
  programs run on until the pseudo-terminal is full, and what they printed shows afterwards. PID 1
  mounts devpts at `/dev/pts`.
- **Drawing:** one back buffer in RAM (screen width x height x 4 bytes, about 20 MB on the Surface). When only text
  changed (same panels, titles, focus, theme, no selection, not the first-run screen) aisui paints and copies just
  the changed rows of each panel, the rows the old and new cursor are on, and the status bar when it or the clock
  changed, one rectangle per row; any other change repaints and copies the whole screen. A pointer move copies only
  the pointer's two rectangles. A glyph is drawn a pixel row at a time. A host test checks that painting rows gives
  exactly the pixels of a full paint.
  `src/psf.rt`, `src/fb.rt`, `src/theme.rt` and `src/ui.rt` are proven never to panic; mapping the framebuffer and
  the VT ioctls are trusted C.
- **VT:** tty1 is in `KD_GRAPHICS` so the kernel console stops drawing there. The kernel ignores Ctrl+Alt+Fn on a
  graphics console in its automatic mode, so aisui puts tty1 in `VT_PROCESS` mode and agrees to every switch: at
  once, or, if the kernel asks during a copy to the screen, as soon as that copy ends (on its own copy of tty1, not
  fd 0, which is /dev/null while the Terminal runs a command). Once it has agreed, no copy to the screen starts
  until tty1 is back in front.
  On exit it puts back `KD_TEXT` and automatic switching.
- **Tested** in QEMU (q35, OVMF, bochs-drm at 1280x800): first-run screen, Terminal panel, Ctrl+Alt+F2 and back,
  `kill` from tty2 restarts it, the third crash in 60 s leaves it down, Ctrl+Q then y (tty2 comes to the front),
  `ui`, and with a USB mouse drag, Ctrl+Shift+C and Ctrl+Shift+V. Also: Ctrl+C on `sleep 30` in the Terminal
  panel ends only `sleep` (status 130); Ctrl+Alt+F2 while the Terminal runs a command; an instrument's
  `Approve?` (row in `approve`) painted again within 0.6 s of Ctrl+Alt+F1; and aisui killed by the kernel (SysRq
  OOM kill) while PID 1 is in `edit` on tty2: tty1 goes back to text and Ctrl+Alt+F2 reaches the editor (before
  this, the screen stayed frozen on aisui's last frame); on leaving `edit`, PID 1 restarts aisui, and its message
  on tty2 redraws the line being typed. **Not yet tested on the Surface** (i915, the touchpad, speed at 2736x1824),
  nor with a vault (`ais theme NAME`, theme.conf, font_size).
- **Terminal windows tested** in QEMU (same setup, no vault): a window opens with an rsh prompt; `ls`; `edit /tmp/x`
  in a window (its alternate screen, reverse-video status line, Ctrl+S, Ctrl+Q, the shell's screen back as it was);
  Ctrl+C on `sleep 30` ends only `sleep` (status 130); two windows side by side, the first resized with its text
  kept; `exit` shows `[process exited 0]` and a key closes the window; Ctrl+W on a window running `sleep 300`
  leaves no process behind (`ps`); Shift+PgUp/PgDn; plain Ctrl+O goes to `edit` while Ctrl+Shift+O moves the focus;
  aisui idle at under 1% CPU with a window open; two windows with an `ais query | ais query` pipe over 222,682 rows
  each, started together, each with its own result; `remember` in two windows, `recall` in both and on tty2 giving
  both notes; `cp` of a 7.5 MB file in a window, undone from the other; `cat /dev/tty2` and `cat /dev/pts/0` refused;
  Ctrl+Shift+W on `edit` asking first; Ctrl+W during a `cp` over an existing file asking first, and after `y` the file still whole, the temp file gone with the next journal use; Ctrl+Q during a `cp` saying that a window runs something; Ctrl+Shift+Q in `edit` on tty2. Host tests replay a recorded GNU `ls --color` and check colours
  pixel by pixel. **Not yet tested:** on the Surface; with a vault (Controller log lines, notes and ais.conf from two shells, `ais net tailscale up`, a
  QR page); a program that prints colour on the image (rsh's own `ls` prints none).
- **Tiling, mission layouts and word wrap tested** in QEMU (q35, OVMF, bochs-drm at 2736x1824, a USB mouse, 512 MB;
  a throwaway unsealed vault for what is saved): panels opened on every side; Ctrl+arrows, an edge evening up with the
  row below and leaving it again; Alt+arrows and Alt+Shift+arrows, with no modifier left down in either release
  order; a border dragged with the mouse; eight Terminal windows and the Agent, then `at most 9 panels` (aisui at 45 MB,
  each window's shell at about 3.5 MB); an old station.conf, and a garbage one; the layout kept over a power cut, with a
  mission active; two missions each with its own layout, back to the plain one, and a window running `sleep` kept;
  Alt+W in Nano and in `edit`; the saved layout at 1024x768. **Not yet tested:** on the Surface (the Type
  Cover's keys, a border dragged with the touchpad), and an `Approve?` in a small tiled panel.
- **Not yet:** wide (CJK) characters take one cell; no mouse reporting to programs; no `ONLINE` title status.

## Login page

With a sealed vault, a framebuffer, and PID 1's console on tty1, the access code is asked on a full-screen page in the
teal theme (the theme setting is inside the locked vault): a large AIS, a box with one dot per character (as many as
fit), and the clock in the corner, in UTC until the vault is open, or nothing while the clock is not set. A wrong code
says so in the box; the third says `Clearance denied.` and powers off. After the code, the same page shows the vault,
network, clock and Tailscale steps, each on its own line, until aisui draws over it. An unsealed vault, a serial
console and `ais reset` keep the text prompt. First-time setup has its own pages (below).

- **Who does what:** PID 1 reads the keys, keeps the code and checks it with the same functions as the text prompt. A
  short-lived process (`aisui --login`) only draws: over a close-on-exec socket pair it is told how many characters are
  typed, never which, and it answers when the page is on the screen. So a crash in drawing cannot take PID 1 down and
  the code does not leave PID 1 for it. (To open the vault, PID 1 gives the code to cryptsetup in a RAM key file, as
  before.)
- **Fallback:** if that process cannot draw, ends, or does not answer within 3 seconds, PID 1 kills it, puts tty1 back
  to text and asks at the text prompt. A half-typed code is dropped and does not count as a try.
- **Keys** are those of the text prompt: Backspace, Ctrl+U or Ctrl+C clear, Ctrl+W a word; every other byte is part of
  the code. Ctrl+Alt+Fn does nothing while the page is up (the kernel ignores it on a graphics console), and no other
  console has a shell before login.
- **Tested** in QEMU (q35, OVMF, bochs-drm at 1280x800, and one login at 2736x1824) with a sealed test vault: right and wrong codes, the third
  wrong code powering off, long codes, keys typed before the page, Ctrl+Alt+F2 ignored; no console text in screen
  captures taken from Enter to aisui; the drawing process killed half way through a code, one that never answers, and
  an image without fonts (all three log in at the text prompt); a serial console with and without a framebuffer; no
  framebuffer; `ui off`; and Tailscale starting in the background (not signed in). **Not yet tested** on the Surface,
  on Wi-Fi, or with a signed-in Tailscale.

## First-boot setup

With a framebuffer and PID 1's console on tty1, first boot asks its questions on full-screen pages instead of the text
wizard. The first page offers **Guided** (the default on Enter: the wizard's screens one at a time, Esc for Back and
Enter for Next) or **Form** (every question on one page; Enter on Done checks them all and saves). Both have the same
fields and refuse the same answers as the text wizard: the screens and checks are one table, `src/setup.rt`.

- **Theme first:** the first question, in both and in the text wizard, is the theme (`teal`, `amber`, `mono`); the pages
  take its colours as the selection moves. It is saved as `theme=NAME` in ais.conf, the key `ais theme NAME` sets.
- **Keys:** Tab or Down next field, Shift+Tab or Up the one before, Left/Right change a choice or step through a
  field's suggestions (Sphere, Agent, model; `?` lets the Agent choose), typing and Backspace edit, Enter the next field
  (on the last: Next), Esc Back (from the first screen or the Form: the first page).
- **Who does what:** as on the login page. PID 1 reads the keys and keeps every answer, the access code and the API
  key included; `aisui --setup` only draws what it is sent over a close-on-exec socket pair, secrets as one dot per
  character.
- **Fallback:** if it cannot start, ends, or does not answer within 3 seconds, tty1 goes back to text and the text
  wizard asks from the start. Nothing is sealed or written before every answer is in, so nothing is done twice.
- **Tested** in QEMU (q35, OVMF, 1280x800) on fresh test images: Guided and Form each through to aisui, which came up
  in the theme chosen (amber, mono); a refused answer; Esc back. **Not yet tested:** the fallback live (the drawing
  process killed or not answering), Shift+Tab on a real keyboard, and the Surface.

## AIS (Agent in Shell)

On boot, rsh looks for an ext4 partition labelled `AIS-VAULT` and mounts it at `/vault`.
- No `/vault/ais.conf`: the 13-screen first-boot wizard runs (on aisui's setup pages when there is a framebuffer,
  above), then writes `ais.conf`, `orders.md`,
  `armoury.conf` and `skills/`.
- With `ais.conf`: asks for the access code (3 tries, then power off), greets the Controller. A sealed vault
  asks on the login page (above) when there is a framebuffer.
- No vault: plain shell, with a warning.

`ais status` prints the readiness report; `ais reset` asks for the code and reruns the wizard.

Agent commands (v2): `ais orient`, `whoami`, `controller`, `sphere`, `standing-orders`, `clearance`,
`quartermaster`, `skills`, `mission new|status|list|resume|abort`, `debrief`, `papertrail`, `instruments`
(the station's instruments; see Station), `role` (the Agent's role; see Agent roles).
`ais discretion CMD..` shows what the gate would decide; `ais act CMD..` runs CMD as the Agent through
it (PROCEED runs, ESCALATE asks y/N, REQUISITION / INVESTIGATE / STAND DOWN refuse). `ais standdown`
stops all Agent actions until `ais resume-ops` (access code). `remember`/`recall`/`forget` persist in /vault.
Short forms: `orient`, `mission`, `sitrep`, `debrief`, `papertrail`, `discretion`, `standing-orders`,
`quartermaster`, `clearance`.
`ais inspect FILE [--json] [--locale dot|comma] [--dates dmy|mdy] [--private COLS] [--rows N]` reads a
CSV/TSV/semicolon file (or JSON/JSONL, below) and reports each column's meaning (identifier, integer, decimal, money, quantity per
unit, date, boolean, text), missing values, restricted columns and rows it would hold back. It never writes.
`ais transform FILE [--recipe PATH] [--dates ..] [--locale ..] [--drop COLS] [--rename old:new] [--na keep]`
previews the clean, typed result (ISO dates, dot decimals, money and quantities split into value + unit) without
writing anything; ambiguous rows stay held until the recipe decides.
`--out PATH [--format csv|json|jsonl|md]` writes the ready rows, but only when nothing is blocked or held
(`--skip-held` writes the ready rows anyway, `--replace` overwrites). The write is atomic and journaled like
`write`, so `undo` brings back a replaced file or removes a new one. Each write files a receipt (rows, sha256 of
output and source, and the lineage for `ais trace`) in `/vault/receipts.log`; `ais receipts` lists them.
Limits for inspect, transform and query, CSV or JSON: a file of at most 64 MiB, and at most 1,000,000 cells
(data rows × columns, a short row counted at the header's width), refused while reading: `more than 1000000 cells
(rows × columns); at most 1000000`. Measured on a host build (`rustc -O`), the peak at the cap is about 290 MB
(64 MiB of text in 100,000 rows × 10 columns, through query); a refused 64 MiB file peaks at about 150 MB. rsh is
PID 1 on 457 MiB, and running out of memory there is a kernel panic. The rendered result of query, join and diff is
checked before it is built (a table's padding, JSON's column name on every cell and its escapes, Markdown's `\|`):
over 64 MiB gives `result would be more than 64 MiB; at most 64 MiB`.
`ais query FILE --where price > 10 --group-by price_currency --agg count,sum:price`: filter, sort, group and total the typed rows, exactly (no floating point; money in two currencies never mixes). Read-only. `--format table|csv|json|jsonl|md`.

### ais join

`ais join A B --on KEY [--left] [--dates dmy|mdy] [--locale dot|comma] [--input csv|json|jsonl] [--format table|csv|json|jsonl|md] [--json]`
matches the rows of two tables on one key column. Read-only: the table goes to stdout, the counts to stderr. Both
inputs are read the way `ais query` reads them (CSV, JSON or JSONL, typed by `transform`), and share one budget:
64 MiB and 1,000,000 cells for both together.

- Keys match exactly, as text: `000731` never matches `731`. An empty key never matches; such rows count as unmatched.
- A key that appears twice on either side gives `DUPLICATE_KEY in A` (or `B`) with the key (control characters shown as `?`) and its data row numbers (20 in all, then `… and N more`), and nothing is written.
- The key column appears once, then A's other columns, then B's. A name found in both gets an `a.` or `b.` prefix.
- Rows come in A's order. By default only matched rows are kept; `--left` keeps the A rows with no match, with empty B cells.
- The counts are matched, A only and B only (and held rows per input). Private columns stay withheld (`(withheld)`), and a private column cannot be the key.
- It may be the last stage of a pipe, where the previous query is A: `ais query a.csv --where 'on_hand > 10' | ais join --stdin b.csv --on sku`. It cannot feed a pipe.
- Held rows block a join: an input with any gives `A has N held row(s); settle them with ais transform first` (or `B`), and nothing is written, so the row numbers in `DUPLICATE_KEY` are always the file's data rows. A column name that is still taken after the prefix gives `column a.n already exists`.
- The result is capped at 1,000,000 cells (rows x columns), counted before any row is built: a bigger one gives `join result would be more than 1000000 cells; at most 1000000`.
- A and B share one input budget: at most 64 MiB of raw bytes and 1,000,000 cells in all. B's size is checked against what A left, before B is read, and A's raw bytes are freed before B is read. Over it: `join inputs total more than 64 MiB; at most 64 MiB` (or `... cells; at most 1000000`). Measured through the real read path (read, transform, join, CSV out) on a host build with 62-character cells: two 28 MB inputs of 500,000 cells each and a 950,000-cell result peaked at 284 MB (229 MB with `--json`, written out a row at a time); one 53 MB input of 900,000 cells at 261 MB. rsh has 457 MiB. The logic is `src/join.rt`, proven never to panic.
- Bare `join` is still the coreutils program; only `ais join` is this command.

### ais diff

`ais diff OLD NEW --key KEY [--threshold COL:N%].. [--dates dmy|mdy] [--locale dot|comma] [--input csv|json|jsonl] [--format table|csv|json|jsonl|md] [--json]`
compares two versions of a table row by row on one key column. Read-only: the changes go to stdout, the counts to
stderr. Both inputs are read the way `ais join` reads them, and share its one budget. In a pipe, OLD's size is checked against the piped NEW before OLD is read.

- The output has one line per added or removed row, carrying the key only, and one per changed field: `change, key, column, old, new, diff, pct, review`. A changed row's key is on its first line only. Removed and changed rows come in OLD's order, then the added rows in NEW's order.
- For a column that is integer or decimal in both files, `diff` is the exact difference NEW - OLD and `pct` is that as a percentage of |OLD|, to 2 places, rounded half-even (`decimal.rt`, no floating point): `10.10` to `10.15` gives `0.05` and `0.50%`. Equal numbers are no change (`10.1` and `10.10`). An OLD of 0 gives no percentage. A money amount whose `_currency` changed, or a `_qty` whose `_unit` changed, gets no arithmetic. Text columns get neither. A number cell wider than 1000 characters is compared as text, with a note.
- A field that changes to or from empty is a change with no arithmetic, never a 0, and is counted apart. That count combines empty and NA, since transform turns NA into empty. A money value that becomes NA counts once, not again for its currency.
- `--threshold price:5%` marks a row `review` when a change in that column is 5% or more, checked exactly (|diff| x 100 >= 5 x |OLD|, not the rounded pct), or cannot be measured (to or from empty, OLD of 0). It never rejects a row. The column must be a number column in both files and not private. Each `--threshold` takes one `COL:N%`; give it again for more columns.
- Keys match exactly, as text, as in `ais join`. An empty key never matches. A key twice on either side gives `DUPLICATE_KEY in OLD` (or `NEW`), in join's form, and nothing is written. Held rows block a diff: `OLD has N held row(s); settle them with ais transform first`.
- A column found on one side only is named once in a note and not compared. A column private on either side is withheld on both.
- The counts are added, removed, changed (and how many for review), same, and field changes to or from empty. stderr says the percentages are exact, 2 places, rounded half-even; `--json` has the counts, the notes and a `pct` member saying the same; its `input` member (for JSON input) describes OLD.
- It may be the last stage of a pipe, where the previous query is NEW, in the slot after OLD: `ais query new.csv --where 'qty > 10' | ais diff old.csv --key sku` (`--stdin` is put in after OLD). It cannot feed a pipe.
- The result is capped at 1,000,000 cells (output lines x 8) and 64 MiB of text, counted as it is built, and the rendered form (a padded table, escaped JSON) is checked against 64 MiB before it is built: over either gives `diff result would be more than 1000000 cells; at most 1000000` or `diff result would be more than 64 MiB; at most 64 MiB`. The input budget is join's 64 MiB and 1,000,000 cells in all (`diff inputs total more than ...`). Measured through the real read path (read, transform, diff, output) on a host build with 62-character cells: two 28 MB inputs of 500,000 cells each and a 992,000-cell result peaked at 193 MB with CSV out, 190 MB as a table and 174 MB with `--json` (written out a row at a time). 120 rows with 250 KB keys and 1,024 changed fields each: 179 MB CSV, and the table (every line padded to the key) refused at 147 MB. Two 31 MB inputs of 30 KB cells, all changed (63 MB out): 187 MB CSV, 126 MB `--json`. rsh has 457 MiB. The logic is `src/diff.rt`, proven never to panic.
- Bare `diff` is still the coreutils program; only `ais diff` is this command.

### ais sources

`ais sources` | `ais sources show NAME` | `ais sources add NAME FILE`

- Versioned source files, kept as plain files in the vault: `/vault/sources/NAME/N.EXT` (EXT is FILE's extension, lowercased, else `dat`) and `/vault/sources/NAME/index.jsonl`, one JSON line per revision with its SHA-256, time (UTC), original path, and the rows and columns `inspect` found (0 and none for a file that is not a table).
- NAME is 1-64 of `a-z`, `0-9`, `_` and `-`, starting with a letter or digit. `add` takes a regular file of at most 64 MiB and prints `added NAME@N  sha256 HEX  R rows, C columns`. If it matches the newest revision, nothing is written: `unchanged: NAME@N`. Both files go through the undo journal, so `undo` reverts an `add`.
- `ais sources` lists one line per NAME: `NAME  @N  TIME  SHA256[..12]`. `show NAME` lists every revision, newest first, then the newest one's columns.
- `NAME@N` or `NAME@latest` works as FILE in `ais inspect`, `transform`, `query`, `join` and `diff`. The file is checked against its recorded SHA-256 (`NAME@N: file does not match its recorded sha256`), and receipts say `from=NAME@N` (in a pipe too), with `@latest` resolved to its number. Any FILE word that is a valid NAME, `@`, and a valid rev is a source ref; to mean a file with such a name, write a path: `./data@2`. Each revision is a regular file read with the 64 MiB cap, and in `join` and `diff` it counts toward the shared 64 MiB budget.
- Without the vault mounted (no `/vault/ais.conf`): `sources need the vault`. A secret (a path the vault keeps from the Agent, such as `*.key`) can't be added, and a revision at a secret path is never read. The index is capped at 4 MiB; one bad index shows as an error on its own line in `ais sources`. Control characters in listed fields show as `?`. Past revision 4294967295: `NAME: revision limit reached`.
- For the Agent, `add` is a journaled write like `transform --out`: a new NAME is reversible, adding to an existing one is an overwrite. Listing and reading are reads.

### ais trace

`ais trace VALUE`

- Shows where VALUE, in an output delivered by `ais transform --out`, came from: the output file, row and column; the source file (or `NAME@N`), its row and cells; the recipe file and its sha256; each step applied to the column (rename, dates, locale, na, the type), or `(copied unchanged)`; and the change made to that cell when it is the one recorded for its column.
- At delivery, with the vault there, `deliver` writes the lineage to `/vault/lineage/<output sha256>.jsonl` (atomic; metadata, so not journaled): a head line, one line per output column, one line per recorded cell change (the first changed cell of each column), and the output-row to source-row map, 10,000 rows per line. The receipt gains ` lineage=<output sha256>`, and records the output and a plain-path source as absolute paths. A record over 4 MiB is cut to its head line: the delivery still succeeds, the receipt says ` lineage=-`, and trace says `no lineage recorded (too big)`.
- VALUE must equal a cell exactly, as the output's own CSV, JSON, JSONL or Markdown reads back (JSON `null` reads as `NA`). Trace reads the newest 200 receipts, newest first. It searches only outputs that still match their receipt's sha256 and have a lineage record. Other outputs get a note: `OUT changed since delivery; skipped`, `OUT missing; skipped`, `OUT not searched (too big for trace)` (over 64 MiB, or a JSON array over the JSON reader's 2 MiB), or `OUT: relative path from an older receipt; not checked`. Receipts from before trace have no record, so their outputs are not searched; a line after the result says `N older outputs not searched (no lineage record)`. It prints at most 20 hits, then `… and N more`. No hit: `VALUE: not found in delivered outputs (newest 200 receipts)`.
- Private columns: the record keeps the recipe's `private` columns and the restricted output columns. A private quantity column's `NAME_qty` and `NAME_unit` are kept too. A cell in one of them is never a hit, so a VALUE found only in private cells reads as not found. In the source row, private columns (by name, as inspect finds them, or named in the recipe) show as `(withheld)`.
- The source is read again: `NAME@N` through `ais sources` (SHA-256 checked), a path compared with the receipt's source sha256. Its row is shown only when it still matches (`sha256 ok`); otherwise `changed since delivery`, or `missing`. A pipe's input is not kept, so its cells can't be shown. Hits are gathered first, a line at a time, and each output is let go before any record or source is read; only the source rows the hits need are kept. Measured on a host build against a 61 MB, 1,000,000-cell CSV source and its CSV output: trace peaked at 121 MB (10 columns) and 131 MB (2 columns), where `transform` of the same source peaked at 182 MB and 255 MB.
- Control characters show as `?`. Outputs, sources and receipts.log are read with the 64 MiB cap; a secret path is never read. Without the vault: `trace needs the vault`. For the Agent, trace is a read, like `ais query`.

JSON and JSONL in: inspect, transform and query also read JSONL (NDJSON: one object per line), a JSON array of
objects, or one JSON object. The first non-space character decides: `[` is an array, `{` is JSONL when the first
line closes its object (else one pretty-printed object), anything else is CSV; `--input csv|json|jsonl` overrides.
Nested objects flatten to dotted names (`price.amount`); arrays stay as JSON text, with a note; numbers keep their
digits (`000731`, 30-digit integers, no floating point). Names are the union of every record's keys, in first-seen
order. A missing key is an empty cell, `null` is `NA`, and both are counted: `s.jsonl: jsonl, 4 records, 6 missing
key(s) left empty, 1 null(s) as NA` on stderr, and an `"input"` member in `--json`. Bad JSON names its line
(`line 3: unexpected ...`); when the format was detected, not given, the error adds `(use --input csv if this is
CSV)`. Line breaks inside values and names become spaces, with a note. A name that appears twice after flattening
(`{"a.b":1,"a":{"b":2}}`) is refused: `key a.b appears twice after flattening`. Limits: at most 1024 columns (`more
than 1024 columns; at most 1024`), at most 1,000,000 cells as for CSV, counted as each record is read at the width so far (a record with no keys,
`{}`, counts as one),
a JSON document (not JSONL) at most 2 MiB, and at most 1,000,000 values in one document or JSONL line (`more than
1000000 values; at most 1000000`). Measured at these caps (host build), a 64 MiB JSONL file peaks at about 285 MB
through query, and refused files (60 MB of `{}` lines, one 64 MiB JSONL line of `[0,0,..]`) at about 85 MB and 130 MB. The records become CSV text before the usual
typing, so a JSONL column types exactly like the same CSV column. This is `src/records.rt`, partly proven.

`--format jsonl` (or `ndjson`) writes one object per line, every value a JSON string exactly as the cell reads
(`{"sku":"000731","qty":"3"}`), for the last stage of a pipe, `ais query` and `transform --out`. A query that feeds
a pipe still sends CSV:

    ais query s.jsonl --where 'qty > 2' | ais query --where 'price.amount > 6' --format jsonl
Demo files are in `/samples` on the image. Spec: docs/specs/2026-12-20-ais-inspect-design.md.
`make-usb-image.sh` adds the vault partition; `--keep-vault OLD.img` keeps an existing one.
The boot (RSH) partition is 1 GiB (`RSH_SECTORS=2097152`). `--browser out/browser-m2.sqfs` puts the
browser's squashfs in its top folder; PID 1 mounts the partition read-only, checks the file against the
sha256 lock in the initramfs once per boot, and uses it with no install step. A new browser bundle comes
with a new image (written with `write-stick.sh --keep-vault`), because the lock in the initramfs names the
one bundle the image accepts. `ais browser install` copies that same bundle into the vault: a fallback for
a missing or damaged boot copy, not a way to install a newer one. `write-stick.sh --keep-vault` refuses a stick whose RSH partition
is a different size: sticks written before the 1 GiB change (67 MiB) need one full write, which erases the
vault.

### Browser

Ctrl+B shows Chromium on tty3; Ctrl+Alt+F1 goes back to aisui. **Chromium is not Rattle and is not proven**, and
neither are cage, seatd, mesa or any library in the bundle. Rattle code starts, jails, limits and stops them.

- **Where it comes from:** Arch Linux packages from one Arch Linux Archive day (`boot/browser/packages-m2.lock`:
  2026-12-25, chromium 159.0.8154.112-1, 219 packages with name, version, file and sha256; `wlr-randr` was
  added by hand later, from the same day).
  `boot/build-browser.sh --m2` fetches exactly those files, checks each sha256, and packs a squashfs
  (`out/browser-m2.sqfs`, 361.5 MiB; 1.03 GB unpacked) and a lock (name, version, snapshot date, size, sha256)
  that goes into the initramfs. PID 1 refuses a squashfs whose sha256 differs. The build also compiles the
  GSettings schemas, the MIME database and the icon caches with the host's `glib-compile-schemas`,
  `update-mime-database` and `gtk-update-icon-cache`, and keeps `bwrap` (gdk-pixbuf's image loader runs in it),
  so the bytes of the squashfs depend on those host tools.
- **Profile:** `/vault/browser/profile` (inside the vault, so encrypted at rest when sealed), seen by Chromium as
  `/home/web`; downloads go to `/vault/downloads`. The profile counts as a secret: `cat` refuses it, and
  `ais act` refuses any command that names it (typed by Control or asked for by the model), as for
  `/vault/secrets`. Policy: en-US only, no saved passwords, no extensions, no `file://`, DevTools allowed, one
  profile (`--profile-directory=Default`; no "Who's using Chromium?" picker, no adding people, no guest mode).
- **Uploading files:** a web page's "attach file" opens GTK's file chooser. Put files in `/vault/uploads`
  (root's, 0755): Chromium sees it read-only as `/home/web/Uploads`, next to `/home/web/Downloads`. Anything in
  `/vault/uploads` can be read by the browser at any time, by any page or a compromised browser process, not
  only through "attach file": put only what may leave the machine there. The Agent's writes there follow its
  usual rules (they are not Control's alone). PID 1 never follows a link where the profile's `Downloads` or
  `Uploads` folder should be: it removes the link and makes the folder.
- **Limits:** it needs 2.5 GiB of memory and 256 MiB free in the vault, or it does not start and says why. Its
  cgroup has `memory.max` 2 GiB and no `memory.high`: with no swap, throttling at `memory.high` can stall the
  browser, while at `memory.max` the kernel's OOM killer ends a process in the cgroup (usually a tab's renderer,
  which Chromium shows as a crashed tab). `pids.max` is 4096 (threads count; a few tabs already reach about 300).
  The HTTP cache is 160 MB in the jail's 256 MiB `/tmp` (RAM, counted in `memory.max`; nothing cached reaches
  the stick). The kernel needs `CONFIG_USER_NS=y` for Chromium's sandbox.
- **What `ais browser status` shows while it runs:** a `renderer:` line (below) and a `cgroup:` line: how often
  the cgroup reached `memory.max`, OOM kills, `memory.high` events (none expected) and its most tasks
  (`pids.peak`). The log's `rsh:` lines (shown first by `ais browser log`) give the scale, the CPU clock driver
  and governor, the DNS servers and the uptime at each start. The kernel's default cpufreq governor here is
  `userspace`, which leaves the clock where the firmware left it: at each start PID 1 switches it to
  `schedutil` when the driver offers it (with `intel_pstate` in active mode the choices are `powersave` and
  `performance`, and it is left alone). Images from `make-usb-image.sh` boot with `iwlmvm.power_scheme=1`
  (the Wi-Fi card does not nap between packets; more battery, less latency).
- **Jail init:** the jail's PID namespace has a small init from rsh as its PID 1. It reaps every process that ends
  there (cage reaps only Chromium), passes SIGTERM on to cage, and ends with cage's status.
- **Scale:** cage's output scale comes from the screen's EDID (its first timing's width in pixels and
  millimetres): from 140 dpi 1.5, from 200 dpi 2 (the Surface Pro 7, 267 dpi), from 300 dpi 3, else 1 (QEMU).
  `browser_scale=1.25` (0.5 to 4, at most two decimals) in ais.conf overrides it; other values are ignored and
  the log says so. It applies at the next start of the browser. cage runs a bash line that sets it with
  `wlr-randr --output NAME --scale S` and then starts Chromium, which fills the screen at that scale.
  (`--force-device-scale-factor` instead drew a 2x window in the top-left quarter.) Chromium is maximized, not
  full screen, so the address bar stays; F11 toggles full screen. Its tab strip keeps a close button: closing
  Chromium counts as a crash, and PID 1 starts it again.
- **GPU:** cage draws with GLES2 on mesa (`iris` on the Surface) and Chromium with ANGLE on the same mesa,
  through `/dev/dri/renderD128` (group `render`, 0660; the jail's uid 1100 is in that group). PID 1 falls back to
  software (cage `WLR_RENDERER=pixman`, Chromium `--disable-gpu`) only when cage's log says it could not make its
  GLES2 renderer; Chromium crashes never take the GPU away, and `ais browser show` tries the GPU again.
  `ais browser status` shows a `renderer:` line: the GPU cage found (`GL renderer: ...` in the log; shown only
  when it is at most 48 characters of letters, digits, spaces and `._()/-`, else `GPU (name hidden)`, because
  the log is also Chromium's output) or software, and whether Chromium's GPU process gave up. `chrome://gpu` shows the rest. Checked in QEMU with virgl
  (`virtio-gpu-gl-pci`): cage `GL renderer: virgl (...)`, Chromium "Hardware accelerated" on ANGLE/mesa. Not
  checked on i915.
- **Log:** seatd's, cage's and Chromium's output goes to `/run/ais/log/browser.log`, on a 2 MiB tmpfs of its own
  (RAM only: emptied by `ais browser show`, cut back past 1 MiB, gone at power off). `ais browser log` shows rsh's
  own lines (up to 8, such as `rsh: browser scale ...`, which says which scale was used and why), then the
  last 60 lines, in any shell, with control characters as `?`. Web pages can put text in it: the Agent may
  run it only with Control's approval, and its output reaches the model between untrusted markers with a fresh
  nonce, as mail does.
- **Shutdown:** `poweroff` and `reboot` ask Chromium to close (`Browser.close` on its debugging pipe; there is
  no TCP debugging port), wait up to 5 s, then stop it, and only then sync the disks and power off. The vault is not unmounted or
  locked: its data is synced like the rest.
- **Age:** 30 days after the snapshot date, `ais browser status` and Ctrl+B say `browser N days old: security
  updates pending`, and Chromium opens a warning page first.
- **Updating:** `boot/build-browser.sh --relock-m2 YYYY-MM-DD` writes a new lock from that day's archive, then
  `--m2` builds the bundle, then a new image with `--browser` is written with `write-stick.sh --keep-vault`.
  The profile stays in the vault.
- Checked in QEMU only (software rendering, and virgl for the GPU path), not on the Surface. Spec and measurements:
  docs/superpowers/specs/2026-12-26-browser-design.md.

Forgot the code? Mount the stick's AIS-VAULT partition on another machine and delete `ais.conf`.

Host tests: `tests/run.sh` (rustc; vault test needs mkfs.ext4). Design: docs/specs/.

## License

Apache License 2.0. See [LICENSE](LICENSE).
