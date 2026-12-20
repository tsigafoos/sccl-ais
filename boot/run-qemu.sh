#!/usr/bin/env bash
# Boots a kernel straight into rsh in QEMU, on this terminal (serial console).
#
#   boot/run-qemu.sh KERNEL [INITRAMFS]
#
#   KERNEL     a bzImage, e.g. out/bzImage from build-kernel.sh, or a copy of the
#              host's /boot/vmlinuz-* (Ubuntu makes it root-only: sudo cp it first)
#   INITRAMFS  default out/initramfs.cpio.gz
#
# Quit: type `poweroff` in rsh, or press Ctrl-A then X.
set -euo pipefail
kernel=${1:?usage: run-qemu.sh KERNEL [INITRAMFS]}
initrd=${2:-out/initramfs.cpio.gz}

accel=()
if [[ -w /dev/kvm ]]; then accel=(-enable-kvm -cpu host); fi

exec qemu-system-x86_64 "${accel[@]}" \
  -m 512M -smp 2 \
  -kernel "$kernel" -initrd "$initrd" \
  -append "console=ttyS0,115200 rdinit=/init panic=-1 quiet" \
  -nographic -no-reboot
