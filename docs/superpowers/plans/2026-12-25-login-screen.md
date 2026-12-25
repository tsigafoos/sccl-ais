# Login screen — Implementation Plan

> **For agentic workers:** use superpowers:subagent-driven-development. Steps are tracked in the ledger.

**Goal:** When a sealed vault exists and the framebuffer works, the access code is asked on a full-screen teal page instead of the text prompt, and boot progress shows there until aisui takes over.

**Look:**
- Full teal screen (built-in teal theme; the theme setting is inside the locked vault). No kernel or boot text visible.
- A large AIS, "Clearance required" below it, then a centred box for the access code that shows one dot per character. The clock in a corner, or nothing while the clock is not set.
- Wrong code: a message in the `approve` colour inside the box, then ask again. The rules for wrong attempts (count, delay, what happens at the limit) are exactly today's.
- "Verifying..." while the key is derived.
- After the code: short progress lines on the same screen (vault, network, clock, Tailscale), each updated in place, then aisui starts with no text console in between.

## Global Constraints
- The vault, its encryption, the seal and the attempt rules do not change.
- The access code is never logged, printed, put in argv, the environment or a file, and is wiped from memory after use as it is today. If it crosses a process boundary it goes over a CLOEXEC pipe or socketpair only.
- PID 1 must not crash or hang because of drawing. No framebuffer, not 32 bpp, missing fonts, a serial console, or any drawing failure: today's text login, unchanged. A failure half way falls back to text and never locks Tim out.
- Ctrl+Alt+F2 or an equivalent rescue must not give a shell before login. No new way past the login.
- Keys typed ahead before the page is drawn, and pastes, are handled as today. The code field accepts every character today's prompt accepts; Backspace works; Ctrl+U clears.
- First-time setup (the wizard) stays text. An image with no vault, or an unsealed one, behaves as today.
- Boot is no slower: the network, clock and Tailscale steps run as today; only their display changes. The up to 10 s Tailscale wait must not hold the screen: start aisui and let Tailscale finish by itself, if that is safe.
- Layout and drawing decisions live in proven code (`#[never_panics]`), reusing fb, psf, theme and ui.

## Tasks
1. Pure, proven page layout and field state (`src/login.rt` or part of `ui`), with tests: field editing, dots, long codes, tiny and huge screens, message states, progress lines.
2. Wire it into PID 1's login with the text fallback. Same functions decide right or wrong as the text login.
3. Progress lines and the hand-over to aisui without a flash of text.
4. QEMU with a throwaway test vault made for this purpose (its own invented code, never Tim's): right code, wrong code, attempts limit, fallback with no framebuffer, serial console. Screenshots. README.
