#!/usr/bin/env bash
# Host tests of base_io's session commands and of the two `ais` (T2, plan task 6), on a built rsh:
#   - `ais ui`: restart, stop, the fallback at the 3rd crash in 60 s, status 3, one instance, and
#     Super+A's `ais ui` bringing aisui back after the fallback;
#   - `ais install|drift|snapboot|session|ui|approve` typed in rsh are base_io's; the station's
#     `ais ...` still works in rsh and from bash as /usr/bin/ais; nothing execs `ais` again.
# rsh finds programs only in /bin, /sbin, /usr/bin, /usr/sbin (c/rsh_sys.c), so each case runs in
# bwrap with a /bin of fakes: rsh (aisui), foot, niri, and an `ais` tripwire.
#   tests/base/run.sh [RSH]     default out/rsh-rattle (boot/build-rattle.sh)
# Needs bwrap (user namespaces).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
rsh=$(realpath "${1:-$here/../../out/rsh-rattle}")
[ -x "$rsh" ] || { echo "no rsh at $rsh (boot/build-rattle.sh)" >&2; exit 1; }
t=$(mktemp -d)
trap 'touch "$t/w/release"; rm -rf "$t"' EXIT
mkdir -p "$t/bin" "$t/w"
cp "$rsh" "$t/w/rsh"
ln -s rsh "$t/w/ais"

# Fake aisui (`rsh --ui`): takes the next line of /w/plan: a status to exit with, "kill" (a crash
# by SIGKILL, status 137) or "hold" (runs until /w/release exists, then exits 0).
cat > "$t/bin/rsh" <<'EOF'
#!/usr/bin/bash
echo "aisui $*" >> /w/log
step=$(head -n1 /w/plan); sed -i 1d /w/plan
case $step in
  kill) kill -9 $$ ;;
  hold) while [ ! -e /w/release ]; do sleep 0.05; done; exit 0 ;;
  *) exit "$step" ;;
