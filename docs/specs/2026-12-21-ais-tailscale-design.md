# AIS Tailscale — design

Status: built on `feat/tailscale`, host tests pass; QEMU and Surface tests pending.
Decision (Tim, 2026-12-20): reach Ollama on OMEN over Tailscale ("tailscale please"), not the open LAN.

## Why
Ollama has no login. Over Tailscale, AIS reaches OMEN (100.125.182.76:11434) from any network, and Ollama can
be bound to the tailnet only. Tailscale does its own encryption, so AIS still needs no TLS of its own.

## Pieces
| Layer | What |
|---|---|
| Kernel | CONFIG_TUN, IP_ADVANCED_ROUTER, IP(V6)_MULTIPLE_TABLES (tailscaled's route table + rules) |
| Image | `build-initramfs.sh --tailscale`: host tailscaled + tailscale (+ any libs), CA bundle at /etc/ssl/certs |
| C edge | `rsh_spawn`: start a daemon in the background (own session, stdin /dev/null, output to a log) |
| src/tailscale.rt | start tailscaled (`--state/--statedir /vault/tailscale`, socket /run/tailscale), `up`, `cli`, `ip` |
| Commands | `ais net tailscale` [status], `up`, `down`, `logout`, `ip`, `ping HOST` |
| Boot | after a DHCP lease, if enrolled: start tailscaled, wait ≤10 s, print `Tailscale: 100.x.y.z` |

## Rules
- `tailscale up --hostname <sphere> --accept-dns=false --netfilter-mode=off --qr --timeout=10m`: AIS keeps its
  own resolver and has no netfilter; login is a link + QR approved on another device. Nothing typed on AIS.
- State only in the vault: a copy of the stick without the access code can't join the tailnet as this machine.
- Discretion: Agent `ais net tailscale` / status / ip = Observe; up, down, logout, ping = Irreversible (escalate).

## Testing
- Host: net_test (up args keep DNS/firewall ours, words encoding), policy cases.
- QEMU (laptop): `ais net tailscale up` shows link/QR; after Tim approves, `ais net tailscale` lists OMEN;
  `ais net tailscale ping 100.125.182.76`; reboot reconnects with no prompt.
- Surface: same over Wi-Fi.

## Next
HTTP client + Ollama link (`/api/tags` model list on screen 08, `ais ask`).
