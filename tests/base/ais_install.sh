#!/usr/bin/env bash
# pkg/ais/ais.install's post_install, run in a temp root (pacman runs install scripts in the root,
# so its paths are relative): /etc/shells without a trailing newline still ends up one line per shell.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
check() {  # check NAME CONTENT-BEFORE (printf format) EXPECTED (printf format)
  mkdir -p "$t/etc"; cd "$t"
  if [ "$2" = - ]; then rm -f etc/shells; else printf "$2" > etc/shells; fi
  ( source "$here/../../pkg/ais/ais.install"; post_install )
  [ "$(cat etc/shells; echo x)" = "$(printf "$3"; echo x)" ] || { echo "FAIL ais.install: $1: $(cat etc/shells)" >&2; exit 1; }
}
check "no trailing newline" '/bin/bash' '/bin/bash\n/usr/bin/rsh\n'
check "trailing newline" '/bin/bash\n' '/bin/bash\n/usr/bin/rsh\n'
check "already listed" '/bin/bash\n/usr/bin/rsh\n' '/bin/bash\n/usr/bin/rsh\n'
check "no file" - '/usr/bin/rsh\n'
check "empty file" '' '/usr/bin/rsh\n'
echo "ais.install: ok"
