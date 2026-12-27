#!/usr/bin/env bash
# Runs as root of the user namespace, in split.sh's bwrap root. uids: 1000 controller, 961 aisgate, 1200 agent.
set -uo pipefail
fails=0
ok() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fails=$((fails+1)); fi; }
rc() { "$@" > /dev/null 2>&1; echo $?; }            # a command's exit status, as text
as() { local u=$1; shift; setpriv --reuid="$u" --regid="$u" --clear-groups "$@"; }
mkdir -p /run/ais /run/aisd /vault/trail /home/tim/proj /var/lib/iwd /etc/systemd/system; chmod 755 /run/ais; chmod 700 /run/aisd; /real-bin/chown 1000:1000 /home/tim
: > /vault/trail/papertrail.log; chmod 666 /vault/trail/papertrail.log; /real-bin/chown 1000:1000 /home/tim/proj
echo 20260101 > /w/archive.date; printf "base\nnftables\n" > /w/ais.packages; mkdir -p /etc/pacman.d
systemd-socket-activate --seqpacket -E AIS_ARCHIVE_DATE_FILE=/w/archive.date -E AIS_PACKAGES_FILE=/w/ais.packages -l /run/ais/aisd.sock /w/rsh --aisd 2>> /w/aisd.err &  # >>: jobs append to it too
sa=$!
sleep 0.5; chmod 666 /run/ais/aisd.sock   # the uid check is aisd's, not the mode's
T=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')
U=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')
V=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')
W=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')
X=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')
Y=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')
H=$(printf "%064d" 0)

