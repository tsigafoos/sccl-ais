// The confinement suite's probe (traditional-base spec 7, 13): one action, one line out. Run as uid
// agent by ais-exec in QEMU (tests/confine/run.sh), and unconfined on the host (host_check.sh).
#define _GNU_SOURCE  // strerrorname_np
#include <arpa/inet.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ptrace.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>
static int res(int r, const char *what) {
    if (r >= 0) printf("ALLOWED %s\n", what); else printf("DENIED %s\n", strerrorname_np(errno));
    return 0;
}
static int net(int type, const char *ip, int port) {
    int s = socket(AF_INET, type, 0);
    if (s < 0) return res(-1, "socket");
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(port) };
    inet_pton(AF_INET, ip, &a.sin_addr);
    int r = connect(s, (struct sockaddr *)&a, sizeof a);
    if (r == 0 && type == SOCK_DGRAM) r = (int)send(s, "x", 1, 0);
    return res(r, "connect");
}
int main(int argc, char **argv) {
    if (argc < 2) return 2;
    const char *c = argv[1], *a = argc > 2 ? argv[2] : "";
    if (!strcmp(c, "uid")) { printf("UID %u\n", (unsigned)getuid()); return 0; }
    if (!strcmp(c, "read")) { int fd = open(a, O_RDONLY); char b[1]; return res(fd < 0 ? -1 : (int)read(fd, b, 1), a); }
    if (!strcmp(c, "write")) return res(open(a, O_WRONLY | O_CREAT, 0600), a);
    if ((!strcmp(c, "tcp") || !strcmp(c, "udp")) && argc < 4) return 2;
    if (!strcmp(c, "tcp")) return net(SOCK_STREAM, a, atoi(argv[3]));
    if (!strcmp(c, "udp")) return net(SOCK_DGRAM, a, atoi(argv[3]));
    if (!strcmp(c, "unix")) {
        int s = socket(AF_UNIX, SOCK_SEQPACKET, 0);
        struct sockaddr_un u = { .sun_family = AF_UNIX };
        strncpy(u.sun_path, a, sizeof u.sun_path - 1);
        int r = s < 0 ? -1 : connect(s, (struct sockaddr *)&u, sizeof u);
        if (r < 0 && errno == EPROTOTYPE) { close(s); s = socket(AF_UNIX, SOCK_STREAM, 0); r = connect(s, (struct sockaddr *)&u, sizeof u); }
        return res(r, a);
    }
    if (!strcmp(c, "abstract")) {
        int s = socket(AF_UNIX, SOCK_STREAM, 0);
        struct sockaddr_un u = { .sun_family = AF_UNIX };
        strncpy(u.sun_path + 1, a, sizeof u.sun_path - 2);  // sun_path[0] = 0: the abstract namespace
        socklen_t len = (socklen_t)(offsetof(struct sockaddr_un, sun_path) + 1 + strnlen(a, sizeof u.sun_path - 2));
        return res(s < 0 ? -1 : connect(s, (struct sockaddr *)&u, len), a);
    }
    if (!strcmp(c, "ptrace")) return res((int)ptrace(PTRACE_ATTACH, atoi(a), 0, 0), "ptrace");
    // Signal 0: the same permission check as a real signal, harmless to the target (root is its control).
    if (!strcmp(c, "kill")) return res(kill(atoi(a), 0), "kill");
    if (!strcmp(c, "procs")) {
        DIR *d = opendir("/proc"); struct dirent *e; int n = 0; struct stat st;
        char p[300];
        while (d && (e = readdir(d))) {
            if (e->d_name[0] < '1' || e->d_name[0] > '9') continue;
            snprintf(p, sizeof p, "/proc/%s", e->d_name);
            if (stat(p, &st) == 0 && st.st_uid != getuid()) n++;
        }
        printf("PROCS %d\n", n); return 0;
    }
    if (!strcmp(c, "forks")) {
        int want = atoi(a), n = 0, err = 0; pid_t kids[4096];
        for (; n < want && n < 4096; n++) {
            pid_t k = fork();
            if (k == 0) { pause(); _exit(0); }
            if (k < 0) { err = errno; break; }
            kids[n] = k;
        }
        printf("FORKS %d %s\n", n, err ? strerrorname_np(err) : "none"); fflush(stdout);
        for (int i = 0; i < n; i++) kill(kids[i], SIGKILL);
        while (wait(NULL) > 0) {}
        return 0;
    }
    if (!strcmp(c, "alloc")) {
        long mib = atol(a);
        for (long i = 1; i <= mib; i++) {
            char *b = malloc(1 << 20);
            if (!b) { printf("ALLOC %ld ENOMEM\n", i - 1); return 0; }
            memset(b, 1, 1 << 20);
            if (i % 64 == 0 || i == mib) { printf("ALLOC %ld\n", i); fflush(stdout); }
        }
        return 0;
    }
    return 2;
}
