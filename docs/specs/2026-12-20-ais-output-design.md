# Format + Output (`ais transform --out`), Design

Date: 2026-12-20 · Status: approved direction (Tim: data v1 = ingest → identify → transform → format → output)

## Command
`ais transform FILE [recipe flags] --out PATH [--format csv|json|md] [--replace] [--skip-held]`
Without `--out` it is the preview, as before. `ais receipts [--last N]` lists deliveries.

## Format (src/format.rt, pure)
- **csv**: RFC 4180, comma, `\n`; quoted only when a value holds `,` `"` or a line break. Re-inspecting the output gives the same types.
- **json**: array of objects. Integers and decimals are JSON numbers written digit for digit (`12.50` stays `12.50`). Booleans are `true`/`false`. Empty cells are `null`. Identifiers, dates and text are strings, so `000731` keeps its zeros.
- **md**: GitHub table; numeric columns right-aligned; `|` escaped.
- The format comes from `--format`, or the file extension. Otherwise it's an error.

## Output rules (nothing is written until everything that has to pass does)
1. If anything is BLOCKED (ambiguous decimal, mixed units), nothing is written.
2. If rows are held, nothing is written, unless `--skip-held` is given; then only the ready rows are written.
3. If the target exists, the command refuses unless `--replace` is given. The target can't be the source file.
4. Writes are atomic (temp file + rename).
5. A receipt line goes to `/vault/receipts.log`: time (UTC), target, format, rows, held, sha256 of the output, source, sha256 of the source.
   The papertrail logs the command as usual.

## Discretion gate
`ais transform .. --out NEW` is Reversible. With `--out EXISTING` it is Overwrite. Without `--out` it is Observe.
So the Agent (`ais act`) proceeds or escalates by the standing orders, like `cp`.
