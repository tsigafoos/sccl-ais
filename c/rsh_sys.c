// rsh_sys.c: the trusted edge of the Rattle shell.
//
// Rattle's logic models one process running one program, so fork, execve and
// wait4 are left out of it on purpose (logic/linux/calls/src/Calls.antt,
// `left_out`), and std has no `Command`. This file does those calls, plus the
// PID 1 chores (mounts, controlling terminal, reaping, power off).
// Rattle takes the declarations in ../src/sys.rt as axioms. Nothing proves this C.
//
// Raw system calls only: no libc headers or functions, so it links the same
// whichever libc Rattle's toolchain ships (LLVM libc today).
//
// Rules from rattle/compiler/backend/abi/ffi/README.md that this follows:
//  - a forked child never returns to Rattle code;
//  - the child resets signal dispositions and the mask before execve, since
//    the Rattle runtime ignores SIGPIPE.

#include <stddef.h>
#include <stdint.h>

// ---- raw system calls (x86-64 Linux) ---------------------------------------

#define SYS_read 0
#define SYS_write 1
#define SYS_close 3
#define SYS_rt_sigaction 13
#define SYS_rt_sigprocmask 14
#define SYS_ioctl 16
#define SYS_dup 32
#define SYS_dup2 33
#define SYS_fork 57
#define SYS_execve 59
#define SYS_exit_group 231
#define SYS_wait4 61
#define SYS_kill 62
#define SYS_setsid 112
#define SYS_sync 162
#define SYS_mount 165
#define SYS_reboot 169
#define SYS_getpid 39
#define SYS_openat 257
#define SYS_mkdirat 258
#define SYS_pipe2 293
#define SYS_finit_module 313
#define SYS_statfs 137
#define SYS_clock_settime 227

static long sc6(long n, long a, long b, long c, long d, long e, long f) {
    long ret;
    register long r10 __asm__("r10") = d;
    register long r8 __asm__("r8") = e;
    register long r9 __asm__("r9") = f;
    __asm__ volatile("syscall"
                     : "=a"(ret)
                     : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9)
                     : "rcx", "r11", "memory");
    return ret;
}
#define sc0(n) sc6((n), 0, 0, 0, 0, 0, 0)
#define sc1(n, a) sc6((n), (long)(a), 0, 0, 0, 0, 0)
#define sc2(n, a, b) sc6((n), (long)(a), (long)(b), 0, 0, 0, 0)
#define sc3(n, a, b, c) sc6((n), (long)(a), (long)(b), (long)(c), 0, 0, 0)
#define sc4(n, a, b, c, d) sc6((n), (long)(a), (long)(b), (long)(c), (long)(d), 0, 0)
#define sc5(n, a, b, c, d, e) sc6((n), (long)(a), (long)(b), (long)(c), (long)(d), (long)(e), 0)

#define AT_FDCWD (-100)
#define O_RDONLY 0
#define O_WRONLY 01
#define O_RDWR 02
#define O_CREAT 0100
#define O_TRUNC 01000
#define O_APPEND 02000
#define O_CLOEXEC 02000000
#define O_NOFOLLOW 0400000 // x86-64
#define ENOENT 2
#define EINTR 4
#define EACCES 13
#define ENOTDIR 20
#define WNOHANG 1
#define TIOCSCTTY 0x540E

static size_t len_of(const char *s) {
    size_t n = 0;
    while (s[n]) n++;
    return n;
}

static void say(const char *s) { sc3(SYS_write, 2, s, len_of(s)); }

static __attribute__((noreturn)) void die(int code) {
    for (;;) sc1(SYS_exit_group, code);
}

// ---- running a pipeline ----------------------------------------------------

#define MAX_STAGES 16
#define MAX_ARGS 64
#define PATH_MAX_LEN 512

static const char *const ENVP[] = {"PATH=/bin:/sbin:/usr/bin:/usr/sbin", "HOME=/root",
                                   "TERM=linux",
                                   // No udev under rsh: device-mapper (cryptsetup) makes its own /dev nodes.
                                   "DM_DISABLE_UDEV=1", 0};
static const char *const SEARCH[] = {"/bin/", "/sbin/", "/usr/bin/", "/usr/sbin/", 0};

// In the child: put signals back the way a new program expects them.
static void reset_signals(void) {
    struct {
        void *handler;
        unsigned long flags;
        void *restorer;
        unsigned long mask;
    } dfl = {0, 0, 0, 0};
    for (int sig = 1; sig < 65; sig++) {
        if (sig == 9 || sig == 19) continue;  // SIGKILL, SIGSTOP can't change
        sc4(SYS_rt_sigaction, sig, &dfl, 0, 8);
    }
    unsigned long none = 0;
    sc4(SYS_rt_sigprocmask, 2 /* SIG_SETMASK */, &none, 0, 8);
}

// In the child: try argv[0] as given, or along SEARCH. Never returns.
static __attribute__((noreturn)) void exec_stage(char **argv) {
    const char *name = argv[0];
    int has_slash = 0;
    for (const char *p = name; *p; p++)
        if (*p == '/') has_slash = 1;

    long err = -ENOENT;
    if (has_slash) {
        err = sc3(SYS_execve, name, argv, ENVP);
    } else {
        char path[PATH_MAX_LEN];
        size_t nlen = len_of(name);
        for (int i = 0; SEARCH[i]; i++) {
            size_t plen = len_of(SEARCH[i]);
            if (plen + nlen + 1 > sizeof path) break;
            for (size_t k = 0; k < plen; k++) path[k] = SEARCH[i][k];
            for (size_t k = 0; k <= nlen; k++) path[plen + k] = name[k];
            long e = sc3(SYS_execve, path, argv, ENVP);
            if (e != -ENOENT && e != -ENOTDIR) {
                err = e;
                break;
            }
        }
    }
    say("rsh: ");
    say(name);
    say(err == -ENOENT ? ": command not found\n"
        : err == -EACCES ? ": permission denied\n"
                         : ": cannot run\n");
    die(err == -ENOENT ? 127 : 126);
}

// Copies a Rattle slice into a NUL-terminated path. 0 if empty or too long.
static int to_path(char *dst, const uint8_t *src, size_t len) {
    if (len == 0 || len >= PATH_MAX_LEN) return 0;
    for (size_t i = 0; i < len; i++) dst[i] = (char)src[i];
    dst[len] = 0;
    return 1;
}

