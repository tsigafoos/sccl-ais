#!/usr/bin/env bash
# Builds the browser's squashfs (docs/superpowers/specs/2026-12-26-browser-design.md section 7) from
# pinned Arch Linux packages. Milestone 1: seatd, cage and a test client (foot), no Chromium.
#
#   boot/build-browser.sh --m1 [OUT_DIR]     default OUT_DIR: out
#       Downloads every package named in boot/browser/packages-m1.lock from archive.archlinux.org,
#       checks each one's sha256 against the lock, unpacks them into one tree, adds AIS's files, and
#       writes OUT_DIR/browser-m1.sqfs and OUT_DIR/browser-m1.lock. The second is the AIS lock (name,
#       version, size, sha256 of the squashfs): give it to build-initramfs.sh --browser-lock, and
#       `ais browser install` accepts only the file it names.
#       Needs: curl, tar with zstd, mksquashfs (squashfs-tools), sha256sum. Any Linux host.
#
#   boot/build-browser.sh --relock-m1
#       Arch hosts only: writes boot/browser/packages-m1.lock again from this host's pacman sync
#       databases (core and extra only; the sha256 values come from those databases, which pacman
#       checked against Arch's signatures when it synced them). Run `pacman -Sy` as root first.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
lock=$here/boot/browser/packages-m1.lock
mode=${1:?usage: build-browser.sh --m1 [OUT_DIR] | --relock-m1}
# The M1 set: the seat daemon, the kiosk compositor, a Wayland terminal as the test client, a font.
want=(seatd cage foot ttf-dejavu)

if [[ $mode == --relock-m1 ]]; then
  t=$(mktemp -d)
  trap 'rm -rf "$t"' EXIT
  mkdir -p "$t/db/local"
  ln -s /var/lib/pacman/sync "$t/db/sync"
  # SigLevel Never only for this dependency walk: the databases were verified when pacman synced them.
  printf '[options]\nArchitecture = x86_64\nSigLevel = Never\n[core]\nServer = https://geo.mirror.pkgbuild.com/$repo/os/$arch\n[extra]\nServer = https://geo.mirror.pkgbuild.com/$repo/os/$arch\n' > "$t/pacman.conf"
  pacman -Sp --config "$t/pacman.conf" --dbpath "$t/db" --print-format '%n %v %r %f' "${want[@]}" > "$t/list"
  for r in core extra; do mkdir -p "$t/$r"; tar -xf "/var/lib/pacman/sync/$r.db" -C "$t/$r"; done
  {
    echo "# boot/build-browser.sh --m1: Arch packages, pinned. Written by --relock-m1 on $(date -u +%F)."
    echo "# name version filename sha256"
    while read -r n v r f; do
      [[ $r == core || $r == extra ]] || { echo "$n comes from $r, not core or extra" >&2; exit 1; }
      s=$(awk '/^%SHA256SUM%/ {getline; print}' "$t/$r/$n-$v/desc")
      [[ $s =~ ^[0-9a-f]{64}$ ]] || { echo "no sha256 for $n" >&2; exit 1; }
      echo "$n $v $f $s"
    done < "$t/list"
  } > "$lock.new"
  mv "$lock.new" "$lock"
  echo "wrote $lock ($(grep -vc '^#' "$lock") packages)"
  exit 0
fi

[[ $mode == --m1 ]] || { echo "usage: build-browser.sh --m1 [OUT_DIR] | --relock-m1" >&2; exit 2; }
out=${2:-$here/out}
mkdir -p "$out"
cache=$out/browser-pkgs
mkdir -p "$cache"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root
mkdir -p "$root"

while read -r n v f s; do
  [[ -z $n || $n == \#* ]] && continue
  p=$cache/$f
  if [[ ! -f $p ]] || [[ $(sha256sum "$p" | cut -d' ' -f1) != "$s" ]]; then
    # The archive keeps every version, so a pinned lock still builds after the mirrors move on.
    url="https://archive.archlinux.org/packages/${n:0:1}/$n/${f//:/%3A}"
    curl -fsSL -o "$p.part" "$url" || { echo "could not fetch $url" >&2; exit 1; }
    mv "$p.part" "$p"
  fi
  [[ $(sha256sum "$p" | cut -d' ' -f1) == "$s" ]] || { echo "sha256 mismatch: $f" >&2; rm -f "$p"; exit 1; }
  tar --zstd -xf "$p" -C "$root" --exclude=.PKGINFO --exclude=.MTREE --exclude=.BUILDINFO --exclude=.INSTALL --exclude=.CHANGELOG
done < "$lock"
echo "unpacked $(grep -vc '^#' "$lock") packages ($(du -sh "$root" | cut -f1))"

# Not needed to run anything: headers, static libraries, manuals, translations.
rm -rf "$root"/usr/include "$root"/usr/share/{man,doc,info,locale,gtk-doc,help,i18n} "$root"/usr/lib/*.a
# Arch's usr-merge links (/bin, /lib64 ...) come from the `filesystem` package.
[[ -L $root/lib64 && -x $root/usr/bin/cage ]] || { echo "the unpacked tree has no /lib64 link or no cage" >&2; exit 1; }

# AIS's own files. Users: web (1100) runs cage and the client; render (1101) may open render nodes.
mkdir -p "$root"/{dev,proc,sys,tmp,run,home/web} "$root/usr/share/ais"
cat > "$root/etc/passwd" <<'EOF'
root:x:0:0:root:/root:/usr/bin/nologin
web:x:1100:1100:browser:/home/web:/usr/bin/nologin
EOF
cat > "$root/etc/group" <<'EOF'
root:x:0:
web:x:1100:
render:x:1101:web
EOF
cat > "$root/usr/share/ais/m1-client" <<'EOF'
#!/usr/bin/bash
# The M1 test client's text (it runs in foot, under cage, on tty3).
printf '\n  AIS browser, milestone 1: test client\n\n'
printf '  cage renderer: %s\n' "${WLR_RENDERER:-gles2 (full)}"
printf '  Ctrl+Alt+F1: back to aisui    Ctrl+Alt+F2: rescue console\n\n'
printf '  Chromium comes in milestone 2. This is foot, a Wayland terminal, showing this text only.\n'
EOF
chmod 0755 "$root/usr/share/ais/m1-client"

name=browser-m1
sq=$out/$name.sqfs
rm -f "$sq"
# Fixed times and root ownership: the same lock gives the same image.
mksquashfs "$root" "$sq" -comp zstd -all-root -mkfs-time 0 -all-time 0 -no-progress -quiet
size=$(stat -c %s "$sq")
sum=$(sha256sum "$sq" | cut -d' ' -f1)
snap=$(sed -n '1s/.* on \([0-9-]*\)\.$/\1/p' "$lock")
printf 'name=%s\nversion=m1\nsnapshot=%s\nsize=%s\nsha256=%s\n' "$name" "$snap" "$size" "$sum" > "$out/$name.lock"
echo "wrote $sq ($(du -h "$sq" | cut -f1)) and $out/$name.lock"
