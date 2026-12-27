// aisui as a Wayland client (traditional-base spec 5.2): the Wayland wire protocol spoken directly
// on one Unix socket, raw syscalls, no libc calls (as rsh_sys.c), so libwayland-client, xkbcommon
// and generated protocol code stay out of the trusted base.
//
// What it does: one xdg_toplevel (app id ais.aisui, fullscreen) drawn from two wl_shm buffers;
// keys become the bytes the Linux console sends with rsh's console keymap (rsh_console_keys), in a
// pipe that replaces fd 0; the pointer becomes evdev input_events for mouse.rt. rsh_fb_flush,
// rsh_vt_active, rsh_vt_back, rsh_vt_graphics and rsh_raw (rsh_sys.c) defer here once it is open.
//
// shortcut: US keyboard layout only (the compositor's keymap is closed unread); other layouts need
// xkbcommon or a table per layout.
// shortcut: the buffer size is fixed at the first configure; a later size change is not followed
// (aisui is fullscreen on one output).
#include <stddef.h>
#include <stdint.h>

static long wsc6(long n, long a, long b, long c, long d, long e, long f) {
    long ret;
    register long r10 __asm__("r10") = d;
    register long r8 __asm__("r8") = e;
    register long r9 __asm__("r9") = f;
    __asm__ volatile("syscall" : "=a"(ret) : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9)
                     : "rcx", "r11", "memory");
    return ret;
}
#define W1(n, a) wsc6((n), (long)(a), 0, 0, 0, 0, 0)
#define W2(n, a, b) wsc6((n), (long)(a), (long)(b), 0, 0, 0, 0)
#define W3(n, a, b, c) wsc6((n), (long)(a), (long)(b), (long)(c), 0, 0, 0)
#define W4(n, a, b, c, d) wsc6((n), (long)(a), (long)(b), (long)(c), (long)(d), 0, 0)
#define W6(n, a, b, c, d, e, f) wsc6((n), (long)(a), (long)(b), (long)(c), (long)(d), (long)(e), (long)(f))
enum { S_READ = 0, S_WRITE = 1, S_CLOSE = 3, S_POLL = 7, S_MMAP = 9, S_DUP2 = 33, S_SOCKET = 41, S_CONNECT = 42,
       S_SENDMSG = 46, S_RECVMSG = 47, S_BIND = 49, S_LISTEN = 50, S_FTRUNCATE = 77, S_UNLINK = 87, S_TIMERFD_CREATE = 283, S_TIMERFD_SETTIME = 286,
       S_CLOCK_GETTIME = 228, S_PIPE2 = 293, S_MEMFD_CREATE = 319 };

int ais_wl_on = 0;            // set once the window is configured (rsh_sys.c reads it)
static int sock = -1, key_w = -1, rep_fd = -1, dead = 0;

// ---- objects: ids this client allocates (in order: the server refuses a gap), and what the
// compositor offers. 0: not made yet (no event names object 0).
enum { O_DISPLAY = 1 };
static uint32_t next_id = 2;
static uint32_t O_REGISTRY, O_COMPOSITOR, O_SHM, O_WM, O_SEAT, O_SURFACE, O_XSURF, O_TOPLEVEL, O_POOL, O_BUF0,
    O_BUF1, O_KEYBOARD, O_POINTER, O_OUTPUT[4], O_INHIBITOR;
static uint32_t newid(void) { return next_id++; }
// Globals wanted: registry name and version, 0 when not offered.
enum { G_COMPOSITOR, G_SHM, G_WM, G_SEAT, G_N };
static const char *const G_NAME[G_N] = {"wl_compositor", "wl_shm", "xdg_wm_base", "wl_seat"};
static uint32_t g_name[G_N], g_ver[G_N];
static uint32_t out_name[4], out_n = 0;

// ---- state from events ---------------------------------------------------------------------
static uint32_t cfg_serial = 0, cfg_w = 0, cfg_h = 0, configured = 0, synced = 0, sync_id = 0;
static uint32_t scale = 1, seat_caps = 0, rep_rate = 25, rep_delay = 600;
static int busy[2] = {0, 0}, fresh[2] = {1, 1};
static uint8_t *mem = 0;
static uint32_t bw = 0, bh = 0;  // buffer size in pixels

static int sstrlen(const char *s) { int n = 0; while (s[n]) n++; return n; }
static int sstreq(const uint8_t *a, uint32_t alen, const char *b) {
    uint32_t n = (uint32_t)sstrlen(b);
    if (alen != n + 1) return 0;
    for (uint32_t i = 0; i < n; i++) if (a[i] != (uint8_t)b[i]) return 0;
    return 1;
}
static void wsay(const char *s) { W3(S_WRITE, 2, s, sstrlen(s)); }