// words: each word ends with a NUL, and each stage ends with one more NUL.
//   "ls\0-l\0\0wc\0\0" is `ls -l | wc`.
// input / output: a file for the first stage's stdin / last stage's stdout,
// or empty for the terminal. append: nonzero for `>>`.
// Returns the last stage's exit status, 128+signal if it was killed,
// or -1 if the line was malformed or a pipe/fork failed.
// The most bytes a program rsh_run starts may write to one file (RLIMIT_FSIZE in the child; past it
// the write fails and SIGXFSZ stops it), or 0 for no limit. Set by rsh_child_fsize.
static uint64_t child_fsize = 0;

#define SYS_setrlimit 160
#define RLIMIT_FSIZE 1

// Sets child_fsize: the station's Terminal caps what a program can write into its capture file.
void rsh_child_fsize(uint64_t bytes) { child_fsize = bytes; }

int32_t rsh_run(const uint8_t *words, size_t words_len, const uint8_t *input, size_t input_len,
                const uint8_t *output, size_t output_len, uint32_t append) {
    if (words_len == 0 || words[words_len - 1] != 0) return -1;

    // The words live in Rattle's buffer. Children get their own copy at fork,
    // and the parent doesn't keep pointers after returning.
    char *argv[MAX_STAGES][MAX_ARGS + 1];
    int stages = 0, argc = 0;
    size_t i = 0;
    while (i < words_len) {
        if (words[i] == 0) {  // end of stage
            if (argc == 0) return -1;
            argv[stages][argc] = 0;
            stages++;
            argc = 0;
            i++;
            continue;
        }
        if (stages >= MAX_STAGES || argc >= MAX_ARGS) return -1;
        argv[stages][argc++] = (char *)&words[i];
        while (i < words_len && words[i] != 0) i++;
        i++;  // skip the word's NUL
    }
    if (argc != 0 || stages == 0) return -1;

    char in_path[PATH_MAX_LEN], out_path[PATH_MAX_LEN];
    int has_in = to_path(in_path, input, input_len);
    int has_out = to_path(out_path, output, output_len);
    if ((input_len && !has_in) || (output_len && !has_out)) return -1;

    long pids[MAX_STAGES];
    int started = 0;
    long prev_read = -1;
    for (int s = 0; s < stages; s++) {
        int fds[2] = {-1, -1};
        if (s + 1 < stages && sc2(SYS_pipe2, fds, O_CLOEXEC) < 0) break;
        long pid = sc0(SYS_fork);
        if (pid == 0) {
            reset_signals();
            if (child_fsize) {
                uint64_t lim[2] = {child_fsize, child_fsize};
                sc2(SYS_setrlimit, RLIMIT_FSIZE, lim);
            }
            if (prev_read >= 0) sc2(SYS_dup2, prev_read, 0);
            else if (has_in) {
                long fd = sc4(SYS_openat, AT_FDCWD, in_path, O_RDONLY | O_CLOEXEC, 0);
                if (fd < 0) { say("rsh: can't open input\n"); die(1); }
                sc2(SYS_dup2, fd, 0);
            }
            if (s + 1 < stages) sc2(SYS_dup2, fds[1], 1);
            else if (has_out) {
                long flags = O_WRONLY | O_CREAT | O_CLOEXEC | ((append & 1) ? O_APPEND : O_TRUNC);
                long fd = sc4(SYS_openat, AT_FDCWD, out_path, flags, 0644);
                if (fd < 0) { say("rsh: can't open output\n"); die(1); }
                sc2(SYS_dup2, fd, 1);
                if (append & 2) sc2(SYS_dup2, fd, 2);  // bit 2: stderr goes there too
            }
            // dup2 clears O_CLOEXEC on 0 and 1; every other pipe end closes at exec.
            exec_stage(argv[s]);
        }
        if (prev_read >= 0) sc1(SYS_close, prev_read);
        if (s + 1 < stages) sc1(SYS_close, fds[1]);
        prev_read = fds[0];
        if (pid < 0) {
            if (prev_read >= 0) sc1(SYS_close, prev_read);
            break;
        }
        pids[started++] = pid;
    }
    if (prev_read >= 0 && started < stages) sc1(SYS_close, prev_read);

    int last = -1;
    for (int s = 0; s < started; s++) {
        int status = 0;
        long r;
        do r = sc4(SYS_wait4, pids[s], &status, 0, 0);
        while (r == -EINTR);
        if (r < 0) continue;
        if ((status & 0x7f) == 0) last = (status >> 8) & 0xff;  // exited
        else last = 128 + (status & 0x7f);                     // killed by a signal
    }
    return started == stages ? last : -1;
}

// ---- PID 1 chores ----------------------------------------------------------

// Loads the kernel modules that a USB image ships, in the order that
// /lib/rsh-modules/order lists them (one path per line, dependencies first).
// Ubuntu builds the USB 3 controller (xhci-pci) and USB keyboards (usbhid) as
// modules, so without these a USB keyboard does nothing. Missing files are skipped.
// MODULE_INIT_COMPRESSED_FILE (4) lets the kernel unpack .ko.zst itself
// (needs CONFIG_MODULE_DECOMPRESS, which Ubuntu has).
static void load_modules(void) {
    static char list[4096];
    long fd = sc4(SYS_openat, AT_FDCWD, "/lib/rsh-modules/order", O_RDONLY | O_CLOEXEC, 0);
    if (fd < 0) return;
    long n = sc3(SYS_read, fd, list, sizeof list - 1);
    sc1(SYS_close, fd);
    if (n <= 0) return;
    list[n] = 0;
    char *line = list;
    while (*line) {
        char *end = line;
        while (*end && *end != '\n') end++;
        char more = *end;
        *end = 0;
        if (*line) {
            long m = sc4(SYS_openat, AT_FDCWD, line, O_RDONLY | O_CLOEXEC, 0);
            if (m >= 0) {
                long r = sc3(SYS_finit_module, m, "", 4);
                if (r < 0 && r != -17 /* EEXIST: built in or loaded */) {
                    say("rsh: couldn't load ");
                    say(line);
                    say("\n");
                }
                sc1(SYS_close, m);
            }
        }
        if (!more) break;
        line = end + 1;
    }
}

