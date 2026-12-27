"""Host test of c/ais_wl.c's wire protocol: a fake compositor on a Unix socket runs the test client
(client.c) and checks what it asks for and what it does with keys, repeats and the pointer.

    python3 fake.py CLIENT PROBE
"""
import array, os, socket, struct, subprocess, sys, tempfile, threading, time

client_bin = sys.argv[1]
probe_bin = sys.argv[2]
fails = []


def ok(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else f"\n     {detail}"), flush=True)
    if not cond:
        fails.append(name)


def s_arg(text):
    b = text.encode() + b"\0"
    return struct.pack("<I", len(b)) + b + b"\0" * (-len(b) % 4)


def read_str(a, i):
    n = struct.unpack_from("<I", a, i)[0]
    return a[i + 4:i + 4 + n - 1].decode(), i + 4 + n + (-n % 4)


class Fake:
    GLOBALS = [(1, "wl_compositor", 6), (2, "wl_shm", 1), (3, "xdg_wm_base", 2), (4, "wl_seat", 7), (5, "wl_output", 4),
               (6, "zwp_keyboard_shortcuts_inhibit_manager_v1", 1),
               (7, "wp_security_context_manager_v1", 1)]

    def __init__(self, conn, globals=None, bad=False, cfg=(400, 300), scale=2):
        self.c = conn
        self.cfg = cfg         # the size the first configure asks for
        self.out_scale = scale  # the scale every wl_output reports
        self.globals = globals or self.GLOBALS
        self.bad = bad         # also send malformed events (a string longer than its message)
        self.iface = {1: "wl_display"}
        self.log = []          # (interface, opcode, args bytes)
        self.fds = []
        self.app_id = None
        self.fullscreen = False
        self.scale_set = None
        self.buffers = {}      # id -> (offset, w, h, stride, format)
        self.attached = []
        self.damage = []
        self.commits = 0
        self.acked = None
        self.buf = b""

    def send(self, obj, op, payload=b""):
        self.c.sendall(struct.pack("<II", obj, ((8 + len(payload)) << 16) | op) + payload)

    def handle(self, obj, op, a):
        it = self.iface.get(obj, "?")
        self.log.append((it, op, a))
        if it == "wl_display" and op == 1:      # get_registry
            reg = struct.unpack_from("<I", a)[0]
            self.iface[reg] = "wl_registry"
            if self.bad:
                self.send(reg, 0, struct.pack("<II", 99, 0xfffffff0) + b"evil")   # length past the message
                self.send(reg, 0, struct.pack("<II", 98, 9) + b"wl_s")             # 9 bytes claimed, 4 sent
            for name, i, v in self.globals:
                self.send(reg, 0, struct.pack("<I", name) + s_arg(i) + struct.pack("<I", v))
        elif it == "wl_display" and op == 0:    # sync (held while the fake "stalls")
            cb = struct.unpack_from("<I", a)[0]
            if getattr(self, "stalled", None) is not None:
                self.stalled.append(cb)
            else:
                self.send(cb, 0, struct.pack("<I", 0))
        elif it == "wl_registry" and op == 0:   # bind(name, interface, version, id)
            name = struct.unpack_from("<I", a)[0]
            i, at = read_str(a, 4)
            ver, nid = struct.unpack_from("<II", a, at)
            self.iface[nid] = i
            self.bound = getattr(self, "bound", {})
            self.bound[i] = (nid, ver)
            if i == "wl_output":
                self.send(nid, 3, struct.pack("<i", self.out_scale))
                self.send(nid, 2)                              # done
            if i == "wl_seat":
                self.send(nid, 0, struct.pack("<I", 3))        # pointer + keyboard
        elif it == "wl_compositor" and op == 0:
            self.iface[struct.unpack_from("<I", a)[0]] = "wl_surface"
        elif it == "xdg_wm_base" and op == 2:
            self.iface[struct.unpack_from("<I", a)[0]] = "xdg_surface"
        elif it == "xdg_surface" and op == 1:
            self.toplevel = struct.unpack_from("<I", a)[0]
            self.iface[self.toplevel] = "xdg_toplevel"
            self.xsurf = obj
        elif it == "xdg_surface" and op == 4:
            self.acked = struct.unpack_from("<I", a)[0]
        elif it == "xdg_toplevel" and op == 3:
            self.app_id = read_str(a, 0)[0]
        elif it == "xdg_toplevel" and op == 11:
            self.fullscreen = True
        elif it == "wl_shm" and op == 0:        # create_pool(id, fd, size)
            pid, size = struct.unpack_from("<Ii", a)
            self.iface[pid] = "wl_shm_pool"
            self.pool_size = size
            self.pool_fd = self.fds.pop(0) if self.fds else None
        elif it == "wl_shm_pool" and op == 0:   # create_buffer(id, offset, w, h, stride, format)
            bid, off, w, h, stride, fmt = struct.unpack_from("<Iiiiii", a)
            self.iface[bid] = "wl_buffer"
            self.buffers[bid] = (off, w, h, stride, fmt)
        elif it == "wl_surface" and op == 8:
            self.scale_set = struct.unpack_from("<i", a)[0]
        elif it == "wl_surface" and op == 9:
            self.damage.append(struct.unpack_from("<iiii", a))
        elif it == "wl_surface" and op == 1:
            self.attached.append(struct.unpack_from("<I", a)[0])
        elif it == "wl_surface" and op == 6:
            self.commits += 1
            if self.commits == 1:               # the first commit asks for a configure
                self.send(self.toplevel, 0, struct.pack("<ii", *self.cfg) + struct.pack("<I", 0))
                self.send(self.xsurf, 0, struct.pack("<I", 7))
        elif it == "wl_seat" and op == 1:       # get_keyboard
            kb = struct.unpack_from("<I", a)[0]
            self.iface[kb] = "wl_keyboard"
            self.kb = kb
        elif it == "zwp_keyboard_shortcuts_inhibit_manager_v1" and op == 1:  # inhibit_shortcuts(id, surface, seat)
            self.inhibitor = struct.unpack_from("<III", a)
            self.send(self.inhibitor[0], 0)                              # active
        elif it == "wp_security_context_manager_v1" and op == 1:  # create_listener(id, listen_fd, close_fd)
            ctx = struct.unpack_from("<I", a)[0]
            self.iface[ctx] = "wp_security_context_v1"
            self.listen_fd, self.close_fd = self.fds.pop(0), self.fds.pop(0)
        elif it == "wp_security_context_v1" and op == 4:
            self.sc_committed = True
        elif it == "wl_seat" and op == 0:
            ptr = struct.unpack_from("<I", a)[0]
            self.iface[ptr] = "wl_pointer"
            self.ptr = ptr

    def pump(self, seconds):
        end = time.time() + seconds
        self.c.settimeout(0.05)
        while time.time() < end:
            try:
                msg, anc, _, _ = self.c.recvmsg(65536, socket.CMSG_SPACE(16 * 4))
            except socket.timeout:
                continue
            if not msg:
                return
            for level, typ, data in anc:
                if level == socket.SOL_SOCKET and typ == socket.SCM_RIGHTS:
                    fa = array.array("i")
                    fa.frombytes(data[:len(data) - len(data) % 4])
                    self.fds.extend(fa)
            self.buf += msg
            while len(self.buf) >= 8:
                obj, so = struct.unpack_from("<II", self.buf)
                size = so >> 16
                if len(self.buf) < size:
                    break
                self.handle(obj, so & 0xffff, self.buf[8:size])
                self.buf = self.buf[size:]


