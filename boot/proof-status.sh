#!/usr/bin/env bash
# Regenerates the proof table in README.md: proves every src/*.rt module that carries
# #[never_panics] with boot/prove.sh, then rewrites the rows between the proof-status markers.
# Run it on the Rattle build box (same RATTLE_TREE / RATTLE_PATH as prove.sh).
#
#   boot/proof-status.sh          prove, then update README.md
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
readme="$here/README.md"
grep -q '^<!-- proof-status:start -->$' "$readme" && grep -q '^<!-- proof-status:end -->$' "$readme" \
  || { echo "README.md has no proof-status markers" >&2; exit 1; }

rows=$(mktemp)
trap 'rm -f "$rows"' EXIT
others=0
for f in "$here"/src/*.rt; do
  m=$(basename "$f" .rt)
  marked=$(grep -cE '^ *#\[never_panics\]$' "$f" || true)
  if [ "$marked" -eq 0 ]; then others=$((others + 1)); continue; fi
  fns=$(grep -cE '^ *(pub )?fn [a-z_0-9]+' "$f")
  # The module's first doc line, up to its first colon: "DNS (RFC 1035) stub resolver".
  what=$(grep -m1 '^//!' "$f" | sed -e 's|^//! *||' -e 's|:.*||' -e 's|\.$||')
  # Modules it uses (`crate::decimal`) are proved with it, as prove.sh needs them to compile.
  cmd="$m$(grep -oE 'crate::[a-z_0-9]+' "$f" | sed 's|crate::| |' | sort -u | tr -d '\n' || true)"
  if "$here/boot/prove.sh" $cmd > /dev/null 2>&1; then
    if [ "$marked" -eq "$fns" ]; then
      status="**Proven never to panic**: all $fns functions are \`#[never_panics]\`, so every index is in bounds and nothing overflows."
    else
      status="**Proven memory safe; $marked of $fns functions proven never to panic.** Every index is in bounds and nothing overflows; the other $((fns - marked)) have no no-panic contract yet."
    fi
    echo "proved: $m ($marked/$fns)" >&2
  else
    status="**Marked, does not prove yet.** \`boot/prove.sh $cmd\` shows the open goals."
    echo "FAILED: $m" >&2
  fi
  echo "| \`src/$m.rt\`: $what | $status Check it: \`boot/prove.sh $cmd\`. |" >> "$rows"
done
echo "| Other \`src/*.rt\` ($others modules): the shell, AIS, network, vault | **Compiled by Rattle, not yet proven.** The verdict says no theorem covers the executable. |" >> "$rows"

# Inside the markers: keep the table's header and hand-written rows, replace the module rows.
awk -v rows="$rows" '
  /^<!-- proof-status:start -->$/ { inside = 1 }
  /^<!-- proof-status:end -->$/   { inside = 0 }
  inside && /^\| `src\/[a-z_0-9]+\.rt`:/ && /boot\/prove\.sh/ { next } # generated rows only
  inside && /^\| Other `src\/\*\.rt`/ { next }
  { print }
  inside && /^\|---/ { while ((getline l < rows) > 0) print l }
' "$readme" > "$readme.new" && mv "$readme.new" "$readme"
