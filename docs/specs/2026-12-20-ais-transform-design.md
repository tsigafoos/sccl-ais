# `ais transform`, Design

Date: 2026-12-20 · Status: approved direction (Tim: data v1 = ingest → identify → transform → format → output)

## Goal
Second data slice. Apply a recipe to a delimited file and show exactly what would come out, before anything
is written. Preview only: WRITTEN is always 0. Format and Output (writing through `ais act`) come next.

`ais transform FILE [--recipe PATH] [--dates auto|dmy|mdy] [--locale auto|dot|comma] [--drop COLS]
[--rename old:new,..] [--na blank|keep] [--private COLS] [--rows N] [--json]`

## Recipe
`key=value` lines (same format as ais.conf), so a recipe can live in `/vault/recipes/`. Flags add to or override it.
Keys: `dates`, `locale` (alias `decimal`), `drop`, `rename` (`old:new,..`), `na`, `private`.
Unknown keys, bad values, and names that aren't columns are errors. A typo never passes silently.

## Rules per column type (from `ais inspect`)
| type | output |
|---|---|
| identifier, text | kept exactly (trimmed) |
| integer | as is, leading `+` dropped |
| decimal | dot form (`12,50` → `12.50`); digits kept, no floating point |
| money | `NAME` amount (dot form) + `NAME_currency` |
| quantity per unit | `NAME_qty` + `NAME_unit` (`12/case` → `12`, `each/case`) |
| date | ISO `YYYY-MM-DD`; 2-digit years 00–69 → 20xx, 70–99 → 19xx; impossible dates (31/02) held |
| boolean | `true` / `false` |
| NA markers | empty (`na=blank`, default) or kept (`na=keep`) |

## Held, never guessed
- Rows `inspect` holds (DATE_ORDER_UNKNOWN, MISSING_VALUE, FIELD_COUNT) stay held until the recipe settles them.
- A cell that doesn't fit its column's type is held as DOES_NOT_FIT.
- Column-level problems block the whole plan (READY 0): AMBIGUOUS_DECIMAL (set `locale`), MIXED_UNITS.

## Preview
One line per column: rule plus the first before → after. Then the first N output rows (default 10), held rows,
and `ROWS · READY · HELD · WRITTEN 0`. Restricted columns show `(withheld)` in text and JSON.
`--json`: `{file, header, changes[], preview[{source_row,cells}], held[], blockers[], restricted[], rows{..}}`.

## Boundaries
Observe class in the discretion gate (reads only). Same 64 MiB limit as inspect.
