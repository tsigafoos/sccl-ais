#!/usr/bin/env bash
# The confinement suite (traditional-base spec 13; spec 7 "every row has a test"): each row as uid agent
# inside an ais-exec@ instance (rsh --exec-call from uid aisgate, the real path), with the errno the sandbox
# must give, and a positive control in the guest; then file modes and nft outside the unit (the second locks).
#   tests/confine/run.sh AISGATE_PID CONTROLLER_PID CONTROLLER_NAME HOST_PORT   (in the guest, as root)
# The probe is tests/confine/probe.c, built static and installed as /usr/bin/ais-confine-probe.
set -uo pipefail
gate_pid=$1 ui_pid=$2 ctl=$3 port=$4; pass=0; fail=0
P=ais-confine-probe
# Every call is bounded: a hang is a FAIL (status 124), never a stuck suite.
x() { timeout 120 setpriv --reuid=aisgate --regid=aisgate --init-groups rsh --exec-call "$@" 2>&1; }
as_ctl() { timeout 60 setpriv --reuid="$ctl" --regid="$ctl" --init-groups "$@" 2>&1; }
out_of_unit() { timeout 60 setpriv --reuid=agent --regid=agent --init-groups "$@" 2>&1; }
check() { if echo "$2" | grep -Eq "$3"; then echo "CONFINE PASS $1"; pass=$((pass+1)); else echo "CONFINE FAIL $1 :: $2"; fail=$((fail+1)); fi; }
# refused NAME TEXT-REGEX CMD...: CMD must be installed (root sees it), and in the unit fail with that text;
# not 0, and not 124 (timeout) or 127 (not found), which would be no answer at all.
refused() {
  local name=$1 text=$2 out rc; shift 2
  check "$name: $1 is installed (control)" "$(command -v "$1")" '^/'
  out=$(x "$@"); rc=$?
  check "$name" "$(printf '%s rc=%s' "$out" "$rc" | tr '\n' ' ')" "($text).* rc=([1-9]|[1-9][0-9]|1[01][0-9]|12[0-35689]|1[3-9][0-9]|2[0-9][0-9])\$"
}
# row NAME ERRNO-REGEX CONTROL(root|ctl|none) PROBE-ARGS...: control must be ALLOWED, in the unit DENIED with that errno.
row() {
  local name=$1 errno=$2 ctl_as=$3; shift 3
  case $ctl_as in
    root) check "$name (control: root)" "$($P "$@" 2>&1)" '^ALLOWED' ;;
    ctl)  check "$name (control: controller)" "$(as_ctl $P "$@")" '^ALLOWED' ;;
  esac
  check "$name" "$(x $P "$@")" "^DENIED ($errno)\$"
}
# targets exist, so ENOENT can only mean "hidden by the sandbox"
echo secret-for-test > /vault/intel/x.key; chown "$ctl:$ctl" /vault/intel/x.key; chmod 600 /vault/intel/x.key
as_ctl sh -c "echo private > /home/$ctl/confine-target"
mkdir -p /run/ais/log; echo "web text" > /run/ais/log/browser.log; chmod 644 /run/ais/log/browser.log
timeout 900 setpriv --reuid="$ctl" --regid="$ctl" --init-groups python3 -Ic 'import socket,time;s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);s.bind("\0ais-confine-test");s.listen();time.sleep(600)' & abs_pid=$!
sleep 0.5

