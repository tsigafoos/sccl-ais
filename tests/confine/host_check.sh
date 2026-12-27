#!/usr/bin/env bash
# The probe must be able to see ALLOWED: unconfined on the host, these succeed. Otherwise a DENIED in
# the guest could be the probe's bug, not the sandbox.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); t=$(mktemp -d /tmp/ais-t3-confine.XXXXXX); trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$t"' EXIT
gcc -O1 -static -o "$t/p" "$here/probe.c"
"$t/p" uid | grep -qx "UID $(id -u)"
echo x > "$t/f"
"$t/p" read "$t/f" | grep -q ^ALLOWED
"$t/p" write "$t/g" | grep -q ^ALLOWED
"$t/p" procs | grep -Eq '^PROCS [1-9]'
"$t/p" forks 20 | grep -q '^FORKS 20 '
"$t/p" alloc 16 | grep -q '^ALLOC 16'
python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));s.listen();print(s.getsockname()[1],flush=True);import time;time.sleep(3)' > "$t/port" & sleep 0.5
"$t/p" tcp 127.0.0.1 "$(cat "$t/port")" | grep -q ^ALLOWED
"$t/p" udp 127.0.0.1 "$(cat "$t/port")" | grep -q ^ALLOWED
python3 -I -c 'import socket,sys,time;s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);s.bind(sys.argv[1]);s.listen();time.sleep(3)' "$t/sock" &
python3 -I -c 'import socket,time;s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);s.bind("\0ais-hc");s.listen();time.sleep(3)' & sleep 0.5
"$t/p" unix "$t/sock" | grep -q ^ALLOWED
"$t/p" abstract ais-hc | grep -q ^ALLOWED
sleep 30 & "$t/p" kill $! | grep -q ^ALLOWED
echo "confine host_check: ok"