// ---- requests ------------------------------------------------------------------------------
static uint32_t msg[64];
static int mlen;  // words
static void begin(uint32_t obj, uint32_t op) { msg[0] = obj; msg[1] = op; mlen = 2; }
static void u32(uint32_t v) { if (mlen < 64) msg[mlen++] = v; }
static void str(const char *s) {
    uint32_t n = (uint32_t)sstrlen(s) + 1, words = (n + 3) / 4;
    u32(n);
    if (mlen + (int)words > 64) return;
    uint8_t *p = (uint8_t *)&msg[mlen];
    for (uint32_t i = 0; i < words * 4; i++) p[i] = i < n - 1 ? (uint8_t)s[i] : 0;
    mlen += (int)words;
}
// Sends the message built by begin/u32/str, with `fd` (and `fd2`) passed alongside when >= 0.
static void send_fd2(int fd, int fd2) {
    if (dead) return;
    msg[1] |= (uint32_t)(mlen * 4) << 16;
    struct { void *base; size_t len; } iov = {msg, (size_t)mlen * 4};
    struct { size_t len; int level, type; int fd[2]; } cm = {fd2 >= 0 ? 24 : 20, 1 /* SOL_SOCKET */, 1 /* SCM_RIGHTS */, {fd, fd2}};
    struct { void *name; uint32_t namelen; void *iov; size_t iovlen; void *ctl; size_t ctllen; int flags; } mh =
        {0, 0, &iov, 1, fd >= 0 ? &cm : 0, fd >= 0 ? 24 : 0, 0};
    long r;
    do r = W3(S_SENDMSG, sock, &mh, 0x4000 /* MSG_NOSIGNAL */); while (r == -4);
    if (r < 0) dead = 1;
}
static void send_fd(int fd) { send_fd2(fd, -1); }
static void send0(void) { send_fd(-1); }
static void bind_global(uint32_t name, const char *iface, uint32_t ver, uint32_t id) {
    begin(O_REGISTRY, 0); u32(name); str(iface); u32(ver); u32(id); send0();
}
static void sync_req(void) { sync_id = newid(); synced = 0; begin(O_DISPLAY, 0); u32(sync_id); send0(); }

// ---- keys ----------------------------------------------------------------------------------
// Linux keycodes 0..58 on a US layout: plain and shifted.
static const char KEY_LO[59] = {0, 27, '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '-', '=', 127, '\t',
    'q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p', '[', ']', '\r', 0, 'a', 's', 'd', 'f', 'g', 'h', 'j', 'k',
    'l', ';', '\'', '`', 0, '\\', 'z', 'x', 'c', 'v', 'b', 'n', 'm', ',', '.', '/', 0, '*', 0, ' ', 0};
static const char KEY_HI[59] = {0, 27, '!', '@', '#', '$', '%', '^', '&', '*', '(', ')', '_', '+', 127, '\t',
    'Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P', '{', '}', '\r', 0, 'A', 'S', 'D', 'F', 'G', 'H', 'J', 'K',
    'L', ':', '"', '~', 0, '|', 'Z', 'X', 'C', 'V', 'B', 'N', 'M', '<', '>', '?', 0, '*', 0, ' ', 0};
enum { M_SHIFT = 1, M_CTRL = 2, M_ALT = 4, M_CAPS = 8 };
static uint32_t held = 0;  // bits: 0 lshift, 1 rshift, 2 lctrl, 3 rctrl, 4 lalt, 5 ralt
static uint32_t caps = 0;

static uint32_t mods(void) {
    return ((held & 3) ? M_SHIFT : 0) | ((held & 12) ? M_CTRL : 0) | ((held & 48) ? M_ALT : 0) | (caps ? M_CAPS : 0);
}
static int put(uint8_t *o, int n, const char *s) { while (*s && n < 16) o[n++] = (uint8_t)*s++; return n; }

