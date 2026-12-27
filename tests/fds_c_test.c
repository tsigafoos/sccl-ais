#define _GNU_SOURCE
// Host check that the terminal window's shell (rsh_pty_spawn) and the login page (rsh_login_spawn)
// start with only the fds they are given (c/rsh_sys.c). tests/run.sh runs this under bwrap with
// /bin/rsh and /bin/aisui linked to this program, which as "rsh" or "aisui" reports its open fds
// (on fd 1 for the window, on fd 0 for the login page) and exits.
#include <assert.h>
#include <dirent.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
int32_t rsh_pty_spawn(uint32_t cols, uint32_t rows, int32_t *out, size_t out_len);
int32_t rsh_login_spawn(int32_t *out, size_t out_len);

static void report(int to) {
    DIR *d = opendir("/proc/self/fd");
    char b[256] = "";
    for (struct dirent *e; d && (e = readdir(d));)
        if (e->d_name[0] != '.' && atoi(e->d_name) != dirfd(d)) snprintf(b + strlen(b), sizeof b - strlen(b), "%s ", e->d_name);
    (void)!write(to, b, strlen(b));
    _exit(0);
}

static void expect(int fd, const char *want, const char *what) {
    char b[256] = "";
    for (int i = 0, n = 0; i < 200 && !strchr(b, '\n') && n < (int)sizeof b - 1; i++) {
        ssize_t r = read(fd, b + n, sizeof b - 1 - n);
        if (r > 0) n += r; else usleep(10000);
        b[n] = 0;
        if (n && !strcmp(b, want)) return;  // exactly what was wanted, nothing more
    }
    fprintf(stderr, "%s: fds are [%s], want [%s]\n", what, b, want);
    assert(0);
}

int main(int argc, char **argv) {
    (void)argc;
    if (!strcmp(argv[0], "rsh")) report(1);
    if (!strcmp(argv[0], "aisui")) report(0);
    int stray = open("/dev/null", O_RDONLY);  // not close-on-exec: leaks into every child unless closed
    assert(stray > 2);
    int32_t out[2] = {0, 0};
    assert(rsh_pty_spawn(80, 24, out, 2) > 0);
    expect(out[0], "0 1 2 ", "pty window");
    out[0] = 0;
    assert(rsh_login_spawn(out, 1) > 0);
    expect(out[0], "0 1 2 ", "login page");
    puts("fds C checks: ok");
    return 0;
}
