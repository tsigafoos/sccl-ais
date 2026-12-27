#!/usr/bin/env bash
# Builds the browser's squashfs (docs/superpowers/specs/2026-12-26-browser-design.md section 7) from
# pinned Arch Linux packages.
#
#   boot/build-browser.sh --m2 [OUT_DIR]     default OUT_DIR: out
#       Milestone 2: Chromium, cage, seatd, mesa and fonts. Downloads every package named in
#       boot/browser/packages-m2.lock from archive.archlinux.org, checks each one's sha256 against the
#       lock, unpacks them into one tree, trims it (manuals, headers, every Chromium locale but en-US),
#       adds AIS's files (users, Chromium's managed policy), and writes OUT_DIR/browser-m2.sqfs and
#       OUT_DIR/browser-m2.lock. The second is the AIS lock (name, version, snapshot, size, sha256 of
#       the squashfs): give it to build-initramfs.sh --browser-lock and make-usb-image.sh --browser
#       takes only the file it names.
#       Needs: curl, tar with zstd, mksquashfs (squashfs-tools), sha256sum, glib-compile-schemas,
#       update-mime-database and gtk-update-icon-cache. Any Linux host.
#
#   boot/build-browser.sh --m1 [OUT_DIR]
#       Milestone 1's bundle (seatd, cage, a test client; no Chromium), from packages-m1.lock.
#
#   boot/build-browser.sh --relock-m2 DATE   (DATE: YYYY-MM-DD, a day the Arch Linux Archive has)
#   boot/build-browser.sh --relock-m1
#       Hosts with pacman only, as a normal user: writes the milestone's lock again by resolving its
#       package set against core and extra. --relock-m2 takes those databases from the Arch Linux
#       Archive's snapshot of DATE (archive.archlinux.org/repos/YYYY/MM/DD), so the lock names one
#       dated snapshot and the browser's age (decision D10) counts from DATE. --relock-m1 uses this
#       host's sync databases (run `pacman -Sy` as root first). The sha256 values come from the
#       databases.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
usage="usage: build-browser.sh --m2|--m1 [OUT_DIR] | --relock-m2 DATE | --relock-m1"
mode=${1:?$usage}
case $mode in
  --m1|--relock-m1) m=m1 ;;
  --m2|--relock-m2) m=m2 ;;
  *) echo "$usage" >&2; exit 2 ;;
esac
lock=$here/boot/browser/packages-$m.lock
# M1: the seat daemon, the kiosk compositor, a Wayland terminal as the test client, a font.
# M2: Chromium (it brings mesa, gtk3's libraries, nss, alsa-lib, fontconfig), cage, seatd, fonts
# (Noto basic and DejaVu; no CJK), wlr-randr (sets cage's output scale, fix3). Audio and VA-API drivers come in milestone 3.
if [[ $m == m1 ]]; then want=(seatd cage foot ttf-dejavu); else want=(chromium cage seatd ttf-dejavu noto-fonts wlr-randr); fi

