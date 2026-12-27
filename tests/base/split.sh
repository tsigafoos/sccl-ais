#!/usr/bin/env bash
# Host tests of the T3 daemons on a built rsh (aisd; ais-exec and ais-agent added by tasks 10, 11), over
# real SEQPACKET sockets with real SO_PEERCRED uids. An unprivileged user namespace with a full subuid
# map (unshare --map-auto) makes us root there; bwrap builds a small root with /vault, /home and /run
# as tmpfs, a fake /etc/passwd, and fakes (that log their argv) over the programs aisd runs; setpriv runs
# each side under its own uid.
#   tests/base/split.sh [RSH]     default out/rsh-rattle (or out/rsh-standin)
# Needs util-linux unshare >= 2.38, setpriv, newuidmap (/etc/subuid for this user), bwrap,
# systemd-socket-activate, python3.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
rsh=$(realpath "${1:-$here/../../out/rsh-rattle}")
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir -p "$t/w"; cp "$rsh" "$t/w/rsh"; ln -s rsh "$t/w/ais"; cp "$here/../qemu/fake_model.py" "$t/w/"; chmod -R a+rX "$t"
printf 'root:x:0:0::/root:/bin/bash\naisgate:x:961:961::/var/lib/aisgate:/usr/bin/nologin\nagent:x:1200:1200::/home/agent:/usr/bin/nologin\ntim:x:1000:1000::/home/tim:/usr/bin/rsh\n' > "$t/passwd"
printf 'root:x:0:\nais:x:950:tim,aisgate\nais-share:x:951:tim,agent\ntim:x:1000:\naisgate:x:961:\nagent:x:1200:\n' > "$t/group"
# /usr/bin inside: links to the host's programs (seen at /real-bin), then fakes that log their argv over
# what aisd runs, whether or not the host has them. `rsh` is the build under test.
mkdir "$t/bin"
for f in /usr/bin/*; do ln -s "/real-bin/${f##*/}" "$t/bin/${f##*/}"; done
for p in systemctl networkctl pacman snapper btrfs cryptsetup chpasswd setfacl chgrp chown tailscale mount umount ais; do
  rm -f "$t/bin/$p"; printf '#!/usr/bin/bash\necho "%s $*" >> /w/log\n' "$p" > "$t/bin/$p"; chmod 755 "$t/bin/$p"
done
rm -f "$t/bin/rsh"; ln -s /w/rsh "$t/bin/rsh"
# split_inner.sh may replace an entry with its own fake (Task 9c's slow pacman and failing mv).
exec unshare --user --map-root-user --map-auto --fork \
  bwrap --cap-add ALL --ro-bind /usr /usr --ro-bind /usr/bin /real-bin --bind "$t/bin" /usr/bin \
    --symlink usr/bin /bin --symlink usr/bin /sbin \
    --symlink usr/lib /lib --symlink usr/lib /lib64 --proc /proc --dev /dev \
    --tmpfs /run --tmpfs /vault --tmpfs /home --tmpfs /tmp --tmpfs /var --tmpfs /boot --dir /etc \
    --ro-bind "$t/passwd" /etc/passwd --ro-bind "$t/group" /etc/group \
    --bind "$t/w" /w --ro-bind "$here" /tests \
    bash /tests/split_inner.sh
