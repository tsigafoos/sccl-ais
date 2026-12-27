#!/usr/bin/env bash
# Builds the `ais` pacman package (pkg/ais) with makepkg, as an ordinary user (fakeroot).
#
#   boot/build-ais-pkg.sh [RSH]      RSH default out/rsh-rattle (boot/build-rattle.sh)
#
# Writes out/ais-VERSION-x86_64.pkg.tar.zst.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
rsh=${1:-$here/out/rsh-rattle}
[ -x "$rsh" ] || { echo "no rsh at $rsh (run boot/build-rattle.sh)" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -r "$here/pkg/ais/." "$work/"
cp "$here/pkg/ais.packages" "$here/pkg/ais.units" "$here/pkg/archive.date" "$work/"
install -m755 "$rsh" "$work/rsh"
cp "$here/LICENSE" "$work/LICENSE"
# aisui's fonts (Terminus, OFL): main.rt's FONT_DIR.
install -Dm644 -t "$work/etc/ais/fonts" "$here"/fonts/ter-v16n.psf "$here"/fonts/ter-v24n.psf "$here"/fonts/ter-v32n.psf
install -Dm644 "$here/fonts/OFL.TXT" "$work/usr/share/licenses/ais/terminus-OFL.TXT"
mkdir -p "$here/out"
(cd "$work" && PKGDEST="$here/out" SRCDEST="$work" BUILDDIR="$work/build" makepkg --force --nodeps --noconfirm >&2)
ls "$here"/out/ais-*-x86_64.pkg.tar.zst