d = tempfile.mkdtemp()
path = os.path.join(d, "wl-test")
srv = socket.socket(socket.AF_UNIX)
srv.bind(path)
srv.listen(1)
env = dict(os.environ, XDG_RUNTIME_DIR=d, WAYLAND_DISPLAY="wl-test")
proc = subprocess.Popen([client_bin, "3"], env=env, stdout=subprocess.PIPE)
conn, _ = srv.accept()
f = Fake(conn, bad=True)   # malformed registry events first: skipped, the rest still works
f.pump(1.0)
ok("app id ais.aisui, fullscreen", f.app_id == "ais.aisui" and f.fullscreen, (f.app_id, f.fullscreen))
ok("configure acknowledged", f.acked == 7, f.acked)
ok("binds the seat at version 5 (frames, axis_discrete)", f.bound.get("wl_seat", (0, 0))[1] == 5, f.bound.get("wl_seat"))
ok("buffer scale 2 from the output", f.scale_set == 2, f.scale_set)
bufs = sorted(f.buffers.values())
ok("two 800x600 XRGB8888 buffers in one pool, passed as an fd",
   f.pool_fd is not None and bufs == [(0, 800, 600, 3200, 1), (800 * 600 * 4, 800, 600, 3200, 1)] and f.pool_size == 2 * 800 * 600 * 4,
   (bufs, f.pool_fd))
