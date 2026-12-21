#!/usr/bin/env bash
# Host tests for the AIS modules, compiled with plain rustc (no Rattle, no QEMU).
#   tests/run.sh            all
#   tests/run.sh seal       one (tests/seal_test.rs)
# vault_test needs mkfs.ext4 (e2fsprogs).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
names=${1:-"seal conf report zones wizard vault policy missions intel inspect transform format lineedit net agent link skills pair"}
for n in $names; do
  rustc --edition 2024 --test -A dead_code "$here/${n}_test.rs" -o "$out/$n" 
  "$out/$n" -q
done
