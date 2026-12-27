// Test client for c/ais_wl.c: opens the window, draws one frame, then prints what arrives for
// `secs` seconds: "KEY <hex>" for bytes on fd 0, "EV <type> <code> <value>" for pointer events.
// `client SECS super` also prints "SUPER <ms>" (ais_wl_super_ms; `take`: then takes the press and prints it again) and `client SECS repeat` prints
// "REPEAT <interval us> <next us>" (the key-repeat timer, when armed), after each read of the socket.
// `client SECS fds` prints "FDS <open fds after the window opened> <open fds at the end>".
// Used by fake.py (host) and by hand against niri in QEMU.
#include <dirent.h>
#include <poll.h>
#include <sys/timerfd.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
int32_t rsh_wl_open(const uint8_t *path, size_t path_len, uint32_t *out, size_t out_len);
int32_t rsh_wl_read(int32_t fd, uint8_t *out, size_t out_len);
int32_t ais_wl_flush(const uint32_t *px, size_t px_len, uint32_t w, uint32_t h, const int32_t *rects, size_t rects_len);
int32_t ais_wl_super_ms(void);
void ais_wl_super_take(void);
static int open_fds(void) {
    int n = 0;
    DIR *d = opendir("/proc/self/fd");
    while (d && readdir(d)) n++;
    if (d) closedir(d);
    return n;
}
int main(int argc, char **argv) {
    double secs = argc > 1 ? atof(argv[1]) : 2;
    const char *mode = argc > 2 ? argv[2] : "";
    const char *d = getenv("WAYLAND_DISPLAY"), *r = getenv("XDG_RUNTIME_DIR");
    char path[200];
    snprintf(path, sizeof path, "%s/%s", r ? r : "/tmp", d ? d : "wayland-0");
    uint32_t o[4];
    int e = rsh_wl_open((const uint8_t *)path, strlen(path), o, 4);
    if (e) { printf("OPEN %d\n", e); return 1; }
    printf("SIZE %u %u\n", o[0], o[1]);
    int fds0 = open_fds();
    fflush(stdout);
    uint32_t w = o[0], h = o[1], *px = malloc((size_t)w * h * 4);
    for (uint32_t y = 0; y < h; y++)
        for (uint32_t x = 0; x < w; x++) px[y * w + x] = (x < 100 && y < 100) ? 0xffffff : 0x203040;
    int32_t all[4] = {0, 0, (int32_t)w, (int32_t)h};
    printf("FLUSH %d\n", ais_wl_flush(px, (size_t)w * h, w, h, all, 4));
    int32_t part[4] = {10, 10, 20, 20};
    printf("FLUSH %d\n", ais_wl_flush(px, (size_t)w * h, w, h, part, 4));
    fflush(stdout);
    struct timespec t0, t1;
    clock_gettime(CLOCK_MONOTONIC, &t0);
    for (;;) {
        clock_gettime(CLOCK_MONOTONIC, &t1);
        double left = secs - ((t1.tv_sec - t0.tv_sec) + (t1.tv_nsec - t0.tv_nsec) / 1e9);
        if (left <= 0) break;
        struct pollfd p[3] = {{0, POLLIN, 0}, {(int)o[2], POLLIN, 0}, {(int)o[3], POLLIN, 0}};
        if (poll(p, 3, (int)(left * 1000) + 1) <= 0) continue;
        if (p[0].revents) {
            uint8_t b[64];
            ssize_t n = read(0, b, sizeof b);
            if (n == 0) { printf("END\n"); break; }
            if (n > 0 && getenv("WL_TIMES")) { struct timespec tn; clock_gettime(CLOCK_MONOTONIC, &tn); printf("T %.3f ", (tn.tv_sec - t0.tv_sec) + (tn.tv_nsec - t0.tv_nsec) / 1e9); }
            if (n > 0) { printf("KEY"); for (ssize_t i = 0; i < n; i++) printf(" %02x", b[i]); printf("\n"); }
            if (n > 0 && getenv("WL_FLUSH2")) {
                // As aisui does with a Terminal window focused: a frame for the key, another for the echo.
                for (int f = 0; f < 2; f++) { px[f] ^= 0xff; int32_t r1[4] = {0, 0, 50, 50}; ais_wl_flush(px, (size_t)w * h, w, h, r1, 4); }
            }
        }
        for (int i = 1; i < 3; i++) if (p[i].revents) {
            uint8_t b[24 * 64];
            int n = rsh_wl_read((int)(i == 1 ? o[2] : o[3]), b, sizeof b);
            if (n < 0 && n != -11) {
                printf("GONE %d\n", n);
                if (!strcmp(mode, "fds")) printf("FDS %d %d\n", fds0, open_fds());
                fflush(stdout);
                return 2;
            }
            if (i == 1 && !strcmp(mode, "super")) printf("SUPER %d\n", ais_wl_super_ms());
            if (i == 1 && !strcmp(mode, "take")) { printf("SUPER %d\n", ais_wl_super_ms()); ais_wl_super_take(); printf("SUPER %d\n", ais_wl_super_ms()); }
            if (i == 1 && !strcmp(mode, "repeat")) {
                struct itimerspec its;
                if (timerfd_gettime((int)o[3], &its) == 0 && (its.it_value.tv_sec || its.it_value.tv_nsec))
                    printf("REPEAT %ld %ld\n", its.it_interval.tv_sec * 1000000 + its.it_interval.tv_nsec / 1000,
                           its.it_value.tv_sec * 1000000 + its.it_value.tv_nsec / 1000);
            }
            for (int a = 0; a + 24 <= n; a += 24) {
                int32_t v; memcpy(&v, b + a + 20, 4);
                printf("EV %u %u %d\n", b[a + 16] | b[a + 17] << 8, b[a + 18] | b[a + 19] << 8, v);
            }
        }
        fflush(stdout);
    }
    if (!strcmp(mode, "fds")) printf("FDS %d %d\n", fds0, open_fds());
    fflush(stdout);
    return 0;
}
