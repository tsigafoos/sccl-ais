#!/usr/bin/env bash
# Packs the Rattle shell as /init in an initramfs.
#
#   boot/build-initramfs.sh RSH_BINARY [OUT] [--busybox] [--extra DIR]
#
#   RSH_BINARY  the static rsh executable (bazel-bin/shell/rsh)
#   OUT         output file, default out/initramfs.cpio.gz
#   --busybox   also put a static busybox in /bin with its applets linked
#               (gives grep, sort, vi, ps ... to run from rsh). Leave it out
#               for an all-Rattle userland.
#   --extra DIR copy every file in DIR into /bin (for example the other Rattle
#               samples: fizzbuzz, explorer)
#   --modules KVER  ship the keyboard modules (xhci-pci, usbhid, i2c-hid ...) of
#               /lib/modules/KVER, for USB images. KVER must match the kernel.
#   --vault-tools   ship cryptsetup, mke2fs and sgdisk (with their shared
#               libraries and loader) in /sbin, so the wizard can grow and seal
#               the vault (LUKS2). Taken from the build host.
#   --net-tools     ship wpa_supplicant and wpa_cli (Wi-Fi), from the build host.
#   --tailscale     ship tailscaled and tailscale (from the build host) and its CA bundle.
#   --firmware FILE put FILE in /lib/firmware (repeatable; .zst/.xz are unpacked),
#               e.g. /usr/lib/firmware/iwlwifi-Qu-c0-hr-b0-77.ucode.zst for a Surface Pro 7,
#               plus /usr/lib/firmware/regulatory.db and regulatory.db.p7s (Wi-Fi country rules).
#               A file under a .../firmware/ folder keeps its subfolder: .../firmware/i915/X goes to
#               /lib/firmware/i915/X (the i915 display firmware, i915/icl_dmc_ver1_09.bin on a Surface Pro 7).
#   --browser-lock FILE  put FILE (build-browser.sh's lock) at /etc/ais/browser.lock: the one browser
#               squashfs `ais browser install` accepts.
#
# Needs: cpio, gzip. No root: /dev/console comes from the kernel's built-in
# initramfs, and rsh mounts devtmpfs on /dev at start.
set -euo pipefail

rsh=${1:?usage: build-initramfs.sh RSH_BINARY [OUT] [--busybox] [--extra DIR]}
shift
out=out/initramfs.cpio.gz
if [[ $# -gt 0 && $1 != --* ]]; then out=$1; shift; fi
busybox=0
extra=""
kver=""
vtools=0
ntools=0
tscale=0
firmware=()
block=""
while [[ $# -gt 0 ]]; do
  case $1 in
    --busybox) busybox=1 ;;
    --extra) extra=${2:?--extra needs a folder}; shift ;;
    --modules) kver=${2:?--modules needs a kernel version}; shift ;;
    --vault-tools) vtools=1 ;;
    --net-tools) ntools=1 ;;
    --tailscale) tscale=1 ;;
    --firmware) firmware+=("${2:?--firmware needs a file}"); shift ;;
    --browser-lock) block=${2:?--browser-lock needs a file}; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
  shift
done

if ! file "$rsh" | grep -q 'statically linked\|static-pie'; then
  echo "warning: $rsh may not be static; it must not need a dynamic loader" >&2
fi

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$root"/{bin,sbin,dev,proc,sys,tmp,root,etc,usr/bin}
install -m 0755 "$rsh" "$root/init"
ln -s /init "$root/bin/rsh"
# aisui, the station in pixels: the same program, which PID 1 starts as `aisui --ui` on tty1.
ln -s /init "$root/bin/aisui"
# sleep N: rsh again, run as a program (so Ctrl+C in the Terminal panel ends it, not aisui).
ln -s /init "$root/bin/sleep"
echo "Rattle shell PoC" > "$root/etc/motd"

