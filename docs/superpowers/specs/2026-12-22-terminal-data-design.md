# Terminal data commands: query, pipes, JSON/JSONL, join, diff, trace, sources

Date: 2026-12-22. Status: approved design, not started. This builds on the "Data as an operating system service" report (20 December 2026). It keeps that report's contract and behavior, but implements everything in Rattle. SQLite, DuckDB, Arrow and the other outside packages wait.

## Starting point

These already exist, pure and with no floating point:
- `ais inspect`: types the columns of a CSV or TSV file, and holds ambiguous values.
- `ais transform`: cleans values by a recipe, and previews before writing.
- `format.rt`: output as CSV, JSON or Markdown.
- Receipts, the paper trail, and `undo`.

The shell has no quotes or pipes yet; words split on spaces.

## Rules for every command

- Read-only unless the command says otherwise.
- The readable form goes to stdout and counts or progress go to stderr. `--json` or `--format jsonl` give the same content for Agents.
- Exact values: decimals are digit strings, and there is no floating point.
- Held, empty, NA, missing and `null` values are counted separately, never silently dropped or treated as 0.
- New pure modules aim at `#[never_panics]` and get a row in the README proof table. `main.rt` and `ais.rt` handle the wiring only.

## 1. `ais query`

```
ais query FILE|--stdin [--where EXPR]... [--select a,b] [--group-by col]
          [--agg sum:price,count,min:date,max:qty,avg:price] [--sort col[:desc]]
          [--limit N] [--format table|csv|json|jsonl] [--json]
```

- **Input:** typed by `inspect` and `transform` (`--dates` and `--locale` as there). Held rows are left out of the results, and their count is reported.
- **`--where`:** `= != < <= > >=`, `contains`, `starts-with`, `is empty`, `and`, `or` and `not`. It compares a column with a column or a literal, by type:
  - decimals and money: exact
  - dates: ISO order
  - text: bytes

  Money in different currencies gives `CURRENCY_MIX`.
- **Aggregates:** `count`, `sum`, `min`, `max`, `avg`. `sum` is exact. `avg` gives a fixed number of digits, rounded half-even, and the output says so.
- **`--json` output:** `{query, rows:{read,matched,held}, columns:[{name,type}], results:[...]}`.
- **Modules:** `src/decimal.rt` (exact add, compare, multiply and divide at a declared scale) and `src/query.rt` (expression parser and evaluator).

## 2. Quotes, pipes, JSON/JSONL

- **Quotes:** port the `'...'` and `"..."` lexing from `next/main.rt` into `main.rt`. Nothing else from `next/` comes along.
- **Pipes, in-process, between `ais` data commands only:**
  - The left command's output is captured as text and becomes the right command's input (`--stdin`). Any number of stages works.
  - No fork, so no new C imports.
  - An external program in a pipe gives the error "pipes join ais data commands only".
  - The first stage that fails stops the chain, and the error names that stage.
- **`src/records.rt`:** reads JSONL (also called NDJSON), a JSON array of objects, or one object. The format is detected from the first character, or set with `--input jsonl|json|csv`.
  - Nested objects flatten to dotted names (`price.amount`). Arrays stay as JSON text, with a note.
  - JSON numbers stay digit strings. A missing key and `null` are counted apart. It parses with `json.rt`.
- **Output:** `--format jsonl` (or `ndjson`) on `inspect`, `transform` and `query`.

## 3. Later commands

- **`ais join A B --on key [--left]`:**
  - Exact key matching with no coercion, so `000731` never matches `731`.
  - A duplicate key on either side gives `DUPLICATE_KEY` and the rows involved.
  - Clashing column names get an `a.` or `b.` prefix.
- **`ais diff OLD NEW --key k [--threshold col:5%]`:**
  - Reports rows added, removed and changed per field, with the exact difference and percentage.
  - The threshold marks a row for review; it never rejects the row.
- **`ais trace VALUE`:**
  - Shows the source file, row and cells, the recipe and its version, and each step.
  - Lineage is recorded per output column, plus per-cell exceptions only, stored with the receipts.
- **`ais sources`:**
  - `add NAME FILE` records a revision: SHA-256, time, and the column summary from `inspect`.
  - `ais sources`, `show NAME`, and `NAME@rev` work wherever a file name does.
  - Plain files under `/vault/sources/`. This needs SHA-256 from TLS stage 2.

## Order, interleaved with the native TLS track (`2026-12-22-native-tls-design.md`)

1. Data: `decimal.rt` and `ais query`.
2. Data: quotes, pipes, `records.rt`, and JSONL output.
3. TLS stage 1: TCP and HTTP/1.1.
4. Data: `join`, then `diff`.
5. TLS stage 2: crypto primitives.
6. Data: `trace`, then `sources`.
7. TLS stages 3 to 5: TLS 1.3, TLS 1.2, then the switch away from curl.

Each item is one or more PRs. Every PR keeps `tests/run.sh` passing and `boot/build-rattle.sh` building.

## Testing

- **Host suites:** `query_test.rs`, `records_test.rs`, `pipe_test.rs`, `join_test.rs`, `diff_test.rs` and `trace_test.rs`. Each covers the supplier sample from the report, plus:
  - leading zeros, NA and `null`
  - currency mixes, ties, duplicate keys
  - unclosed quotes, a 3-stage pipe
  - big numbers
- **Proofs:** `boot/prove.sh` for `decimal`, `query` and `records`, and for each later pure module.
- **Hardware:** a QEMU run, then a Surface run of the supplier mission done entirely in the terminal with AI turned off.