// The bytes the console (with rsh_console_keys' bindings) sends for keycode `k` under modifiers
// `m`; 0 for none. `o` has room for 16.
int ais_wl_key_bytes(uint32_t k, uint32_t m, uint8_t *o) {
    int sh = m & M_SHIFT, ct = m & M_CTRL, al = m & M_ALT, n = 0;
    // Arrows: plain, Ctrl (1;5), Ctrl+Shift (1;6), Alt (1;3), Alt+Shift (1;4).
    const char *arrow = k == 103 ? "A" : k == 108 ? "B" : k == 106 ? "C" : k == 105 ? "D" : 0;
    if (arrow) {
        const char *mod = ct ? (sh ? "1;6" : "1;5") : al ? (sh ? "1;4" : "1;3") : "";
        n = put(o, n, "\x1b[");
        n = put(o, n, mod);
        return put(o, n, arrow);
    }
    switch (k) {
    case 102: return put(o, 0, "\x1b[1~");                       // Home
    case 107: return put(o, 0, "\x1b[4~");                       // End
    case 110: return put(o, 0, "\x1b[2~");                       // Insert
    case 111: return put(o, 0, "\x1b[3~");                       // Delete
    case 104: return put(o, 0, sh ? "\x1b[5;2~" : "\x1b[5~");    // PgUp, Shift+PgUp
    case 109: return put(o, 0, sh ? "\x1b[6;2~" : "\x1b[6~");    // PgDn
    case 96: return put(o, 0, "\r");                              // keypad Enter
    case 98: return put(o, 0, "/");
    case 74: return put(o, 0, "-");
    case 78: return put(o, 0, "+");
    case 59: case 60: case 61: case 62: case 63: {                // F1..F5: the console's ESC [ [ A..E
        char s[5] = {27, '[', '[', (char)('A' + (k - 59)), 0};
        return put(o, 0, s);
    }
    case 64: return put(o, 0, "\x1b[17~");
    case 65: return put(o, 0, "\x1b[18~");
    case 66: return put(o, 0, "\x1b[19~");
    case 67: return put(o, 0, "\x1b[20~");
    case 68: return put(o, 0, "\x1b[21~");
    case 87: return put(o, 0, "\x1b[23~");
    case 88: return put(o, 0, "\x1b[24~");
    }
    if (k >= 59) return 0;
    char c = sh ? KEY_HI[k] : KEY_LO[k];
    if (!c) return 0;
    int letter = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
    if (letter && (m & M_CAPS)) c = (char)(c ^ 0x20);
    if (k == 15 && sh) return put(o, 0, "\x1b[Z");                // Shift+Tab
    if (ct && sh && letter) {
        // Ctrl+Shift+C, V, Q, O, W, P, X, B: xterm's modifyOtherKeys form, as rsh_console_keys binds them.
        char lc = (char)(c | 0x20);
        const char *t = lc == 'c' ? "99" : lc == 'v' ? "118" : lc == 'q' ? "113" : lc == 'o' ? "111"
                      : lc == 'w' ? "119" : lc == 'p' ? "112" : lc == 'x' ? "120" : lc == 'b' ? "98" : 0;
        if (t) { n = put(o, 0, "\x1b[27;6;"); n = put(o, n, t); return put(o, n, "~"); }
    }
    if (ct) {
        if (letter) c = (char)(c & 0x1f);
        else if (c == ' ' || c == '@' || c == '2') c = 0;
        else if (c == '[') c = 27;
        else if (c == '\\') c = 28;
        else if (c == ']') c = 29;
        else if (c == '/' || c == '_' || c == '-') c = 31;
        else if (c != '\r' && c != '\t' && c != 127 && c != 27) return 0;
        if (c == 0) { o[0] = 0; n = 1; if (al) { o[0] = 27; o[1] = 0; n = 2; } return n; }
    }
    if (al) o[n++] = 27;  // Meta sends Escape, as the console does
    o[n++] = (uint8_t)c;
    return n;
}

// Repeats: the timer only asks; a repeat goes out when the compositor answers a wl_display.sync sent
// at the timer (rep_cb). A release it sent before that answer is read first, so a compositor that
// stalls (niri on virtio-gpu after idle, a busy GPU) delays the release without the key running on.
static uint32_t rep_key = 0, rep_cb = 0, rep_due = 0;
static void key_out(uint32_t k) {
    uint8_t b[16];
    int n = ais_wl_key_bytes(k, mods(), b);
    if (n > 0 && key_w >= 0) W3(S_WRITE, key_w, b, n);  // a full pipe drops keys rather than block
}
static void repeat(uint32_t k) {
    rep_key = k;
    rep_due = 0;
    long ms = k && rep_rate ? (long)rep_delay : 0, iv = k && rep_rate ? 1000 / (long)rep_rate : 0;
    long spec[4] = {iv / 1000, (iv % 1000) * 1000000, ms / 1000, (ms % 1000) * 1000000};
    if (rep_fd >= 0) W4(S_TIMERFD_SETTIME, rep_fd, 0, spec, 0);
}
static void key_event(uint32_t k, uint32_t down) {
    static const uint8_t MODK[6] = {42, 54, 29, 97, 56, 100};
    for (int i = 0; i < 6; i++) if (k == MODK[i]) {
        if (down) held |= 1u << i; else held &= ~(1u << i);
        return;
    }
    if (k == 58) { if (down) caps ^= 1; return; }
    if (!down) { if (k == rep_key) repeat(0); return; }
    key_out(k);
    uint8_t b[16];
    repeat(ais_wl_key_bytes(k, mods(), b) > 0 ? k : 0);
}

// ---- pointer: evdev input_events (24 bytes: timeval, type, code, value) ----------------------
static uint8_t *ev_out;
static int ev_len, ev_cap;
static void ev(uint16_t type, uint16_t code, int32_t value) {
    if (!ev_out || ev_len + 24 > ev_cap) return;
    uint8_t *e = ev_out + ev_len;
    for (int i = 0; i < 16; i++) e[i] = 0;
    e[16] = (uint8_t)type; e[17] = (uint8_t)(type >> 8);
    e[18] = (uint8_t)code; e[19] = (uint8_t)(code >> 8);
    for (int i = 0; i < 4; i++) e[20 + i] = (uint8_t)((uint32_t)value >> (8 * i));
    ev_len += 24;
}
static int32_t axis_acc = 0;  // touchpad scrolling not yet a whole notch (wl_fixed, 15.0 per notch)
static int discrete = 0;      // this frame's wheel came as axis_discrete (sent before its axis event)

