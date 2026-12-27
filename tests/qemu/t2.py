#!/usr/bin/env python3
"""Milestone T2 acceptance in QEMU (traditional-base spec section 14, plan T2 task 8), end to end:

  python3 -I tests/qemu/t2.py out/ais-installer-DATE-x86_64.iso
  python3 -I tests/qemu/t2.py --reuse     the session checks again on the disk the last full run installed

T1's install flow and checks (tests/qemu/t1.py phase A), on fresh qcow2 files under /tmp/ais-t2-qemu. Then the
installed disk boots with a GPU niri can use (virtio-vga-gl on the host's render node; niri skips software
EGL) and the T2 checks run: the session after the LUKS code alone, aisui's panels under Wayland with keys and a
pointer sent by QEMU (QMP), the crash rule, the screen lock, tty2, and niri's two properties (tests/wl/probe.c, built on the host).
Then T1's phases B and C again (drift clean with the new packages and units, snapshots, the snapshot boot).
The serial console is a second login (the controller's shell is rsh; `bash` is typed there). Screenshots
are taken by niri in the guest and uploaded to tests/qemu/fileserver.py: QEMU's screendump has no surface
with egl-headless. Logs and screenshots: /tmp/ais-t2-qemu.
"""
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import t1  # noqa: E402

W = t1.W = "/tmp/ais-t2-qemu"
CODE, USER, ok, sudo = t1.CODE, t1.USER, t1.ok, t1.sudo
FILE_PORT = 8724
GPU = ["-vga", "none", "-device", "virtio-vga-gl", "-display", "egl-headless,rendernode=/dev/dri/renderD128",
       "-device", "virtio-tablet-pci", "-qmp", f"unix:{W}/qmp.sock,server=on,wait=off"]
# Spec 5.1, 5.3: a security-context client gets none of these (c/ais_wl.c's FORBID). The two privileged
# ones the spec allows there are logged if offered.
FORBID = ["layer_shell", "session_lock", "screencopy", "image_copy_capture", "data_control", "virtual_keyboard",
          "virtual_pointer", "input_method", "zwlr_foreign_toplevel"]
SPEC_ALLOWED = ["ext_foreign_toplevel_list", "zwlr_output_manager"]


class GVM(t1.VM):
    """t1's VM with the GPU, a tablet and QMP: every boot of the installed disk runs the session."""

    def __init__(self, tag, iso=None, dup=False, extra=()):
        super().__init__(tag, iso, dup, list(extra) + (GPU if not iso else []))
        self.qmp = None

    def q(self, execute, **args):
        if not self.qmp:
            for _ in range(50):
                try:
                    s = socket.socket(socket.AF_UNIX)
                    s.connect(f"{W}/qmp.sock")
                    self.qmp = s.makefile("rwb", buffering=0)
                    break
                except OSError:
                    time.sleep(0.2)
            self.qmp.readline()
            self.q("qmp_capabilities")
        self.qmp.write(json.dumps({"execute": execute, "arguments": args}).encode() + b"\n")
        while True:
            r = json.loads(self.qmp.readline())
            if "return" in r or "error" in r:
                return r

    def key(self, combo, hold=80):
        """A chord like "ctrl-p", "meta_l-ret" or "a" (QEMU qcodes), pressed and released."""
        self.q("send-key", keys=[{"type": "qcode", "data": k} for k in combo.split("-")], **{"hold-time": hold})
        time.sleep(0.15)

    def type(self, text):
        for c in text:
            if c.isupper():
                self.key("shift-" + c.lower())
            elif c in SHIFT:
                self.key("shift-" + SHIFT[c])
            else:
                self.key(NAMES.get(c, c))

    def click(self, fx, fy):
        """A left click at a fraction of the screen (the tablet is absolute: 0..32767)."""
        ev = lambda t, d: {"type": t, "data": d}
        self.q("input-send-event", events=[ev("abs", {"axis": "x", "value": int(fx * 32767)}),
                                           ev("abs", {"axis": "y", "value": int(fy * 32767)})])
        time.sleep(0.3)
        self.q("input-send-event", events=[ev("btn", {"down": True, "button": "left"})])
        time.sleep(0.1)
        self.q("input-send-event", events=[ev("btn", {"down": False, "button": "left"})])
        time.sleep(0.5)

    def out(self, cmd, timeout=120):
        """Runs `cmd`; gives (status, its output alone, between markers)."""
        st, seen = self.sh(f"echo B''EGIN; {cmd}; echo; echo E''ND", timeout)
        m = re.search(r"BEGIN\r?\n(.*)\r?\nEND", seen, re.S)
        return st, (m.group(1).replace("\r", "") if m else "")


