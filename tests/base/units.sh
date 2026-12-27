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
has ais-exec.socket "ListenSequentialPacket=/run/ais/exec.sock"
has ais-exec.socket "SocketUser=aisgate"
has ais-exec.socket "SocketMode=0600"
has ais-exec.socket "Accept=yes"
for l in "User=agent" "Group=agent" "SupplementaryGroups=ais-share" "Slice=ais-agent.slice" "NoNewPrivileges=yes" \
  "RestrictSUIDSGID=yes" "ProtectSystem=strict" "ProtectHome=tmpfs" "BindPaths=/home/agent" "PrivateTmp=yes" \
  "PrivateDevices=yes" "TemporaryFileSystem=/run" "InaccessiblePaths=/vault" "PrivateNetwork=yes" "PrivateIPC=yes" \
  "ProtectKernelTunables=yes" "ProtectKernelModules=yes" "ProtectKernelLogs=yes" "ProtectControlGroups=yes" \
  "ProtectProc=invisible" "IPAddressDeny=any" "RestrictAddressFamilies=AF_UNIX" "SystemCallFilter=@system-service" \
  "SystemCallArchitectures=native" "CapabilityBoundingSet=" "ProtectClock=yes" "ProtectHostname=yes" \
  "RestrictRealtime=yes" "RemoveIPC=yes" "LockPersonality=yes" "RestrictNamespaces=yes" "MemoryMax=768M" \
  "MemorySwapMax=0" "TasksMax=192" "OOMPolicy=continue" "RuntimeMaxSec=10min" "ExecStart=/usr/bin/rsh --exec"; do has ais-exec@.service "$l"; done
! grep -q MemoryDenyWriteExecute "$u/ais-exec@.service" || { echo "FAIL ais-exec: no MemoryDenyWriteExecute (spec 7)"; fails=$((fails+1)); }
for l in "MemoryMax=1G" "TasksMax=256" "CPUWeight=50" "MemorySwapMax=0"; do has ais-agent.slice "$l"; done
has ais-agent.socket "ListenSequentialPacket=/run/ais/agent.sock"
has ais-agent.socket "SocketUser=aisgate"
has ais-agent.socket "SocketGroup=ais"
has ais-agent.socket "SocketMode=0660"
for l in "User=aisgate" "Group=aisgate" "SupplementaryGroups=ais" "Slice=ais-agent.slice" "NoNewPrivileges=yes" \
  "RestrictSUIDSGID=yes" "MemoryDenyWriteExecute=yes" "SystemCallFilter=@system-service" "LockPersonality=yes" \
  "RestrictNamespaces=yes" "ProtectProc=invisible" "ProtectSystem=strict" "ReadWritePaths=/vault/trail /vault/mail /vault/agent" \
  "LoadCredential=intel:/vault/intel" "LoadCredential=secrets:/vault/secrets" "Environment=AIS_MIND=1" \
  "ExecStart=/usr/bin/rsh --agent"; do has ais-agent.service "$l"; done
for f in ais-exec@.service ais-agent.service; do has $f "Requires=ais-nft.service"; done
has ais-exec@.service "After=ais-nft.service"
has ais-agent.service "RequiresMountsFor=/vault"
for l in "CapabilityBoundingSet=" "SystemCallArchitectures=native" "PrivateIPC=yes" "RestrictRealtime=yes" \
  "ProtectHostname=yes" "ProtectClock=yes" "UMask=0027"; do has ais-agent.service "$l"; done
# Arch's nftables.service flushes the whole ruleset, ais's table with it (review M4).
{ [ -f "$u/../../../../../ais.units" ] && ! grep -qx "nftables.service" "$u/../../../../../ais.units"; } || { echo "FAIL ais.units: nftables.service enabled"; fails=$((fails+1)); }
grep -q 'meta skuid "agent" drop' "$u/../../../share/ais/agent.nft" || { echo "FAIL agent.nft"; fails=$((fails+1)); }
# A bare repository the Agent planted in a share is never found implicitly by the Controller's git (T3 13 re-review).
grep -qxF "	bareRepository = explicit" "$u/../../../../etc/gitconfig" && grep -qx "\[safe\]" "$u/../../../../etc/gitconfig" && grep -q "etc/gitconfig" "$u/../../../../PKGBUILD" || { echo "FAIL /etc/gitconfig: [safe] bareRepository = explicit"; fails=$((fails+1)); }
echo "units: $fails failed"; exit $((fails > 0))
