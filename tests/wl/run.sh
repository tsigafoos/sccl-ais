#!/usr/bin/env bash
# Host tests of c/ais_wl.c: the key table (keys_test.c) and the wire protocol against a fake
# compositor (fake.py). Needs gcc and python3.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
gcc -O2 -fno-stack-protector -Wall -Wextra -Werror -c "$here/../../c/ais_wl.c" -o "$t/ais_wl.o"
gcc -O2 -Wall -o "$t/keys" "$here/keys_test.c" "$t/ais_wl.o"
"$t/keys"
gcc -O2 -Wall -o "$t/client" "$here/client.c" "$t/ais_wl.o"
python3 -I "$here/fake.py" "$t/client"