// Mounts /proc, /sys, /dev and makes the console our controlling terminal, so
// Ctrl-C reaches foreground children. Kernel shields PID 1 from signals it
// doesn't handle, so the shell itself survives Ctrl-C.
// Returns 1 if we are PID 1 and did the work, 0 otherwise.
int32_t rsh_init(void) {
    if (sc0(SYS_getpid) != 1) return 0;
    sc3(SYS_mkdirat, AT_FDCWD, "/proc", 0555);
    sc3(SYS_mkdirat, AT_FDCWD, "/sys", 0555);
    sc3(SYS_mkdirat, AT_FDCWD, "/dev", 0755);
    sc3(SYS_mkdirat, AT_FDCWD, "/tmp", 01777);
    sc5(SYS_mount, "proc", "/proc", "proc", 0, 0);
    sc5(SYS_mount, "sysfs", "/sys", "sysfs", 0, 0);
    sc5(SYS_mount, "devtmpfs", "/dev", "devtmpfs", 0, 0);
    sc5(SYS_mount, "tmpfs", "/tmp", "tmpfs", 0, 0);
    load_modules();

    // The kernel gave us /dev/console as 0, 1, 2 from the initramfs. Reopen it
    // from devtmpfs and take it as our terminal.
    sc0(SYS_setsid);
    long fd = sc4(SYS_openat, AT_FDCWD, "/dev/console", O_RDWR, 0);
    if (fd >= 0) {
        sc2(SYS_dup2, fd, 0);
        sc2(SYS_dup2, fd, 1);
        sc2(SYS_dup2, fd, 2);
        if (fd > 2) sc1(SYS_close, fd);
    }
    sc3(SYS_ioctl, 0, TIOCSCTTY, 1);
    return 1;
}

// The terminal's width in characters, or 0 if stdout isn't a terminal.
int32_t rsh_columns(void) {
    struct { unsigned short rows, cols, xpixel, ypixel; } size = {0, 0, 0, 0};
    if (sc3(SYS_ioctl, 1, 0x5413 /* TIOCGWINSZ */, &size) < 0) return 0;
    return size.cols;
}

// Disk size and free space of the file system holding `path`.
// out[0] = total bytes, out[1] = bytes free to a normal user. Gives 0, or -errno.
int32_t rsh_disk(const uint8_t *path, size_t path_len, uint64_t *out, size_t out_len) {
    char p[PATH_MAX_LEN];
    if (out_len < 2 || !to_path(p, path, path_len)) return -22;  // EINVAL
    unsigned long st[15] = {0};  // struct statfs: 120 bytes on x86-64
    long r = sc2(SYS_statfs, p, st);
    if (r < 0) return (int32_t)r;
    // st[1] = f_bsize, st[2] = f_blocks, st[4] = f_bavail
    out[0] = (uint64_t)st[2] * st[1];
    out[1] = (uint64_t)st[4] * st[1];
    return 0;
}

// The console paste child still running (rsh_console_paste), or 0. Cleared when it is collected,
// so rsh_paste_end never signals a pid that was reused.
static long paste_pid = 0;

// Collects orphans that the kernel handed to PID 1.
void rsh_reap(void) {
    int status;
    long p;
    while ((p = sc4(SYS_wait4, -1, &status, WNOHANG, 0)) > 0) {
        if (p == paste_pid) paste_pid = 0;
    }
}

// Flushes disks and powers the machine off. Only works as PID 1 (or root).
__attribute__((noreturn)) void rsh_poweroff(uint32_t reboot) {
    sc0(SYS_sync);
    sc4(SYS_reboot, 0xfee1dead, 672274793, reboot ? 0x01234567 : 0x4321fedc, 0);
    say("rsh: power off failed\n");
    die(1);
}

// ---- AIS: vault mount, echo switch, hostname --------------------------------

#define SYS_sethostname 170
#define MS_NOATIME 1024
#define TCGETS 0x5401
#define TCSETS 0x5402
#define TCSETSF 0x5404
#define ECHO_FLAG 0000010
#define ICANON_FLAG 0000002
#define ISIG_FLAG 0000001
#define IXON_FLAG 0002000 // in c_iflag

// Mounts `source` at `target` as `fstype`, noatime. Gives 0, or -errno.
int32_t rsh_mount(const uint8_t *source, size_t source_len, const uint8_t *target, size_t target_len,
                  const uint8_t *fstype, size_t fstype_len) {
    char s[PATH_MAX_LEN], t[PATH_MAX_LEN], f[PATH_MAX_LEN];
    if (!to_path(s, source, source_len) || !to_path(t, target, target_len) ||
        !to_path(f, fstype, fstype_len))
        return -22;  // EINVAL
    return (int32_t)sc5(SYS_mount, s, t, f, MS_NOATIME, 0);
}

#define SYS_umount2 166
#define BLKRRPART 0x125F

// Unmounts `target`. Gives 0, or -errno.
int32_t rsh_umount(const uint8_t *target, size_t target_len) {
    char t[PATH_MAX_LEN];
    if (!to_path(t, target, target_len)) return -22;
    return (int32_t)sc2(SYS_umount2, t, 0);
}

// Asks the kernel to re-read the partition table of the disk `dev` (after growing a
// partition). Gives 0, or -errno (-16 EBUSY if a partition of it is still in use).
int32_t rsh_rereadpt(const uint8_t *dev, size_t dev_len) {
    char d[PATH_MAX_LEN];
    if (!to_path(d, dev, dev_len)) return -22;
    long fd = sc4(SYS_openat, -100 /* AT_FDCWD */, d, 0 /* O_RDONLY */, 0);
    if (fd < 0) return (int32_t)fd;
    long r = sc3(SYS_ioctl, fd, BLKRRPART, 0);
    sc1(SYS_close, fd);
    return (int32_t)r;
}

// Turns terminal echo on stdin on (1) or off (0). Gives 0, or -errno.
// The console's stdin while rsh_stdin_null has put /dev/null on fd 0 (else -1).
static long saved_in = -1;

// The fd whose terminal settings rsh_echo and rsh_raw change: the console, even while stdin is /dev/null.
static long tty_in(void) { return saved_in >= 0 ? saved_in : 0; }

int32_t rsh_echo(uint32_t on) {
    // struct termios (kernel): c_iflag, c_oflag, c_cflag, c_lflag (u32 each), c_line, c_cc[19].
    uint32_t t[15] = {0};
    long r = sc3(SYS_ioctl, tty_in(), TCGETS, t);
    if (r < 0) return (int32_t)r;
    if (on) t[3] |= ECHO_FLAG; else t[3] &= ~(uint32_t)ECHO_FLAG;
    return (int32_t)sc3(SYS_ioctl, tty_in(), TCSETS, t);
}