ok("first flush damages everything, second only its rectangle",
   f.damage[:2] == [(0, 0, 800, 600), (10, 10, 20, 20)], f.damage)
ok("the second flush uses the other buffer (the first is not released)",
   len(f.attached) == 2 and f.attached[0] != f.attached[1], f.attached)
if f.pool_fd is not None:
    import mmap
    m = mmap.mmap(f.pool_fd, f.pool_size)
    first = struct.unpack_from("<I", m, 0)[0]
    ok("the frame's pixels are in the buffer", first == 0xffffff, hex(first))
# Keys: repeat_info (25/s after 100 ms), 'a' held 330 ms, then Shift+Tab.
f.send(f.kb, 5, struct.pack("<ii", 25, 100))
f.send(f.kb, 3, struct.pack("<IIII", 1, 0, 30, 1))
f.pump(0.33)
f.send(f.kb, 3, struct.pack("<IIII", 2, 0, 30, 0))
f.send(f.kb, 3, struct.pack("<IIII", 3, 0, 42, 1))
f.send(f.kb, 3, struct.pack("<IIII", 4, 0, 15, 1))
f.send(f.kb, 3, struct.pack("<IIII", 5, 0, 15, 0))
f.send(f.kb, 3, struct.pack("<IIII", 6, 0, 42, 0))
f.send(f.kb, 3, struct.pack("<I", 7))                  # truncated key event: missing arguments read as 0
# A key event cut after its key (no state) is no release: Shift held, a cut Shift event, then 'b' is 'B'.
f.send(f.kb, 3, struct.pack("<IIII", 8, 0, 42, 1))
f.send(f.kb, 3, struct.pack("<III", 9, 0, 42))
f.send(f.kb, 3, struct.pack("<IIII", 10, 0, 48, 1))
f.send(f.kb, 3, struct.pack("<IIII", 11, 0, 48, 0))
f.send(f.kb, 3, struct.pack("<IIII", 12, 0, 42, 0))
# Pointer: motion to (10.5, 20) in a scale-2 buffer, a left click, a wheel notch down.
fx = lambda v: struct.pack("<i", int(v * 256))
f.send(f.ptr, 2, struct.pack("<I", 0) + fx(10.5) + fx(20))
f.send(f.ptr, 5)
f.send(f.ptr, 3, struct.pack("<IIII", 7, 0, 0x110, 1))
f.send(f.ptr, 5)
f.send(f.ptr, 8, struct.pack("<Ii", 0, 1))
f.send(f.ptr, 4, struct.pack("<II", 0, 0) + fx(15))
f.send(f.ptr, 5)
f.pump(0.5)
# Ping must be answered with pong.
wm = f.bound["xdg_wm_base"][0]
f.send(wm, 0, struct.pack("<I", 42))
f.pump(0.3)
ok("ping answered with pong", any(i == "xdg_wm_base" and op == 3 and struct.unpack_from("<I", a)[0] == 42 for i, op, a in f.log))
out = proc.communicate(timeout=10)[0].decode()
keys = [l for l in out.splitlines() if l.startswith("KEY")]
a_count = sum(l.split()[1:].count("61") for l in keys)
ok("a key held 330 ms repeats (delay 100 ms, 25/s)", 4 <= a_count <= 9, keys)
toks = sum((l.split()[1:] for l in keys), [])
ok("a key event cut short is no release: Shift stays down (B, not b)", "42" in toks and "62" not in toks, keys)
ok("Shift+Tab sends ESC [ Z", any("1b 5b 5a" in l for l in keys), keys)
evs = [l for l in out.splitlines() if l.startswith("EV")]
ok("pointer: absolute buffer pixels, then SYN", evs[:3] == ["EV 3 0 21", "EV 3 1 40", "EV 0 0 0"], evs)
ok("pointer: left button down", "EV 1 272 1" in evs, evs)
ok("pointer: one wheel notch down is REL_WHEEL -1, once", evs.count("EV 2 8 -1") == 1 and not any(e.startswith("EV 2 8 ") and e != "EV 2 8 -1" for e in evs), evs)
# A compositor that stalls between a key's press and its release (niri on virtio-gpu after idle: the
# first key came out 11 times) must not make the key repeat: the release it sends when it resumes,
# ahead of its answers to the syncs asked meanwhile, ends the key before any repeat goes out.
proc = subprocess.Popen([client_bin, "3"], env=env, stdout=subprocess.PIPE)
conn, _ = srv.accept()
s = Fake(conn)
s.pump(0.8)
s.send(s.kb, 5, struct.pack("<ii", 25, 100))
s.send(s.kb, 3, struct.pack("<IIII", 1, 1000, 48, 1))
s.stalled = []
s.pump(1.0)
s.send(s.kb, 3, struct.pack("<IIII", 2, 1100, 48, 0))
for cb in s.stalled:
    s.send(cb, 0, struct.pack("<I", 0))