ok "controller: net-up goes"            '[ "$(rc as 1000 /w/rsh --aisd-call net-up eth0)" = 0 ]'
ok "  networkctl ran"                    'grep -q "^networkctl up -- eth0" /w/log'   # --: a name may start with -
ok "gate without a token: refused"       '[ "$(rc as 961 /w/rsh --aisd-call net-up eth0)" = 2 ]'
ok "agent uid: refused"                  '[ "$(rc as 1200 /w/rsh --aisd-call reboot)" = 2 ]'
ok "gate cannot grant"                   '[ "$(rc as 961 /w/rsh --aisd-call grant $T net-up eth0)" = 2 ]'
ok "controller grants"                   '[ "$(rc as 1000 /w/rsh --aisd-call grant $T net-up eth0)" = 0 ]'
ok "gate with the token: done"           '[ "$(rc as 961 /w/rsh --aisd-call --token $T net-up eth0)" = 0 ]'
ok "replay: refused"                     '[ "$(rc as 961 /w/rsh --aisd-call --token $T net-up eth0)" = 2 ]'
ok "token for another request: refused" '[ "$(rc as 1000 /w/rsh --aisd-call grant $U net-up eth0)" = 0 ] && [ "$(rc as 961 /w/rsh --aisd-call --token $U reboot)" = 2 ]'
ok "malformed: refused"                  '[ "$(printf "shell\0rm -rf /" | { as 1000 /w/rsh --aisd-call --raw > /dev/null 2>&1; echo $?; })" = 2 ]'
ok "share outside the home: refused"     '[ "$(rc as 1000 /w/rsh --aisd-call share /home/agent/x)" = 2 ]'
ok "browser: T5"                         'grep -q T5 <(as 1000 /w/rsh --aisd-call browser-show)'
ok "gate cannot rekey, even with a token" '[ "$(rc as 1000 /w/rsh --aisd-call grant $V rekey oldcode1 newcode1)" = 0 ] && [ "$(rc as 961 /w/rsh --aisd-call --token $V rekey oldcode1 newcode1)" = 2 ]'
ok "rekey: T4"                           'grep -q "(T4)" <(as 1000 /w/rsh --aisd-call rekey oldcode1 newcode1)'
ok "wifi passphrase never logged"        'as 1000 /w/rsh --aisd-call wifi-join home hunter2hunter2 > /dev/null; ! grep -q hunter2 /vault/trail/papertrail.log /w/aisd.err'
ok "  iwd's file, 0600"                  '[ "$(stat -c %a /var/lib/iwd/home.psk)" = 600 ] && grep -qx "Passphrase=hunter2hunter2" /var/lib/iwd/home.psk'
# No /sys in this root, so "" (every interface but lo) finds none.
ok "net-up with no interfaces: FAILED, nothing run" 'n=$(wc -l < /w/log); [ "$(rc as 1000 /w/rsh --aisd-call net-up "")" = 1 ] && [ "$(wc -l < /w/log)" = "$n" ]'
ok "gate update with a token: refused"  '[ "$(rc as 1000 /w/rsh --aisd-call grant $X update $H)" = 0 ] && [ "$(rc as 961 /w/rsh --aisd-call --token $X update $H)" = 2 ]'
# A job that runs 3 s (a fake rsh for aisd's /usr/bin/rsh): the gate's long request is refused, and its token still works after.
ok "gate long kind while a job runs: refused, token kept" 'rm /usr/bin/rsh; printf "#!/usr/bin/bash\nexec sleep 3\n" > /usr/bin/rsh; chmod 755 /usr/bin/rsh; ( as 1000 /w/rsh --aisd-call update-plan > /dev/null 2>&1 & ); sleep 0.5; [ "$(rc as 1000 /w/rsh --aisd-call grant $W update-plan)" = 0 ] && [ "$(rc as 961 /w/rsh --aisd-call --token $W update-plan)" = 2 ]; r=$?; rm /usr/bin/rsh; ln -s /w/rsh /usr/bin/rsh; sleep 3; [ $r = 0 ] && [ "$(rc as 961 /w/rsh --aisd-call --token $W update-plan)" = 0 ]'
# A quick kind's command that hangs (tailscale up waiting for a login) is stopped at the cap, and aisd serves on.
ok "a hung command is stopped (FAILED in < 22 s), aisd serves on" 'rm /usr/bin/tailscale; printf "#!/usr/bin/bash\nexec sleep 60\n" > /usr/bin/tailscale; chmod 755 /usr/bin/tailscale; s0=$(date +%s%N); o=$(as 1000 /w/rsh --aisd-call tailscale-up); c=$?; ms=$(( ($(date +%s%N) - s0) / 1000000 )); printf "#!/usr/bin/bash\necho \"tailscale \$*\" >> /w/log\n" > /usr/bin/tailscale; [ $c = 1 ] && [ $ms -lt 22000 ] && grep -q "was stopped" <<< "$o" && [ "$(rc as 1000 /w/rsh --aisd-call net-up eth0)" = 0 ]'
# Review C1: root's recursive changes must never follow an agent-made symlink.
mkdir -p /home/tim/proj/sub /home/tim/real; ln -s /etc /home/tim/link; ln -s /etc /home/tim/proj/sub/esc
/real-bin/chown -R 1000:1000 /home/tim/proj /home/tim/real; /real-bin/chown -h 1000:1000 /home/tim/link
ok "share a symlink: refused"            '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/link)" = 2 ]'
ok "share through a symlink: refused"    '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/link/x)" = 2 ]'
mkdir /home/tim/agents; /real-bin/chown 1200:1200 /home/tim/agents
ok "share a folder not the controller's: refused" '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/agents)" = 2 ]'
# Carried finding N1: the home itself, dot folders, a look-alike home; root-owned fixtures behind links in the tree.
mkdir -p /home/tim/.ssh /home/tim/proj/.git /home/timX/a; /real-bin/chown -R 1000:1000 /home/tim/.ssh /home/tim/proj/.git /home/timX
printf 'root:x:0:0\n' > /etc/fake-shadow; chmod 600 /etc/fake-shadow; mkdir -p /etc/fake-dir; chmod 755 /etc/fake-dir
ln -s /etc/fake-shadow /home/tim/proj/sub/shadow; ln -s /etc/fake-dir /home/tim/proj/dir; /real-bin/chown -h 1000:1000 /home/tim/proj/sub/shadow /home/tim/proj/dir
ok "share the home itself: refused"      '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim)" = 2 ]'
ok "share .ssh: refused"                 '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/.ssh)" = 2 ]'
ok "share a .git: refused"               '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/proj/.git)" = 2 ]'
ok "share in /home/timX: refused"        '[ "$(rc as 1000 /w/rsh --aisd-call share /home/timX/a)" = 2 ]'
# Review 9b M2, M3: a world-writable entry or a hard-linked file is refused, and nothing changes.
mkdir -p /home/tim/ww/open /home/tim/hl; chmod 777 /home/tim/ww/open; echo x > /home/tim/hl/f; ln /home/tim/hl/f /home/tim/f2; /real-bin/chown -R 1000:1000 /home/tim/ww /home/tim/hl /home/tim/f2
ok "share with a world-writable folder inside: refused" '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/ww)" = 2 ] && ! grep -q "/home/tim/ww" /w/log && [ "$(stat -c %a /home/tim/ww)" = 755 ]'
ok "share with a hard-linked file inside: refused" '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/hl)" = 2 ] && ! grep -q "/home/tim/hl" /w/log && [ "$(stat -c %a /home/tim/hl/f)" = 644 ]'
mkdir -m 700 /etc/systemd/system/ais-exec@.service.d   # review 9b M6: an existing drop-in folder gets 0755
ok "share in the home: done"             '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/proj)" = 0 ]'
ok "  physical walks only"               'grep -q "^setfacl -R -P -m g:ais-share:rwX /home/tim/proj" /w/log && grep -q "^chgrp -R -P ais-share /home/tim/proj" /w/log && ! grep -q "chmod.*-R" /w/log'
ok "  the symlink's target untouched"    '[ "$(stat -c %a /etc)" != 2770 ]'
ok "  root's files behind links untouched" '[ "$(stat -c %a:%g /etc/fake-shadow)" = 600:0 ] && [ "$(stat -c %a:%g /etc/fake-dir)" = 755:0 ] && ! grep -q "/etc" /w/log'
ok "  the folder itself 2770, sub-folders g+rwxs" '[ "$(stat -c %a /home/tim/proj)" = 2770 ] && [ $(( 0$(stat -c %a /home/tim/proj/sub) & 02070 )) = $(( 02070 )) ]'
ok "  drop-in"                           'grep -qx "BindPaths=-/home/tim/proj" /etc/systemd/system/ais-exec@.service.d/shares.conf && grep -qx "ReadOnlyPaths=-/home/tim/proj/.git" /etc/systemd/system/ais-exec@.service.d/shares.conf'
ok "  drop-in 0644 in a 0755 folder, daemon-reload" '[ "$(stat -c %a /etc/systemd/system/ais-exec@.service.d/shares.conf)" = 644 ] && [ "$(stat -c %a /etc/systemd/system/ais-exec@.service.d)" = 755 ] && grep -qx "systemctl daemon-reload" /w/log'
ok "  ais share lists it"                '[ "$(as 1000 /w/ais share)" = /home/tim/proj ]'
ok "share it again: refused"             '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/proj)" = 2 ]'
ok "share the home's folder holding a share: refused" 'mkdir -p /home/tim/top/in; /real-bin/chown -R 1000:1000 /home/tim/top; ed=/etc/systemd/system/ais-exec@.service.d/shares.conf; cp $ed /w/dropin.keep; printf "BindPaths=-/home/tim/top/in\n" >> $ed; [ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/top)" = 2 ]; r=$?; cp /w/dropin.keep $ed; [ $r = 0 ]'
/real-bin/chgrp 951 /home/tim/proj   # what the real chgrp did (the fake only logged)
ok "share inside a share: refused"       '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/proj/sub)" = 2 ]'
# Review 9b I1: `cp -a` into a share keeps gid 1000, so the parent is not ais-share; refused all the same.
mkdir -p /home/tim/proj/copy/systemd; /real-bin/chown -R 1000:1000 /home/tim/proj/copy
ok "share below a cp -a copy in a share: refused" '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/proj/copy/systemd)" = 2 ] && ! grep -q "copy" /w/log'
mkdir -p /home/tim/left/c/d; /real-bin/chown -R 1000:1000 /home/tim/left; /real-bin/chgrp 951 /home/tim/left
ok "  and under any ais-share folder, listed or not" '[ "$(rc as 1000 /w/rsh --aisd-call share /home/tim/left/c/d)" = 2 ] && ! grep -q "/home/tim/left" /w/log'
ok "unshare what is not shared: refused" '[ "$(rc as 1000 /w/rsh --aisd-call unshare /home/tim/real)" = 2 ]'
# Re-review N1: a controller-made ais-share folder inside a live share is not a leftover to unshare.
mkdir -p /home/tim/proj/inner; /real-bin/chown 1000:1000 /home/tim/proj/inner; /real-bin/chgrp 951 /home/tim/proj/inner
ok "unshare a folder inside a live share: refused, nothing run" 'n=$(wc -l < /w/log); m=$(stat -c %a /home/tim/proj/inner); [ "$(rc as 1000 /w/rsh --aisd-call unshare /home/tim/proj/inner)" = 2 ] && [ "$(wc -l < /w/log)" = "$n" ] && [ "$(stat -c %a /home/tim/proj/inner)" = "$m" ] && grep -qx "BindPaths=-/home/tim/proj" /etc/systemd/system/ais-exec@.service.d/shares.conf'
# Review 9b I2: an unshare whose walk fails is retried to a clean state.
ok "unshare whose walk fails: FAILED, drop-in updated" 'cp /usr/bin/setfacl /w/setfacl.keep; rm /usr/bin/setfacl; printf "#!/usr/bin/bash\nexit 1\n" > /usr/bin/setfacl; chmod 755 /usr/bin/setfacl; [ "$(rc as 1000 /w/rsh --aisd-call unshare /home/tim/proj)" = 1 ]; r=$?; rm /usr/bin/setfacl; cp /w/setfacl.keep /usr/bin/setfacl; [ $r = 0 ] && ! grep -q "proj" /etc/systemd/system/ais-exec@.service.d/shares.conf && grep -qx "systemctl stop ais-exec@\*.service" /w/log'
# T3 13 ruling: a .git the Agent made (a folder, a symlink) is moved aside and stays the Agent's, so the
# chown never hands its hooks or fsmonitor to the Controller; the Controller's own proj/.git stays.
mkdir -p /home/tim/proj/sub/.git/hooks; /real-bin/chown -R 1200:1200 /home/tim/proj/sub/.git
# Re-review N2: a hard link the Agent made to a Controller file; N1: names it took for the next seconds.
echo all: > /home/tim/proj/Makefile; /real-bin/chown 1000:1000 /home/tim/proj/Makefile; ln /home/tim/proj/Makefile /home/tim/proj/sub/.git/hooks/mk
s0=$(date +%s); for i in $(seq 0 30); do mkdir -p /home/tim/proj/sub/.git.agent-$((s0+i))-0/x; done; /real-bin/chown -R 1200:1200 /home/tim/proj/sub/.git.agent-*
mkdir -p /home/tim/proj/sub2; /real-bin/chown 1000:1000 /home/tim/proj/sub2; ln -s /etc /home/tim/proj/sub2/.git; /real-bin/chown -h 1200:1200 /home/tim/proj/sub2/.git
ok "unshare: done"                       'as 1000 /w/rsh --aisd-call unshare /home/tim/proj > /w/unshare.out 2>&1; [ $? = 0 ] && grep -q "^setfacl -R -P -b /home/tim/proj" /w/log && ! grep -q "proj" /etc/systemd/system/ais-exec@.service.d/shares.conf'
ok "  chown -R -P, chmod g-rwxs"         'grep -qx "chown -R -P 1000:1000 /home/tim/proj" /w/log && [ $(( 0$(stat -c %a /home/tim/proj) & 02070 )) = 0 ]'
ok "  the Agent's .git folder moved aside, still the Agent's" '[ ! -e /home/tim/proj/sub/.git ] && a=$(ls -d /home/tim/proj/sub/.git.agent-*-1) && [ -d $a/hooks ] && [ "$(stat -c %u $a)" = 1200 ] && grep "^chown -h 1200:1200 " /w/log | grep -q " $a/hooks\( \|$\)"'
ok "  never over a name the Agent took (N1)" '[ "$(ls -d /home/tim/proj/sub/.git.agent-*-0 | wc -l)" = 31 ] && ( for d in /home/tim/proj/sub/.git.agent-*-0; do [ -d $d/x ] && [ ! -e $d/hooks ] || exit 1; done )'
ok "  a hard link to a Controller file stays the Controller's (N2)" '! grep "^chown -h 1200:1200 " /w/log | grep -q "hooks/mk" && [ "$(stat -c %u /home/tim/proj/Makefile)" = 1000 ]'
ok "  the Agent's .git symlink moved aside, still the Agent's" '[ ! -L /home/tim/proj/sub2/.git ] && a=$(ls -d /home/tim/proj/sub2/.git.agent-*) && [ -L $a ] && [ "$(stat -c %u $a)" = 1200 ] && grep -qx "chown -h 1200:1200 $a" /w/log'
ok "  named in the answer"               'grep -q "The Agent made a .git there" /w/unshare.out && grep -q "sub2/.git.agent-" /w/unshare.out'
ok "  the Controller's .git stays"       '[ -d /home/tim/proj/.git ] && [ "$(stat -c %u /home/tim/proj/.git)" = 1000 ] && ! ls -d /home/tim/proj/.git.agent-* 2>/dev/null'
ok "ais share lists nothing"             'grep -q "nothing is shared with the Agent" <(as 1000 /w/ais share)'
# D-T3-18: a long kind runs in a job; quick kinds and grants do not wait behind it.
rm -f /usr/bin/pacman
cat > /usr/bin/pacman <<'FAKE'
#!/usr/bin/bash
echo "pacman $*" >> /w/log
case "$1" in
  -Sup) printf 'linux 6.17.4.arch1-1 157286400\npipewire-jack 1.4-1 1048576\n'; for i in $(seq -w 1 200); do echo "libzz$i 2.0-1 1048576"; done;;
  -Q) printf 'linux 6.17.1.arch1-1\njack2 1.9-1\n'; for i in $(seq -w 1 200); do echo "libzz$i 1.0-1"; done;;
  -Qqe) echo base;;
  -Si) printf 'Name            : pipewire-jack\nReplaces        : jack2<1.9\n\n';;
  -Sy) sleep 3;;