// ---- events --------------------------------------------------------------------------------
static uint8_t rbuf[65536];
static uint32_t rlen = 0;
static int fds_in[16], nfds_in = 0;
static int take_fd(void) {
    if (!nfds_in) return -1;
    int fd = fds_in[0];
    for (int i = 1; i < nfds_in; i++) fds_in[i - 1] = fds_in[i];
    nfds_in--;
    return fd;
}

// rsh --wl-probe (rsh_wl_probe): 'r' prints the globals, 'i' the inhibitor's state and the keys.
static int probe = 0;  // 'R': the restricted connection, whose globals are printed
static uint32_t inh_name = 0, sc_name = 0, forbidden = 0, super_down = 0, super_ret = 0;
// Globals a security-context (restricted) client must not see (spec 5.1, 5.3): no capture, no clipboard
// snooping, no injected input (input-method too), no control of other windows (wlr foreign-toplevel).
static const char *const FORBID[] = {"layer_shell", "session_lock", "screencopy", "image_copy_capture", "data_control",
    "virtual_keyboard", "virtual_pointer", "input_method", "zwlr_foreign_toplevel", 0};
static int shas(const uint8_t *s, uint32_t len, const char *n) {
    uint32_t k = (uint32_t)sstrlen(n);
    for (uint32_t i = 0; i + k <= len; i++) {
        uint32_t j = 0;
        while (j < k && s[i + j] == (uint8_t)n[j]) j++;
        if (j == k) return 1;
    }
    return 0;
}
static void say(const char *s) { W3(S_WRITE, 1, s, sstrlen(s)); }
static void say_u(uint32_t v) {
    char b[10];
    int i = 10;
    do b[--i] = (char)('0' + v % 10); while (v /= 10);
    W3(S_WRITE, 1, b + i, 10 - i);
}

static void dispatch(uint32_t obj, uint32_t op, const uint32_t *a, uint32_t words) {
    // The compositor is not trusted with sizes: a message shorter than the event reads its missing
    // arguments as 0 (fixed arguments are a[0..3]), and a string must fit in the message.
    uint32_t z[4] = {0, 0, 0, 0};
    if (words < 4) { for (uint32_t i = 0; i < words; i++) z[i] = a[i]; a = z; }
    if (obj == O_DISPLAY && op == 0) {  // error(object, code, message)
        wsay("aisui: Wayland protocol error: ");
        if (words > 3 && a[2] <= (words - 3) * 4) W3(S_WRITE, 2, &a[3], a[2] > 1 ? a[2] - 1 : 0);
        wsay("\n");
        dead = 1;
    } else if (obj && obj == O_REGISTRY && op == 0 && words >= 3 && a[1] <= (words - 3) * 4) {  // global(name, interface, version)
        uint32_t len = a[1];
        const uint8_t *s = (const uint8_t *)&a[2];
        uint32_t ver = a[2 + (len + 3) / 4];
        for (int g = 0; g < G_N; g++) if (sstreq(s, len, G_NAME[g])) { g_name[g] = a[0]; g_ver[g] = ver; }
        if (sstreq(s, len, "wl_output") && out_n < 4) out_name[out_n++] = a[0];
        if (sstreq(s, len, "zwp_keyboard_shortcuts_inhibit_manager_v1")) inh_name = a[0];
        if (sstreq(s, len, "wp_security_context_manager_v1")) sc_name = a[0];
        if (probe == 'R' && len > 0) {
            say("GLOBAL "); W3(S_WRITE, 1, s, len - 1); say(" "); say_u(ver); say("\n");
            for (int i = 0; FORBID[i]; i++) if (shas(s, len, FORBID[i])) forbidden++;
        }
    } else if (obj && obj == sync_id && op == 0) {
        synced = 1;
    } else if (obj && obj == rep_cb && op == 0) {  // the repeat's sync: done
        rep_cb = 0;
        if (rep_due && rep_key) key_out(rep_key);
        rep_due = 0;
    } else if (obj && obj == O_WM && op == 0) {  // ping
        begin(O_WM, 3); u32(a[0]); send0();
    } else if (obj && obj == O_XSURF && op == 0) {  // configure
        cfg_serial = a[0];
        begin(O_XSURF, 4); u32(cfg_serial); send0();
        configured = 1;
    } else if (obj && obj == O_TOPLEVEL && op == 0) {  // configure(width, height, states)
        if (!ais_wl_on) { cfg_w = a[0]; cfg_h = a[1]; }
    } else if (obj && (obj == O_OUTPUT[0] || obj == O_OUTPUT[1] || obj == O_OUTPUT[2] || obj == O_OUTPUT[3]) && op == 3) {  // wl_output.scale
        if (!ais_wl_on && a[0] > scale && a[0] <= 4) scale = a[0];
    } else if (obj && obj == O_SURFACE && op == 2) {  // preferred_buffer_scale
        if (!ais_wl_on && a[0] >= 1 && a[0] <= 4) scale = a[0];
    } else if (obj && (obj == O_BUF0 || obj == O_BUF1) && op == 0) {  // release
        busy[obj == O_BUF1] = 0;
    } else if (obj && obj == O_SEAT && op == 0) {  // capabilities
        uint32_t caps_new = a[0];
        if ((caps_new & 1) && !(seat_caps & 1)) { O_POINTER = newid(); begin(O_SEAT, 0); u32(O_POINTER); send0(); }
        if ((caps_new & 2) && !(seat_caps & 2)) { O_KEYBOARD = newid(); begin(O_SEAT, 1); u32(O_KEYBOARD); send0(); }
        seat_caps |= caps_new;
    } else if (obj && obj == O_KEYBOARD) {
        if (op == 0) { int fd = take_fd(); if (fd >= 0) W1(S_CLOSE, fd); }  // keymap: not read (US table)
        else if (op == 2) { held = 0; repeat(0); }                         // leave: nothing stays down
        else if (op == 3) {                                                 // key(serial, time, key, state)
            if (probe == 'i') {
                say("KEY "); say_u(a[2]); say(a[3] ? " 1\n" : " 0\n");
                if (a[2] == 125 || a[2] == 126) super_down = a[3];
                if (a[2] == 28 && a[3] && super_down) super_ret = 1;
            }
            key_event(a[2], a[3]);
        }
        else if (op == 5) { rep_rate = a[0]; rep_delay = a[1]; }           // repeat_info
    } else if (obj && obj == O_INHIBITOR && op <= 1) {
        say(op == 0 ? "INHIBIT active\n" : "INHIBIT inactive\n");
    } else if (obj && obj == O_POINTER) {
        // Positions are surface-local wl_fixed (24.8); evdev gets buffer pixels.
        if (op == 0 || op == 2) {  // enter(serial, surface, x, y), motion(time, x, y)
            int32_t x = (int32_t)a[op == 0 ? 2 : 1], y = (int32_t)a[op == 0 ? 3 : 2];
            ev(3, 0, (int32_t)(((int64_t)x * scale) >> 8));
            ev(3, 1, (int32_t)(((int64_t)y * scale) >> 8));
            if (g_ver[G_SEAT] < 5) ev(0, 0, 0);
        } else if (op == 3) {  // button(serial, time, button, state): evdev codes already
            ev(1, (uint16_t)a[2], a[3] ? 1 : 0);
            if (g_ver[G_SEAT] < 5) ev(0, 0, 0);
        } else if (op == 8 && a[0] == 0) {  // axis_discrete(vertical, notches): down is positive here
            ev(2, 8, -(int32_t)a[1]);
            discrete = 1;
        } else if (op == 4 && a[1] == 0 && !discrete) {  // axis(time, vertical, value): a touchpad
            axis_acc += (int32_t)a[2];
            int32_t notch = 15 * 256, n = axis_acc / notch;
            if (n) { ev(2, 8, -n); axis_acc -= n * notch; }
            if (g_ver[G_SEAT] < 5) ev(0, 0, 0);
        } else if (op == 5) {  // frame
            discrete = 0;
            ev(0, 0, 0);
        }
    }
}

