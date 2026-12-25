# AIS TUI front end: design

Date: 2026-12-25. Approved by Tim, section by section, in chat. Sources: Tim's "AIS / TUI Architecture Overview" PDF (2026-12-23) and the decisions recorded below.

## Decisions

| Question | Decision |
|---|---|
| What AIS boots into | The TUI. It replaces the bare prompt. The plain console stays available for rescue. |
| How it is drawn | Pixels on the framebuffer, with an embedded bitmap font. Colours come from a theme; teal (the PDF look) is one theme. |
| Terminal window | A full terminal emulator. `edit` and other full-screen programs run inside a window. |
| Window model | Tiling only for now. Floating windows belong to phase 09. |
| Process model | B: PID 1 (`rsh`) is the supervisor and rescue console. It starts and watches `aisui`, a separate program built from the same source tree. |

## 1. Boot and processes

1. PID 1 boots as today: vault unlock, network, clock. Then it starts `/bin/aisui` on the framebuffer console.
2. `aisui` owns `/dev/fb0`, the keyboard and the mouse (evdev). PID 1 stops reading them while `aisui` runs.
3. If `aisui` exits or crashes, PID 1 shows the plain prompt and says how to restart it (`ui`). After 3 crashes within a minute, PID 1 stays on the plain prompt.
4. Rescue: Ctrl+Alt+F2 switches to the plain PID 1 console on a second virtual terminal; Ctrl+Alt+F1 goes back.
5. Request channel: `aisui` asks PID 1 over a Unix socket for the few things only PID 1 may do: reboot, power off, network up/down, and Tailscale up.
   - The request set is closed; only these named requests exist.
   - Each request is checked against the same policy as at the prompt.
6. Shared state stays in vault files: `ais.conf`, the role, the journal, the papertrail and `station.conf`. A file written by both processes is reloaded when it changes.
7. `aisui` is built from the same Rattle tree. Policy, the gate, mail, instruments, roles and missions are shared modules, so the rules exist once.

## 2. Drawing

- **Back buffer:** `aisui` maps `/dev/fb0` and draws into a back buffer in RAM. Only changed rectangles are copied to the screen (damage tracking). At 2736×1824×4 a buffer is about 20 MB.
- **Font:** embedded Terminus bitmap font (OFL), sizes 16, 24 and 32 px, default 24 on the Surface. The size is a setting. Text is a cell grid inside each window.
- **Theme:** `/vault/theme.conf` names the colours: background, panel, title bar, text, dim, accent, warning and approval.
  - Built-in themes: `teal`, `amber` and `mono`.
  - `ais theme NAME` switches theme.
  - Theme files are parsed strictly; a bad file falls back to the built-in theme.
- **Pieces:**
  - title bars with the window name and a right-hand status (for example ONLINE)
  - one-pixel borders
  - a bottom status bar: `ROLE: Controller`, `AGENT ROLE: …`, the active assignment and the clock
  - a mouse pointer that `aisui` draws itself
- **Proven never to panic:** layout maths (rectangles, splits, cell grid), glyph and rectangle clipping (nothing is written outside the buffer), the theme parser and the damage tracker. The framebuffer mapping is small C and is trusted, not proved.

## 3. Terminal window

- **Shell:** each Terminal window has a pseudo-terminal (`/dev/ptmx`) running its own `rsh` in non-PID-1 mode. It has its own working folder; `exit` closes the window.
- **Emulator:** `vt.rt`, pure and proven, is an xterm subset. It covers:
  - cursor movement, erase and scroll regions
  - the alternate screen
  - SGR colours (16, 256 and 24-bit), mapped through the theme
  - bold and reverse
  - wrap and tabs
  - Mouse reporting is off.
- **Answer-back:** unknown sequences are ignored. Requests that make a terminal answer are given fixed, safe replies, so output can never type into the shell.
- **Size:** the window size in cells is sent with `TIOCSWINSZ` on start and on resize.
- **Scrollback:** 2,000 lines / 1 MiB per window. Shift+PgUp and Shift+PgDn scroll it.
- **Copy and paste:**
  - Drag to select. Paste with Ctrl+Shift+C/V or a two-finger click.
  - Paste is blocked while an `Approve?` question is open.
- **Interactive commands:** questions, phone pages, QR codes, `ais net tailscale up` and `edit` all work inside the window.
- **Limits:** at most 8 Terminal windows. Output parsing is capped per frame, so a flood cannot freeze the UI.

## 4. Windows, layout and keys

- **First run:** the Agent window fills the screen with "Your station is ready. What would you like to accomplish?". Other windows open from Ctrl+P or when you ask the Agent.
- **Agent window:** the existing agent loop and gate.
  - Approvals are an overlay in the Agent window, with Command, To and Subject pinned.
  - The status bar shows the Agent's role and the active assignment.
- **Nano window:** the existing editor, drawn by the new renderer.
- **Instrument windows:** the existing manifests, built-in and `/vault/instruments`.
- **Tiling keys:**
  - Ctrl+P: open, split right or down
  - Ctrl+W: close
  - Ctrl+X: maximise or restore
  - Ctrl+arrows: resize
  - Ctrl+O or Alt+arrows: focus
  - Ctrl+Shift+arrows: swap tiles
  - Mouse: click to focus, drag a border to resize
- **Layouts:** saved in `/vault/station.conf` and restored at boot. A mission may carry its own layout; resuming the mission restores it.
- **Overlays (not windows):** the Ctrl+P menu, approvals, error notices and the "make the window bigger" notice.
- **Old `station`:** stays available from the plain console until the new UI is proven on the device, then it is removed.

## 5. Milestones

Each milestone gets its own branch, review, merge and image, and Tim tests it on the device.

1. **Screen engine and boot:** `aisui`, framebuffer drawing, font, themes, status bar, the Agent window only, and the supervisor (crash restart, Ctrl+Alt+F2 rescue).
2. **Real terminal:** pseudo-terminal, `vt.rt`, Terminal windows, scrollback, copy and paste.
3. **Tiling and windows:** splits, focus, resize, swap, mouse, Nano and instrument windows, and saved and mission layouts.
4. **Request channel and cleanup:** reboot, network and Tailscale requests to PID 1; the old `station` removed; README "TUI" section.

## Testing

- **Host tests:** layout, clipping, the theme parser, the damage tracker, and `vt.rt` against recorded escape-sequence transcripts.
- **Proofs:** `boot/prove.sh` on OMEN for every new pure module.
- **QEMU:** a boot check with a framebuffer and a screenshot comparison, where feasible.
- **Device:** Tim tests each milestone image on the Surface Pro 7.

## Memory budget (457 MiB machine)

- `aisui`: under 64 MB, plus about 20 MB of screen buffers.
- Each Terminal window's `rsh`: under 8 MB.
- Existing caps stay: scrollback 2,000 lines / 1 MiB, 64 MiB per file and render, RLIMIT_FSIZE 2 MiB for Terminal children.

## Out of scope

- Floating windows and the desktop and dashboard styles (phase 09).
- Agent-written instruments (phase 07), which follows the TUI.
- Mouse reporting to programs inside a terminal window.
- Wide (CJK) characters.