esac
FAKE
chmod 755 /usr/bin/pacman
ok "update-plan from the gate: allowed with a token" '[ "$(rc as 1000 /w/rsh --aisd-call grant $Y update-plan)" = 0 ]'
n0=$(wc -l < /w/log)
( as 961 /w/rsh --aisd-call --token $Y update-plan > /w/plan.out ) & pj=$!
sleep 0.5
ok "a second long request: refused while one runs" 'grep -q "already running" <(as 1000 /w/rsh --aisd-call update-plan)'
s0=$(date +%s%N)
ok "net-up answers during the job"       '[ "$(rc as 1000 /w/rsh --aisd-call net-up eth0)" = 0 ] && [ $(( ($(date +%s%N) - s0) / 1000000 )) -lt 1500 ]'
wait $pj   # not bare wait: aisd is a child too
ok "the plan id comes first"             'head -1 /w/plan.out | grep -Eq "^plan [0-9a-f]{64}$" && grep -q "^kernel linux" /w/plan.out'
ok "  replaced and missing packages named" 'grep -qx "remove jack2 (replaced by pipewire-jack)" /w/plan.out && grep -qx "install nftables" /w/plan.out && grep -Eqx "pacman -Sup --dbpath /run/aisd/db-[0-9a-f]{8} --noconfirm --print-format %n %v %s" /w/log'
# Review 9c I1: 200 upgrades: the plan fits the answer, removes first, the rest counted, the id is of the text shown.
ok "  a long plan: capped, remove first, the rest counted, id of the shown text" '[ $(wc -c < /w/plan.out) -le 3900 ] && [ "$(sed -n 2p /w/plan.out)" = "remove jack2 (replaced by pipewire-jack)" ] && n=$(grep -c "^upgrade libzz" /w/plan.out) && grep -qx "… and $((200 - n)) more upgrades" /w/plan.out && grep -qx "download size: 351.0 MiB" /w/plan.out && [ "$(tail -n +2 /w/plan.out | head -c -1 | sha256sum | cut -c1-64)" = "$(head -1 /w/plan.out | cut -c6-)" ]'
# Review 9c I2: UpdatePlan syncs a scratch database, never the system's, and removes it.
ok "  the system's sync database untouched" 'tail -n +$((n0 + 1)) /w/log | grep "^pacman -S" > /w/plan.cmds; grep -Eqx "pacman -Sy --dbpath /run/aisd/db-[0-9a-f]{8} --logfile /dev/null" /w/plan.cmds && ! grep -v -- "--dbpath /run/aisd/db-" /w/plan.cmds | grep -q . && ! ls -d /run/aisd/db-* 2> /dev/null'
ok "  the mirrorlist from the archive date, 0644" 'grep -q "/repos/20260101/" /etc/pacman.d/mirrorlist && [ "$(stat -c %a /etc/pacman.d/mirrorlist)" = 644 ]'
ok "the gate cannot update"              '[ "$(rc as 961 /w/rsh --aisd-call --token $Y update $(head -1 /w/plan.out | cut -d" " -f2))" = 2 ]'
ok "update with an old plan id: refused" '[ "$(rc as 1000 /w/rsh --aisd-call update $H)" = 2 ] && ! grep -q "^pacman -Su --noconfirm" /w/log'
ok "update: done, missing ones installed, drift checked, the real database synced" 'grep -qx "pacman -Sy" /w/log && o=$(as 1000 /w/rsh --aisd-call update $(head -1 /w/plan.out | cut -d" " -f2)); [ $? = 0 ] && grep -q "kernel changed" <<< "$o" && grep -A2 -x "pacman -Su --noconfirm" /w/log | tr "\n" "|" | grep -qx "pacman -Su --noconfirm|pacman -S --needed --noconfirm nftables|ais drift|"'
ok "N3: a held job lock refuses the job" '( flock /run/aisd/job.lock sleep 2 & ); sleep 0.3; grep -q "already running" <(as 1000 /w/rsh --aisd-call update-plan); r=$?; sleep 2; [ $r = 0 ]'
# Review C4: a rollback whose step after the swap fails is undone: the disk keeps an @.
mkdir -p /boot/ais/snap; printf 'kernel=k-0123abcd\ninitrd=i-4567ef01\n' > /boot/ais/snap/7
: > /boot/ais/k-0123abcd; : > /boot/ais/i-4567ef01; : > /boot/vmlinuz-linux; : > /boot/initramfs-linux.img
ok "rollback without a boot record: FAILED, nothing run" 'n=$(wc -l < /w/log); o=$(as 1000 /w/rsh --aisd-call rollback 8); [ $? = 1 ] && grep -q "snapshot 8 has no boot record" <<< "$o" && [ "$(wc -l < /w/log)" = "$n" ]'
rm -f /usr/bin/mv   # a link to the host's mv: replace the link, never write through it
printf '#!/usr/bin/bash\necho "mv $*" >> /w/log\n[ "$1" = -T ] && [ "$2" = /run/ais/top/@rollback-new ] && exit 1\nexit 0\n' > /usr/bin/mv; chmod 755 /usr/bin/mv
ok "rollback: keeping the old root fails, FAILED" '[ "$(rc as 1000 /w/rsh --aisd-call rollback 7)" = 1 ]'
ok "  @ put back first"                  'grep -A1 -E "^mv -T /run/ais/top/@rollback-new /run/ais/top/@rollback-[0-9]+$" /w/log | tail -1 | grep -qx "mv --exchange -T /run/ais/top/@rollback-new /run/ais/top/@"'
ok "  the new snapshot deleted, then unmounted" 'grep -q "^btrfs subvolume delete /run/ais/top/@rollback-new" /w/log && tail -3 /w/log | grep -q "^umount /run/ais/top"'
ok "  no reboot"                         '! grep -q "systemctl reboot" /w/log'
# Review 9c M3: the undo's swap back fails too: FAILED, and the answer says so.
printf '#!/usr/bin/bash\necho "mv $*" >> /w/log\n[ "$1" = -T ] && [ "$2" = /run/ais/top/@rollback-new ] && exit 1\nif [ "$1" = --exchange ]; then c=$(( $(cat /w/xc 2> /dev/null || echo 0) + 1 )); echo $c > /w/xc; [ $c -ge 2 ] && exit 1; fi\nexit 0\n' > /usr/bin/mv
ok "rollback whose undo fails: FAILED, the state named" 'o=$(as 1000 /w/rsh --aisd-call rollback 7); [ $? = 1 ] && grep -q "undo also failed at: mv --exchange -T /run/ais/top/@rollback-new /run/ais/top/@; the Limine snapshot entries still boot" <<< "$o" && ! grep -q "systemctl reboot" /w/log'
# A leftover @rollback-new is kept aside under a fresh stamp, never deleted; then the rollback goes through.
printf '#!/usr/bin/bash\necho "mv $*" >> /w/log\n' > /usr/bin/mv
rm -f /usr/bin/btrfs; printf '#!/usr/bin/bash\necho "btrfs $*" >> /w/log\n[ "$2" = list ] && echo "ID 300 gen 9 top level 5 path @rollback-new"\nexit 0\n' > /usr/bin/btrfs; chmod 755 /usr/bin/btrfs
: > /w/log
ok "rollback with a leftover @rollback-new: done, rebooting" 'o=$(as 1000 /w/rsh --aisd-call rollback 7); [ $? = 0 ] && grep -q "rolled back to snapshot 7; rebooting" <<< "$o" && sleep 0.3 && grep -qx "systemctl reboot" /w/log'
ok "  the leftover renamed, not deleted" 'a=$(grep -m1 -oE "^mv -T /run/ais/top/@rollback-new /run/ais/top/@rollback-[0-9]+$" /w/log); b=$(grep -oE "^mv -T /run/ais/top/@rollback-new /run/ais/top/@rollback-[0-9]+$" /w/log | tail -1); [ -n "$a" ] && [ "$a" != "$b" ] && [ "$(grep -n "^mv -T /run/ais/top/@rollback-new" /w/log | head -1 | cut -d: -f1)" -lt "$(grep -n "^btrfs subvolume snapshot" /w/log | cut -d: -f1)" ] && ! grep -q "^btrfs subvolume delete /run/ais/top/@rollback-new" /w/log'
rm -f /usr/bin/mv /usr/bin/btrfs; ln -s /real-bin/mv /usr/bin/mv; printf '#!/usr/bin/bash\necho "btrfs $*" >> /w/log\n' > /usr/bin/btrfs; chmod 755 /usr/bin/btrfs
n_journal=$(grep -c "^aisd: id=" /w/aisd.err); n_trail=$(grep -c "	aisd " /vault/trail/papertrail.log)
ok "every request in the trail ($n_journal)" '[ "$n_journal" -ge 31 ] && [ "$n_journal" -eq "$n_trail" ]'
ok "a silent peer holds aisd at most 1 s" '( as 1000 python3 -Ic "import socket,time;s=socket.socket(socket.AF_UNIX,socket.SOCK_SEQPACKET);s.connect(\"/run/ais/aisd.sock\");time.sleep(5)" & ); sleep 0.2; s0=$(date +%s%N); as 1000 /w/rsh --aisd-call net-up eth0 > /dev/null; [ $(( ($(date +%s%N) - s0) / 1000000 )) -lt 1500 ]'
ok "a trail symlink is refused and journaled" 'mv /vault/trail/papertrail.log /w/trail.keep; ln -s /w/elsewhere /vault/trail/papertrail.log; as 1000 /w/rsh --aisd-call net-up eth0 > /dev/null; [ ! -e /w/elsewhere ] && grep -q TRAIL-FAILED /w/aisd.err; r=$?; rm /vault/trail/papertrail.log; mv /w/trail.keep /vault/trail/papertrail.log; [ $r = 0 ]'
# Request lines only (not TRAIL-FAILED, whose request has no trail line by design); \b keeps uid= out.
ok "ids match one to one" 'diff <(grep "^aisd: id=" /w/aisd.err | grep -v TRAIL-FAILED | grep -vFf <(grep TRAIL-FAILED /w/aisd.err | grep -oE "^aisd: id=[0-9a-f]{8}"; echo NONE) | grep -oE "^aisd: id=[0-9a-f]{8}" | cut -c7- | sort) <(grep -oE "\bid=[0-9a-f]{8}\b" /vault/trail/papertrail.log | sort)'
# ais-exec (Task 10): one connection per process, as systemd's Accept=yes. setpriv execs rsh in the same
# process, so LISTEN_PID stays right.
systemd-socket-activate --accept --seqpacket -l /run/ais/exec.sock setpriv --reuid=1200 --regid=1200 --clear-groups /w/rsh --exec 2>> /w/exec.err &
se=$!
sleep 0.5; chmod 666 /run/ais/exec.sock   # the uid check is ais-exec's, not the mode's
mkdir -p /home/agent; /real-bin/chown 1200:1200 /home/agent; chmod 700 /home/agent; chmod 1777 /tmp   # PrivateTmp gives the unit a 1777 /tmp
echo original > /home/tim/target; /real-bin/chown 1000:1000 /home/tim/target
ok "exec: the gate's words run as agent"   'as 961 /w/rsh --exec-call touch /home/agent/made && [ "$(stat -c %u /home/agent/made)" = 1200 ]'
ok "exec: output and status come back"     'as 961 /w/rsh --exec-call ls /home/agent | grep -q made'
ok "exec: the controller is refused"       '[ "$(rc as 1000 /w/rsh --exec-call ls /)" != 0 ] && grep -q "exec: refused uid 1000" /w/exec.err'
ok "exec: agent itself is refused"         '[ "$(rc as 1200 /w/rsh --exec-call ls /)" != 0 ]'
ok "exec: a secret word is refused again"  'grep -q "secrets" <(as 961 /w/rsh --exec-call cat /vault/ais.conf)'   # <(): pipefail would see its status 1
ok "exec: journaled in /home/agent/.undo"  'as 961 /w/rsh --exec-call write /home/agent/f hi && ls /home/agent/.undo | grep -q .'
# Review I5: a step's background child dies with the step (here: the per-connection process exits; in
# QEMU the instance's cgroup is killed, t3.py phase C).
ok "exec: one process per step"            'as 961 /w/rsh --exec-call true; sleep 0.3; [ "$(pgrep -cu 1200 -f "rsh --exec")" = 0 ]'
# Review M1: concurrent instances each have their own /tmp, so the store's lock lives in the agent's home.
ok "exec: the undo lock is in /home/agent, not /tmp" '[ -e /home/agent/.ais-lock.undo ] && [ ! -e /tmp/.ais-lock+home+agent+.undo ]'
# The agent's store holds only its own changes: a later step (a new process) undoes an earlier one.
ok "exec: undo reverts an earlier step"    'as 961 /w/rsh --exec-call write /home/agent/g x > /dev/null && as 961 /w/rsh --exec-call undo > /dev/null && [ ! -e /home/agent/g ] && [ -e /home/agent/f ]'
ok "exec: a failed step's status comes back"   '[ "$(rc as 961 /w/rsh --exec-call cat /home/agent/none)" != 0 ]'
# Review I11 (D-T3-10): a forged agent undo entry never writes outside what uid agent can write.
# The `undo` builtin replays a journal (`ais undo` is not a command). rsh has no -c: the controller's
# shell reads its lines from stdin.
sed -i "s#/home/agent/f#/home/tim/target#g" /home/agent/.undo/*
ok "undo: forged entry, the undo builtin as agent: target untouched" 'as 961 /w/rsh --exec-call undo >/dev/null 2>&1; [ "$(cat /home/tim/target)" = original ]'
ok "undo: the controller's undo never reads the agent's store" 'printf "undo\n" | as 1000 timeout 10 /w/rsh >/dev/null 2>&1; [ "$(cat /home/tim/target)" = original ]'
# ais-agent (Task 11b): the mind as uid aisgate, socket-activated, with the fake model as the `custom` provider
# and its key from the credentials folder only. rsh has no -c: the clients are /w/ais (argv[0] ais).
printf '[{"act": ["ls", "/home/agent"]}, {"act": ["write", "/home/agent/t3.txt", "hello"]}, {"text": "all done"}, {"text": "slow done", "delay": 3}, {"text": "hi back"}]' > /w/script.json
python3 -I /w/fake_model.py 18731 /w/script.json /w/model.jsonl 2>> /w/model.err &
sm=$!
printf 'agent=Scout\nprovider=custom\nendpoint=http://127.0.0.1:18731/v1\nmodel=fake\nautonomy=discretion\nescalation=irreversible\n' > /vault/ais.conf; chmod 644 /vault/ais.conf
mkdir -p /vault/agent; /real-bin/chown 961:950 /vault/agent; mkdir -p /w/creds; printf 't3-fake-key\n' > /w/creds/intel_custom.key; /real-bin/chown -R 961:961 /w/creds; chmod 700 /w/creds; chmod 600 /w/creds/intel_custom.key
systemd-socket-activate --seqpacket -E CREDENTIALS_DIRECTORY=/w/creds -E AIS_MIND=1 -l /run/ais/agent.sock setpriv --reuid=961 --regid=961 --clear-groups /w/rsh --agent 2>> /w/agent.err &
sg=$!
sleep 0.5; chmod 666 /run/ais/agent.sock   # the uid check is the mind's, not the mode's
ok "ask: end to end without approvals"   'echo | as 1000 /w/ais ask list my files then write t3 > /w/ask.out; grep -q "all done" /w/ask.out'
ok "  the step ran as agent"             '[ "$(stat -c %u /home/agent/t3.txt)" = 1200 ]'
ok "  the fake key came from credentials" 'grep -q "\"key_ok\": true" /w/model.jsonl'
ok "  ls output went back to the model"  'grep -q "t3\|made" /w/model.jsonl'
ok "  paper trail: agent entries"        'grep -c "	agent	" /vault/trail/papertrail.log | grep -qv "^0$"'
ok "ask from uid agent: refused"         '[ "$(rc as 1200 /w/ais ask hi)" != 0 ]'
sed -i 's/^autonomy=.*/autonomy=ask/' /vault/ais.conf
# The first conversation's model answer takes 3 s; the second asker gets Busy once the mind waits again.
# Outputs go to a file first: under pipefail, a client's own status (1 for Busy) would fail a pipe into grep.
ok "a second conversation gets Busy"     'echo | as 1000 /w/ais ask slow > /dev/null & p=$!; sleep 0.5; echo | as 1000 /w/ais ask hi > /w/hi.out; grep -q "busy with another conversation" /w/hi.out; r=$?; wait $p; [ $r = 0 ]'
ok "the task is in the trail"             'grep -q "	controller	.*ais ask list my files then write t3" /vault/trail/papertrail.log'
n0=$(grep -c "request=net-up" /w/aisd.err)
# No approver (aisui) is connected: the mind asks for AIS and waits; the Terminal gives up after 5 s.
ok "a root step with escalation=never still needs approval" 'sed -i "s/^escalation=.*/escalation=never/" /vault/ais.conf; echo | timeout 5 setpriv --reuid=1000 --regid=1000 --clear-groups /w/ais act ais net up > /w/root.out 2>&1; grep -q "Approval needed: open AIS" /w/root.out && [ "$(grep -c "request=net-up" /w/aisd.err)" = "$n0" ]; r=$?; sed -i "s/^escalation=.*/escalation=irreversible/" /vault/ais.conf; [ $r = 0 ]'
ok "approvals never from stdin"          'echo yes | timeout 5 setpriv --reuid=1000 --regid=1000 --clear-groups /w/ais act write /home/agent/piped x > /w/piped.out 2>&1; [ ! -e /home/agent/piped ] && grep -q "Approval needed: open AIS" /w/piped.out'
ok "  the mind serves on after a Terminal left mid-approval" 'sleep 0.3; echo | as 1000 /w/ais ask hi > /w/hi.out; grep -q "hi back" /w/hi.out'
# Review 11b I1: a fake aisui approver (uid 1000). Ask A is left unanswered until its Terminal leaves:
# the mind cancels it. A late "yes" to A, before and after Ask B, must not approve B (ids run on).
# Ask C, answered, is carried out.
cat > /w/approver.py <<'PY'
import socket, time
s = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET); s.connect("/run/ais/agent.sock"); s.send(b"P")
log = open("/w/appr.log", "w")
def ask():
    while True:
        m = s.recv(65536)
        log.write(repr(m[:1]) + " " + m[1:].split(b"\0")[0].decode() + "\n"); log.flush()
        if m[:1] == b"K": return m[1:].split(b"\0")[0]
