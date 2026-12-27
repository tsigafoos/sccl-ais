// Host test of rsh_sys.c's Unix SEQPACKET sockets: listen, connect, accept with the peer's uid
// and pid (SO_PEERCRED), one message per record, a too-long record refused, timeouts, wait_any.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <sys/wait.h>
#include <unistd.h>
int32_t rsh_run(const uint8_t *, size_t, const uint8_t *, size_t, const uint8_t *, size_t, uint32_t);
int32_t rsh_spawn(const uint8_t *, size_t, const uint8_t *, size_t);
int32_t rsh_cloexec(int32_t);
int32_t rsh_unix_listen(const uint8_t *, size_t, uint32_t);
int32_t rsh_unix_accept(int32_t, uint32_t, uint32_t *, size_t);
int32_t rsh_unix_connect(const uint8_t *, size_t);
int32_t rsh_msg_send(int32_t, const uint8_t *, size_t);
int32_t rsh_msg_recv(int32_t, uint8_t *, size_t, uint32_t);
int32_t rsh_wait_any(const int32_t *, size_t, uint32_t);
int32_t rsh_peer_cred(int32_t, uint32_t *, size_t);
int32_t rsh_spawn_fd(const uint8_t *, size_t, const uint8_t *, size_t, int32_t);
static int fails = 0;
#define OK(name, c) do { if (!(c)) { printf("FAIL %s\n", name); fails++; } } while (0)
int main(void) {
    char path[256];
    snprintf(path, sizeof path, "%s/seq-%d.sock", getenv("TMPDIR") ? getenv("TMPDIR") : "/tmp", getpid());
    int32_t l = rsh_unix_listen((const uint8_t *)path, strlen(path), 0600);
    OK("listen", l >= 0);
    uint32_t cred[2] = {0, 0};
    OK("accept times out", rsh_unix_accept(l, 50, cred, 2) == -110);
    int32_t c = rsh_unix_connect((const uint8_t *)path, strlen(path));
    OK("connect", c >= 0);
    int32_t a = rsh_unix_accept(l, 1000, cred, 2);
    OK("accept", a >= 0);
    OK("peer uid", cred[0] == (uint32_t)getuid());
    OK("peer pid", cred[1] == (uint32_t)getpid());
    uint32_t pc[2] = {7, 7};
    OK("peer_cred on an accepted fd", rsh_peer_cred(a, pc, 2) == 0 && pc[0] == (uint32_t)getuid());
    OK("send", rsh_msg_send(c, (const uint8_t *)"net-up\0", 7) == 7);
    OK("send 2", rsh_msg_send(c, (const uint8_t *)"x", 1) == 1);
    uint8_t buf[16];
    OK("one record", rsh_msg_recv(a, buf, sizeof buf, 1000) == 7 && memcmp(buf, "net-up\0", 7) == 0);
    OK("the next", rsh_msg_recv(a, buf, sizeof buf, 1000) == 1);
    OK("recv times out", rsh_msg_recv(a, buf, sizeof buf, 50) == -110);
    uint8_t big[64]; memset(big, 'a', sizeof big);
    rsh_msg_send(c, big, sizeof big);
    OK("too long refused", rsh_msg_recv(a, buf, sizeof buf, 1000) == -90);
    OK("listener non-blocking", fcntl(l, F_GETFL) & O_NONBLOCK);
    int32_t fds[2] = {l, a};
    OK("wait_any timeout", rsh_wait_any(fds, 2, 50) == -110);
    rsh_msg_send(c, (const uint8_t *)"y", 1);
    OK("wait_any index", rsh_wait_any(fds, 2, 1000) == 1);
    rsh_msg_recv(a, buf, sizeof buf, 1000);  // the "y" wait_any saw
    int32_t sp = rsh_spawn_fd((const uint8_t *)"/bin/sh\0-c\0printf hi >&3\0\0", 26, (const uint8_t *)"/dev/null", 9, c);
    OK("spawn_fd: the child writes on fd 3", sp > 0 && rsh_msg_recv(a, buf, sizeof buf, 2000) == 2 && memcmp(buf, "hi", 2) == 0);
    waitpid(sp, NULL, 0);  // the child's copy of c is closed too
    // No program inherits an fd it was not given (systemd's fd 3 is not close-on-exec):
    // fd 40 is open without O_CLOEXEC here; each spawn path's child must not see it.
    OK("dup to 40", dup2(c, 40) == 40);
    int st = -1;
    const char only012[] = "/bin/sh\0-c\0[ ! -e /proc/self/fd/40 ] && [ ! -e /proc/self/fd/3 ]\0\0";
    OK("rsh_run: no extra fds", rsh_run((const uint8_t *)only012, sizeof only012 - 1, (const uint8_t *)"", 0, (const uint8_t *)"", 0, 0) == 0);
    sp = rsh_spawn((const uint8_t *)only012, sizeof only012 - 1, (const uint8_t *)"/dev/null", 9);
    OK("rsh_spawn: no extra fds", sp > 0 && waitpid(sp, &st, 0) == sp && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    const char only3[] = "/bin/sh\0-c\0[ -e /proc/self/fd/3 ] && [ ! -e /proc/self/fd/4 ] && [ ! -e /proc/self/fd/40 ]\0\0";
    sp = rsh_spawn_fd((const uint8_t *)only3, sizeof only3 - 1, (const uint8_t *)"/dev/null", 9, 40);
    OK("rsh_spawn_fd: only fd 3 extra", sp > 0 && waitpid(sp, &st, 0) == sp && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    OK("cloexec", rsh_cloexec(40) == 0 && (fcntl(40, F_GETFD) & FD_CLOEXEC));
    close(40);
    close(c);
    OK("closed peer reads 0", rsh_msg_recv(a, buf, sizeof buf, 1000) == 0);
    OK("connect to nothing", rsh_unix_connect((const uint8_t *)"/nonexistent/x", 14) < 0);
    unlink(path);
    if (!fails) printf("seq_c: ok\n");
    return fails ? 1 : 0;
}