NAMES = {' ': 'spc', '\n': 'ret', '-': 'minus', '=': 'equal', '/': 'slash', '.': 'dot', ',': 'comma', ';': 'semicolon',
         "'": 'apostrophe', '`': 'grave_accent', '[': 'bracket_left', ']': 'bracket_right', '\\': 'backslash', '\t': 'tab'}
SHIFT = {'!': '1', '@': '2', '#': '3', '$': '4', '%': '5', '^': '6', '&': '7', '*': '8', '(': '9', ')': '0', '_': 'minus',
         '+': 'equal', '|': 'backslash', ':': 'semicolon', '"': 'apostrophe', '<': 'comma', '>': 'dot', '?': 'slash',
         '~': 'grave_accent', '{': 'bracket_left', '}': 'bracket_right'}


def unlock_and_login(vm):
    """The LUKS code only; then a second login on the serial console, whose shell is rsh; bash for the test."""
    m, seen = vm.expect(r"[Pp]assphrase for", 300)
    if not ok("stock text LUKS prompt", m, seen):
        return False
    time.sleep(1)
    vm.line(CODE)
    m, seen = vm.expect(r"login: ", 300)
    if not ok("serial login prompt after unlock", m, seen):
        return False
    vm.line(USER)
    vm.expect(r"Password: ", 30)
    vm.line(CODE)
    m, seen = vm.expect(r"rsh:\S*# ", 60)
    if not ok("controller logs in on serial with the access code; the shell is rsh", m, seen):
        return False
    vm.line("bash")
    vm.expect(r"\$ ", 30)
    vm.shell_ready()
    vm.sh("unalias -a")  # Arch's bash colours grep's matches
    vm.sh("export NIRI_SOCKET=$(ls /run/user/$(id -u)/niri.*.sock | tail -1)"
          " WAYLAND_DISPLAY=$(ls /run/user/$(id -u) | grep -E '^wayland-[0-9]+$' | head -1)")
    return True


t1.unlock_and_login = unlock_and_login


def shot(vm, name):
    """A niri screenshot of the whole screen, uploaded to the host; gives its path or None."""
    path = f"{W}/www/up/{name}.png"
    if os.path.exists(path):
        os.unlink(path)
    vm.sh("rm -rf ~/Pictures/Screenshots; niri msg action screenshot-screen; sleep 1.5; "
          f"curl -sf -T ~/Pictures/Screenshots/*.png http://10.0.2.2:{FILE_PORT}/up/{name}.png", 30)
    return path if os.path.exists(path) else None


def pids(vm, pattern):
    _, o = vm.out(f"pgrep -f -x '{pattern}'")
    return set(re.findall(r"^\d+$", o, re.M))


def wait_for(fn, secs, step=1.0):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(step)
    return fn()


def instruments(vm):
    """The `instruments=` entries of the saved layout (/vault/station.conf), one string per entry."""
    _, o = vm.out("cat /vault/station.conf")
    m = re.search(r"^instruments=(.*)$", o, re.M)
    return [i.strip() for i in m.group(1).split(",")] if m else []


def windows(vm):
    _, o = vm.out("niri msg -j windows")
    try:
        return json.loads(o)
    except ValueError:
        return []


