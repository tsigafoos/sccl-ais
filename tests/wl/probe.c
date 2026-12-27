// The QEMU acceptance test's niri checks (tests/qemu/t2.py), moved out of c/ais_wl.c so the shipped
// binary has no probe code. It is ais_wl.c with the test hooks on, plus a main:
//   probe restricted        makes a security-context listener on WAYLAND_DISPLAY's compositor (a
//                           socket of its own at PATH.ais-probe), connects again through it and prints
//                           "GLOBAL name version" for each global that restricted client is offered,
//                           then "RESTRICTED ok|forbidden"; exits 4 when one is privileged (FORBID)
//   probe inhibit [SECS]    opens the window, asks the compositor to inhibit its shortcuts, and for SECS
//                           seconds (default 10) prints "INHIBIT active|inactive" and "KEY code 1|0";
//                           then "SUPER_RETURN yes|no": whether Super+Return reached it
// Exit: 0, 3 (no inhibit or security-context protocol), 2 (usage, no compositor), 1 or 4 otherwise.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define AIS_WL_PROBE 1
#include "../../c/ais_wl.c"

static int probe = 0;  // 'R': the restricted connection, whose globals are printed
static uint32_t inh_name = 0, sc_name = 0, forbidden = 0, psuper_down = 0, super_ret = 0, O_INHIBITOR = 0;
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

// The hooks ais_wl.c calls (a registry global, a key, an inhibitor event).
static void probe_global(uint32_t name, const uint8_t *s, uint32_t len) {
    if (sstreq(s, len, "zwp_keyboard_shortcuts_inhibit_manager_v1")) inh_name = name;
    if (sstreq(s, len, "wp_security_context_manager_v1")) sc_name = name;
    if (probe == 'R' && len > 0) {
        say("GLOBAL "); W3(S_WRITE, 1, s, len - 1); say(" "); say_u(((const uint32_t *)s)[(len + 3) / 4]); say("\n");
        for (int i = 0; FORBID[i]; i++) if (shas(s, len, FORBID[i])) forbidden++;
    }
}
static void probe_key(uint32_t key, uint32_t state) {
    if (probe != 'i') return;
    say("KEY "); say_u(key); say(state ? " 1\n" : " 0\n");
    if (key == 125 || key == 126) psuper_down = state;
    if (key == 28 && state && psuper_down) super_ret = 1;
}
static void probe_inhibit(uint32_t obj, uint32_t op) {
    if (obj && obj == O_INHIBITOR && op <= 1) say(op == 0 ? "INHIBIT active\n" : "INHIBIT inactive\n");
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

static int32_t probe_inhibit_keys(const uint8_t *path, size_t path_len, uint32_t secs) {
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

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "";
    if (strcmp(mode, "restricted") && strcmp(mode, "inhibit")) {
        wsay("usage: probe inhibit [SECS] | restricted\n");
        return 2;
    }
    const char *wd = getenv("WAYLAND_DISPLAY"), *xr = getenv("XDG_RUNTIME_DIR");
    if (!wd || !*wd) { wsay("probe: no compositor (WAYLAND_DISPLAY is not set)\n"); return 1; }
    char path[200];
    if (snprintf(path, sizeof path, "%s%s%s", wd[0] == '/' ? "" : xr ? xr : "", wd[0] == '/' ? "" : "/", wd) >= (int)sizeof path) return 2;
    int32_t e;
    if (mode[0] == 'r') { probe = 'r'; e = probe_restricted((const uint8_t *)path, strlen(path)); }
    else { probe = 'i'; e = probe_inhibit_keys((const uint8_t *)path, strlen(path), argc > 2 ? (uint32_t)atoi(argv[2]) : 10); }
    if (e < 0) fprintf(stderr, "probe: %s: error %d\n", path, e);
    if (e) return e > 0 && e < 256 ? e : 1;
    return 0;
}
