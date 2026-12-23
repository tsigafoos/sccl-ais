# Quotes, Pipes, JSON/JSONL Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development. Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- The shell gets quoted words (`'...'` and `"..."`).
- `ais` data commands can be piped into each other without forking (`ais query a.csv --where "x > 1" | ais transform --stdin ...`).
- `ais inspect`, `ais transform` and `ais query` read JSONL, JSON arrays and single JSON objects as well as CSV.
- They can write `--format jsonl`.

**Architecture:** this follows section 2 of the spec.
- A pure, proven `src/lex.rt` splits a line into words and pipe marks.
- `main.rt` runs a pipeline in-process. Each stage's stdout is captured with the existing `sys::capture` and handed to the next stage as its `--stdin` bytes, through a thread-local or a field that `ais.rt` `read_data` reads when FILE is `--stdin`.
- A pure, proven `src/records.rt` turns JSON or JSONL bytes into the same header and rows that the CSV path gives to `transform::transform`. The simplest join point is CSV text, which reuses all existing typing.

**Spec:** `docs/superpowers/specs/2026-12-22-terminal-data-design.md`, section 2 and the rules for every command. Tim approved the order on 2026-12-22 and asked on 2026-12-23 to keep working through the plan, testing each section before moving on.

## Global Constraints (from the spec)

- **Quotes:** port the `'...'` and `"..."` lexing from `next/main.rt` (`/home/tim/Work/rattle_sample/shell/next/main.rt`, `fn lex`). Nothing else from `next/` comes along.
  - An unclosed quote gives the error `missing closing '` or `missing closing "`.
  - `#` outside a word starts a comment.
  - No `$?` expansion and no `<` `>` redirection in this plan.
- **Pipes:** in-process, between `ais` data commands only.
  - The left stage's output is captured as text and becomes the right stage's input.
  - Any number of stages is allowed.
  - There is no fork and no new C import.
  - An external program, or any command other than `ais inspect|transform|query`, in a pipe gives the error `pipes join ais data commands only`.
  - The first stage that fails stops the chain, and the error names that stage: `stage N (ais query): <error>`.
  - Captured output is capped at 64 MiB, the same as `read_data`.
- **`src/records.rt`:** reads JSONL/NDJSON, a JSON array of objects, or one object.
  - The format is detected from the first non-space character: `[` is an array, `{` followed by more `{` lines is JSONL, otherwise CSV. `--input jsonl|json|csv` overrides the detection.
  - Nested objects flatten to dotted names (`price.amount`). Arrays stay as JSON text, and a note is added.
  - JSON numbers stay digit strings, with no float.
  - A missing key and `null` are counted separately. A missing key becomes an empty cell, `null` becomes `NA`, and the counts are reported.
  - It parses with `json.rt`.
- **Output:** `--format jsonl` (alias `ndjson`) on `inspect`, `transform` and `query`, one object per line.
- New pure modules are `#[never_panics]` and proven on OMEN with a negative control. README proof-table rows and counts are updated by hand.
- Never run `boot/proof-status.sh` on the laptop. No sudo. Nothing in `out/` except named test images.
- The Agent path also uses the lexer: words from `ais act ...` keep today's behaviour. Pipes are allowed for the Agent only through the same gate, with each stage classed on its own and the strictest class winning.
- Commit trailers as usual.

---

### Task 1: `src/lex.rt` (proven) and quoted words at the prompt

**Files:** create `src/lex.rt` and `tests/lex_test.rs`; modify `src/main.rt` (~1675, where `line.split_whitespace()` is used) and `tests/run.sh`.

**Interface:**
```rust
pub enum Tok { Word(String), Pipe }
pub fn lex(line: &str) -> Result<Vec<Tok>, String>
```
- [ ] **Tests:**
  - plain words
  - `'a b'` and `"a b"` as one word
  - adjacent quoting `a"b c"d` gives `ab cd`
  - an empty quoted string `''` gives an empty word
  - an unclosed quote gives an error
  - `#` comments, including `a#b` staying one word
  - `|` with and without spaces
  - a `|` inside quotes stays literal
  - tabs
  - unicode