def session_checks(vm):
    # 1. The session after the LUKS code alone (nothing was typed on tty1).
    _, o = vm.out("for s in $(loginctl list-sessions --no-legend | awk '{print $1}'); do "
                  "loginctl show-session $s -p Name -p TTY -p Service -p Type -p State | tr '\\n' ' '; echo; done")
    ok("greetd logged the controller in on tty1 (a wayland session)",
       re.search(rf"Name={USER} TTY=tty1 Service=greetd Type=wayland", o), o)
    _, ps = vm.out("ps -eo user,pid,ppid,args")
    print(ps, flush=True)
    ok("`ais session` runs niri with AIS's config, `ais ui` runs aisui (as the controller)",
       re.search(rf"^{USER}\s.*\bais session$", ps, re.M) and re.search(rf"^{USER}\s.*\bniri --session$", ps, re.M)
       and re.search(rf"^{USER}\s.*\bais ui$", ps, re.M) and re.search(rf"^{USER}\s.*\brsh --ui$", ps, re.M), ps)
    _, o = vm.out("niri msg -j outputs; echo; niri msg -j workspaces")
    print(o, flush=True)
    ws = windows(vm)
    print(json.dumps(ws), flush=True)
    _, wsj = vm.out("niri msg -j workspaces")
    try:
        wsl = json.loads(wsj)
    except ValueError:
        wsl = []
    one = [w["id"] for w in wsl if w.get("idx") == 1 or w.get("name") == "1"]
    ui = [w for w in ws if w.get("app_id") == "ais.aisui"]
    size = ui[0].get("layout", {}).get("window_size") if ui else None
    ok("niri shows ais.aisui fullscreen (1280x800) on workspace 1",
       ui and ui[0].get("workspace_id") in one and size == [1280, 800], json.dumps(ws) + wsj)
    _, o = vm.out("tr '\\0' '\\n' < /proc/$(pgrep -f -x 'rsh --ui' | head -1)/environ | grep -E '^(WAYLAND_DISPLAY|XDG_RUNTIME_DIR)='")
    ok("WAYLAND_DISPLAY reaches aisui", re.search(r"^WAYLAND_DISPLAY=wayland-\d+$", o, re.M), o)
    p = shot(vm, "1-session")
    st, scr = vm.out("ls /tmp/screendump-test 2>&1")  # keeps the console's prompt in step
    distinct = None
    if p:
        from PIL import Image
        im = Image.open(p).convert("RGB")
        cols = im.getcolors(1 << 20) or []
        top = max(c for c, _ in cols) if cols else 0
        distinct = (len(cols), top / (im.width * im.height), im.size)
    ok("the screen (niri's screenshot) is aisui, not a console: many colours, no one colour over 90%",
       distinct and distinct[0] > 3 and distinct[1] < 0.9 and distinct[2] == (1280, 800), str(distinct))


def panel_checks(vm):
    # 2. Panels under Wayland, keys and pointer from QEMU. The first run shows only the Agent panel.
    vm.sh("rm -f /tmp/ais-t2-*")
    vm.key("ctrl-p")
    vm.type("terminal right\n")
    time.sleep(3)
    # Carried: the first key after a rest came out 11 times (key repeat on the client's clock).
    vm.type("touch /tmp/ais-t2-rep-a")
    time.sleep(5)
    vm.key("b")
    time.sleep(2)
    vm.type("c\n")
    time.sleep(2)
    _, o = vm.out("ls /tmp | grep '^ais-t2-rep'")
    ok("key repeat: after 5 s idle one key press is one character", o.strip() == "ais-t2-rep-abc", o)
    vm.type("touch /tmp/ais-t2-term\n")
    time.sleep(2)
    _, o = vm.out("stat -c '%U %n' /tmp/ais-t2-term")
    ok("a Terminal window runs a typed command (as the controller)", o.strip() == f"{USER} /tmp/ais-t2-term", o)
    _, o = vm.out("for p in $(pgrep -f -x 'rsh --ui'); do for c in $(pgrep -P $p); do "
                  "echo \"$(cat /proc/$c/comm) $(tr '\\0' '\\n' < /proc/$c/environ | grep -c '^AIS_PTY=1$')\"; done; done")
    ok("the Terminal window's shell is rsh with AIS_PTY=1", re.search(r"^rsh 1$", o, re.M), o)
    vm.key("ctrl-p")
    vm.type("nano down\n")
    time.sleep(2)
    vm.type("hello from nano")
    vm.key("ctrl-s")
    time.sleep(1)
    vm.type("/tmp/ais-t2-nano.txt\n")
    time.sleep(2)
    _, o = vm.out("cat /tmp/ais-t2-nano.txt")
    ok("Nano: type and save", o.strip() == "hello from nano", o)
    vm.key("ctrl-p")
    vm.type("system down\n")
    time.sleep(5)
    inst = instruments(vm)
    ok("an instrument opens (system, in the saved layout)", any(re.fullmatch(r"system( down)?", i) for i in inst), inst)
    p = shot(vm, "2-panels")
    print("panels screenshot:", p, flush=True)
    # The Terminal window is the top right quadrant (terminal right of Agent, then nano below it, system
    # below nano); focus is on the system instrument. A click there, then typing.
    vm.click(0.75, 0.15)
    vm.type("touch /tmp/ais-t2-click\n")
    time.sleep(2)
    _, o = vm.out("test -e /tmp/ais-t2-click && echo YES")
    ok("pointer: a click moves focus to the Terminal window under it", o.strip() == "YES", o)
    shot(vm, "3-after-click")