// Raw (on=1) or line (on=0) input on stdin, for rsh's line editor: ICANON, ECHO, ISIG and IXON off, one
// byte per read. ISIG off makes Ctrl-C/Z/\ arrive as bytes: as PID 1 rsh never gets an unhandled
// SIGINT, so with ISIG on the tty ate ^C. on=0 turns ISIG back on, so Ctrl-C interrupts commands.
// IXON off too, so ^S and ^Q reach the editor; on=0 turns it back on.
// on=2 is raw too, after dropping unread input (TCSETSF): keys typed while the station's Terminal
// ran a program must not reach the station as commands.
// Gives 0, or -errno (e.g. -25 ENOTTY when stdin is not a terminal).
int32_t rsh_raw(uint32_t on) {
    uint32_t t[15] = {0};
    long r = sc3(SYS_ioctl, tty_in(), TCGETS, t);
    if (r < 0) return (int32_t)r;
    uint8_t *cc = (uint8_t *)t + 17; // c_cc follows the four flags and c_line
    if (on) {
        t[3] &= ~(uint32_t)(ECHO_FLAG | ICANON_FLAG | ISIG_FLAG);
        t[0] &= ~(uint32_t)IXON_FLAG;
        cc[6] = 1; // VMIN
        cc[5] = 0; // VTIME
    } else {
        t[3] |= ECHO_FLAG | ICANON_FLAG | ISIG_FLAG;
        t[0] |= IXON_FLAG;
    }
    return (int32_t)sc3(SYS_ioctl, tty_in(), on == 2 ? TCSETSF : TCSETS, t);
}

// Sets the machine's hostname. Gives 0, or -errno.
int32_t rsh_sethostname(const uint8_t *name, size_t name_len) {
    if (name_len == 0 || name_len > 64) return -22;
    return (int32_t)sc2(SYS_sethostname, name, name_len);
}

// ---- AIS: network (interfaces, IPv4 address and route, UDP) -----------------
//
// The protocols themselves (DHCP, DNS) are Rattle code in src/dhcp.rt and src/dns.rt.
// This is only what Rattle can't do: sockets and interface ioctls. IPv4 addresses
// travel as 4 bytes in network order (a.b.c.d as [a, b, c, d]).

#define SYS_poll 7
#define SYS_socket 41
#define SYS_connect 42
#define SYS_sendto 44
#define SYS_recvfrom 45
#define SYS_bind 49
#define SYS_setsockopt 54
#define SYS_getsockopt 55
#define SYS_fcntl 72
#define F_DUPFD_CLOEXEC 1030
#define AF_INET 2
#define SOCK_DGRAM 2
#define SOCK_CLOEXEC 02000000
#define SOL_SOCKET 1
#define SO_REUSEADDR 2
#define SO_BROADCAST 6
#define SO_BINDTODEVICE 25
#define SO_SNDTIMEO 21
#define SIOCADDRT 0x890B
#define SIOCDELRT 0x890C
#define SIOCGIFFLAGS 0x8913
#define SIOCSIFFLAGS 0x8914
#define SIOCGIFADDR 0x8915
#define SIOCSIFADDR 0x8916
#define SIOCGIFNETMASK 0x891b
#define SIOCSIFNETMASK 0x891c
#define SIOCGIFHWADDR 0x8927
#define IFF_UP 0x1
#define IFF_RUNNING 0x40
#define RTF_UP 0x1
#define RTF_GATEWAY 0x2

struct in4 {  // struct sockaddr_in
    uint16_t family;
    uint16_t port;  // network order
    uint8_t addr[4];
    uint8_t zero[8];
};

struct ifr {  // struct ifreq
    char name[16];
    union {
        struct in4 addr;
        struct { uint16_t family; uint8_t data[14]; } hw;
        int16_t flags;
        uint8_t pad[24];
    } u;
};

struct rt {  // struct rtentry
    unsigned long pad1;
    struct in4 dst, gateway, genmask;
    uint16_t flags;
    int16_t pad2;
    unsigned long pad3;
    void *pad4;
    int16_t metric;
    char *dev;
    unsigned long mtu, window;
    uint16_t irtt;
};

static void zero(void *p, size_t n) {
    uint8_t *b = p;
    while (n--) *b++ = 0;
}

static int set_name(struct ifr *r, const uint8_t *name, size_t len) {
    zero(r, sizeof *r);
    if (len == 0 || len > 15) return 0;
    for (size_t i = 0; i < len; i++) r->name[i] = (char)name[i];
    return 1;
}

static long ctl_socket(void) { return sc3(SYS_socket, AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0); }

static long ifr_call(unsigned long req, struct ifr *r) {
    long s = ctl_socket();
    if (s < 0) return s;
    long ret = sc3(SYS_ioctl, s, req, r);
    sc1(SYS_close, s);
    return ret;
}

// Interface state into out[0..18]: flags (u16, little end), MAC (6), IPv4 (4), netmask (4),
// then 2 spare. A missing address leaves zeros. Gives 0, or -errno (no such interface).
int32_t rsh_if_info(const uint8_t *name, size_t name_len, uint8_t *out, size_t out_len) {
    struct ifr r;
    if (out_len < 18 || !set_name(&r, name, name_len)) return -22;
    zero(out, out_len);
    long ret = ifr_call(SIOCGIFFLAGS, &r);
    if (ret < 0) return (int32_t)ret;
    out[0] = (uint8_t)(r.u.flags & 0xff);
    out[1] = (uint8_t)((r.u.flags >> 8) & 0xff);
    set_name(&r, name, name_len);
    if (ifr_call(SIOCGIFHWADDR, &r) == 0)
        for (int i = 0; i < 6; i++) out[2 + i] = r.u.hw.data[i];
    set_name(&r, name, name_len);
    if (ifr_call(SIOCGIFADDR, &r) == 0)
        for (int i = 0; i < 4; i++) out[8 + i] = r.u.addr.addr[i];
    set_name(&r, name, name_len);
    if (ifr_call(SIOCGIFNETMASK, &r) == 0)
        for (int i = 0; i < 4; i++) out[12 + i] = r.u.addr.addr[i];
    return 0;
}