esac
EOF
# Fake foot: logs, and runs until /w/release exists when /w/foot-holds does.
cat > "$t/bin/foot" <<'EOF'
#!/usr/bin/bash
echo "foot${*:+ $*}" >> /w/log
while [ -e /w/foot-holds ] && [ ! -e /w/release ]; do sleep 0.05; done
exit 0
EOF
cat > "$t/bin/niri" <<'EOF'
#!/usr/bin/bash
echo "niri $* NIRI_CONFIG=$NIRI_CONFIG" >> /w/log
EOF
# Tripwire: nothing in rsh may start `ais` through the search path (that would loop).
cat > "$t/bin/ais" <<'EOF'
#!/usr/bin/bash
echo "ais $*" >> /w/loop
exit 99
EOF
chmod +x "$t/bin"/*

# Runs a command in the sandbox, as /w (HOME, XDG_RUNTIME_DIR); stdout+stderr to stdout.
box() {
  timeout 20 bwrap --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 --symlink usr/bin /sbin \
    --ro-bind "$t/bin" /bin --bind "$t/w" /w --proc /proc --dev /dev --tmpfs /tmp --chdir /w \
    --clearenv --setenv HOME /w --setenv XDG_RUNTIME_DIR /w --setenv PATH /bin:/usr/bin "$@" 2>&1
}
fresh() { rm -f "$t/w/log" "$t/w/plan" "$t/w/release" "$t/w/foot-holds" "$t/w/ais-ui.pid"; touch "$t/w/log"; printf '%s\n' "$@" > "$t/w/plan"; }
pass=0
fail() { echo "FAIL: $*"; echo "--- log"; cat "$t/w/log"; exit 1; }
ok() { pass=$((pass + 1)); }
expect_log() { [ "$(cat "$t/w/log")" = "$1" ] || fail "$2: log is not: $1"; }

# ---- ais ui --------------------------------------------------------------------------------

# A crash restarts aisui; Ctrl+Q (status 0) stops it, and the pid file goes.
fresh 1 0
out=$(box /w/ais ui) && st=0 || st=$?
[ $st = 0 ] || fail "restart then stop: status $st"
expect_log $'aisui --ui\naisui --ui' "restart then stop"
grep -qx "ais ui: aisui ended (status 1); starting it again" <<<"$out" || fail "restart message: $out"
msgs="$out"
[ ! -e "$t/w/ais-ui.pid" ] || fail "pid file left after stop"
ok

# The third crash within 60 s: foot instead of aisui.
fresh kill kill kill 0
out=$(box /w/ais ui) || true
expect_log $'aisui --ui\naisui --ui\naisui --ui\nfoot env AIS_PTY=1 rsh' "third crash"
grep -qx "ais ui: aisui ended (status 137), 3 times in a minute; a Terminal window instead (Super+A tries aisui again)" <<<"$out" || fail "fallback message: $out"
msgs="$msgs$out"
[ ! -e "$t/w/ais-ui.pid" ] || fail "pid file left at fallback"
ok

# Status 3 (aisui cannot run): the fallback at once.
fresh 3 0
out=$(box /w/ais ui) || true
expect_log $'aisui --ui\nfoot env AIS_PTY=1 rsh' "status 3"
msgs="$msgs$out"
grep -qx "ais ui: aisui ended (status 3), 1 time in a minute; a Terminal window instead (Super+A tries aisui again)" <<<"$out" || fail "status 3 message: $out"
ok

# One instance: a second `ais ui` while aisui runs only says so.
fresh hold
box /w/ais ui > "$t/first.out" &
first=$!
for _ in $(seq 100); do [ -s "$t/w/ais-ui.pid" ] && grep -q aisui "$t/w/log" && break; sleep 0.05; done
# Super+A again under niri: the running aisui's workspace comes to the front (review N1).
out=$(box --setenv NIRI_SOCKET /w/niri.sock /w/ais ui) && st=0 || st=$?
[ $st = 0 ] && grep -qx "ais ui: aisui is already running" <<<"$out" || fail "second instance: status $st: $out"
touch "$t/w/release"; wait $first
expect_log $'aisui --ui\nniri msg action focus-workspace 1 NIRI_CONFIG=' "one instance, brought to the front"
ok

# A pid file naming a live process that is not `ais ui` (a reused pid): `ais ui` starts.
# The process is `bash waiter ui`: an argument `ui`, but not argv[0] ais or rsh.
fresh 0
printf '%s\n' '#!/usr/bin/bash' 'while [ ! -e "$RELEASE" ]; do sleep 0.05; done' > "$t/waiter"
chmod +x "$t/waiter"
RELEASE="$t/w/release" "$t/waiter" ui &
other=$!
echo "$other" > "$t/w/ais-ui.pid"
out=$(box /w/ais ui) && st=0 || st=$?
touch "$t/w/release"; wait $other
[ $st = 0 ] && ! grep -q "already running" <<<"$out" || fail "reused pid: status $st: $out"
expect_log 'aisui --ui' "reused pid"
ok

# XDG_RUNTIME_DIR unset: exit 1, a message, and nothing written under /tmp.
fresh 0
out=$(box --unsetenv XDG_RUNTIME_DIR /usr/bin/bash -c '/w/ais ui; echo "status $?"; ls -A /tmp') || true
[ "$out" = $'ais ui: XDG_RUNTIME_DIR is not set\nstatus 1' ] || fail "no runtime dir: $out"
expect_log '' "no runtime dir"
ok

# After the fallback, Super+A (`ais ui`) starts aisui again while the Terminal window is open.
fresh kill kill kill 0
touch "$t/w/foot-holds"
box /w/ais ui > "$t/first.out" &
first=$!
for _ in $(seq 100); do grep -q foot "$t/w/log" && break; sleep 0.05; done
grep -q foot "$t/w/log" || fail "no fallback before Super+A"
out=$(box /w/ais ui) && st=0 || st=$?
[ $st = 0 ] || fail "Super+A: status $st: $out"
touch "$t/w/release"; wait $first
expect_log $'aisui --ui\naisui --ui\naisui --ui\nfoot env AIS_PTY=1 rsh\naisui --ui' "Super+A after the fallback"
ok

# ---- the two ais ---------------------------------------------------------------------------

# Typed in rsh: the base commands are base_io's.
fresh hold
touch "$t/w/release"
out=$(printf 'ais approve\nais ui\nais session\nais drift\nais snapboot extra\nais install\n' | box /w/rsh)
grep -qx "rsh:/w# ais approve: aisui is not running" <<<"$out" || fail "rsh: ais approve: $out"
grep -q "usage: ais install" <<<"$out" || fail "rsh: ais snapboot extra / install give base_io's usage: $out"
grep -q "^drift" <<<"$out" || grep -q "drift:" <<<"$out" || fail "rsh: ais drift: $out"
! grep -q "unknown subcommand" <<<"$out" || fail "rsh: a base command went to the station: $out"
expect_log $'aisui --ui\nniri --session NIRI_CONFIG=/usr/share/ais/niri.kdl' "rsh: ais ui, ais session"
ok

# `ais approve` with no aisui says so and exits 1, from bash too.
out=$(box /w/ais approve 2>&1) && st=0 || st=$?
[ $st = 1 ] && [ "$out" = "ais approve: aisui is not running" ] || fail "bash: ais approve: status $st: $out"
ok

# The station's own ais still works in rsh, and from bash /usr/bin/ais reaches it the same way.
fresh
in_rsh=$(printf 'ais whoami\nais bogus\n' | box /w/rsh)
grep -q "unknown subcommand bogus" <<<"$in_rsh" || fail "rsh: ais bogus: $in_rsh"
from_bash=$(box /w/ais whoami) && st=0 || st=$?
[ -n "$from_bash" ] && grep -qF "$from_bash" <<<"$in_rsh" || fail "bash: ais whoami ($st) differs from rsh's: $from_bash / $in_rsh"
out=$(box /w/ais bogus) && st=0 || st=$?
[ $st = 1 ] && grep -q "unknown subcommand bogus" <<<"$out" || fail "bash: ais bogus: status $st: $out"
out=$(box /w/ais) && st=0 || st=$?
[ $st != 124 ] || fail "bash: bare ais hangs"
ok

# `rsh --wl-probe restricted` is no mode (the probe is tests/wl/probe.c now): rsh runs as the shell with
# a script argument, and prints no GLOBAL.
fresh
out=$(box /w/rsh --wl-probe restricted </dev/null) || true
grep -q '^GLOBAL' <<<"$out" && fail "rsh --wl-probe is still a mode: $out"
ok

# Nothing above started `ais` through the search path.
[ ! -e "$t/w/loop" ] || fail "an ais exec loop: $(cat "$t/w/loop")"
ok

# No message says "1 times".
! grep -q "1 times" <<<"$msgs" || fail "1 times: $msgs"
ok

bash "$here/ais_install.sh"
ok

echo "base: $pass checks pass"
