#!/usr/bin/env bash
# Writes an AIS image to a USB stick, safely.
#
#   boot/write-stick.sh [--fresh|--keep-vault] [IMAGE]      default IMAGE: out/ais.img
#
# Lists only USB disks (never NVMe/SATA/internal), asks you to pick one and type its name back,
# unmounts it, writes, flushes, and checks the stick's partitions (RSH + AIS-VAULT) afterwards.
# --fresh writes the image with an empty vault, so the first-boot wizard runs on the stick;
# without it, the image's vault (your settings and access code) goes onto the stick.
# --keep-vault rewrites only the RSH (boot) partition and keeps the stick's own vault: no wizard.
#   The stick must already hold an AIS stick with the same RSH partition size.
# The image file itself is never changed. Needs: lsblk, sudo, dd, sgdisk; --fresh also mkfs.ext4.
set -euo pipefail
fresh=0 keep=0
if [[ ${1:-} == --fresh ]]; then fresh=1; shift; fi
if [[ ${1:-} == --keep-vault ]]; then keep=1; shift; fi
img=${1:-out/ais.img}
[[ -f $img ]] || { echo "no image at $img; build one first (README: Bootable USB)" >&2; exit 1; }

# USB whole disks only.
mapfile -t disks < <(lsblk -dnpo NAME,TRAN,TYPE | awk '$2=="usb" && $3=="disk" {print $1}')
if (( ${#disks[@]} == 0 )); then echo "no USB disk found; plug the stick in and try again" >&2; exit 1; fi

echo "USB disks:"
for i in "${!disks[@]}"; do
  d=${disks[$i]}
  printf "  %d) %-10s %8s  %s %s\n" $((i + 1)) "$d" "$(lsblk -dno SIZE "$d")" \
    "$(lsblk -dno VENDOR "$d" | xargs)" "$(lsblk -dno MODEL "$d" | xargs)"
  lsblk -nlo NAME,SIZE,LABEL,MOUNTPOINTS "$d" | tail -n +2 | sed 's/^/       /'
done
read -rp "Pick a number: " n
[[ $n =~ ^[0-9]+$ ]] && (( n >= 1 && n <= ${#disks[@]} )) || { echo "no such number" >&2; exit 1; }
dev=${disks[$((n - 1))]}

# Belt and braces: still USB, and nothing the running system depends on.
[[ $(lsblk -dno TRAN "$dev") == usb ]] || { echo "$dev is not a USB disk" >&2; exit 1; }
if lsblk -nlo MOUNTPOINTS "$dev" | grep -qxE '/|/boot|/boot/efi|/home|/usr|/var|\[SWAP\]'; then
  echo "$dev holds a system mount; refusing" >&2; exit 1
fi
if (( keep )); then
  part=$(lsblk -nlpo NAME,PARTLABEL "$dev" | awk '$2=="RSH" {print $1}')
  [[ -n $part ]] && lsblk -nlo PARTLABEL "$dev" | grep -qx AIS-VAULT || { echo "$dev has no RSH + AIS-VAULT; write it once without --keep-vault" >&2; exit 1; }
  start=$(sgdisk -i 1 "$img" | awk '/^First sector/ {print $3}')
  sectors=$(( $(sgdisk -i 1 "$img" | awk '/^Last sector/ {print $3}') - start + 1 ))
  (( $(lsblk -bdno SIZE "$part") == sectors * 512 )) || { echo "RSH partition size differs from $img; write it once without --keep-vault" >&2; exit 1; }
  echo
  echo "This rewrites only $part (RSH) on $dev. The stick's vault is kept."
  read -rp "Type the device name to confirm ($dev): " typed
  [[ $typed == "$dev" ]] || { echo "did not match; nothing written" >&2; exit 1; }
  if [[ -n $(lsblk -dno MOUNTPOINTS "$part" | tr -d '[:space:]') ]]; then
    udisksctl unmount -b "$part" >/dev/null 2>&1 || sudo umount "$part"
  fi
  sudo dd if="$img" of="$part" bs=4M skip=$(( start * 512 )) count=$(( sectors * 512 )) iflag=skip_bytes,count_bytes conv=fsync status=progress
  sync
  echo "OK: RSH rewritten, vault kept. Remove it with: udisksctl power-off -b $dev"
  exit 0
fi
echo
echo "This ERASES everything on $dev ($(lsblk -dno SIZE "$dev") $(lsblk -dno MODEL "$dev" | xargs))."
if (( fresh )); then echo "The stick gets an EMPTY vault: the setup wizard runs on first boot."
else echo "The stick gets the vault inside $img (its settings and access code)."; fi
read -rp "Type the device name to confirm ($dev): " typed
[[ $typed == "$dev" ]] || { echo "did not match; nothing written" >&2; exit 1; }

src=$img
if (( fresh )); then
  tmp=$(mktemp --suffix=.img)
  trap 'rm -f "$tmp"' EXIT
  cp "$img" "$tmp"
  start=$(sgdisk -i 2 "$tmp" | awk '/^First sector/ {print $3}')
  sectors=$(( $(sgdisk -i 2 "$tmp" | awk '/^Last sector/ {print $3}') - start + 1 ))
  mkfs.ext4 -q -F -L AIS-VAULT -E offset=$(( start * 512 )) "$tmp" "$(( sectors / 2 ))k"
  src=$tmp
fi

# Unmount everything on the stick, deepest first (an opened sealed vault mounts its
# mapped device, not the partition), then close any opened LUKS vault.
while read -r p; do
  if [[ -n $(lsblk -dno MOUNTPOINTS "$p" | tr -d '[:space:]') ]]; then
    udisksctl unmount -b "$p" >/dev/null 2>&1 || sudo umount "$p"
  fi
done < <(lsblk -nlpo NAME "$dev" | tail -n +2 | tac)
while read -r name type; do
  [[ $type == crypt ]] || continue
  udisksctl lock -b "$(lsblk -nlpso NAME "$name" | sed -n 2p)" >/dev/null 2>&1 || sudo cryptsetup close "$name"
done < <(lsblk -nlpo NAME,TYPE "$dev")
# The Anthropic API key, if ~/Documents/ais-key.txt (or AIS_KEY_FILE) exists, rides along on the boot
# partition; AIS moves it into the vault at first boot or `ais link import`.
keyfile=${AIS_KEY_FILE:-$HOME/Documents/ais-key.txt}
if [[ -f $keyfile ]]; then
  bash "$(dirname "$0")/put-key.sh" "$src" < "$keyfile"
fi
sudo dd if="$src" of="$dev" bs=4M conv=fsync status=progress
sync
sudo partprobe "$dev" 2>/dev/null || true
sleep 1
echo
lsblk -o NAME,SIZE,PARTLABEL,LABEL "$dev"
labels=$(lsblk -nlo PARTLABEL "$dev")
if grep -qx RSH <<<"$labels" && grep -qx AIS-VAULT <<<"$labels"; then
  echo "OK: $dev has RSH + AIS-VAULT. Remove it with: udisksctl power-off -b $dev"
else
  echo "warning: expected partitions RSH and AIS-VAULT on $dev; check the output above" >&2
  exit 1
fi
