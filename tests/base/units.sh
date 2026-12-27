#!/usr/bin/env bash
# The units say what spec 2.2, 2.3 and 7 require, word for word.
set -euo pipefail
u=$(cd "$(dirname "$0")/../../pkg/ais/usr/lib/systemd/system" && pwd); fails=0
has() { grep -qxF "$2" "$u/$1" || { echo "FAIL $1: missing '$2'"; fails=$((fails+1)); }; }
has aisd.socket "ListenSequentialPacket=/run/ais/aisd.sock"
has aisd.socket "SocketUser=root"
has aisd.socket "SocketGroup=ais"
has aisd.socket "SocketMode=0660"
has aisd.service "ExecStart=/usr/bin/rsh --aisd"
has aisd.service "RuntimeDirectory=aisd"
has aisd.service "RuntimeDirectoryMode=0700"
for k in UMask=0077 PrivateTmp=yes LockPersonality=yes RestrictRealtime=yes ProtectHostname=yes; do has aisd.service "$k"; done
# Device limits would stop the rollback job mounting /dev/mapper/root (Task 9c).
! grep -qE "^(DeviceAllow|ProtectClock|PrivateDevices)=" "$u/aisd.service" || { echo "FAIL aisd.service: a device limit"; fails=$((fails+1)); }
echo "units: $fails failed"; exit $((fails > 0))