// Reads what the socket has (blocking when `wait`), and dispatches every whole message.
static int pump(int wait) {
    uint8_t ctl[128];
    struct { void *base; size_t len; } iov = {rbuf + rlen, sizeof rbuf - rlen};
    struct { void *name; uint32_t namelen; void *iov; size_t iovlen; void *ctl; size_t ctllen; int flags; } mh =
        {0, 0, &iov, 1, ctl, sizeof ctl, 0};
    if (dead || rlen >= sizeof rbuf) { dead = 1; return -32; }
    long r;
    do r = W3(S_RECVMSG, sock, &mh, (wait ? 0 : 0x40 /* MSG_DONTWAIT */) | 0x40000000 /* MSG_CMSG_CLOEXEC */);
    while (r == -4);
    if (r == -11) return -11;
    if (r <= 0) { dead = 1; return r ? (int)r : -104; }
    // SCM_RIGHTS: queue the fds (only wl_keyboard.keymap sends one).
    if (mh.ctllen >= 16) {
        size_t clen = *(size_t *)ctl;
        int *fds = (int *)(ctl + 16);
        for (size_t i = 0; 16 + (i + 1) * 4 <= clen && nfds_in < 16; i++) fds_in[nfds_in++] = fds[i];
    }
    rlen += (uint32_t)r;
    uint32_t at = 0;
    while (at + 8 <= rlen) {
        uint32_t obj = *(uint32_t *)(rbuf + at), so = *(uint32_t *)(rbuf + at + 4), size = so >> 16;
        if (size < 8 || (size & 3)) { dead = 1; return -71; }
        if (at + size > rlen) break;
        dispatch(obj, so & 0xffff, (const uint32_t *)(rbuf + at + 8), (size - 8) / 4);
        at += size;
    }
    for (uint32_t i = at; i < rlen; i++) rbuf[i - at] = rbuf[i];
    rlen -= at;
    return 0;
}

