# `ais inspect` for CSV, Design

Date: 2026-12-20 · Status: approved direction (Tim picked this slice) · Source: docs/vision/ais-data-platform.md §2, §5 step 1

## Goal
First data-platform slice, inside rsh, offline, no model: open a delimited text file and report what each
column *means* without changing anything. Never cast, round or guess silently; hold what is ambiguous.

`ais inspect FILE [--json] [--locale auto|dot|comma] [--dates auto|dmy|mdy] [--private COL,..] [--rows N]`

## What it detects
- **Dialect**: delimiter (`,` `;` tab `|`) by the most consistent field count over the first 50 lines; header row;
  quotes (`"…"`, `""` escapes); UTF-8 with BOM stripped; non-UTF-8 or ragged rows reported, not fixed.
- **Column types** (first match over all non-empty cells):
  - `identifier`: digits only and at least one value has a leading zero, or the header says id/sku/code/zip/phone. Kept as text, exact match. Never an integer.
  - `integer`, `decimal`: exact digits; decimal separator from `--locale`, or inferred (`12,50` with a `;` delimiter, or thousands groups) — when both readings are possible the column is held as **AMBIGUOUS_DECIMAL**.
  - `money`: decimal with a currency symbol or ISO code (`€ $ £ ¥`, `EUR USD GBP JPY …`) before or after.
  - `quantity_per_unit`: `N unit/unit` (e.g. `10 pcs/box`) → factor N, unit, per.
  - `date`: ISO `YYYY-MM-DD` unambiguous. `a/b/c` or `a.b.c` or `a-b-c`: DMY if some a > 12, MDY if some b > 12, otherwise **AMBIGUOUS_DATE** with both readings (unless `--dates`).
  - `boolean`: true/false, yes/no, y/n.
  - `text` otherwise.
- **Missing values**: empty, and the markers `NA N/A null NULL - n/a` counted separately (absent ≠ empty ≠ zero).
- **Sensitivity**: header contains note/comment/private/internal/email/phone/ssn/password, or `--private` → `restricted`
  (reported, and later excluded from deliveries and model calls).

## Output
Human: one line per column — name, type, sample, missing count, issues — then a summary
`ROWS 100 · READY 95 · HELD 5 · WRITTEN 0` (a row is held if any of its cells is ambiguous or fails its column type).
`--json`: `{file, dialect, rows:{input,ready,held,written:0}, columns:[{name,type,unit,currency,locale,samples,missing,classification,issues}], held:[{row,column,code,value,choices}]}`.

## Boundaries
Read-only (Observe class, so `ais act ais inspect` proceeds). Max 64 MiB file, 1 MiB line, 4096 columns.
Decimals are carried as digit strings plus scale (no floating point anywhere).

## Rattle note
The rsh build uses a Rust-dialect line splitter (memory-safe by Rattle, tested here). The parked
`rattle_samples/csv` splitter is proved equal to its spec and round-trips exactly; swapping it in is part of the
Rattle compile on OMEN.

## Tests (seeded from the vision doc §2)
SKU `000731` → identifier; `12,50` + `EUR` with `;` → money 12.50 EUR; `10 pcs/box` → factor 10; `04/05/26` →
AMBIGUOUS_DATE, row held; `13/05/26` resolves the column to DMY; `supplier_notes` → restricted; quoted fields with
delimiters and `""`; empty vs NA vs 0; ragged row reported; BOM stripped; 100-row corpus with 3 ambiguous dates and
2 missing pack sizes → READY 95 / HELD 5 / WRITTEN 0.
