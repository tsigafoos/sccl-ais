// Host check of the request channel's fd passing (c/rsh_sys.c): rsh_req_send, rsh_req_recv, rsh_req_take.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>
#include <fcntl.h>
int32_t rsh_req_send(int32_t fd, const uint8_t *msg, size_t len, int32_t out_fd);
int32_t rsh_req_recv(int32_t fd, uint8_t *buf, size_t len, int32_t *out, size_t out_len);
int32_t rsh_req_take(void);
int32_t rsh_req_spawn(const uint8_t *name, size_t len, int32_t out_fd, int32_t reply_fd);
#include <sys/wait.h>
int main(int argc, char **argv) {
    // rsh_req_spawn runs this binary again (no /bin/aisui here) as the request's process: it prints a lot
    // to a window that is gone, then answers on fd 3. It must get to the answer.
    if (argc == 3 && strcmp(argv[1], "--req") == 0) {
        char big[4096];
        memset(big, 'x', sizeof big);
        for (int i = 0; i < 64; i++) if (write(1, big, sizeof big) < 0) return 2;
        return write(3, "\0", 1) == 1 ? 0 : 3;
    }
    int ch[2], p[2];
    dup2(2, 3);  // keep fd 3 out of the way until the fd 3 checks
    assert(socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, ch) == 0);
    assert(pipe(p) == 0);
    uint8_t buf[16];
    int32_t out[2];
    assert(rsh_req_recv(ch[1], buf, sizeof buf, out, 2) == -11);  // nothing waits
    int reply = rsh_req_send(ch[0], (const uint8_t *)"u", 1, p[1]);
    assert(reply >= 0);
    assert(fcntl(reply, F_GETFD) & FD_CLOEXEC);
    int n = rsh_req_recv(ch[1], buf, sizeof buf, out, 2);
    assert(n == 1 && buf[0] == 'u');
    assert(out[0] >= 0 && out[1] >= 0);
    assert(fcntl(out[0], F_GETFD) & FD_CLOEXEC);
    assert(write(out[1], "hi", 2) == 2);
    char t[4] = {0};
    assert(read(p[0], t, 2) == 2 && strcmp(t, "hi") == 0);
    assert(write(out[0], "\0ok", 3) == 3);
    close(out[0]); close(out[1]);
    char r[8] = {0};
    assert(read(reply, r, sizeof r) == 3 && r[0] == 0 && r[1] == 'o');
    assert(read(reply, r, sizeof r) == 0);  // PID 1's side closed: the end
    // A message without descriptors: both -1.
    assert(send(ch[0], "p", 1, 0) == 1);
    n = rsh_req_recv(ch[1], buf, sizeof buf, out, 2);
    assert(n == 1 && out[0] == -1 && out[1] == -1);
    // An empty message is not the end: -74, its descriptors closed, and the channel still works.
    assert(send(ch[0], "", 0, 0) == 0);
    assert(rsh_req_recv(ch[1], buf, sizeof buf, out, 2) == -74);
    int before = rsh_req_send(ch[0], (const uint8_t *)"", 0, p[1]);
    assert(before >= 0);
    assert(rsh_req_recv(ch[1], buf, sizeof buf, out, 2) == -74 && out[0] == -1 && out[1] == -1);
    char z;
    assert(read(before, &z, 1) == 0);  // PID 1's copy of the reply socket was closed
    close(before);
    reply = rsh_req_send(ch[0], (const uint8_t *)"d", 1, p[1]);
    assert(rsh_req_recv(ch[1], buf, sizeof buf, out, 2) == 1 && buf[0] == 'd');
    close(out[0]); close(out[1]); close(reply);
    // fd 3: taken only when it is a seqpacket socket.
    close(3);
    assert(rsh_req_take() == -1);
    assert(dup2(p[0], 3) == 3);
    assert(rsh_req_take() == -1);  // a pipe
    assert(dup2(ch[0], 3) == 3);
    int k = rsh_req_take();
    assert(k >= 10 && (fcntl(k, F_GETFD) & FD_CLOEXEC) && fcntl(3, F_GETFD) == -1);
    // The channel ends: 0.
    close(ch[0]); close(k);
    assert(rsh_req_recv(ch[1], buf, sizeof buf, out, 2) == 0);
    // The relay: the window (a pipe here) is closed before the request prints; it still finishes.
    int w[2], rp[2];
    assert(pipe(w) == 0 && socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, rp) == 0);
    close(w[0]);
    int pid = rsh_req_spawn((const uint8_t *)"net-up", 6, w[1], rp[1]);
    assert(pid > 0);
    close(w[1]); close(rp[1]);
    char a[4] = {1};
    assert(read(rp[0], a, sizeof a) == 1 && a[0] == 0);
    int st = 0;
    assert(waitpid(pid, &st, 0) == pid && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    puts("req channel C checks: ok");
    return 0;
}
