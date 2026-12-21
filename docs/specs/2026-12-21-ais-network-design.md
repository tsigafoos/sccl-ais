# AIS network — design

Status: built on `feat/network`, host tests pass; QEMU (wired) and Surface Pro 7 (Wi-Fi) tests pending.
Decision (Tim, 2026-12-20): network next; target hardware is a Surface Pro 7 (no ethernet port), so Wi-Fi and
wired land together.

## Target
Surface Pro 7: Intel Wi-Fi 6 AX201 (CNVi, 8086:34f0), iwlwifi/iwlmvm, firmware `iwlwifi-Qu-c0-hr-b0-77.ucode`
(Tim's dmesg). QEMU: virtio-net on user networking (DHCP 10.0.2.2, DNS 10.0.2.3).

## Pieces
| Layer | What | Where |
|---|---|---|
| Kernel | cfg80211, mac80211, iwlwifi+iwlmvm, USB ethernet (r8152, ax88179, cdc), PACKET; Surface SAM + HID (Type Cover) | boot/kernel/ais.config |
| Image | wpa_supplicant + wpa_cli (`--net-tools`), firmware in /lib/firmware (`--firmware`, .zst unpacked) | boot/build-initramfs.sh |
| C edge | interface info/up/address, default route, UDP open/send/recv (poll), close | c/rsh_sys.c, src/sys.rt |
| DHCP | DISCOVER/REQUEST builders, OFFER/ACK/NAK parser, broadcast flag set | src/dhcp.rt |
| DNS | A query builder, answer parser (compression, CNAME skip, NXDOMAIN) | src/dns.rt |
| Orchestration | interfaces, carrier, lease (apply addr/route/resolv.conf), resolve, status | src/net.rt |
| Wi-Fi | scan parse, network blocks (SSID as hex), passphrase rules, saved networks in vault | src/wifi.rt |
| Commands | `ais net` [status], up [IF], scan, join, forget NAME, resolve HOST | src/ais.rt |

## Rules
- Wi-Fi passwords are only ever in `/vault/net/wifi.conf` (0600, sealed with the vault) and the RAM copy
  `/run/ais-wpa.conf`. Typed with echo off.
- SSIDs are written as hex so no network name can inject config lines. Passphrase: 8–63 printable ASCII.
- Boot: loopback; lease on the first wired link with carrier, else start Wi-Fi if a network is saved. Silent when
  there's nothing to connect.
- Discretion (Agent via `ais act`): `ais net`/status = Observe; scan, resolve = Unissued (requisition);
  up, join, forget = Irreversible (escalate). Controller commands run ungated and are logged.

## Testing
- Host: tests/net_test.rs (DHCP build/parse, foreign replies ignored, truncation, DNS encode/parse with
  compression and CNAME, NXDOMAIN, scan parsing incl. \xNN SSIDs, passphrase rules, config replace-on-rejoin).
- Container: `ais net` status lists interfaces/route/DNS via the new ioctls; a DNS round trip completes.
- Image chroot: wpa_supplicant/wpa_cli 2.10 run; firmware lands unpacked in /lib/firmware.
- QEMU (laptop): `ais net`, `ais net up`, `ais net resolve example.com`, boot auto-lease.
- Surface Pro 7: Type Cover types; `ais net join` to home Wi-Fi; reboot auto-joins; `ais net resolve`.

## Not yet
IPv6, lease renewal (leases are long on home routers; renew at reboot), ping/HTTP, Wi-Fi in the first-boot
wizard, enterprise Wi-Fi.