def foot_rsh(vm):
    """The foot windows' shells: "rsh AIS_PTY" lines."""
    _, o = vm.out("for f in $(pgrep -x foot); do for c in $(pgrep -P $f); do "
                  "echo \"$(cat /proc/$c/comm) $(tr '\\0' '\\n' < /proc/$c/environ | grep -c '^AIS_PTY=1$')\"; done; done")
    return o


def super_t(vm):
    vm.key("meta_l-t")
    o = wait_for(lambda: re.search(r"^rsh 1$", foot_rsh(vm), re.M), 15)
    ok("Super+T opens foot running rsh with AIS_PTY=1", o, foot_rsh(vm))
    vm.key("meta_l-q")
    ok("Super+Q closes it", wait_for(lambda: not pids(vm, "foot env AIS_PTY=1 rsh") and not foot_rsh(vm).strip(), 10),
       foot_rsh(vm))


def probes(vm):
    # Super+Return reaches no client, not one that inhibits shortcuts (allow-inhibiting=false). Return
    # alone must reach the probe, so "no Super+Return" cannot mean "no focus".
    vm.sh(f"curl -sf -o /tmp/wl-probe http://10.0.2.2:{FILE_PORT}/wl-probe && chmod +x /tmp/wl-probe")
    vm.sh("(/tmp/wl-probe inhibit > /tmp/probe-i.txt 2>&1; echo EXIT=$? >> /tmp/probe-i.txt) & true")
    time.sleep(2)
    # niri does not focus a new window opened over the fullscreen aisui: focus the probe's (the newest).
    newest = max((w["id"] for w in windows(vm)), default=0)
    vm.sh(f"niri msg action focus-window --id {newest}")
    time.sleep(1)
    vm.key("ret")
    time.sleep(1)
    vm.key("meta_l-ret")
    time.sleep(9)
    _, o = vm.out("cat /tmp/probe-i.txt")
    print(o, flush=True)
    ok("inhibit probe: the inhibitor is active and Return reached the probe (KEY 28 1)",
       re.search(r"^INHIBIT active$", o, re.M) and re.search(r"^KEY 28 1$", o, re.M), o)
    ok("the probe got Super's press (KEY 125 1), so Super+Return was really pressed at it",
       re.search(r"^KEY 125 1$", o, re.M), o)
    ok("Super+Return does not reach a client that inhibits shortcuts", re.search(r"^SUPER_RETURN no$", o, re.M) and re.search(r"^EXIT=0$", o, re.M), o)
    st, o = vm.out("/tmp/wl-probe restricted; echo EXIT=$?")
    print(o, flush=True)
    globs = re.findall(r"^GLOBAL (\S+) (\d+)$", o, re.M)
    print("niri 26.04 security-context client's globals: " + ", ".join(f"{g} v{v}" for g, v in globs), flush=True)
    extras = [g for g, _ in globs if any(a in g for a in SPEC_ALLOWED)]
    print("spec-allowed but privileged extras offered: " + (", ".join(extras) or "none"), flush=True)
    bad = [g for g, _ in globs if any(f in g for f in FORBID)]
    ok("a security-context client sees no layer-shell, session-lock, screencopy, data-control or virtual input globals",
       globs and not bad and re.search(r"^RESTRICTED ok$", o, re.M) and re.search(r"^EXIT=0$", o, re.M), o)
    vm.sh("rm -f /tmp/probe-i.txt /tmp/wl-probe")