// Blocks until `*flag` is set (a sync's done, a configure), or the connection fails.
static int until(volatile uint32_t *flag) {
    while (!*flag) if (pump(1) < 0 && dead) return -1;
    return 0;
}

static int wl_connect(const uint8_t *path, size_t len) {
    struct { uint16_t family; char path[108]; } sa;
    if (len == 0 || len >= sizeof sa.path) return -22;
    sa.family = 1;
    for (size_t i = 0; i < sizeof sa.path; i++) sa.path[i] = i < len ? (char)path[i] : 0;
    long fd = W3(S_SOCKET, 1, 1 | 02000000 /* SOCK_CLOEXEC */, 0);
    if (fd < 0) return (int)fd;
    long r = W3(S_CONNECT, fd, &sa, 2 + len + 1);
    if (r < 0) { W1(S_CLOSE, fd); return (int)r; }
    sock = (int)fd;
    O_REGISTRY = newid();
    begin(O_DISPLAY, 1); u32(O_REGISTRY); send0();  // get_registry
    sync_req();
    return until(&synced) < 0 ? -104 : 0;
}

// Opens the window on the compositor at socket `path`: out = [width, height, socket fd, repeat
// timer fd]; the buffer size is in pixels (the configured size times the output's scale). fd 0
// becomes the key pipe. Gives 0, -2 when a needed global is missing, or -errno.
int32_t rsh_wl_open(const uint8_t *path, size_t path_len, uint32_t *out, size_t out_len) {
    if (out_len < 4 || sock >= 0) return -22;
    int r = wl_connect(path, path_len);
    if (r < 0) return r;
    for (int g = 0; g < G_N; g++) if (!g_name[g]) return -2;
    uint32_t cv = g_ver[G_COMPOSITOR] < 6 ? g_ver[G_COMPOSITOR] : 6;
    bind_global(g_name[G_COMPOSITOR], "wl_compositor", cv, O_COMPOSITOR = newid());
    bind_global(g_name[G_SHM], "wl_shm", 1, O_SHM = newid());
    bind_global(g_name[G_WM], "xdg_wm_base", 1, O_WM = newid());
    g_ver[G_SEAT] = g_ver[G_SEAT] < 5 ? g_ver[G_SEAT] : 5;
    bind_global(g_name[G_SEAT], "wl_seat", g_ver[G_SEAT], O_SEAT = newid());
    for (uint32_t i = 0; i < out_n; i++) bind_global(out_name[i], "wl_output", 2, O_OUTPUT[i] = newid());
    O_SURFACE = newid();
    begin(O_COMPOSITOR, 0); u32(O_SURFACE); send0();
    O_XSURF = newid();
    begin(O_WM, 2); u32(O_XSURF); u32(O_SURFACE); send0();
    O_TOPLEVEL = newid();
    begin(O_XSURF, 1); u32(O_TOPLEVEL); send0();
    begin(O_TOPLEVEL, 2); str("AIS"); send0();
    begin(O_TOPLEVEL, 3); str("ais.aisui"); send0();
    begin(O_TOPLEVEL, 11); u32(0); send0();  // set_fullscreen on the compositor's choice of output
    begin(O_SURFACE, 6); send0();            // commit: ask for the first configure
    if (until(&configured) < 0) return -104;
    sync_req();                              // the outputs' scale and the seat's capabilities
    if (until(&synced) < 0) return -104;
    if (cfg_w == 0 || cfg_h == 0) { cfg_w = 1280; cfg_h = 800; }
    if (cv < 3) scale = 1;
    // A compositor's size is not trusted: at most 16384 buffer pixels a side (bounds the memfd).
    if (cfg_w > 16384 / scale) cfg_w = 16384 / scale;
    if (cfg_h > 16384 / scale) cfg_h = 16384 / scale;
    bw = cfg_w * scale; bh = cfg_h * scale;
    long size = (long)bw * bh * 4 * 2;
    long mfd = W2(S_MEMFD_CREATE, "ais-wl", 1 /* MFD_CLOEXEC */);
    if (mfd < 0) return (int32_t)mfd;
    if ((r = (int)W2(S_FTRUNCATE, mfd, size)) < 0) { W1(S_CLOSE, mfd); return r; }
    long p = W6(S_MMAP, 0, size, 3, 1 /* MAP_SHARED */, mfd, 0);
    if (p < 0 && p > -4096) { W1(S_CLOSE, mfd); return (int32_t)p; }
    mem = (uint8_t *)p;
    O_POOL = newid();
    begin(O_SHM, 0); u32(O_POOL); u32((uint32_t)size); send_fd((int)mfd);
    W1(S_CLOSE, mfd);
    O_BUF0 = newid();
    O_BUF1 = newid();
    for (int b = 0; b < 2; b++) {
        begin(O_POOL, 0); u32(b ? O_BUF1 : O_BUF0); u32((uint32_t)(b * bw * bh * 4)); u32(bw); u32(bh); u32(bw * 4); u32(1 /* XRGB8888 */);
        send0();
    }
    if (cv >= 3) { begin(O_SURFACE, 8); u32(scale); send0(); }
    int kp[2];
    if ((r = (int)W2(S_PIPE2, kp, 02000000 | 04000 /* O_CLOEXEC | O_NONBLOCK */)) < 0) return r;
    W2(S_DUP2, kp[0], 0);  // fd 0 (not close-on-exec): aisui's keyboard
    W1(S_CLOSE, kp[0]);
    key_w = kp[1];
    rep_fd = (int)W2(S_TIMERFD_CREATE, 1 /* CLOCK_MONOTONIC */, 02000000 | 04000);
    if (dead) return -104;
    out[0] = bw; out[1] = bh; out[2] = (uint32_t)sock; out[3] = (uint32_t)rep_fd;
    ais_wl_on = 1;
    return 0;
}