if [[ $busybox == 1 ]]; then
  bb=$(command -v busybox || true)
  [[ -n $bb ]] || { echo "busybox not found (apt install busybox-static)" >&2; exit 1; }
  file "$bb" | grep -q 'statically linked\|static-pie' || { echo "$bb is not static" >&2; exit 1; }
  install -m 0755 "$bb" "$root/bin/busybox"
  # Link applets, but keep rsh's builtins as rsh's.
  for app in $("$bb" --list); do
    case $app in sh|ash|init|linuxrc) continue ;; esac
    [[ -e $root/bin/$app ]] || ln -s busybox "$root/bin/$app"
  done
fi

if [[ -n $extra ]]; then
  for f in "$extra"/*; do [[ -f $f ]] && install -m 0755 "$f" "$root/bin/"; done
fi

if [[ -n $kver ]]; then
  # Input drivers that Ubuntu builds as modules, dependencies first. Any that are
  # built in (=y) or not installed have no file and are skipped.
  #   xhci: USB 3 controller (QEMU's qemu-xhci and nearly every PC's USB ports)
  #   hid, usbhid, hid-generic: USB keyboards
  #   i2c-hid*: many laptops' built-in keyboards and touchpads
  #   scsi_mod, sd_mod, usb-storage, uas: the USB stick itself, so AIS can find its vault
  #   ahci, nvme: internal disks (a vault may live there later)
  #   ext4 and its helpers: only if this kernel builds ext4 as a module (Ubuntu builds it in)
  mods=(
    drivers/usb/host/xhci-pci-renesas drivers/usb/host/xhci-pci
    drivers/hid/hid drivers/hid/usbhid/usbhid drivers/hid/hid-generic
    drivers/hid/i2c-hid/i2c-hid drivers/hid/i2c-hid/i2c-hid-acpi drivers/hid/hid-multitouch
    drivers/scsi/scsi_mod drivers/scsi/scsi_common drivers/scsi/sd_mod
    drivers/usb/storage/usb-storage drivers/usb/storage/uas
    drivers/ata/libahci drivers/ata/ahci
    drivers/nvme/common/nvme-auth drivers/nvme/host/nvme-core drivers/nvme/host/nvme
    lib/crc16 fs/mbcache fs/jbd2/jbd2 fs/ext4/ext4
  )
  mkdir -p "$root/lib/rsh-modules"
  : > "$root/lib/rsh-modules/order"
  for m in "${mods[@]}"; do
    f=/lib/modules/$kver/kernel/$m.ko.zst
    if [[ -f $f ]]; then
      cp "$f" "$root/lib/rsh-modules/"
      echo "/lib/rsh-modules/$(basename "$f")" >> "$root/lib/rsh-modules/order"
    fi
  done
  echo "modules: $(wc -l < "$root/lib/rsh-modules/order") of ${#mods[@]} found for $kver"
fi

# Copies a binary and every library ldd lists for it (with the loader) to the
# same path in the image, so dynamic tools run from the initramfs.
ship() {
  local bin=$1 dest=$2 lib
  install -D -m 0755 "$bin" "$root$dest"
  for lib in $(ldd "$bin" | grep -o '/[^ ]*' | sort -u); do
    [[ -e $root$lib ]] || install -D -m 0755 "$(readlink -f "$lib")" "$root$lib"
  done
}
# Root certificates for HTTPS (Tailscale's coordination server, the Claude API).
# The host's CA bundle: the first that exists.
ca_bundle() {
  local ca
  for ca in /etc/ssl/certs/ca-certificates.crt /etc/ca-certificates/extracted/tls-ca-bundle.pem /etc/pki/tls/certs/ca-bundle.crt; do
    if [[ -f $ca ]]; then echo "$ca"; return 0; fi
  done
  echo "no CA bundle found on this host (Arch: pacman -S ca-certificates)" >&2
  exit 1
}
ship_ca() {
  local ca
  [[ -f $root/etc/ssl/certs/ca-certificates.crt ]] && return 0
  ca=$(ca_bundle)
  install -D -m 0644 "$(readlink -f "$ca")" "$root/etc/ssl/certs/ca-certificates.crt"
}
# Finds a host tool in PATH or the sbin folders.
host_tool() {
  local p
  p=$(command -v "$1" || true)
  [[ -z $p && -x /sbin/$1 ]] && p=/sbin/$1
  [[ -z $p && -x /usr/sbin/$1 ]] && p=/usr/sbin/$1
  echo "$p"
}

if [[ $vtools == 1 ]]; then
  for t in cryptsetup mke2fs sgdisk; do
    p=$(host_tool "$t")
    [[ -n $p ]] || { echo "$t not found (Arch: pacman -S cryptsetup e2fsprogs gptfdisk)" >&2; exit 1; }
    ship "$p" "/sbin/$t"
  done
  mkdir -p "$root/run/cryptsetup" "$root/dev/mapper"
  echo "vault tools: cryptsetup mke2fs sgdisk ($(du -sh "$root" | cut -f1) so far)"
fi

if [[ $ntools == 1 ]]; then
  for t in wpa_supplicant wpa_cli; do
    p=$(host_tool "$t")
    [[ -n $p ]] || { echo "$t not found (Arch: pacman -S wpa_supplicant)" >&2; exit 1; }
    ship "$p" "/sbin/$t"
  done
  mkdir -p "$root/run/wpa_supplicant"
  echo "net tools: wpa_supplicant wpa_cli"
fi

if [[ $tscale == 1 ]]; then
  for t in tailscaled tailscale; do
    p=$(host_tool "$t")
    [[ -n $p ]] || { echo "$t not found (Arch: pacman -S tailscale)" >&2; exit 1; }
    ship "$p" "/sbin/$t"
  done
  ship_ca
  mkdir -p "$root/run/tailscale"
  echo "tailscale: tailscaled tailscale"
fi

for f in "${firmware[@]}"; do
  [[ -e $f ]] || { echo "no firmware file $f" >&2; exit 1; }
  mkdir -p "$root/lib/firmware"
  # Keep the name asked for (the kernel requests it by that name) but read the real file:
  # distro firmware is often a symlink, which zstd refuses.
  base=$(basename "$f")
  [[ $f == */firmware/*/* ]] && base=${f##*/firmware/}
  name=${base%.zst}; name=${name%.xz}
  mkdir -p "$(dirname "$root/lib/firmware/$name")"
  real=$(readlink -f "$f")
  case $real in
    *.zst) zstd -qdc "$real" > "$root/lib/firmware/$name" || { echo "could not unpack $f" >&2; exit 1; } ;;
    *.xz) xz -dc "$real" > "$root/lib/firmware/$name" || { echo "could not unpack $f" >&2; exit 1; } ;;
    *) cp "$real" "$root/lib/firmware/$name" ;;
  esac
  echo "firmware: $name"
