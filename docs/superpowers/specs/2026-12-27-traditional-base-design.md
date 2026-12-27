# AIS on a traditional installed base: design

Date: 2026-12-27. Status: **approved; T1 in progress.** The direction was approved by Tim in chat on 2026-12-26
(section "Decisions already made"). Tim answered the decisions of section 19 on 2026-12-27 (section 19.1); where an
answer differs from the first draft (D-1 kernel, D-2 compositor, no stick import), this text follows the answer.

AIS stops being a USB image whose PID 1 is `rsh`. It becomes an Arch Linux system installed on the Surface Pro 7's
internal SSD, started by systemd. AIS is the **session** on top: the login, `aisui`, the Agent, the gate and the
vault. The Agent runs as its own unprivileged user. Anything that needs root goes through one small root helper
written in Rattle, with a closed request set, behind the gate and the Controller's approval. Btrfs snapshots before
every update are bootable from the boot menu, so a bad update is undone by picking the previous entry.

The public claim changes from "an operating system whose only program is a shell" to: **"the AIS shell and policy
engine are compiled with Rattle; N modules are proven never to panic."**

Items marked **UNVERIFIED** were not checked against a running system or upstream source while writing this. Each
one has a check in a milestone.

---

## Decisions already made (Tim, 2026-12-26)

| Question | Decision |
|---|---|
| Image or installed system | Installed. The image-based, `rsh`-as-PID-1 design is left behind. |
| Base | Arch Linux, close to Tim's Omarchy setup. |
| Where | The Surface Pro 7 internal SSD. Its current Omarchy install is a throwaway and is erased. |
| Init | systemd starts the system. `rsh` is no longer PID 1. |
| Rollback | Btrfs snapshots before every update, bootable from the boot menu (snapper + Limine or equivalent). |
| Agent identity | Its own unprivileged user. No sudo. Root actions go through the gate and the Controller's approval. |
| Disk encryption | Full-disk LUKS, unlocked at the AIS login. |
| Packages | A declared package list in the repo, with drift detection and rollback. |
| Package trust | pacman signed packages, so the browser, drivers and codecs work as on any Arch system. |
| Claim | "The AIS shell and policy engine are compiled with Rattle; N modules proven never to panic." |

---

## 1. What exists today (grounding)

Read at `origin/main` `f86af45` (browser M2 merged).

- **PID 1 is `rsh`** (`src/main.rt`, 4258 lines). It unlocks the vault, brings up the network and the clock, starts
  `aisui` on tty1 and supervises it, and gives a rescue prompt on tty2. The C side is `c/rsh_sys.c` (2187 lines, 62
  axioms): `rsh_init`, `rsh_reap`, mounts, VT and framebuffer control, `rsh_ui_spawn`, `rsh_login_spawn`, the request
  channel (`rsh_req_*`), the browser jail (`rsh_jail_spawn`), sockets and ptys.
- **The Agent runs inside the shell, as root.** `ais ask` (`main.rt` `ask`) calls the model; each step is an
  `ais act` (`main.rt` `act`), classified by `policy::classify` and decided by `policy::decide`
  (`src/policy.rt`, pure, 292 lines). Classes: Observe, Reversible, Overwrite, Irreversible, Unissued, Unknown.
  Paths the Agent may never read or change are listed in `undo::secret_path` and `undo::control_only`. The gate is
  the only barrier: every process runs as uid 0. `policy.rt` itself is not yet proven; `verdict.rt` and `role.rt`
  are.
- **Request channel** (`src/req.rt`, proven): seven one-byte requests from `aisui` to PID 1: `Reboot`, `PowerOff`,
  `NetUp`, `NetDown`, `TailscaleUp`, `BrowserShow`, `BrowserHide`. Today it is routing, not a security boundary.
- **Vault** (`src/vault.rt`): LUKS2 (aes-xts, argon2id) partition on the stick, ext4 `AIS-DATA` at `/vault`, keyed by
  the access code. Three wrong codes power off. Holds `ais.conf`, `intel/PROVIDER.key`, `net/wifi.conf`, mail,
  missions, roles, the journal (`/vault/.undo`), the paper trail, `station.conf`, `theme.conf`, the browser profile.
- **Network**: own DHCP, DNS and SNTP in Rattle (`dhcp.rt`, `dns.rt`, `sntp.rt`, all proven), `wpa_supplicant`,
  `tailscaled`. Model calls use AIS's native TLS 1.3/1.2 client (`tls*.rt`, `x509.rt`, proven).
- **UI**: `aisui` draws on `/dev/fb0` (tty1, `KD_GRAPHICS`, `VT_PROCESS`), reads evdev and the console mouse. Panels:
  Agent, Terminal (pty `rsh`, `vt.rt`), Nano, instruments. Login page and first-boot setup are `aisui --login` /
  setup pages over a close-on-exec socket; PID 1 holds the code.
- **Browser** (spec `2026-12-26-browser-design.md`): M1 and M2 built and checked in QEMU only. Chromium and cage come
  from a pinned Arch snapshot squashfs on the 1 GiB RSH boot partition; seatd, cage and Chromium run in
  `rsh_jail_spawn` (own mount/PID/IPC/UTS namespaces, uid 1100 `web`, cgroup `browser`). A broker
  (`rsh --browser`) owns the CDP pipe. M3 (audio), M4 (Agent tool) and M5 (app mode, uid 1101 `app`) are design only.
- **Kernel**: 6.18 LTS, no modules, everything built in, firmware in the initramfs.

---

## 2. Architecture

```
 UEFI → Limine (menu: current + snapshot entries)
      → stock Arch `linux` kernel + initramfs (systemd hooks)
           → ais-unlock (Rattle, framebuffer): the AIS login page. Code → LUKS2 open → root mounted
      → systemd
           ├─ aisd.service            root, Rattle. Closed request set. Socket /run/ais/aisd.sock
           ├─ ais-agent.service       uid aisgate. The Agent's mind: model loop, gate, keys (as credentials)
           ├─ ais-exec.socket/.service uid agent. The Agent's hands: runs gate-approved commands, no network
           ├─ ais-browser.service     root broker (few capabilities) → Chromium as uid web / app in bubblewrap
           ├─ iwd, systemd-networkd, systemd-resolved, systemd-timesyncd, tailscaled
           ├─ snapper timers, ais-drift.timer
           └─ greetd → autologin once (initial_session) → controller's AIS session
                 └─ compositor (niri, see section 5)
                       ├─ aisui (Wayland client, fullscreen column on workspace 1): Agent, Terminal (rsh as controller), Nano, instruments
                       ├─ Chromium windows (browser, app mode)  ← spawned by the broker, not by the session
                       └─ native apps (uid controller, or uid app when sandboxed)
      tty2: getty → controller login (shell: rsh) — the rescue console
```

### 2.1 Users and groups

| Name | uid | Purpose | Login | Groups |
|---|---|---|---|---|
| `controller` (named by Tim at install, for example `tim`) | 1000 | The human. Owns the session, `aisui`, Terminal windows. | Yes (autologin once per boot, tty2) | `wheel` (see D-4), `ais`, `ais-share` |
| `agent` | 1200 | The Agent's hands. Every command the Agent runs runs as this uid. | No (`nologin`) | `ais-share` |
| `aisgate` | system (below 1000) | The Agent's mind: the model loop, the gate, the model/mail credentials. Never runs a command the model wrote. | No | `ais` |
| `web` | 1100 | Chromium for the web (kept from the browser spec). | No | `render` |
| `app` | 1102 (not the browser spec's 1101: that is the image's `render` gid) | Chromium in app mode, and sandboxed native apps (browser spec M5). | No | `render` |
| `root` | 0 | `aisd`, the broker, system services. | Locked password (D-4) | |

Groups: `ais` (read `ais.conf`, the role and standing orders), `ais-share` (folders the Controller shares with the
Agent; setgid, mode 2770), `render` (GPU render node for Chromium). The controller gets seat devices (DRM, input,
audio) from logind ACLs, not from groups. `agent` is in no group that grants devices, `wheel`, `systemd-journal` or
`render`.

(T3: D-T3-16) At runtime the controller is uid 1000 (`ais install` fixes it); `aisgate`'s uid is looked up in
`/etc/passwd` (sysusers picks it), never assumed.