// Brings an interface up (1) or down (0). Gives 0, or -errno.
int32_t rsh_if_up(const uint8_t *name, size_t name_len, uint32_t up) {
    struct ifr r;
    if (!set_name(&r, name, name_len)) return -22;
    long ret = ifr_call(SIOCGIFFLAGS, &r);
    if (ret < 0) return (int32_t)ret;
    if (up) r.u.flags |= IFF_UP; else r.u.flags &= ~IFF_UP;
    return (int32_t)ifr_call(SIOCSIFFLAGS, &r);
}

// Sets an interface's IPv4 address and netmask (4 bytes each). Gives 0, or -errno.
int32_t rsh_if_addr(const uint8_t *name, size_t name_len, const uint8_t *ip, size_t ip_len,
                    const uint8_t *mask, size_t mask_len) {
    struct ifr r;
    if (ip_len != 4 || mask_len != 4 || !set_name(&r, name, name_len)) return -22;
    r.u.addr.family = AF_INET;
    for (int i = 0; i < 4; i++) r.u.addr.addr[i] = ip[i];
    long ret = ifr_call(SIOCSIFADDR, &r);
    if (ret < 0) return (int32_t)ret;
    set_name(&r, name, name_len);
    r.u.addr.family = AF_INET;
    for (int i = 0; i < 4; i++) r.u.addr.addr[i] = mask[i];
    return (int32_t)ifr_call(SIOCSIFNETMASK, &r);
}

// Replaces the default route with one via `gw` (4 bytes) on interface `name`. Gives 0, or -errno.
int32_t rsh_route_default(const uint8_t *name, size_t name_len, const uint8_t *gw, size_t gw_len) {
    char dev[16];
    if (gw_len != 4 || name_len == 0 || name_len > 15) return -22;
    for (size_t i = 0; i < name_len; i++) dev[i] = (char)name[i];
    dev[name_len] = 0;
    struct rt r;
    zero(&r, sizeof r);
    r.dst.family = r.gateway.family = r.genmask.family = AF_INET;
    long s = ctl_socket();
    if (s < 0) return (int32_t)s;
    while (sc3(SYS_ioctl, s, SIOCDELRT, &r) == 0) {}  // drop any old default routes
    for (int i = 0; i < 4; i++) r.gateway.addr[i] = gw[i];
    r.flags = RTF_UP | RTF_GATEWAY;
    r.dev = dev;
    long ret = sc3(SYS_ioctl, s, SIOCADDRT, &r);
    sc1(SYS_close, s);
    return (int32_t)ret;
}

