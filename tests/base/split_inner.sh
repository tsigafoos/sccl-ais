#!/usr/bin/env bash
# Runs as root of the user namespace, in split.sh's bwrap root. uids: 1000 controller, 961 aisgate, 1200 agent.
set -uo pipefail
fails=0
ok() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fails=$((fails+1)); fi; }
rc() { "$@" > /dev/null 2>&1; echo $?; }            # a command's exit status, as text
as() { local u=$1; shift; setpriv --reuid="$u" --regid="$u" --clear-groups "$@"; }
mkdir -p /run/ais /run/aisd /vault/trail /home/tim/proj /var/lib/iwd /etc/systemd/system; chmod 755 /run/ais; chmod 700 /run/aisd; /real-bin/chown 1000:1000 /home/tim
: > /vault/trail/papertrail.log; chmod 666 /vault/trail/papertrail.log; /real-bin/chown 1000:1000 /home/tim/proj
systemd-socket-activate --seqpacket -l /run/ais/aisd.sock /w/rsh --aisd 2>> /w/aisd.err &  # >>: jobs append to it too
sa=$!
sleep 0.5; chmod 666 /run/ais/aisd.sock   # the uid check is aisd's, not the mode's
T=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')
U=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')
V=$(head -c32 /dev/urandom | od -An -tx1 | tr -d ' \n')

ok "controller: net-up goes"            '[ "$(rc as 1000 /w/rsh --aisd-call net-up "")" = 0 ]'
ok "  networkctl ran"                    'grep -q "^networkctl up --" /w/log'   # --: a name may start with -
ok "gate without a token: refused"       '[ "$(rc as 961 /w/rsh --aisd-call net-up "")" = 2 ]'
ok "agent uid: refused"                  '[ "$(rc as 1200 /w/rsh --aisd-call reboot)" = 2 ]'
ok "gate cannot grant"                   '[ "$(rc as 961 /w/rsh --aisd-call grant $T net-up "")" = 2 ]'
ok "controller grants"                   '[ "$(rc as 1000 /w/rsh --aisd-call grant $T net-up "")" = 0 ]'
ok "gate with the token: done"           '[ "$(rc as 961 /w/rsh --aisd-call --token $T net-up "")" = 0 ]'
ok "replay: refused"                     '[ "$(rc as 961 /w/rsh --aisd-call --token $T net-up "")" = 2 ]'
ok "token for another request: refused" '[ "$(rc as 1000 /w/rsh --aisd-call grant $U net-up "")" = 0 ] && [ "$(rc as 961 /w/rsh --aisd-call --token $U reboot)" = 2 ]'
ok "malformed: refused"                  '[ "$(printf "shell\0rm -rf /" | { as 1000 /w/rsh --aisd-call --raw > /dev/null 2>&1; echo $?; })" = 2 ]'
ok "share outside the home: refused"     '[ "$(rc as 1000 /w/rsh --aisd-call share /home/agent/x)" = 2 ]'
ok "browser: T5"                         'grep -q T5 <(as 1000 /w/rsh --aisd-call browser-show)'
ok "gate cannot rekey, even with a token" '[ "$(rc as 1000 /w/rsh --aisd-call grant $V rekey oldcode1 newcode1)" = 0 ] && [ "$(rc as 961 /w/rsh --aisd-call --token $V rekey oldcode1 newcode1)" = 2 ]'
ok "rekey: T4"                           'grep -q "(T4)" <(as 1000 /w/rsh --aisd-call rekey oldcode1 newcode1)'
ok "wifi passphrase never logged"        'as 1000 /w/rsh --aisd-call wifi-join home hunter2hunter2 > /dev/null; ! grep -q hunter2 /vault/trail/papertrail.log /w/aisd.err'
ok "a long kind starts a job"            '[ "$(rc as 1000 /w/rsh --aisd-call update-plan)" = 1 ] && grep -q "Task 9c" <(as 1000 /w/rsh --aisd-call update-plan)'
ok "  iwd's file, 0600"                  '[ "$(stat -c %a /var/lib/iwd/home.psk)" = 600 ] && grep -qx "Passphrase=hunter2hunter2" /var/lib/iwd/home.psk'
n_journal=$(grep -c "^aisd: id=" /w/aisd.err); n_trail=$(grep -c "	aisd " /vault/trail/papertrail.log)
ok "every request in the trail ($n_journal)" '[ "$n_journal" -ge 14 ] && [ "$n_journal" -eq "$n_trail" ]'
ok "a silent peer holds aisd at most 1 s" '( as 1000 python3 -Ic "import socket,time;s=socket.socket(socket.AF_UNIX,socket.SOCK_SEQPACKET);s.connect(\"/run/ais/aisd.sock\");time.sleep(5)" & ); sleep 0.2; s0=$(date +%s%N); as 1000 /w/rsh --aisd-call net-up "" > /dev/null; [ $(( ($(date +%s%N) - s0) / 1000000 )) -lt 1500 ]'
ok "a trail symlink is refused and journaled" 'mv /vault/trail/papertrail.log /w/trail.keep; ln -s /w/elsewhere /vault/trail/papertrail.log; as 1000 /w/rsh --aisd-call net-up "" > /dev/null; [ ! -e /w/elsewhere ] && grep -q TRAIL-FAILED /w/aisd.err; r=$?; rm /vault/trail/papertrail.log; mv /w/trail.keep /vault/trail/papertrail.log; [ $r = 0 ]'
# Request lines only (not TRAIL-FAILED, whose request has no trail line by design); \b keeps uid= out.
ok "ids match one to one" 'diff <(grep "^aisd: id=" /w/aisd.err | grep -v TRAIL-FAILED | grep -vFf <(grep TRAIL-FAILED /w/aisd.err | grep -oE "^aisd: id=[0-9a-f]{8}"; echo NONE) | grep -oE "^aisd: id=[0-9a-f]{8}" | cut -c7- | sort) <(grep -oE "\bid=[0-9a-f]{8}\b" /vault/trail/papertrail.log | sort)'
kill $sa 2> /dev/null   # aisd runs until stopped
echo "split: $fails failed"; exit $((fails > 0))
