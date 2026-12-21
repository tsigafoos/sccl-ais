#!/usr/bin/env bash
# Builds rsh with plain rustc instead of Rattle, to test the boot path before the
# Rattle compiler is ready. Same source and C; only sys.rt is swapped for
# standin/sys_rustc.rs, since rustc can't pass &[u8] to C as Rattle does.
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
cp "$here/standin/sys_rustc.rs" "$work/src/sys.rs"
# The other modules (AIS: ais, conf, report, seal, vault, wizard) compile as they are.
for f in "$here"/src/*.rt; do
  # rustc has no #[never_panics] or derive(Drop); drop the Rattle-only attributes.
  case $(basename "$f") in main.rt|sys.rt) ;; *) sed -e '/^ *#\[never_panics\]$/d' -e '/^#\[derive(Drop)\]$/d' -e 's/, Drop)\]/)]/' "$f" > "$work/src/$(basename "$f" .rt).rs" ;; esac
done
gcc -O2 -fno-stack-protector -c "$here/c/rsh_sys.c" -o "$work/rsh_sys.o"
ar rcs "$work/librsh_sys.a" "$work/rsh_sys.o"
rustc --edition 2024 -O -C target-feature=+crt-static -L "$work" -l static=rsh_sys \
  "$work/src/main.rs" -o "$out"
echo "wrote $out"
