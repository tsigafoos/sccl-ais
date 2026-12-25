#!/usr/bin/env bash
# Builds a UEFI-bootable disk image that boots straight into rsh.
#
#   boot/make-usb-image.sh [--keep-vault OLD.img] KERNEL INITRAMFS [OUT]
#
# Partition 2 is the AIS vault: 32 MiB of ext4 labelled AIS-VAULT, where the first-boot
# wizard saves its config. It starts empty (so the wizard runs), unless --keep-vault
# copies the vault from an older image built by this script.
#
# Makes one EFI file (a unified kernel image: kernel + initramfs + command line,
# via systemd's ukify) at EFI/BOOT/BOOTX64.EFI on a FAT partition, so any UEFI
# PC boots it with no boot loader. Default OUT is out/rsh-usb.img.
#
# Writes only the image file. Copying it to a USB stick is a separate, manual
# step (see README.md), because it wipes the stick.
#
# Needs: ukify + systemd-boot-efi (stub), sgdisk, mtools, dosfstools, e2fsprogs (1.43+).
#   sudo apt install systemd-ukify systemd-boot-efi gdisk mtools dosfstools e2fsprogs
# The target PC needs Secure Boot off: this image isn't signed.
set -euo pipefail
keep=
if [[ ${1:-} == --keep-vault ]]; then keep=${2:?--keep-vault needs an image}; shift 2; fi
kernel=${1:?usage: make-usb-image.sh KERNEL INITRAMFS [OUT]}
initrd=${2:?usage: make-usb-image.sh KERNEL INITRAMFS [OUT]}
out=${3:-out/rsh-usb.img}
# The last console= is /dev/console, where rsh talks: the screen. ttyS0 also gets
# kernel messages, which helps in QEMU and on machines with a serial port.
# fbcon=font:TER16x32: the big Terminus font, built into Ubuntu kernels (CONFIG_FONT_TER16x32).
cmdline=${CMDLINE:-"console=ttyS0,115200 console=tty0 fbcon=font:TER16x32 rdinit=/init panic=-1 quiet"}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ukify build --linux "$kernel" --initrd "$initrd" --cmdline "$cmdline" \
  --output "$work/BOOTX64.EFI" >/dev/null

# Partition size: the EFI file plus 16 MiB, at least 64 MiB.
need=$(( $(stat -c %s "$work/BOOTX64.EFI") / 1048576 + 16 ))
(( need < 64 )) && need=64
mkdir -p "$(dirname "$out")"
rm -f "$out"
vault_mb=32
truncate -s $(( need + vault_mb + 2 ))M "$out"
sgdisk --clear -n 1:2048:+${need}M -t 1:ef00 -c 1:RSH \
  -n 2:0:0 -t 2:8300 -c 2:AIS-VAULT "$out" >/dev/null
vault_start=$(sgdisk -i 2 "$out" | awk '/^First sector/ {print $3}')
vault_sectors=$(( $(sgdisk -i 2 "$out" | awk '/^Last sector/ {print $3}') - vault_start + 1 ))
if [[ -n $keep ]]; then
  old_start=$(sgdisk -i 2 "$keep" | awk '/^First sector/ {print $3}')
  old_sectors=$(( $(sgdisk -i 2 "$keep" | awk '/^Last sector/ {print $3}') - old_start + 1 ))
  (( old_sectors <= vault_sectors )) || { echo "old vault is bigger than the new one" >&2; exit 1; }
  dd if="$keep" of="$out" bs=512 skip="$old_start" seek="$vault_start" count="$old_sectors" \
    conv=notrunc status=none
  echo "kept the vault from $keep"
else
  # Formats in place at the partition's offset: no root, no loop device.
  mkfs.ext4 -q -F -L AIS-VAULT -E offset=$(( vault_start * 512 )) "$out" "$(( vault_sectors / 2 ))k"
fi

# Format and fill the partition in place, at 1 MiB, without root or loop devices.
part="$out@@1M"
# -T: the partition's own size. Without it mformat takes the rest of the image, vault included.
# -c 1: enough clusters for FAT32 at the smallest size (64 MiB).
mformat -i "$part" -F -T $(( need * 2048 )) -c 1 -v RSH ::
mmd -i "$part" ::/EFI ::/EFI/BOOT
mcopy -i "$part" "$work/BOOTX64.EFI" ::/EFI/BOOT/BOOTX64.EFI
# A blank key file (same text as src/provider.rt KEY_TEMPLATE): fill in a line on any computer.
cat > "$work/ais-key.txt" <<'TEMPLATE'
# AIS key file. Fill in the line for your provider, save, and boot the stick.
# AIS moves the key into the sealed vault and erases this file.
# Or skip this file: on the stick, run  ais link pair  and scan the code with your phone.
ANTHROPIC_API_KEY=
OPENAI_API_KEY=
XAI_API_KEY=
OLLAMA_API_KEY=
TEMPLATE
mcopy -i "$part" "$work/ais-key.txt" ::/ais-key.txt
echo "wrote $out ($(du -h "$out" | cut -f1))"
