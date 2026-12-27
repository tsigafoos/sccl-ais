#!/usr/bin/env bash
# Builds a UEFI-bootable disk image that boots straight into rsh.
#
#   boot/make-usb-image.sh [--keep-vault OLD.img] [--browser SQFS] KERNEL INITRAMFS [OUT]
#   RSH_SECTORS=N   size of partition 1 in 512-byte sectors (default 2097152 = 1 GiB, see below)
#
# --browser SQFS puts the browser squashfs (build-browser.sh) in the RSH partition's top folder,
# where PID 1 looks first; it checks the file against the sha256 lock in the initramfs before use.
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
browser=
while [[ ${1:-} == --* ]]; do
  case $1 in
    --keep-vault) keep=${2:?--keep-vault needs an image}; shift 2 ;;
    --browser) browser=${2:?--browser needs a squashfs}; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 1 ;;
  esac
done
kernel=${1:?usage: make-usb-image.sh KERNEL INITRAMFS [OUT]}
initrd=${2:?usage: make-usb-image.sh KERNEL INITRAMFS [OUT]}
out=${3:-out/rsh-usb.img}
# --browser: the file must be the one the initramfs's lock names (PID 1 looks for NAME.sqfs and
# checks its size and sha256 against the lock).
if [[ -n $browser ]]; then
  [[ -f $browser ]] || { echo "no file $browser" >&2; exit 1; }
  lock=$(gzip -dc "$initrd" | cpio -i --quiet --to-stdout etc/ais/browser.lock 2>/dev/null || true)
  name=$(sed -n 's/^name=//p' <<<"$lock")
  size=$(sed -n 's/^size=//p' <<<"$lock")
  [[ -n $name ]] || { echo "--browser: $initrd has no browser lock (build-initramfs.sh --browser-lock)" >&2; exit 1; }
  [[ $(basename "$browser") == "$name.sqfs" ]] || { echo "--browser: $(basename "$browser") is not $name.sqfs, the name in $initrd's browser lock" >&2; exit 1; }
  [[ $(stat -c %s "$browser") == "$size" ]] || { echo "--browser: $browser is $(stat -c %s "$browser") bytes; the lock says $size" >&2; exit 1; }
fi
# The last console= is /dev/console, where rsh talks: the screen. ttyS0 also gets
# kernel messages, which helps in QEMU and on machines with a serial port.
# fbcon=font:TER16x32: the big Terminus font, built into Ubuntu kernels (CONFIG_FONT_TER16x32).
# iwlmvm.power_scheme=1: the Wi-Fi card stays awake (no power-save naps between packets), which costs
# battery but not page-load latency (fix3).
cmdline=${CMDLINE:-"console=ttyS0,115200 console=tty0 fbcon=font:TER16x32 rdinit=/init panic=-1 quiet iwlmvm.power_scheme=1"}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ukify build --linux "$kernel" --initrd "$initrd" --cmdline "$cmdline" \
  --output "$work/BOOTX64.EFI" >/dev/null

# The RSH partition has a fixed size, RSH_SECTORS (512-byte sectors), whatever the EFI file's size:
# write-stick.sh --keep-vault rewrites only this partition and needs the stick's to be exactly as big.
# 2097152 (1 GiB) holds the EFI file and the browser squashfs with room for updates. Sticks written
# before 2026-12-27 have 137216 (67 MiB): they need one full write (it erases the vault) before
# --keep-vault works again. FAT32's tables and folders take under 3 MiB.
rsh_sectors=${RSH_SECTORS:-2097152}
efi=$(stat -c %s "$work/BOOTX64.EFI")
sqfs=0
[[ -n $browser ]] && sqfs=$(stat -c %s "$browser")
if (( (efi + sqfs) / 512 + 6144 > rsh_sectors )); then
  echo "the EFI file ($(( efi / 1048576 )) MiB) and browser ($(( sqfs / 1048576 )) MiB) do not fit the RSH partition (RSH_SECTORS=$rsh_sectors, $(( rsh_sectors / 2048 )) MiB, about 3 MiB of it for FAT)." >&2
  echo "A different RSH_SECTORS makes an image that write-stick.sh --keep-vault cannot write onto existing sticks." >&2
  exit 1
fi
mkdir -p "$(dirname "$out")"
rm -f "$out"
vault_mb=32
# 2048 sectors before the RSH partition, and 1 MiB at the end for the backup GPT.
truncate -s $(( (2048 + rsh_sectors) * 512 + (vault_mb + 1) * 1048576 )) "$out"
sgdisk --clear -n 1:2048:$(( 2048 + rsh_sectors - 1 )) -t 1:ef00 -c 1:RSH \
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
# -c 1: enough clusters for FAT32 at the smallest size (64 MiB); 4 KiB clusters from 256 MiB up.
mformat -i "$part" -F -T "$rsh_sectors" -c $(( rsh_sectors >= 524288 ? 8 : 1 )) -v RSH ::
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
[[ -n $browser ]] && mcopy -i "$part" "$browser" "::/$(basename "$browser")"
echo "wrote $out ($(du -h "$out" | cut -f1))"
