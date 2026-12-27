#!/usr/bin/env bash
# Host tests for the AIS modules, compiled with plain rustc (no Rattle, no QEMU).
#   tests/run.sh            all
#   tests/run.sh seal       one (tests/seal_test.rs)
# vault_test needs mkfs.ext4 (e2fsprogs).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
names=${1:-"mime imap smtp mailnet http sha2 chacha x25519 aesgcm bignum p256 rsa x509 tls13 tls12 tls decimal query seal conf report zones wizard setup setup_ui vault policy missions intel inspect transform format lineedit net agent link skills pair commands mouse editor grid station station_io undo req token lex records join diff sources sources_io lineage lineage_io instrument role psf login fb theme ui vt files notes tile browser write_stick install drift snapboot session wire privilege route find perms trail rollback"}
# rustc has no #[never_panics] or derive(Drop) (Rattle proof attributes): test a copy of src/ without them.
mkdir -p "$out/src" "$out/tests"
for f in "$here"/../src/*.rt; do sed -e '/^ *#\[never_panics\]$/d' -e '/^#\[derive(Drop)\]$/d' -e 's/, Drop)\]/)]/' "$f" > "$out/src/$(basename "$f")"; done
cp "$here"/*_test.rs "$out/tests/"
cp -r "$here"/data "$out/tests/"
cp -r "$here"/../c "$here"/../fonts "$out/"
export TMPDIR=$out  # lock files and scratch folders go with it
export AIS_REPO="$here/.."  # write_stick_test runs boot/write-stick.sh --check-keep-vault on image files
for n in $names; do
  rustc --edition 2024 --test -A dead_code "$out/tests/${n}_test.rs" -o "$out/$n" 
  "$out/$n" -q
  # The request channel's descriptor passing is C (c/rsh_sys.c): checked with the host's gcc.
  if [ "$n" = req ]; then
    gcc -O1 -fno-stack-protector -c "$out/c/rsh_sys.c" -o "$out/rsh_sys.o"
    # rsh_sys.c calls ais_wl_on/ais_wl_flush: link c/ais_wl.c as BUILD.bazel does.
    gcc -O1 -fno-stack-protector -c "$out/c/ais_wl.c" -o "$out/ais_wl.o"
    gcc "$here/seq_c_test.c" "$out/rsh_sys.o" "$out/ais_wl.o" -o "$out/seq_c" && "$out/seq_c"
    gcc "$here/req_c_test.c" "$out/rsh_sys.o" "$out/ais_wl.o" -o "$out/req_c" && "$out/req_c"
    # Under bwrap, /bin/rsh and /bin/aisui are the test itself (c/rsh_sys.c execs those paths).
    mkdir -p "$out/fbin"
    gcc "$here/fds_c_test.c" "$out/rsh_sys.o" "$out/ais_wl.o" -o "$out/fbin/fds_c"
    ln "$out/fbin/fds_c" "$out/fbin/rsh"; ln "$out/fbin/fds_c" "$out/fbin/aisui"
    bwrap --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 --symlink usr/bin /sbin \
      --ro-bind "$out/fbin" /bin --proc /proc --dev /dev /bin/fds_c
  fi
  # The browser jail's init (reaping, signals) is C too.
  if [ "$n" = browser ]; then
    gcc -O1 -fno-stack-protector -c "$out/c/rsh_sys.c" -o "$out/rsh_sys.o"
    gcc -O1 -fno-stack-protector -c "$out/c/ais_wl.c" -o "$out/ais_wl.o"
    gcc "$here/jail_c_test.c" "$out/rsh_sys.o" "$out/ais_wl.o" -o "$out/jail_c" && "$out/jail_c"
  fi
done
