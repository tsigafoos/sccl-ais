#!/usr/bin/env bash
# Builds rsh with plain rustc instead of Rattle, to test the boot path before the Rattle compiler is ready.
# Same source and C; sys.rt is rewritten by boot/standin-sys.py (rustc cannot pass &[u8] to C
# as Rattle does: each slice becomes a pointer and a length), so it never drifts from the real one.
# This binary has none of Rattle's proofs.
#
#   boot/build-standin.sh [OUT]      default out/rsh-standin
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-out/rsh-standin}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/src" "$(dirname "$out")"
grep -v '^#!\[dialect(Rust)\]' "$here/src/main.rt" > "$work/src/main.rs"
python3 -I "$here/boot/standin-sys.py" "$here/src/sys.rt" | sed -e '/^ *#\[never_panics\]$/d' > "$work/src/sys.rs"
# The other modules (AIS: ais, conf, report, seal, vault, wizard) compile as they are.
for f in "$here"/src/*.rt; do
  # rustc has no #[never_panics] or derive(Drop); drop the Rattle-only attributes.
  case $(basename "$f") in main.rt|sys.rt) ;; *) sed -e '/^ *#\[never_panics\]$/d' -e '/^#\[derive(Drop)\]$/d' -e 's/, Drop)\]/)]/' "$f" > "$work/src/$(basename "$f" .rt).rs" ;; esac
done
gcc -O2 -fno-stack-protector -c "$here/c/rsh_sys.c" -o "$work/rsh_sys.o"
gcc -O2 -fno-stack-protector -c "$here/c/ais_wl.c" -o "$work/ais_wl.o"  # rsh_sys.c calls ais_wl_on/ais_wl_flush
ar rcs "$work/librsh_sys.a" "$work/rsh_sys.o" "$work/ais_wl.o"
rustc --edition 2024 -O -C target-feature=+crt-static -L "$work" -l static=rsh_sys \
  "$work/src/main.rs" -o "$out"
echo "wrote $out"
