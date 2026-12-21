#!/usr/bin/env bash
# Boots the USB image in QEMU with UEFI firmware (OVMF), as a real PC would.
#
#   boot/run-qemu-uefi.sh [IMAGE]      default out/rsh-usb.img
#
# Opens a window, since rsh talks on the screen (tty0). Add NOGRAPHIC=1 to see only
# the serial port (kernel messages) on this terminal.
# Needs OVMF: Ubuntu `sudo apt install ovmf`, Arch `sudo pacman -S edk2-ovmf`.
set -euo pipefail
img=${1:-out/rsh-usb.img}
code="" vars_src=""
for pair in /usr/share/OVMF/OVMF_CODE_4M.fd:/usr/share/OVMF/OVMF_VARS_4M.fd \
            /usr/share/edk2/x64/OVMF_CODE.4m.fd:/usr/share/edk2/x64/OVMF_VARS.4m.fd \
            /usr/share/edk2/ovmf/OVMF_CODE.fd:/usr/share/edk2/ovmf/OVMF_VARS.fd; do
  if [[ -f ${pair%%:*} && -f ${pair##*:} ]]; then code=${pair%%:*}; vars_src=${pair##*:}; break; fi
done
[[ -n $code ]] || { echo "OVMF firmware not found; install ovmf / edk2-ovmf" >&2; exit 1; }
vars=$(mktemp)
cp "$vars_src" "$vars"
trap 'rm -f "$vars"' EXIT
accel=()
if [[ -w /dev/kvm ]]; then accel=(-enable-kvm -cpu host); fi
# Crisp text: show the guest screen 1:1 instead of stretching it to the window,
# which blurs it. QEMU_DISPLAY=sdl tries SDL instead of GTK if it still looks soft.
display=(-display "${QEMU_DISPLAY:-gtk,zoom-to-fit=off}")
if [[ ${NOGRAPHIC:-0} == 1 ]]; then display=(-nographic); fi
qemu-system-x86_64 "${accel[@]}" "${display[@]}" -m 512M -machine q35 \
  -drive if=pflash,format=raw,readonly=on,file="$code" \
  -drive if=pflash,format=raw,file="$vars" \
  -drive if=none,id=stick,format=raw,file="$img" \
  -device qemu-xhci -device usb-storage,drive=stick -device usb-kbd \
  -nic "${QEMU_NIC:-user,model=virtio-net-pci}" \
  -no-reboot