def cancel():
    m = s.recv(65536); log.write("cancel " + m[1:].decode() + "\n"); log.flush(); return m[1:]
yes = lambda i: s.send(b"N" + i + b"\0y\0")
a = ask(); c = cancel(); yes(a)
b = ask(); yes(a); cancel()
yes(ask())
log.write("ids %s %s\n" % (a.decode(), b.decode())); log.flush(); time.sleep(1)
PY
touch /w/appr.log; chmod 666 /w/appr.log   # /w is root's here
as 1000 python3 -I /w/approver.py 2>> /w/appr.err & pa=$!
sleep 0.5
timeout 3 setpriv --reuid=1000 --regid=1000 --clear-groups /w/ais act write /home/agent/a1 x > /w/a1.out 2>&1
timeout 3 setpriv --reuid=1000 --regid=1000 --clear-groups /w/ais act write /home/agent/b1 x > /w/b1.out 2>&1
setpriv --reuid=1000 --regid=1000 --clear-groups /w/ais act write /home/agent/c1 x > /w/c1.out 2>&1
wait $pa
ok "approver: an Ask left is cancelled"   'grep -q "^cancel " /w/appr.log && [ "$(sed -n "s/^cancel //p" /w/appr.log | head -1)" = "$(grep -m1 "^b.K. " /w/appr.log | cut -d" " -f2)" ]'
ok "  the next Ask has a new id"          'set -- $(sed -n "s/^ids //p" /w/appr.log); [ -n "${2:-}" ] && [ "${1:-}" != "$2" ]'
ok "  a late yes to it approves nothing"  '[ ! -e /home/agent/a1 ] && [ ! -e /home/agent/b1 ]'
ok "  an answered Ask is carried out"     '[ "$(stat -c %u /home/agent/c1)" = 1200 ] && grep -q "waiting for approval in AIS" /w/c1.out'
# A second approver takes the place: the first hears so (aisui shows it) and is closed.
cat > /w/replaced.py <<'PY'
import socket, time
def approver():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET); s.connect("/run/ais/agent.sock"); s.send(b"P"); return s
a = approver(); time.sleep(0.3); b = approver(); a.settimeout(5)
open("/w/replaced.log", "w").write(a.recv(65536).decode() + "|" + a.recv(65536).decode())
PY
ok "a replaced approver is told, then closed" 'touch /w/replaced.log; chmod 666 /w/replaced.log; as 1000 python3 -I /w/replaced.py 2>> /w/appr.err; [ "$(cat /w/replaced.log)" = "Xanother program connected as the approver|" ]'
kill $sg $sm 2> /dev/null
kill $se 2> /dev/null
kill $sa 2> /dev/null   # aisd runs until stopped
echo "split: $fails failed"; exit $((fails > 0))
