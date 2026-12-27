#define _GNU_SOURCE
// Host check of the browser jail's init (c/rsh_sys.c, rsh_jail_init): it reaps orphans, passes
// SIGTERM on, and ends with the program's status. A subreaper stands in for the PID namespace.
#include <assert.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <unistd.h>
#include <stdint.h>
#include <string.h>
#include <sys/stat.h>
void rsh_jail_init(void);
int32_t rsh_chown(const uint8_t *path, size_t path_len, uint32_t uid, uint32_t gid, uint32_t mode);

// rsh_chown changes a folder, and refuses a symbolic link without touching its target.
static void chown_never_follows_a_link(void) {
    char dir[] = "/tmp/jail_c_XXXXXX";
    assert(mkdtemp(dir));
    char target[64], link[64];
    snprintf(target, sizeof target, "%s/target", dir);
    snprintf(link, sizeof link, "%s/Uploads", dir);
    assert(mkdir(target, 0755) == 0 && symlink(target, link) == 0);
    struct stat st;
    assert(rsh_chown((const uint8_t *)link, strlen(link), getuid(), getgid(), 0700) != 0);
    assert(stat(target, &st) == 0 && (st.st_mode & 0777) == 0755);
    assert(rsh_chown((const uint8_t *)target, strlen(target), getuid(), getgid(), 0700) == 0);
    assert(stat(target, &st) == 0 && (st.st_mode & 0777) == 0700);
    unlink(link); rmdir(target); rmdir(dir);
}

// Forks a jail init; its program (the child that returns) runs `prog`. Gives the init's pid.
static pid_t jail(void (*prog)(void)) {
    pid_t p = fork();
    assert(p >= 0);
    if (p == 0) {
        prctl(PR_SET_CHILD_SUBREAPER, 1);
        rsh_jail_init();
        prog();
        _exit(99);
    }
    return p;
}

static int ended(pid_t p) {
    int st = 0;
    assert(waitpid(p, &st, 0) == p);
    return WIFEXITED(st) ? WEXITSTATUS(st) : 1000 + WTERMSIG(st);
}

// Leaves an orphan that ends at once (as a double-forked helper does), then checks it was reaped.
static void orphan_then_7(void) {
    int fd[2];
    assert(pipe(fd) == 0);
    if (fork() == 0) {
        pid_t g = fork();
        if (g == 0) _exit(0);
        write(fd[1], &g, sizeof g);
        _exit(0);
    }
    pid_t g = 0;
    assert(read(fd[0], &g, sizeof g) == sizeof g);
    for (int i = 0; i < 100; i++) {
        char path[64];
        snprintf(path, sizeof path, "/proc/%d", g);
        if (access(path, F_OK) != 0) _exit(7);  // gone: reaped, not a zombie
        usleep(10000);
    }
    _exit(8);
}

static void wait_forever(void) {
    for (;;) pause();
}

int main(void) {
    assert(ended(jail(orphan_then_7)) == 7);
    pid_t p = jail(wait_forever);
    usleep(100000);
    kill(p, SIGTERM);
    assert(ended(p) == 128 + SIGTERM);
    chown_never_follows_a_link();
    printf("jail_c: 3 checks passed\n");
    return 0;
}
