#!/usr/bin/env bash
# Builds the AIS kernel: a pinned longterm (LTS) kernel from kernel.org, x86_64_defconfig plus
# boot/kernel/ais.config, everything built in (no modules). Run on the build box (OMEN).
#
#   boot/build-kernel.sh [VERSION]      default: the newest release of the LTS series below that
#                                       kernel.org's checksum list covers
#
# Output: out/kernel/vmlinuz-ais-VERSION, out/kernel/config-ais-VERSION, and out/kernel/vmlinuz-ais
# (a copy of the latest), ready for make-usb-image.sh. The tarball is checked against kernel.org's
# sha256sums.asc before it is unpacked.
#
# Needs: curl, xz, gcc, make, flex, bison, bc, libelf-dev, libssl-dev, perl.
#   sudo apt install build-essential flex bison bc libelf-dev libssl-dev
set -euo pipefail
SERIES=${SERIES:-6.18}   # longterm, supported to 2028-12 (kernel.org/category/releases.html)
here=$(cd "$(dirname "$0")/.." && pwd)
work=${WORK:-$here/out/kernel-src}
dest=$here/out/kernel
mkdir -p "$work" "$dest"
cd "$work"

# kernel.org's signed checksum list can lag a fresh release by a day, so the default version is
# the newest of the series that the list already covers.
probe=$(curl -fsSL https://cdn.kernel.org/pub/linux/kernel/v${SERIES%%.*}.x/sha256sums.asc) \
  || { echo "could not fetch sha256sums.asc from kernel.org" >&2; exit 1; }
ver=${1:-}
if [[ -z $ver ]]; then
  ver=$(grep -o "linux-$SERIES\.[0-9]*\.tar\.xz" <<<"$probe" | sed 's/^linux-//; s/\.tar\.xz$//' | sort -V | tail -1 || true)
  [[ -n $ver ]] || { echo "no $SERIES.y release in kernel.org's checksum list; pass a VERSION" >&2; exit 1; }
fi
major=${ver%%.*}
tar=linux-$ver.tar.xz
base=https://cdn.kernel.org/pub/linux/kernel/v$major.x
echo "AIS kernel: Linux $ver"

if [[ ! -f $tar ]]; then curl -fL -o "$tar.part" "$base/$tar" && mv "$tar.part" "$tar"; fi
curl -fsSL -o sha256sums.asc "$base/sha256sums.asc"
want=$(grep " $tar\$" sha256sums.asc | awk '{print $1}' || true)
[[ -n $want ]] || { echo "$tar is not in kernel.org's sha256sums.asc yet; pass an older VERSION" >&2; exit 1; }
have=$(sha256sum "$tar" | awk '{print $1}')
[[ $want == "$have" ]] || { echo "checksum mismatch for $tar" >&2; rm -f "$tar"; exit 1; }
echo "checksum ok"

[[ -d linux-$ver ]] || tar -xf "$tar"
cd "linux-$ver"
make -s x86_64_defconfig
scripts/kconfig/merge_config.sh -m .config "$here/boot/kernel/ais.config" >/dev/null
make -s olddefconfig
# Report any wanted option that did not stick (renamed or missing dependency).
missing=0
while IFS= read -r line; do
  [[ $line =~ ^(CONFIG_[A-Z0-9_]+)=y$ ]] || continue
  grep -qx "${BASH_REMATCH[1]}=y" .config || { echo "warning: ${BASH_REMATCH[1]} is not =y"; missing=1; }
done < "$here/boot/kernel/ais.config"
make -j"$(nproc)" bzImage
cp arch/x86/boot/bzImage "$dest/vmlinuz-ais-$ver"
cp .config "$dest/config-ais-$ver"
cp "$dest/vmlinuz-ais-$ver" "$dest/vmlinuz-ais"
echo "wrote $dest/vmlinuz-ais-$ver ($(du -h "$dest/vmlinuz-ais-$ver" | cut -f1))"
[[ $missing == 0 ]] || echo "(some options above did not stick; check before relying on them)"