def lock_checks(vm):
    swaylock = lambda: pids(vm, "swaylock -f")
    vm.key("meta_l-l")
    ok("Super+L starts swaylock", wait_for(swaylock, 10), "")
    time.sleep(2)
    vm.type("wrong-code\n")
    time.sleep(6)
    ok("a wrong code keeps it locked", swaylock(), "")
    vm.type(CODE + "\n")
    ok("the access code unlocks it", wait_for(lambda: not swaylock(), 15), "")
    _, sid = vm.out(f"loginctl show-user {USER} -p Display --value")  # the user's graphical session
    vm.sh(sudo(f"loginctl lock-session {sid.strip()}"))
    ok("`loginctl lock-session` locks it too (swayidle)", wait_for(swaylock, 10), sid)
    time.sleep(2)
    vm.type(CODE + "\n")
    ok("... and the access code unlocks it", wait_for(lambda: not swaylock(), 15), "")
    # Before sleep: suspend, wake from QEMU, the lock is there.
    st, o = vm.sh(sudo("systemctl suspend"), 30)
    time.sleep(5)
    vm.q("system_wakeup")
    time.sleep(5)
    vm.line("")
    vm.expect(re.escape(t1.PS1), 20)
    _, k = vm.out(sudo("journalctl -k -b --no-pager -o cat | grep -c 'PM: suspend exit'"))
    ok("before sleep (swayidle -w before-sleep): swaylock runs after a suspend",
       st == 0 and re.search(r"^[1-9]", k, re.M) and wait_for(swaylock, 10), o + k)
    vm.type(CODE + "\n")
    wait_for(lambda: not swaylock(), 15)


def crash_checks(vm):
    ui = lambda: pids(vm, "rsh --ui")
    first = ui()
    for n in (1, 2):
        old = ui()
        vm.sh("pkill -KILL -f -x 'rsh --ui'")
        new = wait_for(lambda: ui() - old, 10)
        ok(f"crash {n}: aisui is started again", new, str((old, new)))
        time.sleep(1)
    vm.sh("pkill -KILL -f -x 'rsh --ui'")
    o = wait_for(lambda: re.search(r"^rsh 1$", foot_rsh(vm), re.M), 15)
    ok("crash 3 in a minute: a Terminal window (foot running rsh, AIS_PTY=1) instead", o and not ui(), foot_rsh(vm))
    vm.key("meta_l-a")
    new = wait_for(ui, 15)
    ok("Super+A brings aisui back", new and any(w.get("app_id") == "ais.aisui" for w in windows(vm)), str(first))
    # Focused, with the fallback foot still open: a key only aisui acts on (open the events instrument).
    _, o = vm.out("niri msg -j focused-window")
    try:
        focused = json.loads(o).get("app_id")
    except ValueError:
        focused = None
    ok("... and it has the focus (the fallback foot still open)", focused == "ais.aisui", o)
    before = instruments(vm)  # an `events` already in the layout must not count
    vm.key("ctrl-p")
    vm.type("events down\n")
    time.sleep(5)
    new = [i for i in instruments(vm) if i not in before]
    ok("... and takes keys: Ctrl+P opens the events instrument", any(re.fullmatch(r"events( down)?", i) for i in new), (before, new))
    vm.sh("pkill -x foot")


