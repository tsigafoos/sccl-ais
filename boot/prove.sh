#!/usr/bin/env bash
# Proves one pure module of src/ on its own with the real Rattle compiler, the way a
# reader checks the claim "sntp.rt proves". Run it on the Rattle build box.
#
#   boot/prove.sh sntp            proves src/sntp.rt (plus any modules named after it, and those it uses)
#
#   RATTLE_TREE, RATTLE_PATH      as in build-rattle.sh
#
# It copies the module(s) into the Rattle tree as samples/ais_prove, with an empty main and
# proofs/Lib.antt naming Rattle's `auto` as the default tactic, then runs `bazel build`, which
# checks every proof goal and the verdict. Success ends in "Build completed successfully".
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: boot/prove.sh MODULE [MODULE...]" >&2; exit 2; }
here=$(cd "$(dirname "$0")/.." && pwd)
tree=${RATTLE_TREE:-$HOME/Work/rattle_sample/rattle/rattle}
export PATH="${RATTLE_PATH:-$HOME/Work/rattle_sample/gnubin:$HOME/.local/bin}:$PATH"
[ -d "$tree/samples" ] || { echo "no Rattle tree at $tree (set RATTLE_TREE)" >&2; exit 1; }
dest="$tree/samples/ais_prove"
rm -rf "$dest"
mkdir -p "$dest/src" "$dest/proofs"
# const_eval as in BUILD.bazel: setup.rt's screens are a `pub const` table of &str.
printf 'load("@rattle//bazel:rules.bzl", "rattle_binary")\n\nrattle_binary(\n    name = "ais_prove",\n    const_eval = True,\n    deps = ["@rattle//library/std"],\n)\n' > "$dest/BUILD.bazel"
echo 'pub from Rattle.core.specs.Lemmas.Auto use auto as default_tactic' > "$dest/proofs/Lib.antt"
: > "$dest/src/main.rt"
# Each module brings the modules it names with `use crate::X`, and theirs in turn (ui needs station,
# which needs editor's Key).
mods=$(printf '%s\n' "$@")
while :; do
  more=$(for m in $mods; do echo "$m"; sed -n 's/^use crate::\([a-z0-9_]*\).*/\1/p' "$here/src/$m.rt"; done | awk '!seen[$0]++')
  [ "$more" = "$mods" ] && break
  mods=$more
done
for m in $mods; do
  cp "$here/src/$m.rt" "$dest/src/"
  echo "mod $m;" >> "$dest/src/main.rt"
done
printf '\nfn main() {}\n' >> "$dest/src/main.rt"
cd "$tree" && bazel build //samples/ais_prove
