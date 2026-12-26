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
int main(void) {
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
    puts("req channel C checks: ok");
    return 0;
}