s.stalled = None
s.pump(0.3)
conn.close()
out = proc.communicate(timeout=10)[0].decode()
keys = [l for l in out.splitlines() if l.startswith("KEY")]
b_count = sum(l.split()[1:].count("62") for l in keys)
ok("a stalled compositor's late release: no repeats (one b)", b_count == 1, keys)
# Held still, after the stall: repeats resume (one per answered sync).
proc = subprocess.Popen([client_bin, "3"], env=env, stdout=subprocess.PIPE)
conn, _ = srv.accept()
s = Fake(conn)
s.pump(0.8)
s.send(s.kb, 5, struct.pack("<ii", 25, 100))
s.send(s.kb, 3, struct.pack("<IIII", 1, 1000, 48, 1))
s.stalled = []
s.pump(0.5)
for cb in s.stalled:
    s.send(cb, 0, struct.pack("<I", 0))
s.stalled = None
s.pump(0.4)
s.send(s.kb, 3, struct.pack("<IIII", 2, 1900, 48, 0))
s.pump(0.2)
conn.close()
out = proc.communicate(timeout=10)[0].decode()
keys = [l for l in out.splitlines() if l.startswith("KEY")]
b_count = sum(l.split()[1:].count("62") for l in keys)
ok("held through a stall: one repeat for the stall, then 25/s again", 6 <= b_count <= 13, keys)
# tests/wl/probe restricted: makes a security-context listener, connects through it, and lists that
# client's globals; a privileged one fails it. Malformed registry events (bad string lengths) are skipped.
SAFE = [(1, "wl_compositor", 6), (2, "wl_shm", 1), (4, "wl_seat", 7)]
# Injected input (input-method) and control of other windows (wlr foreign-toplevel management) are forbidden;
# the read-only toplevel list and output-management are allowed.
ALLOWED = [(11, "ext_foreign_toplevel_list_v1", 1), (12, "zwlr_output_manager_v1", 4)]
for restricted, want in ((SAFE, 0), (SAFE + [(8, "zwlr_layer_shell_v1", 4)], 4), (SAFE + [(9, "ext_data_control_manager_v1", 1)], 4),
                         (SAFE + ALLOWED, 0), (SAFE + [(13, "zwlr_screencopy_manager_v1", 3)], 4),
                         (SAFE + [(10, "zwp_input_method_manager_v2", 1)], 4),
                         (SAFE + [(14, "zwlr_foreign_toplevel_manager_v1", 3)], 4)):
    proc = subprocess.Popen([probe_bin, "restricted"], env=env, stdout=subprocess.PIPE)
    conn, _ = srv.accept()
    p = Fake(conn, bad=True)
    p.pump(0.3)
    lst = socket.socket(fileno=p.listen_fd) if hasattr(p, "listen_fd") else None
    q = None
    if lst:
        lst.settimeout(3)
        c2, _ = lst.accept()
        q = Fake(c2, globals=restricted, bad=True)
        q.pump(0.3)
    out = proc.communicate(timeout=10)[0].decode()
    conn.close()
    close_ok = hasattr(p, "close_fd") and getattr(p, "sc_committed", False)
    ok(f"probe restricted ({restricted[-1][1]}): listener made, restricted client's globals listed, exit {want}",
       q is not None and close_ok and [l for l in out.splitlines() if l.startswith("GLOBAL")] ==
       [f"GLOBAL {i} {v}" for _, i, v in restricted] and proc.returncode == want, (proc.returncode, out))
