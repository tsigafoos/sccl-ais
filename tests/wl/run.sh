#!/usr/bin/env bash
# Host tests of c/ais_wl.c: the key table (keys_test.c) and the wire protocol against a fake
# compositor (fake.py). Needs gcc and python3.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
[ "$(wc -l < "$here/../../c/ais_wl.c")" -lt 600 ] || { echo "ais_wl.c is 600 lines or more" >&2; exit 1; }
gcc -O2 -fno-stack-protector -Wall -Wextra -Werror -c "$here/../../c/ais_wl.c" -o "$t/ais_wl.o"
gcc -O2 -Wall -o "$t/keys" "$here/keys_test.c" "$t/ais_wl.o"
"$t/keys"
gcc -O2 -Wall -o "$t/client" "$here/client.c" "$t/ais_wl.o"
# The probe (the QEMU test's niri checks) is its own program: ais_wl.c ships without it.
gcc -O1 -Wall -DAIS_WL_PROBE -o "$t/probe" "$here/probe.c"
# With no WAYLAND_DISPLAY it must say so and exit 1.
if out=$(env -u WAYLAND_DISPLAY "$t/probe" restricted 2>&1); then echo "probe: no compositor must exit 1" >&2; exit 1; fi
grep -q 'no compositor' <<<"$out"
python3 -I "$here/fake.py" "$t/client" "$t/probe"
