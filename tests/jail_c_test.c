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
void rsh_jail_init(void);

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
    printf("jail_c: 2 checks passed\n");
    return 0;
}