- [ ] Implement, then prove on OMEN with a negative control.
- [ ] Wire it into the prompt. A line with no `Pipe` runs as today with the lexed words. Lex errors print `rsh: missing closing "`.
- [ ] Commit "shell: quoted words (lex.rt, proven)".

### Task 2: In-process pipes between ais data commands

**Files:** `src/main.rt` (pipeline runner) and `src/ais.rt` (`read_data` accepts `--stdin`, and the inspect, transform and query usage texts allow `--stdin` in the FILE position).

- [ ] Split the tokens into stages at `Pipe`. Check that every stage is `ais inspect|transform|query`; otherwise give the exact error from the constraints.
- [ ] For each stage except the last, capture stdout with `sys::capture` (as `agent_act` does) into a temp file in /tmp, cap it at 64 MiB, and pass the bytes to the next stage as stdin data. The first stage reads its own FILE. Use an explicit `--stdin` in later stages, and if a later stage has no FILE, insert `--stdin`.
- [ ] Return the error for the first failing stage, and stop.
- [ ] Policy: the Agent's `ais act A | B` classes each stage separately, and the strictest disposition wins. Add a test.
- [ ] Tests:
  - the stage split and validation, kept pure and in `lex.rt` if possible, e.g. `pub fn stages(toks) -> Result<Vec<Vec<String>>, String>`
  - a stand-in pty drive of a 3-stage pipe on the spec's supplier sample (`tests/data/` already has CSV samples; use one)
- [ ] Commit "shell: in-process pipes between ais data commands".

### Task 3: `src/records.rt` (proven) and JSONL in and out

**Files:**
- Create `src/records.rt` and `tests/records_test.rs`.
- Modify `src/ais.rt`: `read_data`, or a small `load` that turns JSON into CSV text before `transform::transform`; add the `--input` flag.
- Modify `src/format.rt` or the output paths: add `jsonl`.
- Modify the README.

**Interface:**
```rust
pub enum Kind { Csv, Json, Jsonl }
pub fn detect(bytes: &[u8]) -> Kind
pub struct Table { pub header: Vec<String>, pub rows: Vec<Vec<String>>, pub missing: usize, pub nulls: usize, pub notes: Vec<String> }
pub fn read(bytes: &[u8], kind: Kind) -> Result<Table, String>
pub fn to_csv(t: &Table) -> String   // RFC 4180 quoting
```
- [ ] **Tests:**
  - JSONL with a missing key vs `null`
  - nested objects flatten
  - array values kept as JSON text, with a note
  - big numbers and leading zeros stay exact strings (`000731`)
  - a JSON array of objects
  - a single object
  - a blank line in JSONL is skipped
  - bad JSON on line N gives an error naming line N
  - mixed key order: the union of keys, in first-seen order
  - CSV passthrough via detect
- [ ] Implement, then prove with a negative control.
- [ ] Wire it into inspect, transform and query, with `--input` and auto-detect. Report the missing and null counts on stderr, and in `--json`.
- [ ] Add `--format jsonl` (`ndjson`): one JSON object per line, with values as JSON strings. Use the existing format/json helpers.
- [ ] Do a stand-in drive. A JSONL file through `ais query ... --format jsonl | ais query --stdin --where ...`.
- [ ] Update the README: quotes, pipes, JSONL, the module rows and the counts.
- [ ] Commit "data: records.rt (JSON/JSONL in), --format jsonl".

### Task 4: Test image

- [ ] The controller builds `out/data-test.img`. A Surface check for Tim:
  - `ais query /vault/x.csv --where "name contains 'a b'"`
  - a 2-stage pipe
  - a JSONL file
