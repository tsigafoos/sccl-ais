#!/usr/bin/env bash
# Builds the AIS installer ISO (archiso releng + pkg/iso overlay + ais install) without root on the
# host: mkarchiso runs in a rootless podman container (Arch, pinned to pkg/archive.date). Rootless
# podman cannot mount devtmpfs or sysfs, so pacstrap/arch-chroot in the container are patched to
# bind-mount the container's /dev and /sys instead (as pacstrap's own -N mode does).
#
#   boot/build-iso.sh            needs out/ais-*.pkg.tar.zst (boot/build-ais-pkg.sh) and out/rsh-rattle
#
# Writes out/ais-installer-DATE-x86_64.iso (DATE = pkg/archive.date) and out/ais-installer.log.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
date=$(cat "$here/pkg/archive.date")
pkgfile=$(ls "$here"/out/ais-*-x86_64.pkg.tar.zst | tail -1)
[ -f "$pkgfile" ] || { echo "no ais package in out/ (boot/build-ais-pkg.sh)" >&2; exit 1; }
[ -x "$here/out/rsh-rattle" ] || { echo "no out/rsh-rattle (boot/build-rattle.sh)" >&2; exit 1; }
# Pinned by digest (pulled 2026-12-27); its packages are then moved to the archive date with -Syuu.
image=docker.io/library/archlinux@sha256:4d20337386fe97f8da4f9815250ea19adbb813db31a8e2cf47d9c8dceefd6c7b
podman pull -q "$image" >/dev/null
podman run --rm --privileged \
  -v "$here/pkg:/ais/pkg:ro" -v "$here/out:/ais/out" -e DATE="$date" -e PKG="$(basename "$pkgfile")" \
  "$image" bash -euo pipefail -c '
    echo "Server = https://archive.archlinux.org/repos/${DATE//-//}/\$repo/os/\$arch" > /etc/pacman.d/mirrorlist
    # The archive is one server and stalls at times: no stall timeout, and three tries.
    sed -i "s/^#DisableDownloadTimeout/DisableDownloadTimeout/" /etc/pacman.conf
    grep -q "^DisableDownloadTimeout" /etc/pacman.conf || sed -i "/^\[options\]/a DisableDownloadTimeout" /etc/pacman.conf
    for try in 1 2 3; do pacman -Syuu --noconfirm archiso >/dev/null && break; [ $try = 3 ] && exit 1; sleep 10; done
    for f in /usr/bin/pacstrap /usr/bin/arch-chroot; do
      sed -i -e "s|chroot_add_mount udev \"\$1/dev\" -t devtmpfs -o mode=0755,nosuid|chroot_add_mount_lazy /dev \"\$1/dev\" --rbind|" \
             -e "s|chroot_add_mount sys \"\$1/sys\" -t sysfs -o nosuid,noexec,nodev,ro|chroot_add_mount_lazy /sys \"\$1/sys\" --rbind|" \
             -e "s|chroot_add_mount devpts \"\$1/dev/pts\".*|true \&\&|" -e "s|chroot_add_mount shm \"\$1/dev/shm\".*|true \&\&|" "$f"
      grep -q "chroot_add_mount_lazy /dev" "$f" || { echo "could not patch $f" >&2; exit 1; }
    done
    p=/tmp/profile
    cp -r /usr/share/archiso/configs/releng "$p"
    cp -r /ais/pkg/iso/airootfs/. "$p/airootfs/"
    # The same for the image build and for pacstrap on the live system (ais install).
    sed -i "/^\[options\]/a DisableDownloadTimeout" "$p/pacman.conf"
    install -Dm644 "$p/pacman.conf" "$p/airootfs/etc/pacman.conf"
    sed -i -e "s/^iso_name=.*/iso_name=\"ais-installer\"/" -e "s/^iso_label=.*/iso_label=\"AIS_${DATE//-/}\"/" \
           -e "s/^iso_version=.*/iso_version=\"$DATE\"/" -e "s/^iso_application=.*/iso_application=\"AIS installer\"/" \
           -e "s|^file_permissions=(|file_permissions=(\n  [\"/usr/bin/rsh\"]=\"0:0:755\"|" "$p/profiledef.sh"
    # Serial console as well as the screen (QEMU tests); tty0 last, so it stays /dev/console.
    grep -rl "archisosearchuuid=%ARCHISO_UUID%" "$p/grub" "$p/efiboot" "$p/syslinux" | while read -r f; do
      sed -i "s/archisosearchuuid=%ARCHISO_UUID%/& console=ttyS0,115200 console=tty0/" "$f"
    done
    install -Dm755 /ais/out/rsh-rattle "$p/airootfs/usr/bin/rsh"
    ln -s rsh "$p/airootfs/usr/bin/ais"
    install -Dm644 -t "$p/airootfs/usr/share/ais" /ais/pkg/ais.packages /ais/pkg/ais.units /ais/pkg/archive.date
    install -Dm644 "/ais/out/$PKG" "$p/airootfs/usr/share/ais-install/$PKG"
    rm -f /ais/out/ais-installer-*.iso
    mkarchiso -v -w /tmp/work -o /ais/out "$p"
  ' > "$here/out/ais-installer.log" 2>&1 || { tail -20 "$here/out/ais-installer.log" >&2; exit 1; }
ls -la "$here"/out/ais-installer-*.iso
