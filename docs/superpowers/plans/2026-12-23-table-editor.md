# Table Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `edit FILE.csv` opens a grid editor (structure only, no formatting): move between cells, edit a cell, add/delete rows and columns, rename a column, save.

**Architecture:** A pure, proven module `src/grid.rt` holds the table state, cursor, scroll and key handling and renders to a string of escape sequences, mirroring `src/editor.rt` (reuse its `Key` and `decode`). `main.rt`'s `edit` routes `.csv` files to the grid and keeps the text editor for everything else and for `edit --text FILE`. CSV parse/write reuse the existing CSV reader and `format` CSV writer; save reuses `save_file` (atomic, journaled, undo works).

**Tech Stack:** Rattle (`.rt`), host tests `tests/*_test.rs` via `bash tests/run.sh`, proofs `boot/prove.sh grid` on OMEN.

**Spec:** Tim's request 2026-12-23 (no written spec): "Nano version of an editable table, not with formatting but organization and structure"; scope chosen: basics only.

## Global Constraints

- Keys: arrows and Tab/Shift+Tab move; Enter starts editing a cell, Enter again commits, Esc cancels the cell edit; Ctrl+S save; Ctrl+Q quit (asks once if unsaved, like `edit`).
- Structure keys (shown in a one-line help bar): Ctrl+N insert row below, Ctrl+D delete row, Ctrl+R insert column right, Ctrl+K delete column, Ctrl+E rename column (edits the header cell). The header row stays fixed at the top.
- No formulas, no types, no sorting, no find (out of scope).
- Wide tables scroll horizontally; a column shows at most 24 chars, cut with `…`; full text kept.
- Control characters in cells shown as `?` on screen (stored unchanged).
- Limits: file at most 1,048,576 bytes and 1,000,000 cells (same bounded read as `edit`); refuse larger with a message pointing to `ais query`.
- Save writes RFC 4180 CSV with the original delimiter; quoting only where needed; file mode kept; via `save_file` so `undo` reverts.
- Agent refused, like `edit`.
- `#[never_panics]` rules: get() not indexing, checked/saturating arithmetic, no unwrap, no BTreeMap.

---

### Task 1: grid.rt (pure, proven) + host tests

**Files:** Create `src/grid.rt`, `tests/grid_test.rs`; register like `editor.rt` in `tests/run.sh`, `src/main.rt`, `boot/prove.sh`.

**Produces:**
- `pub struct Grid` with `pub fn new(rows: Vec<Vec<String>>, width: usize, height: usize) -> Grid` (row 0 = header; ragged rows padded to the widest).
- `pub fn key(&mut self, k: editor::Key) -> Effect` where `Effect` is `None | Save | Quit | Redraw` (reuse `editor::Effect` if its variants fit).
- `pub fn render(&self) -> String` (full-screen frame: header, visible rows, status line `ROW r/R  COL c/C  name  [modified]`, help bar).
- `pub fn rows(&self) -> &Vec<Vec<String>>`, `pub fn modified(&self) -> bool`, `pub fn resize(&mut self, w: usize, h: usize)`.

- [ ] Tests first: moves clamp at edges; Tab wraps to next row; edit+commit changes cell and sets modified; Esc restores; insert/delete row and column (never delete the last column or the header; deleting the only data row leaves an empty row); rename header; horizontal scroll keeps the cursor visible; render cuts at 24 chars with `…` and masks control chars; ragged input padded.
- [ ] Implement; `bash tests/run.sh` all pass; `boot/prove.sh grid` all proven on OMEN.
- [ ] Commit.

### Task 2: wire into edit

**Files:** Modify `src/main.rt` (`edit`), README command list.

- [ ] `edit FILE` where FILE ends `.csv` (case-insensitive) and `--text` absent: bounded read, parse with the existing CSV reader (keep the detected delimiter), refuse over 1M cells, run the grid loop (same raw-mode / key decode / resize handling as the text editor), save via `save_file` with CSV written by the existing writer with that delimiter.
- [ ] `edit --text FILE.csv` opens the text editor.
- [ ] Round-trip test (host): parse → grid → write equals input for a CSV with quotes, commas, newlines in cells.
- [ ] `bash tests/run.sh`; `boot/build-rattle.sh` on OMEN.
- [ ] Commit.
