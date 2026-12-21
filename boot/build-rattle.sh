#!/usr/bin/env bash
# Builds rsh with the real Rattle compiler. Run it on the build box (x86-64 Linux)
# where Rattle was bootstrapped. Copies src/, c/ and BUILD.bazel into the Rattle
# tree as samples/rsh, builds it with Bazel, and copies the binary out.
#
#   boot/build-rattle.sh [OUT]       default out/rsh-rattle
#
#   RATTLE_TREE  Rattle checkout holding samples/ (default ~/Work/rattle_sample/rattle/rattle)
#   RATTLE_PATH  dirs put first on PATH: GNU coreutils + bazelisk
#                (default ~/Work/rattle_sample/gnubin:~/.local/bin)
#
# The result is dynamic (glibc, libgcc_s, ld-linux). build-initramfs.sh with
# --curl or --net-tools already ships those libraries; pass the binary as RSH.
# Today it compiles but is not proven: the verdict says "No theorem covers the executable".
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$here/out/rsh-rattle}
tree=${RATTLE_TREE:-$HOME/Work/rattle_sample/rattle/rattle}
export PATH="${RATTLE_PATH:-$HOME/Work/rattle_sample/gnubin:$HOME/.local/bin}:$PATH"
[ -d "$tree/samples" ] || { echo "no Rattle tree at $tree (set RATTLE_TREE)" >&2; exit 1; }
dest="$tree/samples/rsh"
rm -rf "$dest"
mkdir -p "$dest"
cp -r "$here/src" "$here/c" "$here/proofs" "$here/BUILD.bazel" "$dest/"
(cd "$tree" && bazel build //samples/rsh)
mkdir -p "$(dirname "$out")"
install -m 0755 "$tree/bazel-bin/samples/rsh/rsh" "$out"
echo "wrote $out"