// The compositor went away or broke the protocol: aisui's keyboard ends (EOF on fd 0).
static void gone(void) {
    if (key_w >= 0) { W1(S_CLOSE, key_w); key_w = -1; }
}

// Serves `fd` (the socket or the repeat timer from rsh_wl_open) when it is readable: keys go to
// fd 0, pointer events to `out` as evdev input_events. Gives the bytes written to `out`, -11 when
// there was nothing to read, or -errno when the connection is gone.
int32_t rsh_wl_read(int32_t fd, uint8_t *out, size_t out_len) {
    ev_out = out; ev_len = 0; ev_cap = (int)out_len;
    if (fd == rep_fd) {
        uint64_t n = 0;
        if (W3(S_READ, fd, &n, 8) != 8) return -11;
        if (n && rep_key) {
            rep_due = 1;  // at most one per answer: repeats a stalled client or compositor missed are dropped
            if (!rep_cb) { rep_cb = newid(); begin(O_DISPLAY, 0); u32(rep_cb); send0(); }
        }
        return 0;
    }
    if (fd != sock) return -9;
    int r = pump(0);
    // Whatever arrived in the same read is served now; poll wakes again for the rest.
    while (r == 0 && !dead) r = pump(0);
    ev_out = 0;
    if (dead) { gone(); return -104; }
    return ev_len;
}

int32_t rsh_wl_fd(int32_t i) { return i == 0 ? sock : i == 1 ? rep_fd : -1; }

// rsh_fb_flush under Wayland: the damaged rectangles of this frame and the last one (the buffer
// written now last held the frame before) into a released buffer, then damage_buffer, attach and
// commit. A buffer the compositor still holds after 1 s is written anyway (a torn frame, not a lost one).
static int32_t prev[256 * 4], nprev = -1;  // -1: copy everything
int32_t ais_wl_flush(const uint32_t *px, size_t px_len, uint32_t w, uint32_t h, const int32_t *rects, size_t rects_len) {
    if (!mem || dead) return -9;
    if ((size_t)w * h > px_len) return -22;
    int b = !busy[0] ? 0 : !busy[1] ? 1 : -1;
    for (int tries = 0; b < 0 && tries < 20 && !dead; tries++) {
        struct { int32_t fd; int16_t events, revents; } p = {sock, 1, 0};
        if (W3(S_POLL, &p, 1, 50) > 0) pump(0);
        b = !busy[0] ? 0 : !busy[1] ? 1 : -1;
    }
    if (dead) { gone(); return -104; }
    if (b < 0) b = 0;
    uint32_t *dst = (uint32_t *)(mem + (size_t)b * bw * bh * 4);
    uint32_t cw = w < bw ? w : bw, ch = h < bh ? h : bh;
    for (int pass = 0; pass < 2; pass++) {
        const int32_t *rs = pass ? prev : rects;
        size_t n = pass ? (size_t)(nprev < 0 ? 0 : nprev) : rects_len;
        int all = fresh[b] || (pass && nprev < 0);
        int32_t full[4] = {0, 0, (int32_t)cw, (int32_t)ch};
        if (all) { rs = full; n = 4; }
        for (size_t i = 0; i + 3 < n; i += 4) {
            long x0 = rs[i], y0 = rs[i + 1], x1 = x0 + (uint32_t)rs[i + 2], y1 = y0 + (uint32_t)rs[i + 3];
            if (x0 < 0) x0 = 0;
            if (y0 < 0) y0 = 0;
            if (x1 > cw) x1 = cw;
            if (y1 > ch) y1 = ch;
            for (long y = y0; y < y1; y++)
                for (long x = x0; x < x1; x++) dst[(size_t)y * bw + x] = px[(size_t)y * w + x];
        }
        if (all) break;
    }
    fresh[b] = 0;
    nprev = rects_len <= 256 * 4 ? (int32_t)rects_len : -1;
    for (int32_t i = 0; i < nprev; i++) prev[i] = rects[i];
    for (size_t i = 0; i + 3 < rects_len; i += 4) {
        begin(O_SURFACE, 9); u32((uint32_t)rects[i]); u32((uint32_t)rects[i + 1]); u32((uint32_t)rects[i + 2]); u32((uint32_t)rects[i + 3]);
        send0();
    }
    begin(O_SURFACE, 1); u32(b ? O_BUF1 : O_BUF0); u32(0); u32(0); send0();
    begin(O_SURFACE, 6); send0();
    busy[b] = 1;
    return dead ? -104 : 0;
}