# tests/wl/probe inhibit: asks to inhibit on its surface and seat, then reports whether Super+Return came.
for keys_sent, want in (([125, 28], "SUPER_RETURN yes"), ([28], "SUPER_RETURN no")):
    proc = subprocess.Popen([probe_bin, "inhibit", "1"], env=env, stdout=subprocess.PIPE)
    conn, _ = srv.accept()
    p = Fake(conn)
    p.pump(0.5)
    for k in keys_sent:
        p.send(p.kb, 3, struct.pack("<IIII", 1, 0, k, 1))
    for k in reversed(keys_sent):
        p.send(p.kb, 3, struct.pack("<IIII", 2, 0, k, 0))
    p.pump(0.8)
    out = proc.communicate(timeout=10)[0].decode()
    conn.close()
    inh = getattr(p, "inhibitor", None)
    ok(f"probe inhibit, keys {keys_sent}: {want}", inh is not None and p.iface.get(inh[1]) == "wl_surface" and
       inh[2] == p.bound["wl_seat"][0] and "INHIBIT active" in out and want in out and proc.returncode == 0, (inh, proc.returncode, out))
# A compositor asking for a huge window: the buffer is clamped to 16383 pixels a side (here scale 2, so
# 8191 x 8191 logical), not a multi-GiB allocation.
proc = subprocess.Popen([client_bin, "1"], env=env, stdout=subprocess.PIPE)
conn, _ = srv.accept()
h = Fake(conn, cfg=(100000, 0x7fffffff))
h.pump(1.0)
size_line = proc.stdout.readline().decode().strip()
proc.kill()
proc.wait()
conn.close()
ok("a huge configure is clamped: 16382 x 16382 buffer pixels at scale 2", size_line == "SIZE 16382 16382", size_line)
# 16384 x 16384 at scale 1: two buffers of 4 bytes a pixel would be 2^31, which create_pool's int32 reads
# as negative; the clamp keeps the pool size positive.
proc = subprocess.Popen([client_bin, "1"], env=env, stdout=subprocess.PIPE)
conn, _ = srv.accept()
h = Fake(conn, cfg=(16384, 16384), scale=1)
h.pump(1.0)
size_line = proc.stdout.readline().decode().strip()
proc.kill()
proc.wait()
conn.close()
ok("16384 x 16384 at scale 1: create_pool's size is positive and under 2^31 (read as int32)",
   0 < h.pool_size < 2**31 and size_line == "SIZE 16383 16383", (h.pool_size, size_line))


def kb_enter(f, keys):
    arr = b"".join(struct.pack("<I", k) for k in keys)
    f.send(f.kb, 1, struct.pack("<III", 1, 0, len(arr)) + arr)   # enter(serial, surface, keys)


def run_mode(mode, script, secs=4):
    """Runs the client in `mode` (it prints after each socket read) against a fresh fake; script(f) drives it."""
    proc = subprocess.Popen([client_bin, str(secs), mode], env=env, stdout=subprocess.PIPE)
    conn, _ = srv.accept()
    f = Fake(conn)
    f.pump(0.8)
    script(f)
    conn.close()
    return proc.communicate(timeout=10)[0].decode().splitlines()


def t_fds(f):
    # Three fds ride on a wl_shm.format (an event that takes none): the client must close them.
    shm = f.bound["wl_shm"][0]
    keep = [os.open("/dev/null", os.O_RDONLY) for _ in range(3)]
    f.c.sendmsg([struct.pack("<II", shm, (12 << 16) | 0) + struct.pack("<I", 0)],
                [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array("i", keep).tobytes())])
    for k in keep: os.close(k)
    f.pump(0.3)
    f.send(f.bound["xdg_wm_base"][0], 0, struct.pack("<I", 1))   # makes the client read the socket again
    f.pump(0.1)


def t_nofds(f):
    f.send(f.bound["xdg_wm_base"][0], 0, struct.pack("<I", 1))
    f.pump(0.4)


base = [l for l in run_mode("fds", t_nofds, 1.5) if l.startswith("FDS")]
fd_lines = [l for l in run_mode("fds", t_fds, 1.5) if l.startswith("FDS")]
ok("fds that came with an event that takes none are closed (same count at the end as with none sent)",
   len(base) == 1 and len(fd_lines) == 1 and base[0].split()[2] == fd_lines[0].split()[2], (base, fd_lines))


def ping(f, wait):
    f.send(f.bound["xdg_wm_base"][0], 0, struct.pack("<I", 1))   # makes the client read the socket (and print)
    f.pump(wait)


def key(f, k, down):
    f.send(f.kb, 3, struct.pack("<IIII", 1, 0, k, down))


def super_vals(lines):
    return [int(l.split()[1]) for l in lines if l.startswith("SUPER ")]


# Super timing (aisui's approval check): ms since Super went down while focused, -1 after the focus is lost.
def t_super(f):
    kb_enter(f, [])
    key(f, 125, 1)
    f.pump(0.2)
    ping(f, 0.1)
    f.send(f.kb, 2, struct.pack("<II", 2, 0))                    # leave
    ping(f, 0.2)