done

here=$(cd "$(dirname "$0")/.." && pwd)

# Root certificates for native https:// (net.rt), as concatenated DER. Always shipped.
ca=$(ca_bundle)
mkdir -p "$root/etc/ais"
bash "$here/boot/roots-der.sh" "$ca" "$root/etc/ais/roots.der"
# aisui's Terminus fonts (fonts/README: source and checksums).
mkdir -p "$root/etc/ais/fonts"
cp "$here"/fonts/*.psf "$here"/fonts/OFL.TXT "$root/etc/ais/fonts/"

# Sample files for `ais inspect` (read-only demo data).
if [ -d "$here/samples" ]; then
  mkdir -p "$root/samples" && cp "$here"/samples/*.csv "$root/samples/"
fi

if [[ -n $block ]]; then
  grep -q '^sha256=[0-9a-f]\{64\}$' "$block" || { echo "$block is not a browser lock (build-browser.sh)" >&2; exit 1; }
  install -m 0644 "$block" "$root/etc/ais/browser.lock"
  echo "browser lock: $(grep '^name=' "$block" | cut -d= -f2)"
fi

mkdir -p "$(dirname "$out")"
(cd "$root" && find . -print0 | sort -z | cpio --null -o -H newc --owner=0:0 --quiet) | gzip -9 > "$out"
echo "wrote $out ($(du -h "$out" | cut -f1))"