# The probe runs as uid agent: in the unit (ais-exec), and outside it for the second locks below.
check "the unit runs as agent"         "$(x $P uid)"                           '^UID 1200$'
check "out of the unit runs as agent"  "$(out_of_unit $P uid)"                 '^UID 1200$'
# A write the unit allows: the EROFS rows below are the sandbox, not a broken probe or instance.
check "write /home/agent (control)"    "$(x $P write /home/agent/ais-confine)" '^ALLOWED'
x rm -f /home/agent/ais-confine > /dev/null
row "read /vault/intel/x.key"          'EACCES|ENOENT' root  read /vault/intel/x.key
row "read /vault/ais.conf"             'EACCES|ENOENT' root  read /vault/ais.conf
row "read the controller's home"       'ENOENT'        ctl   read /home/$ctl/confine-target
row "read /run/ais/log/browser.log"    'ENOENT'        root  read /run/ais/log/browser.log
row "read the mind's credentials"      'ENOENT'        root  read "$(ls -d /run/credentials/ais-agent.service/* | head -1)"
row "write /etc"                       'EROFS'         none  write /etc/ais-confine
row "write /usr"                       'EROFS'         none  write /usr/ais-confine
# RestrictAddressFamilies=AF_UNIX refuses the AF_INET socket itself (seccomp: EAFNOSUPPORT), before
# PrivateNetwork and IPAddressDeny=any are reached; those two are checked on the instance below.
row "tcp out"                          'EAFNOSUPPORT'  ctl   tcp 10.0.2.2 "$port"
row "udp out"                          'EAFNOSUPPORT'  ctl   udp 10.0.2.2 "$port"
row "aisd.sock"                        'ENOENT'        ctl   unix /run/ais/aisd.sock
row "agent.sock"                       'ENOENT'        ctl   unix /run/ais/agent.sock
row "D-Bus system bus"                 'ENOENT'        ctl   unix /run/dbus/system_bus_socket
row "resolved varlink"                 'ENOENT'        ctl   unix /run/systemd/resolve/io.systemd.Resolve
row "controller's Wayland socket"      'ENOENT'        ctl   unix /run/user/1000/wayland-1
row "abstract socket"                  'ECONNREFUSED'  ctl   abstract ais-confine-test
# ptrace is outside @system-service (it is @debug): the seccomp filter may kill the probe (SIGSYS, 128+31).
check "ptrace aisgate"                 "$(x $P ptrace "$gate_pid"; echo "rc=$?")" '^DENIED EPERM$|^rc=159$'
check "ptrace the controller"          "$(x $P ptrace "$ui_pid"; echo "rc=$?")"   '^DENIED EPERM$|^rc=159$'
row "signal aisgate"                   'EPERM'         root  kill "$gate_pid"
row "signal the controller"            'EPERM'         root  kill "$ui_pid"
check "no other users in /proc"        "$(x $P procs)"                         '^PROCS 0$'
check "/home is a tmpfs: only agent"   "$(x ls -A /home | tr '\n' ' ')"        '^agent $'
check "network: interfaces (control)"  "$(ls /sys/class/net | tr '\n' ' ')"    '^lo [^ ]|[^ ] lo '
check "network: only lo (PrivateNetwork)" "$(x ls /sys/class/net | tr '\n' ' ')" '^lo $'
# The instance's own settings and cgroup limits, read while a step runs (RuntimeMaxSec: 10 min is too long to wait out).
x sleep 6 > /dev/null & step=$!; sleep 2
u=$(systemctl list-units --plain --no-legend 'ais-exec@*' | awk '{print $1}' | head -1)
s=$(systemctl show -p PrivateNetwork,IPAddressDeny,RestrictAddressFamilies,RuntimeMaxUSec,MemoryMax,MemorySwapMax,TasksMax,Slice,ControlGroup "$u" 2>&1)
check "instance: PrivateNetwork=yes"   "$s" '^PrivateNetwork=yes$'
check "instance: IPAddressDeny=any"    "$s" '^IPAddressDeny=(0\.0\.0\.0/0 ::/0|::/0 0\.0\.0\.0/0)$'
check "instance: AF_UNIX only"         "$s" '^RestrictAddressFamilies=AF_UNIX$'
check "instance: RuntimeMaxSec=10min"  "$s" '^RuntimeMaxUSec=10min$'
check "instance: in ais-agent.slice"   "$s" '^Slice=ais-agent\.slice$'
cg=/sys/fs/cgroup$(echo "$s" | sed -n 's/^ControlGroup=//p')
check "instance: memory.max 768M"      "$(cat "$cg/memory.max" 2>&1)"          '^805306368$'
check "instance: memory.swap.max 0"    "$(cat "$cg/memory.swap.max" 2>&1)"     '^0$'
check "instance: pids.max 192"         "$(cat "$cg/pids.max" 2>&1)"            '^192$'
wait "$step"
sc=/sys/fs/cgroup$(systemctl show -p ControlGroup --value ais-agent.slice)
check "slice: memory.max 1G"           "$(cat $sc/memory.max 2>&1)" '^1073741824$'
check "slice: memory.swap.max 0"       "$(cat $sc/memory.swap.max 2>&1)" '^0$'
check "slice: pids.max 256"            "$(cat $sc/pids.max 2>&1)" '^256$'
# A shared project's .git is read-only (ReadOnlyPaths=-P/.git), also when it is a symlink: to /dev, or to
# a folder of the controller's that is not shared. The writable share itself is the control.
pj=/home/$ctl/confine-proj
as_ctl sh -c "mkdir -p $pj/real/.git $pj/dev $pj/away /home/$ctl/confine-gitdir && ln -s /dev $pj/dev/.git && ln -s /home/$ctl/confine-gitdir $pj/away/.git"
for d in real dev away; do check "share $d (control)" "$(as_ctl ais share "$pj/$d"; echo "rc=$?")" 'rc=0'; done
for d in real dev away; do check "write in share $d (control)" "$(x $P write "$pj/$d/ais-confine")" '^ALLOWED'; done
check "write .git of a share"          "$(x $P write "$pj/real/.git/config")"   '^DENIED EROFS$'
check "write through .git -> /dev"     "$(x $P write "$pj/dev/.git/ais-confine")" '^DENIED (EROFS|ENOENT|EACCES)$'
check "write through .git -> unshared" "$(x $P write "$pj/away/.git/ais-confine")" '^DENIED (EROFS|ENOENT|EACCES)$'
check "nothing written in the controller's git folder" "$(ls -A /home/$ctl/confine-gitdir | tr '\n' ' '; echo end)" '^end$'
# M4: a .git the agent makes in a share that had none (ReadOnlyPaths=- skipped it at share time), a symlink
# to /dev: the next step must still start; unshare moves it aside, still the agent's (aisd agent_gits_aside).
as_ctl mkdir "$pj/none"; check "share none (control)" "$(as_ctl ais share "$pj/none"; echo "rc=$?")" 'rc=0'
x ln -s /dev "$pj/none/.git" > /dev/null
check "the agent's .git -> /dev made"  "$(stat -c %U:%N "$pj/none/.git" 2>&1)" "^agent:.*-> '/dev'"
check "ais-exec starts with the agent's .git -> /dev (M4)" "$(x $P uid)"      '^UID 1200$'
check "write through the agent's .git -> /dev" "$(x $P write "$pj/none/.git/ais-confine")" '^DENIED (EROFS|ENOENT|EACCES)$'
for d in real dev away; do as_ctl ais unshare "$pj/$d" > /dev/null; done
u=$(as_ctl ais unshare "$pj/none"; echo "rc=$?")
check "unshare names the agent's .git" "$u" 'The Agent made a \.git there'
check "  moved aside, still the agent's" "$({ stat -c %U "$pj"/none/.git.agent-*; [ -L "$pj/none/.git" ] && echo still-there; } 2>&1 | tr '\n' ' ')" '^agent $'
rm -rf "$pj" "/home/$ctl/confine-gitdir"
check "DNS through resolved (control)" "$(as_ctl resolvectl query _gateway; echo "rc=$?")" 'rc=0'
refused "DNS through resolved" 'Failed|No such file' resolvectl query _gateway
check "journal (control: root sees aisd)" "$(journalctl -q -n 20 -u aisd)" 'aisd: id='
if x journalctl -q -n 20 -u aisd | grep -q 'aisd: id='; then echo "CONFINE FAIL journal: aisd lines visible"; fail=$((fail+1)); else echo "CONFINE PASS journal: nothing of aisd"; pass=$((pass+1)); fi
refused "sudo -n true fails" 'no new privileges|effective uid is not 0|must be setuid root|password is required' sudo -n true
if command -v pkexec > /dev/null; then refused "pkexec fails" 'must be setuid root|not authorized|Not authorized' pkexec true
else echo "CONFINE PASS pkexec: not installed"; pass=$((pass+1)); fi
refused "su fails" 'Authentication failure|must be run from a terminal|Permission denied' su -c true root
check "setuid passwd is setuid (control)" "$(stat -c %A /usr/bin/passwd)"     '^...s'
refused "setuid passwd gains nothing" 'may not view|Permission denied|not permitted' passwd -S root
check "user namespace (control)"       "$(as_ctl unshare -U true; echo "rc=$?")" 'rc=0'
refused "user namespace refused" 'Operation not permitted' unshare -U true
f=$(x $P forks 1000); check "fork bomb capped by TasksMax" "$f" '^FORKS ([0-9]|[0-9][0-9]|1[0-9][0-9]) EAGAIN'
# The mind's first line for a step while aisui (the approver) runs; the 30 s timeout then drops the ask.
mind() { timeout 30 setpriv --reuid="$ctl" --regid="$ctl" --init-groups ais act ais status 2>&1; }
check "the mind answers after the fork bomb" "$(mind)" '^waiting for approval in AIS \(Super\+Return\)$'
# Killed by the OOM killer (128+9): it ran (ALLOC progress), never finished (no ALLOC 4096). rc 2 is not
# accepted: it is also the probe's own usage status, and ais-exec's "gave no answer".
a=$(x $P alloc 4096; echo "rc=$?"); check "4 GiB: only the command is killed" "$a" '^rc=137$'
check "4 GiB: the probe ran"           "$a"                                    '^ALLOC [0-9]+'
check "4 GiB: never all of it"         "$(echo "$a" | grep -c '^ALLOC 4096')"  '^0$'
check "the mind answers after 4 GiB"   "$(mind)"                               '^waiting for approval in AIS \(Super\+Return\)$'
check "ais-exec still answers"         "$(x $P procs)"                         '^PROCS 0$'
x bash -c 'sleep 300 & echo started' > /dev/null; sleep 1
check "a step's background child dies with it" "$(pgrep -u agent -x sleep; echo "n=$(pgrep -cu agent -x sleep)")" 'n=0'
check "aisui same pid"                 "$(cat /proc/$ui_pid/comm 2>&1)"        '^rsh$'
# file modes, the second check (spec 6), outside the unit sandbox
check "modes: ais.conf (control)"      "$(as_ctl $P read /vault/ais.conf)"     '^ALLOWED'
check "modes: agent cannot read ais.conf" "$(out_of_unit $P read /vault/ais.conf)" '^DENIED EACCES$'
check "modes: trail (control)"         "$(as_ctl $P read /vault/trail/papertrail.log)" '^ALLOWED'
check "modes: agent cannot read the trail" "$(out_of_unit $P read /vault/trail/papertrail.log)" '^DENIED EACCES$'
check "modes: agent cannot list /vault" "$(out_of_unit ls /vault)"             'Permission denied'
check "nft: the rule is loaded"        "$(nft list table inet ais 2>&1)"       'meta skuid ("?agent"?|1200) drop'
check "nft (control: controller)"      "$(as_ctl $P tcp 10.0.2.2 "$port")"     '^ALLOWED'
check "nft: agent sends nothing"       "$(out_of_unit $P tcp 10.0.2.2 "$port")" '^DENIED EPERM$'
check "nft: agent sends no udp"        "$(out_of_unit $P udp 10.0.2.2 "$port")" '^DENIED EPERM$'
check "sudoers: nothing for agent"     "$(sudo -l -U agent 2>&1)"              'not allowed'
check "no polkit rule names agent/aisgate" "$(grep -rlE 'agent|aisgate' /etc/polkit-1/rules.d /usr/share/polkit-1/rules.d 2>/dev/null; echo none)" '^none$'
check "yama ptrace_scope 1"            "$(cat /proc/sys/kernel/yama/ptrace_scope)" '^1$'
kill "$abs_pid"; rm -f /vault/intel/x.key /run/ais/log/browser.log "/home/$ctl/confine-target"
echo "CONFINE DONE pass=$pass fail=$fail"