if [[ $mode == --relock-* ]]; then
  t=$(mktemp -d)
  trap 'rm -rf "$t"' EXIT
  mkdir -p "$t/db/local"
  if [[ $m == m2 ]]; then
    date=${2:?$usage}
    [[ $date =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || { echo "DATE must be YYYY-MM-DD" >&2; exit 2; }
    mkdir -p "$t/db/sync"
    for r in core extra; do
      curl -fsSL -o "$t/db/sync/$r.db" "https://archive.archlinux.org/repos/${date//-//}/$r/os/x86_64/$r.db" \
        || { echo "the Arch Linux Archive has no $r database for $date" >&2; exit 1; }
    done
    sync=$t/db/sync
  else
    date=$(date -u +%F)
    ln -s /var/lib/pacman/sync "$t/db/sync"
    sync=/var/lib/pacman/sync
  fi
  # SigLevel Never only for this dependency walk: the databases were verified when pacman synced them.
  printf '[options]\nArchitecture = x86_64\nSigLevel = Never\n[core]\nServer = https://geo.mirror.pkgbuild.com/$repo/os/$arch\n[extra]\nServer = https://geo.mirror.pkgbuild.com/$repo/os/$arch\n' > "$t/pacman.conf"
  pacman -Sp --config "$t/pacman.conf" --dbpath "$t/db" --print-format '%n %v %r %f' "${want[@]}" > "$t/list"
  for r in core extra; do mkdir -p "$t/$r"; tar -xf "$sync/$r.db" -C "$t/$r"; done
  {
    echo "# boot/build-browser.sh --$m: Arch packages, pinned. Written by --relock-$m on $date."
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
if [[ $m == m1 ]]; then
cat > "$root/usr/share/ais/m1-client" <<'EOF'
#!/usr/bin/bash
# The M1 test client's text (it runs in foot, under cage, on tty3).
printf '\n  AIS browser, milestone 1: test client\n\n'
printf '  cage renderer: %s\n' "${WLR_RENDERER:-gles2 (full)}"
printf '  Ctrl+Alt+F1: back to aisui    Ctrl+Alt+F2: rescue console\n\n'
printf '  Chromium comes in milestone 2. This is foot, a Wayland terminal, showing this text only.\n'
EOF
chmod 0755 "$root/usr/share/ais/m1-client"

  version=m1
else
  [[ -x $root/usr/lib/chromium/chromium ]] || { echo "the unpacked tree has no /usr/lib/chromium/chromium" >&2; exit 1; }
  # Decision D8: en-US only.
  find "$root/usr/lib/chromium/locales" -type f ! -name 'en-US.pak' -delete
  # Nothing in the jail runs them: every program but cage, seatd, a shell, bwrap and wlr-randr (Chromium runs from
  # /usr/lib/chromium), WebDriver, introspection data, systemd's and udev's own files (no init, no
  # udevd here), Python, and dbus's setuid helper (the squashfs is nosuid anyway). bwrap stays: GTK's
  # icons (the file chooser's) load through glycin, which decodes images in a bwrap sandbox and
  # aborts GTK when bwrap is missing (fix3).
  find "$root/usr/bin" -mindepth 1 ! -name cage ! -name seatd ! -name bash ! -name sh ! -name bwrap ! -name wlr-randr -delete
  rm -rf "$root"/usr/share/gir-1.0 "$root"/usr/lib/girepository-1.0 "$root"/usr/lib/systemd "$root"/usr/lib/udev \
    "$root"/usr/lib/python3* "$root"/usr/lib/dbus-daemon-launch-helper
  # What pacman's hooks would have made, and GTK's file chooser (an upload's "Choose file") needs:
  # without compiled GSettings schemas GLib aborts and takes Chromium with it (fix3). The MIME and
  # icon caches let the dialog name and draw files. Made with this host's glib, shared-mime-info and
  # gtk tools (stable file formats).
  glib-compile-schemas "$root/usr/share/glib-2.0/schemas"
  update-mime-database "$root/usr/share/mime" >/dev/null
  for t in "$root"/usr/share/icons/*/index.theme; do gtk-update-icon-cache -q -f -t "$(dirname "$t")"; done
  [[ -s $root/usr/share/glib-2.0/schemas/gschemas.compiled ]] || { echo "glib-compile-schemas made nothing" >&2; exit 1; }
  # The jail binds the host's /etc/resolv.conf (net.rt rewrites it in place) over this empty file.
  rm -f "$root/etc/resolv.conf"; : > "$root/etc/resolv.conf"
  # Chromium's managed policy (spec section 3; decisions D5 and D6). file:// is blocked: the jail has
  # nothing private to show, and nothing needs it.
  mkdir -p "$root/etc/chromium/policies/managed"
  cat > "$root/etc/chromium/policies/managed/ais.json" <<'JSON'
{
  "DeveloperToolsAvailability": 1,
  "PasswordManagerEnabled": false,
  "ExtensionInstallBlocklist": ["*"],
  "MetricsReportingEnabled": false,
  "BackgroundModeEnabled": false,
  "DefaultBrowserSettingEnabled": false,
  "AudioCaptureAllowed": false,
  "VideoCaptureAllowed": false,
  "DownloadDirectory": "/home/web/Downloads",
  "PromptForDownloadLocation": false,
  "URLBlocklist": ["file://*"],
  "ProfilePickerOnStartupAvailability": 1,
  "BrowserAddPersonEnabled": false,
  "BrowserGuestModeEnabled": false
}
JSON
  version=$(sed -n 's/^chromium \([^ ]*\) .*/\1/p' "$lock")
  [[ -n $version ]] || { echo "no chromium in $lock" >&2; exit 1; }
fi

name=browser-$m
sq=$out/$name.sqfs
rm -f "$sq"
# Fixed times and root ownership: the same lock gives the same image.
mksquashfs "$root" "$sq" -comp zstd -all-root -mkfs-time 0 -all-time 0 -no-progress -quiet
size=$(stat -c %s "$sq")
sum=$(sha256sum "$sq" | cut -d' ' -f1)
snap=$(sed -n '1s/.* on \([0-9-]*\)\.$/\1/p' "$lock")
printf 'name=%s\nversion=%s\nsnapshot=%s\nsize=%s\nsha256=%s\n' "$name" "$version" "$snap" "$size" "$sum" > "$out/$name.lock"
echo "wrote $sq ($(du -h "$sq" | cut -f1)) and $out/$name.lock"
