#!/usr/bin/env bash
# Puts an Anthropic API key on an AIS image's boot partition as ais-key.txt, so nobody types it.
# At first boot (screen 08 left empty) or `ais link setup` / `ais link import`, AIS moves it into
# the vault and erases the file.
#
#   boot/put-key.sh out/claude-qemu.img ~/ais-key.txt   key from a file (keep it outside the repo)
#   boot/put-key.sh out/claude-qemu.img          key from the clipboard (wl-paste), else asked hidden
#   pass show anthropic | boot/put-key.sh IMG    key from stdin
#
# For a real stick, just copy a file named ais-key.txt onto its RSH partition instead.
# Needs: mtools.
set -euo pipefail
img=${1:?usage: put-key.sh IMAGE [KEYFILE]}
src=${2:-}
[[ -f $img ]] || { echo "$img is not an image file (for a stick, copy ais-key.txt onto its RSH partition)" >&2; exit 1; }
if [[ -n $src ]]; then
  [[ -f $src ]] || { echo "no file $src" >&2; exit 1; }
  key=$(cat "$src")
elif [[ ! -t 0 ]]; then
  key=$(cat)
elif command -v wl-paste >/dev/null && key=$(wl-paste -n 2>/dev/null) && [[ $key == sk-ant-* ]]; then
  echo "Key taken from the clipboard."
else
  read -rsp "API key: " key; echo
fi
key=$(printf '%s' "$key" | tr -d '[:space:]')
[[ $key == sk-ant-* && ${#key} -ge 20 ]] || { echo "that does not look like an Anthropic key (sk-ant-...)" >&2; exit 1; }
tmp=$(mktemp)
trap 'shred -u "$tmp" 2>/dev/null || rm -f "$tmp"' EXIT
chmod 600 "$tmp"
printf '%s\n' "$key" > "$tmp"
mcopy -o -i "$img@@1M" "$tmp" ::/ais-key.txt
echo "ais-key.txt is on $img's boot partition. AIS moves it into the vault on first boot or 'ais link import'."