v = super_vals(run_mode("super", t_super))
ok("Super pressed while focused: 150..1000 ms later it reads that, then -1 after the focus is lost",
   any(150 <= x <= 1000 for x in v) and v[-1:] == [-1], v)


def t_super_held(f):
    kb_enter(f, [125])                  # focus arrives with Super already held (review I8)
    f.pump(0.2)
    ping(f, 0.1)


v = super_vals(run_mode("super", t_super_held))
ok("Super held when the focus arrives: counted from the enter", any(150 <= x <= 1000 for x in v), v)


def t_super_empty(f):
    kb_enter(f, [28])
    f.pump(0.2)
    ping(f, 0.1)


v = super_vals(run_mode("super", t_super_empty))
ok("an enter without Super in its keys: -1", v and all(x == -1 for x in v), v)


def t_super_two(f):
    kb_enter(f, [])
    key(f, 125, 1)
    f.pump(0.3)
    key(f, 126, 1)
    f.pump(0.1)
    ping(f, 0.05)


v = super_vals(run_mode("super", t_super_two))
ok("two Super keys: the newest press counts (under 250 ms, not 400)", v and 0 <= v[-1] < 250, v)


def t_super_tap(f):
    kb_enter(f, [])
    key(f, 125, 1)
    f.pump(0.05)
    key(f, 125, 0)
    f.pump(0.1)
    ping(f, 0.05)          # released 100 ms ago: still counts
    f.pump(0.4)
    ping(f, 0.1)           # released 500+ ms ago: no


v = super_vals(run_mode("super", t_super_tap))
ok("Super tapped and released: counts within 300 ms, -1 after 400 ms", any(0 <= x <= 400 for x in v[1:-1]) and v[-1] == -1, v)


def t_super_one_up(f):
    kb_enter(f, [])
    key(f, 125, 1)
    key(f, 126, 1)
    f.pump(0.1)
    key(f, 125, 0)
    f.pump(0.5)
    ping(f, 0.1)


v = super_vals(run_mode("super", t_super_one_up))
ok("one Super key released while the other is held: still valid", v and v[-1] >= 500, v)


def t_super_held_long(f):
    kb_enter(f, [126])
    f.pump(0.6)
    ping(f, 0.1)


v = super_vals(run_mode("super", t_super_held_long))
ok("Super held at the focus, still down 600 ms later: valid", v and v[-1] >= 500, v)


def t_super_take(f):
    kb_enter(f, [])
    key(f, 125, 1)
    f.pump(0.1)
    ping(f, 0.1)           # Super still held, but its press was taken
    key(f, 125, 0)
    key(f, 125, 1)         # a new press counts once more
    f.pump(0.1)
    ping(f, 0.1)


v = super_vals(run_mode("take", t_super_take))
ok("a taken Super press reads -1 until Super is pressed again: one approval per press",
   v and all(x == -1 for x in v[1::2]) and sum(1 for x in v[0::2] if x >= 0) == 2, v)


# Key repeat: a rate of 5000 and a delay of -1 (int32) must not make a zero interval or a disarmed timer.
def t_repeat(f):
    f.send(f.kb, 5, struct.pack("<ii", 5000, -1))
    key(f, 30, 1)
    f.pump(0.2)
    ping(f, 0.1)
    key(f, 30, 0)
    f.pump(0.1)


rl = [l.split() for l in run_mode("repeat", t_repeat) if l.startswith("REPEAT ")]
ok("key repeat clamps rate 5000 and delay -1: interval >= 1 ms, timer armed (first delay 1 ms)",
   rl and all(int(r[1]) >= 1000 and 0 < int(r[2]) <= 1000 for r in rl), rl)
# The compositor going away ends the keyboard (EOF on fd 0) for a running client.
proc = subprocess.Popen([client_bin, "5"], env=env, stdout=subprocess.PIPE)
conn, _ = srv.accept()
g = Fake(conn)
g.pump(0.8)
g.send(1, 0, struct.pack("<III", 1, 0, 0xffffff00))   # error() whose message length is past the message
g.pump(0.2)
conn.close()
out = proc.communicate(timeout=10)[0].decode()
ok("compositor gone: the client sees it", "GONE" in out or "END" in out, out[-300:])
print(f"wl: {'all passed' if not fails else str(len(fails)) + ' failed'}")
sys.exit(1 if fails else 0)
