# Station instruments (TUI phases 03 + 05 + 06) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Station panels host instruments: a strict manifest format (phase 03), built-in instruments for existing AIS services (phase 05), and a library plus saved layouts (phase 06).

**Architecture:** AIS compiles everything in. It has no interpreter, so an instrument is a declarative manifest, not code. A manifest names `ais`/shell commands that already exist; their policy class decides what they may do. A proven `src/instrument.rt` parses and checks manifests. Built-in manifests are compiled in. User manifests live in `/vault/instruments/NAME.ais-instrument`. Station panels become generic: Agent, Nano and Terminal stay as they are, and any other panel is an instrument panel.

**Tech Stack:** Rattle (`.rt`), host tests `bash tests/run.sh`, proofs `boot/prove.sh` on OMEN.

**Spec:** Tim's "AIS / TUI Architecture Overview" PDF (2026-12-23), sections 4, 5, 7 and 10 (phases 03, 05 and 06). Chat 2026-12-25: Tim approved the order "03+05+06 together, then 07", and an instrument is a manifest because AIS cannot run new code.

## Global Constraints

- Instrument commands run through the same path as the station Terminal panel, with the same refusals, RLIMIT_FSIZE and capture. An instrument never runs a command whose policy class is above Observe without Tim's yes. Auto-refresh runs only Observe-class commands; a manifest that asks to auto-refresh anything else is refused at load.
- Manifest text is untrusted, because the Agent will write manifests in phase 07. The parser is strict:
  - at most 16 KiB
  - at most 8 commands
  - no control characters
  - a name of `[a-z0-9-]{1,32}`
  - an unknown key is an error naming the line
- Output shown in a panel is masked like mail (`mime::shown`) and wrapped. At most 2,000 lines / 1 MiB per panel, like the Terminal scrollback.
- Memory: at most 6 open panels. Refresh at most every 2 s, default 30 s.
- `#[never_panics]` rules: get() not indexing; checked or saturating arithmetic; no unwrap; nested if let; no BTreeMap; no Iterator::max/min.

## Manifest format (ruling)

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

- `run`: the command whose output fills the panel.
- `refresh`: seconds; 0 means only on `r`.
- `key X`: an action on a key. `{line:N}` puts in the Nth word of the selected output line. An action above Observe goes through the station approval (from feat/station-act).

## Tasks

### Task 1: `src/instrument.rt` (proven) plus tests
**Produces:**
- `pub struct Manifest { name, version, title, about, run, refresh, keys: Vec<(char, String)> }`
- `pub fn parse(text: &str) -> Result<Manifest, String>`
- `pub fn fill(template: &str, line: &str) -> Option<String>`: `{line:N}`; None when word N is missing or holds `;|&$` or a backquote.
- `pub fn auto_ok(class) -> bool`
- `pub const BUILTIN: &[(&str, &str)]`: the built-in manifests as text.

Tests cover: good manifests, every refusal, fill injection, and that every BUILTIN parses.

### Task 2: built-in instruments
Each existing command is reused; only show a missing part as a note.

| Instrument | run | refresh | Keys and notes |
|---|---|---|---|
| system | `ais net status` and memory/CPU | 5 s | Add `ais sys` (Observe) if there is no memory/CPU command: /proc/meminfo, /proc/loadavg, uptime. |
| explorer | `ls -l` of the panel's folder | none | Enter opens a folder or a file in Nano; `u` goes up. |
| data | `ais sources` | none | `o` runs `ais sources show {line:1}`. |
| mail | `ais mail` | 60 s | `o` reads the message. |
| events | tail of papertrail plus receipts | 10 s | |
| assignments | `ais missions` (or what exists) | none | |

### Task 3: station hosts instruments, library, layouts
- Ctrl+P lists Agent, Nano, Terminal and every instrument (built-in and `/vault/instruments`) and opens the chosen one in a new panel.
- The grid splits right or down; at most 6 panels.
- Layout and open instruments are saved in `/vault/station.conf` and restored when station starts.
- `ais instruments` lists them, with source (built-in/vault) and any parse error per file.
- Update README, help and the commands_test.