def tty2_checks(vm):
    vm.key("ctrl-alt-f2")
    time.sleep(3)
    vm.type(USER + "\n")
    time.sleep(2)
    vm.type(CODE + "\n")
    time.sleep(4)
    _, o = vm.out("cat /sys/class/tty/tty0/active; ps -t tty2 -o user=,comm=")
    ok("tty2: Ctrl+Alt+F2 shows it; the controller logs in with the code and gets rsh",
       o.startswith("tty2\n") and re.search(rf"^{USER}\s+rsh$", o, re.M), o)
    vm.type("bash\n")
    time.sleep(2)
    _, o = vm.out("ps -t tty2 -o user=,comm=")
    ok("tty2: bash can be typed there", re.search(rf"^{USER}\s+bash$", o, re.M), o)
    vm.type("exit\n")
    time.sleep(1)
    vm.type("exit\n")
    time.sleep(1)
    vm.key("ctrl-alt-f1")
    time.sleep(3)
    _, o = vm.out("cat /sys/class/tty/tty0/active")
    ok("Ctrl+Alt+F1: back on tty1, aisui still there",
       o.strip() == "tty1" and any(w.get("app_id") == "ais.aisui" for w in windows(vm)), o)


def phase_s():
    vm = GVM("s-session")
    try:
        if not unlock_and_login(vm):
            return
        # Settle: aisui needs a moment after niri starts.
        wait_for(lambda: any(w.get("app_id") == "ais.aisui" for w in windows(vm)), 60)
        for step in (session_checks, panel_checks, super_t, probes, lock_checks, crash_checks, tty2_checks):
            try:
                step(vm)
            except Exception as e:  # a step that crashes is a failed check, and the others still run
                ok(f"{step.__name__} ran to the end", False, repr(e))
        _, o = vm.out("systemctl --failed --no-legend --no-pager; systemctl --user --failed --no-legend --no-pager")
        print("failed units:\n" + o, flush=True)
        vm.line(sudo("poweroff"))
        vm.wait_off()
    finally:
        vm.proc.kill()


def fresh_disks():
    for f in ("target.qcow2", "twin.qcow2", "small.qcow2", "dup.qcow2"):
        if os.path.exists(f"{W}/{f}"):
            os.unlink(f"{W}/{f}")
    for f, size in (("target", "64G"), ("twin", "64G"), ("small", "8G"), ("dup", "64G")):
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", f"{W}/{f}.qcow2", size], check=True)
    shutil.copy(t1.OVMF_VARS, f"{W}/vars.fd")


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    reuse = sys.argv[1] == "--reuse"
    os.makedirs(f"{W}/www/up", exist_ok=True)
    here = os.path.dirname(os.path.abspath(__file__))
    # The niri probe (not part of the shipped rsh): built here, static, and fetched by probes().
    subprocess.run(["gcc", "-O1", "-static", "-o", f"{W}/www/wl-probe", f"{here}/../wl/probe.c"], check=True)
    proxy = subprocess.Popen([sys.executable, "-I", f"{here}/archive_proxy.py", str(t1.PROXY_PORT), f"{W}/cache"])
    files = subprocess.Popen([sys.executable, "-I", f"{here}/fileserver.py", str(FILE_PORT), f"{W}/www"])
    try:
        if not reuse:
            fresh_disks()
            installed = t1.phase_a(os.path.abspath(sys.argv[1]))
            if not installed:
                raise SystemExit("install failed")
            # Kept as installed: the boots below run on a throwaway overlay (also what --reuse uses).
            os.replace(f"{W}/target.qcow2", f"{W}/installed.qcow2")
            shutil.copy(f"{W}/vars.fd", f"{W}/installed-vars.fd")
        if os.path.exists(f"{W}/target.qcow2"):
            os.unlink(f"{W}/target.qcow2")
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-b", f"{W}/installed.qcow2", "-F", "qcow2",
                        f"{W}/target.qcow2"], check=True)
        shutil.copy(f"{W}/installed-vars.fd", f"{W}/vars.fd")
        t1.VM = GVM
        phase_s()
        b = t1.phase_b()
        if b:
            t1.phase_c(*b)
    finally:
        proxy.kill()
        files.kill()
    failed = [n for n, good in t1.results if not good]
    print(f"\n{len(t1.results) - len(failed)}/{len(t1.results)} checks passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