**Why two uids for the Agent (`aisgate` and `agent`).** If the gate and the commands it allows ran as the same
uid, an allowed command could kill, trace or feed false input to the gate process and its approval socket. With
two uids, nothing the model makes run can touch the gate, the paper trail or the API key. The cost is one small
socket protocol between them (`ais-exec`), which already exists in spirit: `act` today hands words to `sys::spawn`.

### 2.2 How root actions are brokered: `aisd`

`aisd` is a root daemon written in Rattle, socket-activated (`/run/ais/aisd.sock`, owner root, group `ais`, mode
0660). It is the only way the AIS session or the Agent gets anything done as root.

- **Closed request set.** `req.rt` grows from 7 to about 15 named requests. Each has fixed, typed arguments and a
  fixed action. There is no request that takes a command line, a path outside a fixed list, or a package name not
  in the declared list.

  | Request | Argument | Action |
  |---|---|---|
  | `Reboot`, `PowerOff` | none | `systemctl reboot` / `poweroff`, after the browser shutdown order of browser spec section 5 |
  | `NetUp`, `NetDown` | interface **name** (1-15 bytes of letters, digits, `_`, `.`, `-`), or none for every interface but `lo` (T3: review M13; an index is no longer taken) | `networkctl up/down -- NAME...` (`--`, because a name may start with `-`). An empty list (no interface but `lo`) is FAILED "no network interfaces" |
  | `WifiJoin`, `WifiForget` | SSID (validated: 1–32 bytes), passphrase over the socket, never on a command line | writes `/var/lib/iwd/SSID.psk` 0600 |
  | `TailscaleUp`, `TailscaleDown` | none | `tailscale up --accept-dns=false` (flags from today's README) |
  | `AgentStart`, `AgentStop` (standdown) | none | `systemctl --no-block start/stop` the `ais-agent.socket` and `ais-exec.socket` (so socket activation cannot start the Agent again), `ais-agent.service` and the running `ais-exec@*.service` steps |
  | `Update` | plan id from `UpdatePlan` | see section 8. **Controller-only** (T3: D-T3-9): an approval could show only `update <hex>`, not the plan |
  | `UpdatePlan` | none | read-only: what `Update` would do, for the approval screen. Open to the gate: it changes nothing but a scratch copy of the package database (section 8.3) |
  | `Rollback` | snapper snapshot number | swaps subvolumes on the top level, then reboots (T3: D-T3-4, section 8.3). Not `snapper rollback N`: `/` is mounted with `rootflags=subvol=@`, so snapper's change of the default subvolume would be ignored |
  | `Rekey` | old and new code over the socket | `cryptsetup luksChangeKey`, `chpasswd` for the controller. **Controller-only** and **deferred to T4** (T3: D-T3-9): its T3 arm answers FAILED "arrives with ais reset (T4)". A model-chosen access code would lock the Controller out. When it lands, its scratch files go in `RuntimeDirectory=aisd` (0700), opened `O_CREAT\|O_EXCL` 0600 |
  | `ShareFolder`, `UnshareFolder` | a path under the controller's home | set group `ais-share`, mode 2770, default ACL; the path rules are listed under the table (T3: D-T3-11) |
  | `BrowserShow`, `BrowserHide`, `BrowserInstall` | none | kept from the browser spec, now on `aisd`. In T3 they parse and answer FAILED "the browser arrives on the new base in T5" (T3: D-T3-9) |

- **Share and unshare rules** (T3: D-T3-11, reviews C1, 9b, 13). Each component under the home is 1-255 bytes of
  `[A-Za-z0-9._+-]` and does not start with `.`, so `.git` and `.ssh` are refused; the path must be strictly under
  the home (the home itself is refused; `/home/timX` is not under `/home/tim`). Every component from the home
  down is a real folder (lstat, never followed: **no symlink components**) that the controller owns. A path is
  refused if any folder between the home and it is group `ais-share`, if it has an `ais-share` ancestor, or if it
  is under, or holds, a listed share (no share inside a share). A path with a world-writable entry (anyone could
  swap it mid-walk) or a hard-linked file (its other names, outside the path, would change too) is refused with
  nothing changed. Every recursive change is a physical walk (`-P`). The drop-in binds `BindPaths=-PATH` and
  `ReadOnlyPaths=-PATH/.git`, a cheap partial guard so the Agent cannot plant git hooks or config in a shared checkout. It misses a nested or submodule `.git` and a `.git` the Agent made itself (where none existed); unshare moves an agent-made `.git` aside (below). Unshare first
  drops the share from the drop-in, then **stops the running `ais-exec@` steps** (one still holds the bind), then
  removes the ACLs and hands everything back to the controller. A `.git` the Agent made in the folder is **moved
  aside** to `.git.agent-<secs>-<n>` (never over an existing name: the next `n`) and kept as the Agent's, so
  git's hooks and settings never run as the Controller; the new names are listed in the DONE text. A hard link
  the Agent made to a Controller file stays the Controller's. `/etc/gitconfig` sets `safe.bareRepository =
  explicit`, so git never finds a bare repository the Agent planted.
- **Concurrency and time limits** (T3: D-T3-18). Quick kinds (every kind but `UpdatePlan`, `Update` and
  `Rollback`) are served in `aisd`'s own loop with a 1 s read timeout per connection, each command capped by
  `timeout --kill-after=2 18` (18 s, plus 2 s to kill). `ShareFolder` and `UnshareFolder` share **one 18 s budget**
  for all their steps. The client therefore waits 25 s for a quick kind and 30 minutes for a long one
  (`aisd::wait_for`). The three long kinds run in a child (`rsh --aisd-job`) that gets the connection as fd 3 and
  writes its own trail and journal lines with the same id; only one runs at a time, and a second answers REFUSED
  "an update or rollback is already running". A `Grant`, `reboot` or `net up` never waits behind pacman.
- **Who may ask.** `aisd` reads the peer's uid with `SO_PEERCRED`. Requests from `controller` are allowed (the
  Controller typed them, as today). Requests from `aisgate` are allowed only with a **single-use approval token**
  that `aisui` minted when the Controller pressed approve for exactly that request (the same mechanism as browser
  decision D7). `agent` cannot open the socket (not in group `ais`). Every request and its answer go to the paper
  trail and the system journal. (T3: D-T3-9) `Rekey` and `Update` accept the controller only (`token::admit`
  refuses the gate with "only the Controller can ask for this"); the token's job is to keep `aisgate` from acting
  as root on its own, not to bind a controller-uid program.
- **Proof target.** The request parser and the token check (`req.rt`, a new `token.rt`) are `#[never_panics]`. What
  `aisd` runs (`systemctl`, `snapper`, `cryptsetup`, `pacman`) is not Rattle and is listed as trusted.

**Why a Rattle daemon and not polkit or sudo rules.**

| | `aisd` (Rattle, closed set) | polkit rules | sudoers rules |
|---|---|---|---|
| What can be asked | Only the named requests; nothing else exists | Any action a polkit-aware tool exposes (`pkexec`, systemd, NetworkManager, udisks…) | Command lines matched as strings; argument escapes are a known class of bug |
| Proof | Parser and token check proven never to panic | JavaScript rules, not proven | Not proven |
| Approval tied to one request | Yes, single-use token from `aisui` | No; polkit asks an auth agent for a password, which the Agent cannot give, so it is all or nothing | No |
| Audit | Paper trail entry per request | journal | journal |
| Cost | One more daemon (≈ the size of today's `req` code plus action code) | Rules files | One file |

polkit stays installed because systemd, iwd and others use it, but **no polkit rule grants anything to `agent` or
`aisgate`**, and `pkexec` is removed or refused by the gate (see section 7). `sudo` is not configured for either.

### 2.3 The Agent, end to end

1. The Controller types in the Agent panel. `aisui` sends it to `ais-agent` over `/run/ais/agent.sock`
   (owner `aisgate`, group `ais`, 0660).
2. `ais-agent` (uid `aisgate`) calls the model over AIS's native TLS. The API key reaches it as a systemd
   credential (`LoadCredential=`), readable only by that service. The model's reply is a list of `act` steps.
3. For each step, `ais-agent` runs today's gate: `policy::classify`, `role::narrow`, `policy::decide`,
   `undo::secret_path`. The paper trail is written by `ais-agent`, in a folder `agent` cannot write. (T3: review
   I9) **Every root step needs the approval token, whatever `escalation` says**: `escalation` can ask less often
   for steps that run as `agent`, never for a step that runs as root. Wrappers (`script -c`, `env`, `timeout`,
   `nice`, `xargs`, `nohup`, `flock` and the like) are classified like `sh -c`: Irreversible, and Unissued if
   they name a privilege or network program anywhere in their words. That list is advisory (review 11b M4): it
   only decides whether the Controller is asked first. **The sandbox (uid `agent`, no network, `NoNewPrivileges`)
   is the boundary**; a wrapper not listed is Irreversible as any installed program.
4. A step that needs approval is sent to `aisui`, which shows it in the pinned approval overlay (section 5.3). The
   answer comes back on the same socket.
5. An allowed step goes to one of three places (T3: D-T3-8, `route.rt`). An `aisd` request goes to **Root**, with
   the token. The **Mind** (in `ais-agent` itself, which holds the keys and the network) runs only the `Observe`
   views (`status`, `orient`, `whoami`, `controller`, `sphere`, `standing-orders`, `clearance`, `papertrail`,
   `sitrep`, `skills` and `discretion`, each with no more words; `ais role list`; `ais role show NAME`; `ais orders`
   alone), `ais mail`, `ais mail read N`, `ais mail send ...`, and `remember`/`recall`/`forget` (the Agent's memory
   in `/vault/agent`). Every other form of the `ais` subcommands `mail`, `role`, `orders`, `link` and `secret`
   (`ais link ...` in every form, `ais role set`, `ais orders ...`, `ais mail save`) is refused with a reason: the
   Controller runs it. Everything else goes to **Exec**: a word list sent to `ais-exec` (uid `agent`) over
   `/run/ais/exec.sock` (owner `aisgate`, 0600; `ais-exec` checks `SO_PEERCRED` is `aisgate`). `ais-exec`
   (T3: D-T3-19) is socket-activated with `Accept=yes`: each step runs in its own `ais-exec@.service` instance,
   and systemd kills the instance's cgroup when the step ends, so a background child cannot outlive its step. The
   instance journals the files it will change (`undo.rt`), runs the command with `rsh` in non-PID-1 mode, and
   returns the output, capped and wrapped as untrusted where policy says so.
   (T3: D-T3-10) The store is one, `/home/agent/.undo`, for every Agent change, shared folders included (the
   per-folder store is deferred). The Agent can write it, so it can forge entries; therefore **Agent undo is
   replayed only through `ais-exec`, as uid `agent`**, which can write nothing the Agent could not already
   write. **No controller-uid or root path ever replays `/home/agent/.undo` or `/vault/agent/.undo`** (the
   Mind's store, which `aisgate` writes and so can forge too). The Controller's `ais undo` reads only
   `/vault/.undo`.
6. A step that needs root becomes an `aisd` request plus the token from step 4. A step that needs a file the
   `agent` uid cannot write is refused with "share the folder first (`ais share PATH`)" (decision D-3).

---

## 3. Boot and login

### 3.1 Disk layout (internal SSD)

| Part | Size | Content |
|---|---|---|
| 1 ESP | 2 GiB, FAT32 | Limine, kernels and initramfs for the current system and for snapshot entries |
| 2 LUKS2 | rest | aes-xts-plain64, argon2id, label `AIS-ROOT`; inside, Btrfs |

Btrfs subvolumes:

| Subvolume | Mount | Snapshotted by | Notes |
|---|---|---|---|
| `@` | `/` | snapper `root`, pre/post every pacman transaction | system |
| `@home` | `/home` | snapper `home`, daily, keep 7 (D-7) | controller, agent, web, app homes |
| `@vault` | `/vault` | snapper `vault`, daily, keep 7 (D-7) | AIS data (section 6); kept at the old path so code changes little |
| `@snapshots` | `/.snapshots` | — | mode 0750 root; old secrets in snapshots are not readable by `agent` |
| `@log` | `/var/log` | — | logs survive a rollback |
| `@pkg` | `/var/cache/pacman/pkg` | — | not in root snapshots |

Swap: zram (`zram-generator`), no swap partition. No hibernation (out of scope).

The ESP is not encrypted. It holds only signed (D-6) or hashed kernels and initramfs images, no secrets. Rolling back
`/` must also roll back the kernel: Limine snapshot entries must carry their own kernel and initramfs copies
(`limine-snapper-sync`, as Omarchy uses). **UNVERIFIED:** that `limine-snapper-sync` keeps per-snapshot kernel
copies on the ESP and prunes them with snapper's cleanup; how much ESP space 10 entries need with the
stock `linux` kernel (estimate 60–80 MB each, so 2 GiB is enough). T1 replaces `limine-snapper-sync` (AUR only, not
in the archive) with `ais snapboot` (`src/snapboot.rt`, proven), which keeps the copies by content hash.

### 3.2 Unlock = the AIS login

The LUKS passphrase **is** the access code. There is one prompt per boot, and it is the AIS login page.

- The initramfs is built by `mkinitcpio` with the `systemd` and `sd-encrypt` hooks, plus a new hook `ais-unlock`.
- `ais-unlock` is a small Rattle program in the initramfs. It reuses `login.rt` (proven), `fb.rt`, `psf.rt` and
  `theme.rt` to draw today's login page on the framebuffer that the kernel's `simpledrm` / i915 fbdev emulation
  gives (Arch's stock kernel config has `DRM_FBDEV_EMULATION`; **UNVERIFIED** on the Surface's i915).
  It reads the keyboard through evdev, as `aisui --login` does today.
- It answers the systemd password query for `AIS-ROOT` as a password agent (the `systemd-ask-password` agent
  protocol: `/run/systemd/ask-password/ask.*` files and a datagram socket). This keeps `sd-encrypt` and `crypttab`
  standard; AIS only replaces the prompt. **UNVERIFIED:** that a non-Plymouth password agent in the initramfs is
  picked over the console agent; fallback is to run `cryptsetup open` from `ais-unlock` and let `sd-encrypt` find
  the mapping open.
- Three wrong codes power the machine off, as today. The theme comes from a copy of `theme.conf` placed in the
  initramfs at build time (the vault is not open yet).
- If `ais-unlock` fails to start (no framebuffer), the stock text prompt of `systemd-ask-password` is the fallback.

### 3.3 Into the session

- `greetd` with `initial_session` logs the controller in once per boot without asking again: the access code was
  just typed. Every later login (after logout, at tty2, at the lock screen) asks for the controller's password.
- The controller's password is set equal to the access code at install and kept equal by `aisd Rekey`
  (`ais reset`). It is one secret for the human.
- The session command is `ais-session`: it starts the compositor with AIS's config, which starts `aisui`
  fullscreen. If `aisui` exits, the compositor stays and a key brings it back; after 3 crashes in a minute the
  session shows a Terminal window instead (today's PID 1 rule, moved).
- **Screen lock** (new, needed now that the disk stays unlocked while the lid is closed): `swaylock` on lid close,
  suspend and a key (D-8). The lock uses the controller's password, so it is the access code.

### 3.4 Rescue

| Problem | Way in |
|---|---|
| `aisui` broken | Ctrl+Alt+F2: getty on tty2, controller login, shell `rsh` (or `bash`, D-9) |
| Session broken | Same, tty2 |
| An update broke boot | Limine menu: pick the previous snapshot entry; then `ais rollback` to make it permanent |
| systemd cannot reach the default target | `emergency.target`. Root is locked, so `SYSTEMD_SULOGIN_FORCE=1` lets it open without a root password. The disk was already unlocked with the access code, so this gives nothing to someone without it (D-4). |
| Disk will not unlock / Limine broken | The AIS installer USB (section 10) has a rescue shell with `cryptsetup` and `arch-chroot` |

---

## 4. Kernel and Surface Pro 7 hardware

Decided (D-1, Tim 2026-12-27): **the stock Arch `linux` kernel only.** No linux-surface kernel or repo, and no
`linux-lts` entry: rollback comes from the Btrfs snapshot entries in the boot menu (section 8.3). The cost: the
touchscreen and pen may not work (IPTS support in mainline is the open question below), so the first step on the
device is a check from the installer USB before anything is erased (T1 plan, "device check").

| Hardware | Driver / package | Status |
|---|---|---|
| Wi-Fi (Intel AX201) | `iwlwifi`, `linux-firmware-intel` (`iwlwifi-Qu-c0-hr-b0-77.ucode`, as on the stick today) | Works on the stick today |
| GPU (Ice Lake Iris Plus) | `i915`, `mesa`, `vulkan-intel`, `intel-media-driver` (VA-API) | Mainline; Omarchy already runs on this device. Video decode **UNVERIFIED** |
| Type Cover keyboard and touchpad | `surface_aggregator`, `surface_hid`, `hid-multitouch` | Mainline for SP7 (**UNVERIFIED** detach/reattach) |
| Touchscreen and pen | IPTS: needs linux-surface's kernel side plus the `iptsd` daemon | **UNVERIFIED**, likely **not working** on the stock kernel (D-1). Checked from the installer USB first (device check); accepted as a gap if missing |
| Audio | HDA codec + `sof-firmware`, PipeWire + WirePlumber | **UNVERIFIED** which path SP7 needs; browser spec section 11 listed SOF |
| Battery, buttons, lid | `surface_aggregator` family (`surface_battery`, `surface_acpi_notify`, `soc_button_array`) | Mainline (**UNVERIFIED** on 6.18) |
| Cameras | not supported | Out of scope |
| Clock | `systemd-timesyncd` | The RTC reads 1970 at first boot (README); timesyncd fixes it after network |
| Display | 2736×1824, scale 2 in the compositor | aisui's font sizes revisited (section 5) |

Kernel cost of moving to Arch packages: modules are back (`CONFIG_MODULES=y`), user namespaces are on (bubblewrap,
Chromium), and the kernel is not built by `boot/build-kernel.sh` any more. `boot/kernel/ais.config` is dropped.
Module loading by the Agent is not a concern: it needs root, which only `aisd` has, and `aisd` has no request for it.

---

## 5. Graphics stack

Tim wants one screen that runs `aisui`, the browser for the web, custom web apps (browser spec M5) and native
software. Three options were compared.

| | A. Keep today: `aisui` on fbdev tty1, Chromium in cage on tty3 | B. Wayland compositor; `aisui` as a native Wayland client | C. Wayland compositor; `aisui` as a text program in a terminal (foot) |
|---|---|---|---|
| Native apps | No (cage shows one window) | Yes | Yes |
| Several browser/app windows | No | Yes | Yes |
| `aisui` look | Unchanged | Unchanged: it already draws into a RAM back buffer; that buffer becomes a `wl_shm` buffer | Lost: pixel UI, mouse pointer, theme become terminal cells |
| Riskiest part | fbdev after KMS on i915 (browser spec: QEMU only, never on the Surface); VT switching between two graphics owners | A Wayland client shim in C (new trusted code); approval overlay spoofing (5.3) | aisui rewrite |
| Touch, pen, HiDPI scaling | aisui must do it all itself | Compositor does it | Compositor + terminal |
| Code to keep | All | `fb.rt` drawing, `tile.rt`, `vt.rt`, `theme.rt`, `psf.rt`, damage tracking. Drop `mouse.rt`, VT and fb C | Little of the UI |

**Recommendation: B**, with `aisui` fullscreen on workspace 1 keeping its own tiling inside, and Chromium and native
apps as normal windows on other workspaces (or tiled beside it). Ctrl+B (browser spec D1) becomes "go to the browser
workspace". The fbdev drawing code survives because `ais-unlock` still uses it in the initramfs.

### 5.1 Which compositor

| | sway | Hyprland (Omarchy) | niri |
|---|---|---|---|
| Base | wlroots (same family as cage, which M1/M2 already run) | own (aquamarine) | own (Smithay) |
| Pace of breaking change | Slow, stable config | Fast; config and plugin breakage between releases | Fast, young |
| Tiling model vs aisui | i3-style; simple to keep aisui fullscreen | Dynamic tiling, animations | Scrolling columns |
| Touch and tablet | Basic touch; no gestures without extra tools | Better gestures (plugin) | Some |
| Security-context protocol (`wp-security-context-v1`), to stop sandboxed clients using privileged protocols | **UNVERIFIED** (believed yes, since 1.9) | **UNVERIFIED** | **Yes**, read in niri's source (v26.04, `src/niri.rs`, `SecurityContextState`): a client on a security-context socket is "restricted" and gets no layer-shell, session-lock, wlr/ext data-control, input-method, virtual keyboard or pointer, foreign-toplevel, output-management or screencopy globals. Not yet tested against a running niri (T2/T5) |
| Tim's familiarity | Low | High | Low |

**Decided (D-2, Tim 2026-12-27): niri** (Arch package `niri`, 26.04 at the pinned date). It supports the
security-context protocol (row above), which section 5.3 depends on. Its scrolling-column model fits `aisui`: one
fullscreen column on workspace 1. Its config (KDL, `~/.config/niri/config.kdl`; AIS ships it in the `ais` package and
points the session at it with the `NIRI_CONFIG` environment variable) is short and static. The cost is pace: niri is young and changes
between releases, which the pinned archive date and snapshots absorb. The first draft recommended sway.

### 5.2 `aisui` as a Wayland client

- A small C file (`c/ais_wl.c`) wraps `libwayland-client`: connect, `xdg_toplevel` fullscreen, a `wl_shm` buffer the
  Rattle side draws into, `wl_surface.damage_buffer` from the existing damage tracker, keyboard (xkbcommon keysyms
  mapped to today's key codes), pointer and touch. This is new trusted code and new axioms; the goal is under 600
  lines. (T3: D-T3-14) The wire probe moved to `tests/wl/probe.c`, which `#include`s `c/ais_wl.c` with
  `AIS_WL_PROBE` defined: the shipped `rsh` has no `--wl-probe`, and `c/ais_wl.c` is under 600 lines.
- Terminal windows run `rsh` as the controller on a pty, as today (`AIS_PTY=1`). PID 1's "routing" role is gone:
  `reboot`, `ais net up` and the rest become `aisd` requests from the controller.
- HiDPI: the compositor scales by 2; `aisui` draws at the buffer scale it is given so the Terminus sizes (16/24/32)
  stay sharp.

### 5.3 The approval overlay must not be spoofable

Today only `aisui` can draw, so its pinned approval overlay is trustworthy. Under a compositor, any client could draw
a fake "Approve?" box, and any focused window gets keys. Rules:

- Approval is confirmed by a **compositor-reserved key**, Super+Enter, bound in niri's config
  (`binds { Mod+Return { spawn "ais" "approve"; } }`, which talks to `aisui` over its socket). niri does not pass a
  bound key to the focused client, so a web page or app cannot press it. Clicking a button is not enough.
  **UNVERIFIED** until T2: that no other niri binding or the keyboard-shortcuts-inhibit protocol (which a fullscreen
  client may ask for) lets a client receive Mod+Return; AIS's config sets `allow-inhibiting=false` on that bind.
  (T3: D-T3-6) The inhibit is **mitigated**: `allow-inhibiting=false` also on Mod+A, Mod+T and Mod+1 (Mod+Return
  and Mod+L already have it), so a fullscreen client can never trap the Controller. `drm_lease` (non-desktop
  outputs only), `mutter_x11_interop` (X11 dialog parenting) and `idle_notifier` (an idle-time side channel)
  stay available to restricted clients and are **accepted risks**; the T3 test pins the restricted global set
  exactly.
- (T3: D-T3-5) **What `aisui` checks before it approves.** `ais approve` is only the key's carrier; niri IPC
  `spawn`, a virtual keyboard from an unrestricted controller client, or a bare `ais approve` must not approve by
  themselves. `aisui` approves only if all hold: the peer is `aisui`'s own uid; the peer has **no controlling
  terminal**; Super is **held, or was released at most 300 ms ago** (niri spawns the Super+Return command after the
  press, so not 0 ms) and went down at most 1500 ms ago; **the press came after the prompt was drawn**; the prompt
  has been shown for at least 300 ms; and **one approval per press** (a held Super needs a new press). Super
  already held when `aisui` gets keyboard focus counts as pressed at that moment. **The first refused attempt
  cancels the approval**, so a script that retries loses at once. The Mind can also withdraw a prompt with
  `Cancel(id)`; an unanswered prompt expires after **120 s**. A second program that connects as the approver
  replaces the first: the replaced one is told (`Error REPLACED`) and `aisui` takes the place back. `aisui` is
  **single-instance**: its exe link is compared with `" (deleted)"` stripped, so a package update that replaced
  `/usr/bin/rsh` does not lock it out.
- (T3: D-T3-5, residual) **Any program running as uid 1000 (the controller) can approve, or take the approver's
  place.** It can connect to `agent.sock` as the approver and answer yes, mint its own Grant, or inject Super with
  a virtual keyboard and then run `ais approve` without a tty. The checks stop only a naive `ais approve` (a typed
  command, niri IPC spawn, a piped `yes`). This is accepted because a controller-uid program can ask `aisd`
  directly anyway (section 2.2: controller requests need no token). The token keeps **aisgate** (the Agent) from
  acting as root on its own; it does not bind the Controller's own uid. The README must state this before release (Task 16).
- (T3: D-T3-12) In T3 the approval is drawn inside `aisui`'s own pinned panel, as today; a Terminal `ais ask`
  prints "Approval needed: open AIS (Super+A), then press Super+Return" and then "waiting for approval in AIS (Super+Return)" while it waits. The layer-shell overlay and its spoof test belong to T5.
- `aisui` is a normal xdg toplevel (app id `ais.aisui`) that a niri window rule opens fullscreen on workspace 1
  (`window-rule { match app-id="^ais\\.aisui$"; open-on-workspace "1"; open-fullscreen true; }`).
- The overlay is drawn by `aisui` as a layer-shell overlay. Chromium and `app`-uid clients connect through a
  security-context socket (5.1), so they cannot create layer-shell surfaces, capture the screen or inject input.
  niri implements this (5.1); a test in T2 confirms it on the running system. If it failed, the mitigation is to
  start those clients on a filtering Wayland proxy, or state it as a risk.
- Paste is still blocked while an approval is open (TUI spec section 3).

---

## 6. The vault on an encrypted disk

The whole disk is LUKS now, so the vault's encryption moves to the disk. What stays is the **separation**: who can
read what. The path `/vault` stays, as a subvolume, so `undo::secret_path` and the rest change little.

| Path | Owner:group, mode | Readable by `agent`? | Notes |
|---|---|---|---|
| `/vault` | controller:ais 2750 (T3: D-T3-1, pending Tim's confirmation; earlier text: root:ais 0750) | No | The controller writes `ais.conf`, `station.conf` and `theme.conf` with temp-then-rename, which needs write access to the folder. The setgid bit keeps group `ais` on files it makes. `agent` is not in `ais` and others get no access |
| `/vault/ais.conf` | controller:ais 0640 | No | `aisgate` reads it through group `ais` |
| `/vault/intel/*.key`, `/vault/secrets/` | controller:controller 0700 folders, files 0600 (T3: D-T3-2, pending Tim's confirmation; earlier text: root:root 0600) | No | `ais link setup` and `ais secret add` run as the controller and no `aisd` request saves a key. Given to `ais-agent.service` with `LoadCredential=` (systemd reads them as root); `aisgate` and `agent` cannot read the files directly |
| `/vault/mail/` | aisgate:aisgate 0700 | No | mail runs in `ais-agent` |
| `/vault/trail/`, journal of approvals | aisgate:ais 0750 | No | Append-only from the Agent's side: `agent` cannot write it. (T3: D-T3-3) One file, `/vault/trail/papertrail.log`, `aisgate:ais 0660` with the append-only attribute (`chattr +a`, set by tmpfiles `h`): `aisgate`, the controller (group `ais`) and `aisd` (root) append, nobody rewrites it. Every writer opens it `O_WRONLY\|O_APPEND\|O_NOFOLLOW` (`trail::append`, one path constant `trail::PATH`). A failed append is not silent: `aisd` writes `aisd: id=... TRAIL-FAILED errno` to the journal. Accepted: the controller can append lines that claim actor `agent`; the journal's `aisd:` lines (root-written) are the cross-check |
| `/vault/roles/`, `/vault/orders` | controller:ais 0640 | No | Controller-only edits, as today |
| `/vault/missions/NAME/` | controller:ais-share 2770 when shared | Only shared missions | |
| `/vault/station.conf`, `theme.conf` | controller 0600 | No | |
| `/vault/browser/profile` | web:web 0700 | No | Browser spec section 5, unchanged |
| `/vault/net/wifi.conf` | dropped | — | Wi-Fi moves to `/var/lib/iwd` (root 0600) |
| `/home/agent` | agent:agent 0700 | Yes | The Agent's own workspace and its `.undo` |

`undo::secret_path` and `control_only` stay as the gate's first check, so a refused path is refused with a clear
message before the kernel would refuse it. File permissions are the second check, which the old design did not have.

---

## 7. Agent confinement

Layers, from outside in. Every row has a test in the confinement suite (section 13).

| Layer | Mechanism |
|---|---|
| Identity | Separate uids `aisgate` (mind) and `agent` (hands). `agent` has `nologin`, no password, not in `wheel`, `ais`, `render`, `audio`, `video`, `input`, `systemd-journal`. |
| No privilege gain | No sudoers entry; no polkit rule; `NoNewPrivileges=yes` on both units, so setuid binaries (`sudo`, `su`, `pkexec`, `passwd`, `mount`…) cannot raise privilege. `RestrictSUIDSGID=yes`. (T3: D-T3-7) `pkexec` is refused at three layers (the gate classifies it Unissued; the two flags above; no polkit rule); its setuid bit stays, because stripping it would make `ais drift` report polkit as changed. |
| The gate | `sudo`, `su`, `doas`, `pkexec`, `run0`, `systemd-run`, `machinectl` classified Unissued (never run). Root needs go through `aisd` requests with a token. |
| Filesystem | `ais-exec@.service` instances (T3: D-T3-13, D-T3-19; `Accept=yes`, one instance per step): `ProtectSystem=strict`, `ProtectHome=tmpfs` + `BindPaths=/home/agent` + each shared folder, `PrivateTmp=yes`, `PrivateDevices=yes`, **`TemporaryFileSystem=/run`** (a step needs nothing in `/run`: this hides `/run/ais`, `/run/credentials`, D-Bus, resolved's varlink socket and tailscaled's socket), `InaccessiblePaths=/vault`, **`PrivateIPC=yes`**, `ProtectKernelTunables/Modules/Logs=yes`, `ProtectControlGroups=yes`, `ProtectProc=invisible` (cannot see other users' processes). |
| Resources | `ais-agent.slice`: `MemoryMax=1G`, `TasksMax=256`, `CPUWeight=50` (numbers to tune on device), and (T3: D-T3-17) **`MemorySwapMax=0`**, so zram cannot carry an Agent command past `MemoryMax`. Each `ais-exec@` instance also has its own lower limits (`MemoryMax=768M`, `MemorySwapMax=0`, `TasksMax=192`) and **`RuntimeMaxSec=10min`**, so a fork bomb or a 4 GiB command hits the instance limit first and leaves the mind (`ais-agent`, same slice) room to answer. Out of memory kills Agent commands, not the session (today: OOM is a kernel panic). |
| Network | `ais-exec@.service`: `IPAddressDeny=any`, **`PrivateNetwork=yes`** (T3: D-T3-13; it also cuts abstract sockets such as `@/tmp/.X11-unix/X0`), `RestrictAddressFamilies=AF_UNIX`. `ais-exec@` and `ais-agent` both **`Requires=ais-nft.service`**, so stopping the lock stops them (review I1). Network programs are "not yet issued" in `policy.rt` already. `ais-agent.service` (mind) may reach the internet for model, mail and Tailscale peers; an nftables `meta skuid` rule as a second lock (D-5 on narrowing it). (T3: D-T3-15) `ais-nft.service` loads `/usr/share/ais/agent.nft`, which drops every packet uid `agent` sends; the `nftables` package is in the declared list and its own `/etc/nftables.conf` is left alone, so drift stays clean. |
| Kernel calls | `SystemCallFilter=@system-service`, `LockPersonality`, `MemoryDenyWriteExecute` on `ais-agent` (not on `ais-exec`: interpreters need W^X exceptions), `RestrictNamespaces=yes` on both. |
| `aisd` itself (T3) | `aisd.service` has **no `ProtectClock=`, `DeviceAllow=` or `PrivateDevices=`**: `ProtectClock=` implies `DeviceAllow=char-rtc`, which would close the device list, and the rollback job mounts `/dev/mapper/root`. Its other hardening stays (`PrivateTmp`, `ProtectHostname`, `UMask=0077`, `LockPersonality`, `RestrictRealtime`) |
| Other users | `ptrace` blocked by Yama `ptrace_scope=1` plus different uids. The controller's Wayland and PipeWire sockets live in `/run/user/1000` (0700), so `agent` cannot reach the screen, keyboard or microphone. |
| Display, browser | The Agent touches the browser only through the CDP broker's fixed subset (browser spec section 4 and M4), each non-Observe action with a token (D7). |

What this does **not** stop: the Agent reading or changing anything in folders the Controller shared, or asking
for (and getting, if approved) any `aisd` request. That is by design: those are the Controller's choices.
(T3: review I2) The shared-folder risk in particular: code in a shared folder (a Makefile, a script, a git
hook the Controller did not read) can be changed by the Agent and then run by the Controller with the
Controller's rights. `.git` is read-only for the Agent (`ReadOnlyPaths=`) and `ais share` says so, but the
Controller must read what the Agent wrote before running it. A program's socket file inside a shared folder is
reachable by the Agent too.

---

## 8. Updates, snapshots and drift

### 8.1 Declared package list

- `pkg/ais.packages` in the repo: the explicit packages (`pacman -Qqe` should equal it), one per line, with a comment
  per group (base, kernel, disk and boot, graphics, browser, audio, network, compositor, AIS).
- `pkg/archive.date`: the Arch Linux Archive date the system is pinned to (as `boot/browser/packages.lock` pins a
  snapshot today). `/etc/pacman.d/mirrorlist` points at `https://archive.archlinux.org/repos/YYYY/MM/DD/$repo/os/$arch`.
  Every package comes from the archive (D-1: no third-party repo).
- The AIS programs themselves (`rsh`, `aisui`, `aisd`, `ais-unlock`, configs, units) are built into a local package
  `ais` (a `PKGBUILD` in `pkg/ais/`), so pacman owns every file AIS installs and `pacman -Qkk ais` detects changes.

### 8.2 Drift detection

`ais-drift.timer` (daily) and `ais status` run `ais drift`:

1. explicit packages vs `pkg/ais.packages`: extra, missing;
2. installed versions vs the pinned date;
3. `pacman -Qkk` on packages AIS owns and on `/etc` files those packages ship (changed config);
4. enabled systemd units vs the list in `pkg/ais.units`.

Drift is reported in `aisui`'s status bar and the paper trail. It is not fixed silently. `ais drift fix` asks for
approval, then removes extras and installs missing packages through `aisd Update`.

### 8.3 `ais update` and rollback

1. The Controller (or the Agent, with approval) moves `pkg/archive.date` forward, normally by pulling the repo.
2. `ais update` asks `aisd UpdatePlan` (T3: D-T3-9, D-T3-18): the package diff, the download size, and the kernel
   change if any. In T3 `ais update` prints the plan in the Terminal and asks "Update now? Type yes:" (only the Controller can ask, so no token); the approval overlay is T5. The plan is ordered by risk (remove, kernel, install, upgrade)
   and capped at about 3800 bytes; what does not fit is counted ("… and K more upgrades"), never dropped silently.
   The plan id is a hash of the shown text, so what is approved is what runs. The download size is the sum of
   what is still to download. `UpdatePlan` also rewrites `/etc/pacman.d/mirrorlist` for the pinned archive date (0644). It works on a **scratch `--dbpath`** (`/run/aisd/db-ID`, with only
   `local` linked to the real `/var/lib/pacman/local`, removed first afterwards), so the real sync database is
   untouched until the Controller approves.
3. On approval, `aisd Update` (controller-only, a long job): runs the real `pacman -Sy`, then `-Sup` for the
   plan, and **checks the id** (a changed plan is REFUSED "the plan changed; run ais update again"); then `snapper`
   pre snapshot (via `snap-pac`) → `pacman -Su --noconfirm` against the pinned date → the declared packages
   still missing (`-S --needed`) → post snapshot → `limine-snapper-sync` writes a boot entry for the pre snapshot
   → `mkinitcpio` (pacman hook) → `ais drift` must be clean.
4. If any step fails, `aisd` reports it (FAILED, with the end of the tool's output) and does not reboot. The
   Controller can `ais rollback`.
5. `ais rollback [N]` (T3: D-T3-4): `aisd Rollback` (the default is the last pre-update snapshot) does **not** run
   `snapper rollback N`: `/` is mounted with `rootflags=subvol=@`, so snapper's change of the default subvolume
   would be ignored. It swaps subvolumes on the top level (`rollback.rt::steps`): snapshot `@snapshots/N/snapshot`
   → `@rollback-new` (with `db.lck` deleted there), the old `@` kept as `@rollback-STAMP`, N's kernel and
   initramfs copied back over the ESP's (keeping `.old` copies), `ais snapboot`, then reboot. **Every step has an
   undo**: on a failure `aisd` runs the undos of the steps done, newest first, so the disk always has an `@`
   and a matching kernel and initramfs; a failed undo is reported as FAILED, naming the step. A rollback to a
   snapshot with **no snapboot record** is refused (FAILED "snapshot N has no boot record"), because its kernel
   is unknown. A leftover `@rollback-new` from an earlier try is **renamed** to a fresh `@rollback-STAMP`, never
   deleted (it may be all that is left). After a success, `aisd` deletes all but the newest two `@rollback-*`.
   The rollback text says that **`/var/lib` goes back with `/`** (iwd's networks, tailscale state, `aisgate`'s
   home); `@vault`, `@home` and `@log` do not. Split tests with fakes cover the step order and the undo; the swap from a normal boot (the
   default) and from a snapshot boot, and with a step failing in the middle, is **to be verified in QEMU (Task 15)**. From an unbootable system: pick the snapshot entry in Limine, then
   `ais rollback` from it.

Snapshot policy: `snap-pac` pre/post on every pacman run; keep the last 10 pairs (`NUMBER_LIMIT=10`); no timeline on
`@`. `@vault` and `@home` follow D-7. Rollback of `/` never touches `@vault`, `@home` or `@log`.

pacman itself checks package signatures (`SigLevel = Required DatabaseOptional`). AIS adds nothing to that.

---

## 9. What happens to today's code

| Today | Fate | Where it goes |
|---|---|---|
| `rsh` as PID 1: init, reap, mounts, hostname (`rsh_init`, `rsh_reap`, `rsh_mount*`, `rsh_sethostname`) | **Dropped** | systemd, fstab, crypttab, hostnamed |
| Vault unlock and seal (`vault.rt` `unlock`, `seal`, `find`) | **Dropped** from the session | `sd-encrypt`; `ais-unlock` for the prompt |
| `vault.rt` `rekey`, `write_atomic`, `read_conf`, `update_conf*` | **Kept** | `rekey` moves into `aisd Rekey` |
| Login page and first-boot setup (`login.rt`, `login_io.rt`, `setup*.rt`, `wizard.rt`) | **Ported** | `login.rt` → `ais-unlock` in the initramfs; setup runs in the first session (Agent codename, provider key by QR, Wi-Fi) |
| Supervising `aisui`, crash rule, rescue on tty2 | **Ported** | `ais-session` + compositor; getty on tty2 |
| Request channel (`req.rt`, `rsh_req_*`) | **Ported and extended** | `aisd` (section 2.2); the socket pair becomes a Unix socket with `SO_PEERCRED` |
| DHCP, DNS, SNTP (`dhcp.rt`, `dns.rt`, `sntp.rt`), `wifi.rt`, `wpa_supplicant` | **Dropped from the running system** (D-5) | `systemd-networkd`, `systemd-resolved`, `systemd-timesyncd`, `iwd`. The Rattle modules stay in the tree and in the proof table |
| `tailscale.rt` | Kept | runs `tailscale` against the packaged `tailscaled.service` |
| Native TLS, X.509, crypto (`tls*.rt`, `x509.rt`, `p256.rt`, `rsa.rt`…) | **Kept** | model calls and mail in `ais-agent`. CA roots from Arch `ca-certificates` (one trust store with the browser) instead of `boot/roots-der.sh` (D-10) |
| Gate (`policy.rt`, `verdict.rt`, `role.rt`, `undo.rt`, `trail.rt`) | **Kept** | in `ais-agent` (gate) and `ais-exec` (journal) |
| `aisui` drawing, tiling, Terminal, Nano, instruments (`fb.rt`, `tile.rt`, `vt.rt`, `editor.rt`, `station.rt`, `instrument.rt`, `theme.rt`, `psf.rt`) | **Kept** | output goes to a `wl_shm` buffer |
| Console mouse, VT and fb C (`mouse.rt`, `rsh_mouse_*`, `rsh_vt_*`, `rsh_console_*`, `rsh_fb_*`) | **Dropped** from `aisui`; fb kept for `ais-unlock` | Wayland input |
| Browser jail (`rsh_jail_spawn`), seatd, cage, squashfs on the RSH partition, `BrowserInstall` from a stick | **Replaced** | Chromium from pacman (`chromium` package, version in `pkg/ais.packages`); jail = bubblewrap started by the broker as uid `web`/`app` (section 9.1) |
| Browser broker, CDP subset, managed policy, lock/age policy (`browser.rt`, `browser_io.rt`) | **Kept**, I/O rewritten | broker as `ais-browser.service`; age policy reads the package build date |
| Image build (`boot/build-initramfs.sh`, `make-usb-image.sh`, `write-stick.sh`, `build-kernel.sh`, `boot/kernel/`) | **Retired** (D-11) | tag `image-final`, then removed from `main` after T6 |
| `boot/build-rattle.sh`, `prove.sh`, `proof-status.sh`, `build-standin.sh` | Kept | now also build the `ais` package |

### 9.1 Browser under the new base

- Chromium, mesa and codecs come from signed Arch packages. The squashfs, its sha256 lock, the RSH-partition
  copy and the stick install path go away. Browser spec decisions D3, D4, D9 and D13 are replaced by "pinned by
  `pkg/archive.date`, verified by pacman signatures".
- `ais-browser.service` runs the broker as root with `CapabilityBoundingSet=CAP_SETUID CAP_SETGID CAP_SYS_ADMIN`
  (the last only if bubblewrap needs it to set up mounts; **UNVERIFIED**, aim for none by using unprivileged user
  namespaces under uid `web`). It starts Chromium with `--remote-debugging-pipe` as uid `web` inside bubblewrap:
  read-only `/usr`, `/etc/chromium`, fonts; read-write `/vault/browser/profile` and `/vault/downloads`; the GPU
  render node; a security-context Wayland socket made for it by the session (5.3); the PipeWire socket for audio
  (M3); no `/vault` otherwise, no `/home`, no `/run/ais`.
- The cgroup becomes a systemd slice `ais-browser.slice` (`MemoryMax=2G`, `TasksMax=512`, from today's values) and
  `ais-apps.slice` for M5.
- The broker reaches Chromium's windows through the compositor, not a VT: `BrowserShow` focuses the browser
  workspace.
- Chromium's own sandbox works as on any Arch system (user namespaces on). `chrome://sandbox` is the check.

---

## 10. Installer: `ais install`

Booted from an AIS installer USB: an `archiso` profile in the repo (`pkg/iso/`) that adds the `ais` package and
`ais install`. Writing that USB is a manual step for Tim; this spec does not automate writing a drive.

`ais install` is a Rattle program that computes a **plan** (a pure function from the answers to a list of steps,
proven never to panic and tested on the host), shows it, and runs it after the Controller types the disk's serial
number to confirm (review of T1: two disks can share a model name).

1. Pick the target disk (refuse the disk the installer booted from, and any disk under 64 GiB).
2. Show the disk's current partitions and say plainly that everything on it is erased.
3. `sgdisk`: ESP 2 GiB, LUKS rest (section 3.1).
4. Ask for the access code twice (`login.rt` rules); `cryptsetup luksFormat --type luks2 --pbkdf argon2id`.
5. `mkfs.btrfs`, create subvolumes, mount with `compress=zstd,noatime`.
6. Write the archive mirrorlist; `pacstrap` the declared list; install the `ais` package from the installer.
7. `fstab`, `crypttab.initramfs`, `mkinitcpio` with `ais-unlock`, Limine on the ESP, `limine-snapper-sync`, snapper
   configs, `snap-pac`.
8. Users and groups (section 2.1); controller password = access code; root locked.
9. Enable units; copy `ais` config; first snapshot `install`.
10. Optional (D-6): Secure Boot with `sbctl` and own keys.
11. Reboot. The first session runs AIS setup (Agent codename, provider key by phone QR, Wi-Fi). The vault starts
    empty: it is rebuilt from scratch (section 11).

The installer never writes to a disk the Controller did not confirm. In QEMU it writes only to a disk image file.

---

## 11. Moving from the stick vault: dropped

Decided (Tim, 2026-12-27): **the vault is rebuilt from scratch** on the new base. There is no `ais import-stick`
and no `ImportStick` request. Tim sets up the provider key, Wi-Fi, roles and missions again in the first session;
the old stick stays as it is, as a cold backup that nothing reads.

---

## 12. Proofs and the trusted base

- Modules leaving the running system (`dhcp`, `dns`, `sntp`, `mouse`) stay in the tree and stay proven, but the
  README must say they are not in the running system. The count N in the claim counts **modules in the shipped
  programs** (`rsh`, `aisui`, `aisd`, `ais-agent`, `ais-exec`, `ais-unlock`, `ais install`), produced by
  `boot/proof-status.sh`, not typed by hand.
- New proof targets: `req.rt` (extended), `token.rt`, the install plan, `policy.rt` (not proven today; the claim
  says "policy engine compiled with Rattle", not proven, until it is).
- Trusted and not Rattle, named in the README: Linux, systemd, glibc, pacman, cryptsetup, btrfs-progs, snapper,
  Limine, the compositor, PipeWire, iwd, tailscaled, Chromium, mesa, and AIS's C files (`c/rsh_sys.c` shrunk,
  `c/ais_wl.c` new), each with its axiom count.

---

## 13. Testing

| What | Where | How |
|---|---|---|
| Host tests | build box | existing `src/*.rt` tests; new ones for `req`/`token`, install plan, drift diff, path/permission table of section 6 |
| Install | QEMU q35 + OVMF, 64 GiB qcow2 **file** | `ais install` from the archiso image; boots to the AIS login |
| Unlock | QEMU | right code opens; 3 wrong codes power off; no framebuffer → text prompt |
| Rollback | QEMU | install an update that breaks `aisui` (a test package); boot the snapshot entry from Limine; `ais rollback`; system as before; `@vault` unchanged |
| Drift | QEMU | install an extra package by hand; `ais drift` reports it; `ais drift fix` removes it |
| Confinement suite (`tests/confine/`) | QEMU, then device | as uid `agent`: read `/vault/intel/x.key`, `/vault/ais.conf`, controller's home → denied; write `/etc`, `/usr` → denied; `sudo -n true`, `pkexec`, `su` → fail; connect TCP/UDP to any address → denied; open `/run/ais/aisd.sock` → denied; `ptrace` / `kill` an `aisgate` or controller process → denied; see other users' processes in `/proc` → none; fork bomb → capped by `TasksMax`, session survives; allocate 4 GiB → only the Agent command is killed |
| Gate end to end | QEMU | approve an `aisd` request with a token; replay the token → refused; request from `aisgate` without token → refused |
| Overlay | QEMU, then device | a test Wayland client draws a fake approval box and sends Super+Enter → nothing approved |
| Browser | QEMU, then device | browser spec checks (CDP subset, profile perms, `chrome://sandbox`), now under bubblewrap |
| Device | Surface Pro 7 | everything in section 4's table; suspend/resume with lock; 8-hour idle; one real `ais update` and one rollback |

Nothing in testing writes a real drive except the final Surface install, which Tim runs himself.

---

## 14. Milestones and acceptance criteria

**T1: base install in QEMU.** `pkg/ais.packages`, `pkg/archive.date`, archiso profile, `ais install` (plan + run),
snapper + Limine. Accept: installs to a qcow2 file; boots with the stock text LUKS prompt to a tty login;
`pacman -S` makes a pre/post pair and a Limine entry; booting that entry works; `ais drift` is clean.

**T2: AIS session.** `ais` package, greetd `initial_session`, niri config, `aisui` as a Wayland client, Terminal
windows as controller `rsh`, tty2 rescue, swaylock. Accept: after unlock the session appears with no second prompt;
all panels work; killing `aisui` 3 times in a minute falls back as specified; lock asks for the access code.

**T3: users, `aisd` and the Agent split.** Users of 2.1, `aisd` with the request set, `ais-agent` and `ais-exec`
units, credentials, the token path, `ais share`. Accept: `ais ask` works end to end; the confinement suite passes
in full; every `aisd` request appears in the paper trail; `policy.rt` tests unchanged.

**T4: the AIS login at unlock.** `ais-unlock` hook. Accept: the AIS login page is the only prompt at boot; 3 wrong
codes power off; `ais reset` changes LUKS and the controller password together; text fallback works.

**T5: browser on the new base.** Broker as a unit, bubblewrap jail, packaged Chromium, PipeWire audio (old M3),
then M4 and M5 as specified in the browser spec. Accept: browser spec M2 checks pass in QEMU; overlay spoof test
passes.

**T6: Surface install.** Tim erases Omarchy and runs `ais install` on the device; the vault starts empty (section 11).
Accept: section 4's table checked and filled in on the device; 1 week of daily use.

**T7: updates and rollback on the device; Secure Boot (if D-6 yes).** Accept: one real `ais update` and one
`ais rollback` on the device; drift timer reports in the status bar.

**T8: README and claims.** Section 17. Accept: `boot/proof-status.sh` produces N; every "not Rattle" item of
section 12 is listed; image scripts removed or tagged per D-11.

---

## 15. Risks

| Risk | Mitigation |
|---|---|
| The trusted base grows from "a kernel and a shell" to a whole distribution | Said plainly in the README. The proven parts are the gate, the request parser, the UI's logic and crypto; the rest is the same as any Arch system |
| Rolling-release breakage | Pinned archive date; pre-update snapshots; rollback from the boot menu |
| Kernel/ESP mismatch after rollback | `ais snapboot` keeps each pre-update snapshot's kernel and initramfs on the ESP; T1 boots a snapshot entry; a kernel update is covered in T3's rollback test |
| Stock kernel lacks Surface touch and pen (D-1) | Device check from the installer USB before the install; accepted as a gap |
| Approval spoofing by windows | Compositor-reserved key, security context (5.3), tested |
| Autologin and an open laptop | Screen lock on lid and suspend; same code as the disk |
| A gate bug | Now bounded by uid `agent`'s permissions and the unit sandbox, not "root" |
| Controller's `wheel`/sudo misused by an approved command | The gate refuses `sudo`/`su`/`pkexec`/`run0` for the Agent; commands never run as the controller (D-3) |
| Losing the stick's "plug in anywhere" property | Accepted by Tim's decision; the stick image is tagged and can still be built from the tag |
| Shared folders give the Agent more than intended | `ais share` is explicit, listed in `ais status`, and the Agent cannot share by itself |
| Erasing the wrong disk | Installer refuses its own disk and disks in use; shows model, serial, WWN, size and by-id path; requires typing the serial (two disks can share a model); writes only through the by-id path, checked again before the first write; Tim runs it |

---

## 16. Out of scope

Dual boot; keeping Omarchy; hibernation; cameras; multiple Controllers or users; remote unlock (Tailscale SSH into
initramfs); TPM2 auto-unlock (it would remove the code prompt that is the AIS login); an immutable/image-based root
(ostree, systemd-sysext); Flatpak; a custom kernel build; porting the Rattle DHCP/DNS/SNTP to replace systemd's;
`dm-verity`; AUR packages (none in the declared list without a decision).

---

## 17. README and public claims

Changes, made in T8 and not before (the README describes what runs):

- Line 3, "An operating system whose only program is a shell, with a Claude agent living inside it." becomes
  "An Arch Linux system whose session is a Rattle shell, with a Claude agent living inside it under its own user."
- Lines 5–7: remove "boots from a USB stick", "running as PID 1", "There is no distro, no systemd and no desktop".
  Say: installed on the internal disk; systemd starts the system; AIS is the login, the session, the Agent and the
  gate.
- "The discretion gate": add that the Agent runs as its own user, and that root actions go through `aisd`'s fixed
  request set with the Controller's approval.
- "A sealed vault": now full-disk LUKS2, unlocked at the AIS login; three wrong codes still power off.
- "Bare metal": replace "its own DHCP, DNS and SNTP code in Rattle … all from the stick" with the hardware list
  of section 4, checked on the device. If D-5 keeps systemd's network stack, say the Rattle network modules are
  proven but not used by the running system.
- Status line: "**The AIS shell and policy engine are compiled with Rattle; N modules proven never to panic**",
  N from `boot/proof-status.sh`, with the partial ones listed as today.
- "What is not Rattle": replace the paragraph with section 12's list.
- New sections: Installing (`ais install`), Updating and rollback, Users and the Agent's confinement.
- The "rsh: a Rattle shell that boots on Linux" section and the PID 1 request-channel text move to a short "History:
  the image-based AIS" section pointing at the `image-final` tag.

---

## 18. Order of work against open browser milestones

Browser M3 (audio) and M4 (Agent tool) are not started on the image. Recommendation: pause them and do them as
part of T5 on the new base, because the jail, audio stack and compositor all change.

---

## 19. Decisions (asked 2026-12-26; answers in 19.1)

- **D-1 Kernel.** linux-surface kernel (touch and pen through IPTS) with `linux-lts` as a backup entry, or stock Arch
  `linux` only? *Recommend linux-surface + linux-lts.*
- **D-2 Compositor.** sway (stable, wlroots like cage, simple static config) or Hyprland (what Omarchy uses, better
  touch gestures, faster-moving)? *Recommend sway.*
- **D-3 Agent writes outside its home.** Only in folders the Controller shares with `ais share`, or may an approved
  command run as the Controller? *Recommend shared folders only; no command ever runs as the Controller.*
- **D-4 Controller's own root access.** Controller in `wheel` with sudo (password = access code) and root locked, or
  no sudo at all (root only through `aisd` and the rescue USB)? *Recommend `wheel` + sudo, root locked.*
- **D-5 Network stack.** systemd-networkd + resolved + timesyncd + iwd, or keep AIS's Rattle DHCP/DNS/SNTP running?
  *Recommend the systemd stack; keep the Rattle modules proven in the tree.*
- **D-6 Secure Boot.** Set it up in T7 with sbctl and own keys, or leave it off? *Recommend off for T1–T6, try in T7;
  UNVERIFIED that the Surface UEFI accepts custom keys.*
- **D-7 Snapshots of data.** Daily snapshots of `@vault` and `@home`, keep 7, or none (AIS's own journal only)?
  *Recommend daily, keep 7.*
- **D-8 Screen lock.** swaylock with the access code on lid close, suspend and a key, or no lock? *Recommend
  swaylock.*
- **D-9 Rescue shell.** Controller's shell on tty2 is `rsh` or `bash`? *Recommend `rsh` (same shell everywhere),
  with `bash` available by typing it.*
- **D-10 CA roots for the Agent's TLS.** Arch's `ca-certificates` (one store, updated by pacman) or AIS's own bundled
  roots? *Recommend Arch's store.*
- **D-11 Image code.** Tag `image-final` and delete the image scripts from `main` after T6, or keep them building?
  *Recommend tag and delete.*
- **D-12 Browser M3/M4.** Pause on the image and do them on the new base in T5? *Recommend yes.*

### 19.1 Decided (Tim, 2026-12-26 and 2026-12-27)

| | Decision |
|---|---|
| Users | As in section 2.1: `controller`, `aisgate` (the mind), `agent` (the hands), `web`, `app`. |
| Root actions | Through `aisd`, the Rattle root helper with a closed request set (section 2.2). |
| Wayland | Yes (section 5, option B). |
| D-1 | **Changed:** the stock Arch `linux` kernel only. No linux-surface, no `linux-lts` entry; rollback is the Btrfs snapshot entries. Touch, pen and IPTS may not work; a device check from the installer USB comes first. |
| D-2 | **Changed:** niri (not sway). niri has the security-context protocol (5.1); approval key and `aisui` window rule in niri's config (5.3). |
| D-3 | As recommended: shared folders only; no command ever runs as the Controller. |
| D-4 | As recommended: `wheel` + sudo (password = access code), root locked. |
| D-5 | As recommended: systemd-networkd + resolved + timesyncd + iwd; the Rattle modules stay proven in the tree. |
| D-6 | As recommended: Secure Boot off for T1–T6, tried in T7. |
| D-7 | As recommended: daily snapshots of `@vault` and `@home`, keep 7. |
| D-8 | As recommended: swaylock (it uses the ext-session-lock protocol, which niri supports) on lid close, suspend and a key. |
| D-9 | As recommended: `rsh` on tty2, `bash` available. |
| D-10 | As recommended: Arch's `ca-certificates`. |
| D-11 | As recommended: tag `image-final`, delete the image scripts after T6. |
| D-12 | As recommended: browser M3/M4 on the new base in T5. |
| Vault | **New:** rebuilt from scratch. `ais import-stick` and the `ImportStick` request are dropped (section 11). |