// Opens a UDP socket bound to local `port` (0 = any), able to broadcast, tied to interface
// `name` if it isn't empty (so DHCP works before the interface has an address).
// Gives the socket, or -errno.
int32_t rsh_udp_open(const uint8_t *name, size_t name_len, uint32_t port) {
    long s = ctl_socket();
    if (s < 0) return (int32_t)s;
    int one = 1;
    sc5(SYS_setsockopt, s, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    sc5(SYS_setsockopt, s, SOL_SOCKET, SO_BROADCAST, &one, sizeof one);
    if (name_len) {
        char dev[16];
        if (name_len > 15) { sc1(SYS_close, s); return -22; }
        for (size_t i = 0; i < name_len; i++) dev[i] = (char)name[i];
        dev[name_len] = 0;
        long r = sc5(SYS_setsockopt, s, SOL_SOCKET, SO_BINDTODEVICE, dev, name_len + 1);
        if (r < 0) { sc1(SYS_close, s); return (int32_t)r; }
    }
    struct in4 a;
    zero(&a, sizeof a);
    a.family = AF_INET;
    a.port = (uint16_t)(((port & 0xff) << 8) | ((port >> 8) & 0xff));
    long r = sc3(SYS_bind, s, &a, sizeof a);
    if (r < 0) { sc1(SYS_close, s); return (int32_t)r; }
    return (int32_t)s;
}

// Sends `data` to ip:port (ip = 4 bytes). Gives the bytes sent, or -errno.
int32_t rsh_udp_send(int32_t fd, const uint8_t *ip, size_t ip_len, uint32_t port,
                     const uint8_t *data, size_t data_len) {
    if (ip_len != 4) return -22;
    struct in4 a;
    zero(&a, sizeof a);
    a.family = AF_INET;
    a.port = (uint16_t)(((port & 0xff) << 8) | ((port >> 8) & 0xff));
    for (int i = 0; i < 4; i++) a.addr[i] = ip[i];
    return (int32_t)sc6(SYS_sendto, fd, (long)data, (long)data_len, 0, (long)&a, sizeof a);
}

// Waits up to `ms` for one datagram into `buf`; its sender's IPv4 goes to from[0..4].
// Gives its length, 0 on timeout, or -errno.
int32_t rsh_udp_recv(int32_t fd, uint8_t *buf, size_t buf_len, uint8_t *from, size_t from_len,
                     uint32_t ms) {
    struct { int32_t fd; int16_t events, revents; } p = {fd, 1 /* POLLIN */, 0};
    long n = sc3(SYS_poll, &p, 1, (long)ms);
    if (n <= 0) return (int32_t)n;
    struct in4 a;
    zero(&a, sizeof a);
    uint32_t alen = sizeof a;
    long got = sc6(SYS_recvfrom, fd, (long)buf, (long)buf_len, 0, (long)&a, (long)&alen);
    if (got >= 0 && from_len >= 4)
        for (int i = 0; i < 4; i++) from[i] = a.addr[i];
    return (int32_t)got;
}

// Closes a socket or file descriptor.
void rsh_close(int32_t fd) { sc1(SYS_close, fd); }

// Starts one program in the background (a daemon such as tailscaled) and does not wait.
// `words`: as for rsh_run, one stage. Its stdin is /dev/null; stdout and stderr go to
// `log` (appended). It gets its own session, so it outlives the command that started it;
// PID 1's reaper collects it if it exits. Gives its pid, or -errno / -1.
int32_t rsh_spawn(const uint8_t *words, size_t words_len, const uint8_t *log, size_t log_len) {
    if (words_len < 2 || words[words_len - 1] != 0 || words[words_len - 2] != 0) return -1;
    char *argv[MAX_ARGS + 1];
    int argc = 0;
    size_t i = 0;
    while (i < words_len && words[i] != 0) {
        if (argc >= MAX_ARGS) return -1;
        argv[argc++] = (char *)&words[i];
        while (i < words_len && words[i] != 0) i++;
        i++;
    }
    if (argc == 0 || i != words_len - 1) return -1;  // exactly one stage
    argv[argc] = 0;
    char log_path[PATH_MAX_LEN];
    if (!to_path(log_path, log, log_len)) return -22;
    long pid = sc0(SYS_fork);
    if (pid != 0) return (int32_t)pid;
    reset_signals();
    sc0(SYS_setsid);
    long null = sc4(SYS_openat, AT_FDCWD, "/dev/null", O_RDONLY | O_CLOEXEC, 0);
    if (null >= 0) sc2(SYS_dup2, null, 0);
    long fd = sc4(SYS_openat, AT_FDCWD, log_path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
    if (fd >= 0) {
        sc2(SYS_dup2, fd, 1);
        sc2(SYS_dup2, fd, 2);
    }
    exec_stage(argv);
}

// ---- capture (AIS: `ais ask` sends an action's output to the model) ----------

static long saved_out = -1, saved_err = -1;

// Sends this process's stdout and stderr (and so any program it starts) to `path`
// (created 0600, truncated; a symlink there is refused) until rsh_uncapture. Returns 0, or -errno.
int32_t rsh_capture(const uint8_t *path, size_t path_len) {
    char p[PATH_MAX_LEN];
    if (!to_path(p, path, path_len) || saved_out >= 0) return -22;
    long fd = sc4(SYS_openat, AT_FDCWD, p, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (fd < 0) return (int32_t)fd;
    saved_out = sc3(SYS_fcntl, 1, F_DUPFD_CLOEXEC, 3);
    saved_err = sc3(SYS_fcntl, 2, F_DUPFD_CLOEXEC, 3);
    if (saved_out < 0 || saved_err < 0) {
        long e = saved_out < 0 ? saved_out : saved_err;
        if (saved_out >= 0) sc1(SYS_close, saved_out);
        if (saved_err >= 0) sc1(SYS_close, saved_err);
        saved_out = saved_err = -1;
        sc1(SYS_close, fd);
        return (int32_t)e;
    }
    sc2(SYS_dup2, fd, 1);
    sc2(SYS_dup2, fd, 2);
    sc1(SYS_close, fd);
    return 0;
}

// Puts stdout and stderr back.
void rsh_uncapture(void) {
    if (saved_out < 0) return;
    sc2(SYS_dup2, saved_out, 1);
    sc2(SYS_dup2, saved_err, 2);
    sc1(SYS_close, saved_out);
    sc1(SYS_close, saved_err);
    saved_out = saved_err = -1;
}

// on=1: stdin becomes /dev/null (the station's Terminal: nothing it runs may read the console's
// keys); on=0 puts the saved stdin back. Returns 0, or -errno (and stdin is as it was).
int32_t rsh_stdin_null(uint32_t on) {
    if (!on) {
        if (saved_in < 0) return 0;
        sc2(SYS_dup2, saved_in, 0);
        sc1(SYS_close, saved_in);
        saved_in = -1;
        return 0;
    }
    if (saved_in >= 0) return -22;
    long fd = sc4(SYS_openat, AT_FDCWD, "/dev/null", O_RDONLY | O_CLOEXEC, 0);
    if (fd < 0) return (int32_t)fd;
    long in = sc3(SYS_fcntl, 0, F_DUPFD_CLOEXEC, 3);
    if (in < 0) {
        sc1(SYS_close, fd);
        return (int32_t)in;
    }
    saved_in = in;
    sc2(SYS_dup2, fd, 0);
    sc1(SYS_close, fd);
    return 0;
}

// Sets the system clock (CLOCK_REALTIME) to t[0] seconds + t[1] nanoseconds since 1970.
// Returns 0, or -errno.
int32_t rsh_set_clock(const uint64_t *t, size_t len) {
    if (len < 2 || t[1] >= 1000000000ULL) return -22;
    struct { long sec; long nsec; } ts = { (long)t[0], (long)t[1] };
    return (int32_t)sc2(SYS_clock_settime, 0 /* CLOCK_REALTIME */, &ts);
}

// ---- AIS: TCP, for the one-time pairing page (src/pair.rt does the HTTP) ------

#define SYS_listen 50
#define SYS_accept4 288
#define SOCK_STREAM 1

// A TCP socket listening on every IPv4 address at `port`. Gives it, or -errno.
int32_t rsh_tcp_listen(uint32_t port) {
    long s = sc3(SYS_socket, AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (s < 0) return (int32_t)s;
    int one = 1;
    sc5(SYS_setsockopt, s, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct in4 a;
    zero(&a, sizeof a);
    a.family = AF_INET;
    a.port = (uint16_t)(((port & 0xff) << 8) | ((port >> 8) & 0xff));
    long r = sc3(SYS_bind, s, &a, sizeof a);
    if (r >= 0) r = sc2(SYS_listen, s, 4);
    if (r < 0) { sc1(SYS_close, s); return (int32_t)r; }
    return (int32_t)s;
}

// Waits up to `ms` for a connection on `fd`; the peer's IPv4 goes to from[0..4].
// Gives the new connection, 0 on timeout, or -errno.
int32_t rsh_tcp_accept(int32_t fd, uint8_t *from, size_t from_len, uint32_t ms) {
    struct { int32_t fd; int16_t events, revents; } p = {fd, 1 /* POLLIN */, 0};
    long n = sc3(SYS_poll, &p, 1, (long)ms);
    if (n <= 0) return (int32_t)n;
    struct in4 a;
    zero(&a, sizeof a);
    uint32_t alen = sizeof a;
    long c = sc4(SYS_accept4, fd, &a, &alen, SOCK_CLOEXEC);
    if (c >= 0 && from_len >= 4)
        for (int i = 0; i < 4; i++) from[i] = a.addr[i];
    return (int32_t)c;
}

// Waits up to `ms` for bytes on a connection. Gives how many were read, 0 at end of
// stream, -110 on timeout, or -errno.
int32_t rsh_tcp_read(int32_t fd, uint8_t *buf, size_t buf_len, uint32_t ms) {
    struct { int32_t fd; int16_t events, revents; } p = {fd, 1 /* POLLIN */, 0};
    long n = sc3(SYS_poll, &p, 1, (long)ms);
    if (n == 0) return -110; // ETIMEDOUT: nothing within ms
    if (n < 0) return (int32_t)n;
    return (int32_t)sc3(SYS_read, fd, buf, buf_len);
}

#define SYS_getrandom 318

// Fills buf completely from the kernel's CSPRNG (blocks until it is seeded).
// Gives 0, or -errno. Never returns a partial fill.
int32_t rsh_getrandom(uint8_t *buf, size_t len) {
    size_t got = 0;
    while (got < len) {
        long n = sc3(SYS_getrandom, buf + got, len - got, 0);
        if (n == -EINTR) continue;
        if (n <= 0) return n < 0 ? (int32_t)n : -5; // 0 never happens for len > 0; fail closed
        got += (size_t)n;
    }
    return 0;
}

// Writes all of `data`. Gives 0, or -errno.
int32_t rsh_tcp_write(int32_t fd, const uint8_t *data, size_t len) {
    size_t done = 0;
    while (done < len) {
        long w = sc6(SYS_sendto, fd, (long)(data + done), (long)(len - done), 0x4000 /* MSG_NOSIGNAL */, 0, 0);
        if (w <= 0) return w < 0 ? (int32_t)w : -5;
        done += (size_t)w;
    }
    return 0;
}

// Connects to ip[0..4]:port, waiting up to `ms`. Gives the socket, or -errno
// (-110 on timeout). The socket is blocking again once connected; sends time out after 60 s.
int32_t rsh_tcp_connect(const uint8_t *ip, size_t ip_len, uint32_t port, uint32_t ms) {
    if (ip_len < 4 || port == 0 || port > 65535) return -22;
    long s = sc3(SYS_socket, AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (s < 0) return (int32_t)s;
    long fl = sc3(SYS_fcntl, s, 3 /* F_GETFL */, 0);
    sc3(SYS_fcntl, s, 4 /* F_SETFL */, fl | 04000 /* O_NONBLOCK */);
    struct in4 a;
    zero(&a, sizeof a);
    a.family = AF_INET;
    a.port = (uint16_t)(((port & 0xff) << 8) | ((port >> 8) & 0xff));
    a.addr[0] = ip[0]; a.addr[1] = ip[1]; a.addr[2] = ip[2]; a.addr[3] = ip[3];
    long r = sc3(SYS_connect, s, &a, sizeof a);
    if (r == -115 /* EINPROGRESS */) {
        struct { int32_t fd; int16_t events, revents; } p = {(int32_t)s, 4 /* POLLOUT */, 0};
        long n = sc3(SYS_poll, &p, 1, (long)ms);
        if (n == 0) r = -110;
        else if (n < 0) r = n;
        else {
            int err = 0;
            uint32_t len = sizeof err;
            sc5(SYS_getsockopt, s, SOL_SOCKET, 4 /* SO_ERROR */, &err, &len);
            r = err ? -err : 0;
        }
    }
    if (r < 0) { sc1(SYS_close, s); return (int32_t)r; }
    // A blocked send gives up after 60 s (-11 EAGAIN) instead of hanging forever.
    struct { long sec, usec; } tv = {60, 0};
    sc5(SYS_setsockopt, s, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof tv);
    sc3(SYS_fcntl, s, 4 /* F_SETFL */, fl);
    return (int32_t)s;
}

// ---- mouse (evdev in, console selection out) --------------------------------
// The kernel draws the pointer and the selection and pastes it (TIOCLINUX),
// as gpm does; rsh only reads the pointer devices and says where.

#define O_NONBLOCK 04000
#define O_NOCTTY 0400
#define EAGAIN 11
#define EVIOC(nr, len) ((2UL << 30) | ((unsigned long)(len) << 16) | ('E' << 8) | (nr))
#define EVIOCGBIT(ev, len) EVIOC(0x20 + (ev), len)
#define EVIOCGABS(abs) EVIOC(0x40 + (abs), 24)
#define TIOCLINUX 0x541C

static int has_bit(const uint8_t *bits, int n) { return (bits[n / 8] >> (n % 8)) & 1; }

// Opens each /dev/input/eventN (N 0..31, bit N of `skip` clear) that is a pointer:
// EV_REL with REL_X, or EV_ABS with ABS_X plus BTN_TOUCH or BTN_LEFT. Each goes into
// out as the pair (fd, N). Gives how many pairs. Other devices are closed at once.
int32_t rsh_mouse_open(uint32_t skip, int32_t *out, size_t out_len) {
    int32_t n = 0;
    for (int i = 0; i < 32 && (size_t)(2 * n + 2) <= out_len; i++) {
        if ((skip >> i) & 1) continue;
        char path[] = "/dev/input/event\0\0";
        if (i < 10) path[16] = (char)('0' + i);
        else { path[16] = (char)('0' + i / 10); path[17] = (char)('0' + i % 10); }
        long fd = sc4(SYS_openat, AT_FDCWD, path, O_RDONLY | O_NONBLOCK | O_CLOEXEC, 0);
        if (fd < 0) continue;
        uint8_t ev[4], rel[4], abs[8], key[96];
        zero(ev, sizeof ev); zero(rel, sizeof rel); zero(abs, sizeof abs); zero(key, sizeof key);
        sc3(SYS_ioctl, fd, EVIOCGBIT(0, sizeof ev), ev);
        sc3(SYS_ioctl, fd, EVIOCGBIT(2, sizeof rel), rel);
        sc3(SYS_ioctl, fd, EVIOCGBIT(3, sizeof abs), abs);
        sc3(SYS_ioctl, fd, EVIOCGBIT(1, sizeof key), key);
        int relx = has_bit(ev, 2) && has_bit(rel, 0);
        int absx = has_bit(ev, 3) && has_bit(abs, 0) && (has_bit(key, 0x14a) || has_bit(key, 0x110));
        if (relx || absx) { out[2 * n] = (int32_t)fd; out[2 * n + 1] = i; n++; }
        else sc1(SYS_close, fd);
    }
    return n;
}

// The range of absolute axis `axis` into out[0] (min) and out[1] (max). Gives 0, or -errno.
int32_t rsh_mouse_absrange(int32_t fd, uint32_t axis, int32_t *out, size_t out_len) {
    int32_t info[6]; // value, minimum, maximum, fuzz, flat, resolution
    if (out_len < 2) return -22;
    long r = sc3(SYS_ioctl, fd, EVIOCGABS(axis), info);
    if (r < 0) return (int32_t)r;
    out[0] = info[1];
    out[1] = info[2];
    return 0;
}

// Waits up to `ms` for fd_a or any of fds. Gives -1 on error, 0 on timeout,
// 1 if fd_a is readable (or closed), 2 if only a mouse is.
int32_t rsh_wait2(int32_t fd_a, const int32_t *fds, size_t n, uint32_t ms) {
    struct { int32_t fd; int16_t events, revents; } p[9];
    if (n > 8) n = 8;
    p[0].fd = fd_a; p[0].events = 1; p[0].revents = 0;
    for (size_t i = 0; i < n; i++) { p[i + 1].fd = fds[i]; p[i + 1].events = 1; p[i + 1].revents = 0; }
    long r;
    do r = sc3(SYS_poll, p, n + 1, (long)ms); while (r == -EINTR);
    if (r < 0) return -1;
    if (r == 0) return 0;
    return p[0].revents ? 1 : 2;
}

// One read of fd (raw input_events from a mouse, or key bytes from stdin). Gives bytes, or -errno.
int32_t rsh_mouse_read(int32_t fd, uint8_t *buf, size_t len) {
    long r;
    do r = sc3(SYS_read, fd, buf, len); while (r == -EINTR);
    return (int32_t)r;
}

static long tty0 = -1;

static long open_tty0(void) {
    if (tty0 < 0) tty0 = sc4(SYS_openat, AT_FDCWD, "/dev/tty0", O_WRONLY | O_NOCTTY | O_CLOEXEC, 0);
    return tty0;
}

// TIOCL_SETSEL on the console: mode 3 (TIOCL_SELPOINTER) draws the pointer, 0 (TIOCL_SELCHAR)
// selects characters (linux/tiocl.h). Cells are 1-based.
int32_t rsh_console_sel(uint32_t xs, uint32_t ys, uint32_t xe, uint32_t ye, uint32_t mode) {
    struct __attribute__((packed)) { char sub; short xs, ys, xe, ye, mode; } s = {
        2, (short)xs, (short)ys, (short)xe, (short)ye, (short)mode};
    if (open_tty0() < 0) return (int32_t)tty0;
    return (int32_t)sc3(SYS_ioctl, tty0, TIOCLINUX, &s);
}

// TIOCL_PASTESEL: the kernel types the selection into the console's input. That ioctl
// sleeps while the tty input is full (about 4 KiB) and rsh is its only reader, so a child
// does it and the caller returns at once; PID 1's reap collects the child. The child runs
// only this C (default signals, one ioctl, exit), never Rattle code. If fork fails the paste
// is dropped. Gives the child's pid (kept for rsh_paste_end), 0 if fork failed, or -errno if tty0
// won't open.
int32_t rsh_console_paste(void) {
    if (open_tty0() < 0) return (int32_t)tty0;
    long pid = sc0(SYS_fork);
    if (pid == 0) {
        char sub = 3;
        reset_signals();
        sc3(SYS_ioctl, tty0, TIOCLINUX, &sub);
        die(0);
    }
    if (pid <= 0) return 0;
    paste_pid = pid;
    return (int32_t)pid;
}

// Ends a paste the kernel may still be typing: the paste child, if not yet finished, is killed
// (its ioctl sleeps interruptibly), and collected either way. Before a question, so a paste
// can't answer it.
void rsh_paste_end(void) {
    if (paste_pid <= 0) return;
    int status;
    long r;
    do r = sc4(SYS_wait4, paste_pid, &status, WNOHANG, 0); while (r == -EINTR);
    if (r == 0) {
        sc2(SYS_kill, paste_pid, 9);
        do r = sc4(SYS_wait4, paste_pid, &status, 0, 0); while (r == -EINTR);
    }
    paste_pid = 0;
}

// Ctrl+Shift+C and Ctrl+Shift+V on the console. Linux sends ^C for both Ctrl+C and
// Ctrl+Shift+C, so the shift+ctrl keymap (table KG_SHIFT|KG_CTRL = 1|4) gets KEY_C (46)
// and KEY_V (47) bound to function strings 250 and 251, which the default keymap leaves
// empty (defkeymap.c sets 0..29 only). linux/kd.h: KDSKBSENT 0x4B49, KDSKBENT 0x4B47;
// linux/keyboard.h: K(KT_FN 1, n). Keymaps are global to all VTs. Gives 0, or -errno.
#define KDSKBENT 0x4B47
#define KDSKBSENT 0x4B49

static int32_t bind_key(uint8_t table, uint8_t keycode, uint8_t func, const char *seq) {
    struct { uint8_t func; char s[512]; } ks;
    zero(&ks, sizeof ks);
    ks.func = func;
    for (size_t i = 0; seq[i] && i < 511; i++) ks.s[i] = seq[i];
    long r = sc3(SYS_ioctl, tty0, KDSKBSENT, &ks);
    if (r < 0) return (int32_t)r; // string not set: leave the key as ^C
    struct { uint8_t table, index; uint16_t value; } ke = {table, keycode, (1 << 8) | func};
    return (int32_t)sc3(SYS_ioctl, tty0, KDSKBENT, &ke);
}

// The station resizes with Ctrl+arrows, which the console otherwise sends as plain arrows: the
// ctrl keymap (table KG_CTRL = 4) gets KEY_UP 103, KEY_DOWN 108, KEY_RIGHT 106 and KEY_LEFT 105
// bound to function strings 252..255 holding xterm's ESC[1;5A..D (the editors read them as arrows).
int32_t rsh_console_keys(void) {
    if (open_tty0() < 0) return (int32_t)tty0;
    int32_t r = bind_key(1 | 4, 46, 250, "\x1b[27;6;99~");
    if (r >= 0) r = bind_key(1 | 4, 47, 251, "\x1b[27;6;118~");
    if (r >= 0) r = bind_key(4, 103, 252, "\x1b[1;5A");
    if (r >= 0) r = bind_key(4, 108, 253, "\x1b[1;5B");
    if (r >= 0) r = bind_key(4, 106, 254, "\x1b[1;5C");
    if (r >= 0) r = bind_key(4, 105, 255, "\x1b[1;5D");
    return r;
}

// The terminal's height in rows, or <= 0 if unknown.
int32_t rsh_rows(void) {
    struct { unsigned short rows, cols, xpixel, ypixel; } size = {0, 0, 0, 0};
    if (sc3(SYS_ioctl, 1, 0x5413 /* TIOCGWINSZ */, &size) < 0) return -1;
    return size.rows;
}