// rsh --wl-probe, for the QEMU acceptance test's niri properties (plan T2 task 8). Mode 'r': connects to
// `path`, makes a security-context listener there (wp_security_context_manager_v1.create_listener on a
// socket of its own at `path`.ais-probe), connects again through it, and prints "GLOBAL interface
// version" for each global that restricted client is offered; gives 4 when one is privileged (FORBID). Mode 'i': opens the window, asks the compositor to inhibit its
// shortcuts, and for `secs` seconds prints "INHIBIT active|inactive" and "KEY code 1|0"; then
// "SUPER_RETURN yes|no": whether Super+Return reached it. Gives 0, 3 (no inhibit protocol) or -errno.
static long now_ms(void) {
    long ts[2] = {0, 0};
    W2(S_CLOCK_GETTIME, 1 /* CLOCK_MONOTONIC */, ts);
    return ts[0] * 1000 + ts[1] / 1000000;
}
static int32_t probe_restricted(const uint8_t *path, size_t path_len) {
    uint8_t lp[108];
    const char *ext = ".ais-probe";
    size_t el = (size_t)sstrlen(ext);
    if (path_len + el >= sizeof lp) return -36;
    for (size_t i = 0; i < path_len; i++) lp[i] = path[i];
    for (size_t i = 0; i <= el; i++) lp[path_len + i] = (uint8_t)ext[i];
    int r = wl_connect(path, path_len);
    if (r < 0) return r;
    if (!sc_name) { say("SECURITY_CONTEXT unsupported\n"); return 3; }
    struct { uint16_t family; char path[108]; } sa;
    sa.family = 1;
    for (size_t i = 0; i < sizeof sa.path; i++) sa.path[i] = i <= path_len + el ? (char)lp[i] : 0;
    long lfd = W3(S_SOCKET, 1, 1 | 02000000, 0);
    if (lfd < 0) return (int32_t)lfd;
    W1(S_UNLINK, lp);
    if ((r = (int)W3(S_BIND, lfd, &sa, 2 + path_len + el + 1)) < 0 || (r = (int)W2(S_LISTEN, lfd, 4)) < 0) return r;
    int cfd[2];
    if ((r = (int)W2(S_PIPE2, cfd, 02000000)) < 0) return r;
    uint32_t mgr = newid(), ctx = newid();
    bind_global(sc_name, "wp_security_context_manager_v1", 1, mgr);
    begin(mgr, 1); u32(ctx); send_fd2((int)lfd, cfd[0]);  // create_listener(id, listen_fd, close_fd)
    begin(ctx, 1); str("ais"); send0();                    // set_sandbox_engine
    begin(ctx, 4); send0();                                 // commit
    W1(S_CLOSE, lfd);
    W1(S_CLOSE, cfd[0]);  // cfd[1] stays open: the listener lives while this probe does
    sync_req();
    if (until(&synced) < 0) { W1(S_UNLINK, lp); return -104; }
    // Again, as a new client of the listener: a fresh connection state (the first one stays open).
    sock = -1; next_id = 2; rlen = 0; probe = 'R';
    r = wl_connect(lp, path_len + el);
    W1(S_UNLINK, lp);
    if (r < 0) return r;
    say(forbidden ? "RESTRICTED forbidden\n" : "RESTRICTED ok\n");
    return forbidden ? 4 : 0;
}

int32_t rsh_wl_probe(uint32_t mode, const uint8_t *path, size_t path_len, uint32_t secs) {
    probe = (int)mode;
    if (mode == 'r') return probe_restricted(path, path_len);
    uint32_t o[4];
    int32_t r = rsh_wl_open(path, path_len, o, 4);
    if (r) return r;
    // A frame maps the window, so it can have the keyboard.
    begin(O_SURFACE, 1); u32(O_BUF0); u32(0); u32(0); send0();
    begin(O_SURFACE, 9); u32(0); u32(0); u32(bw); u32(bh); send0();
    begin(O_SURFACE, 6); send0();
    if (!inh_name) { say("INHIBIT unsupported\n"); return 3; }
    uint32_t mgr = newid();
    bind_global(inh_name, "zwp_keyboard_shortcuts_inhibit_manager_v1", 1, mgr);
    O_INHIBITOR = newid();
    begin(mgr, 1); u32(O_INHIBITOR); u32(O_SURFACE); u32(O_SEAT); send0();  // inhibit_shortcuts
    for (long end = now_ms() + (long)secs * 1000, left; !dead && (left = end - now_ms()) > 0;) {
        struct { int32_t fd; int16_t events, revents; } p = {sock, 1, 0};
        if (W3(S_POLL, &p, 1, left) > 0) pump(0);
    }
    say(super_ret ? "SUPER_RETURN yes\n" : "SUPER_RETURN no\n");
    return dead ? -104 : 0;
}
