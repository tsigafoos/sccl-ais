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
#define SYS_dup2 33
#define SYS_fork 57
#define SYS_execve 59
#define SYS_exit_group 231
#define SYS_wait4 61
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

// Collects orphans that the kernel handed to PID 1.
void rsh_reap(void) {
    int status;
    while (sc4(SYS_wait4, -1, &status, WNOHANG, 0) > 0) {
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
#define ECHO_FLAG 0000010
#define ICANON_FLAG 0000002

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
int32_t rsh_echo(uint32_t on) {
    // struct termios (kernel): c_iflag, c_oflag, c_cflag, c_lflag (u32 each), c_line, c_cc[19].
    uint32_t t[15] = {0};
    long r = sc3(SYS_ioctl, 0, TCGETS, t);
    if (r < 0) return (int32_t)r;
    if (on) t[3] |= ECHO_FLAG; else t[3] &= ~(uint32_t)ECHO_FLAG;
    return (int32_t)sc3(SYS_ioctl, 0, TCSETS, t);
}

// Raw (on=1) or line (on=0) input on stdin, for rsh's line editor: ICANON and ECHO off, one byte
// per read. Gives 0, or -errno (e.g. -25 ENOTTY when stdin is not a terminal).
int32_t rsh_raw(uint32_t on) {
    uint32_t t[15] = {0};
    long r = sc3(SYS_ioctl, 0, TCGETS, t);
    if (r < 0) return (int32_t)r;
    uint8_t *cc = (uint8_t *)t + 17; // c_cc follows the four flags and c_line
    if (on) {
        t[3] &= ~(uint32_t)(ECHO_FLAG | ICANON_FLAG);
        cc[6] = 1; // VMIN
        cc[5] = 0; // VTIME
    } else {
        t[3] |= ECHO_FLAG | ICANON_FLAG;
    }
    return (int32_t)sc3(SYS_ioctl, 0, TCSETS, t);
}

// Sets the machine's hostname. Gives 0, or -errno.
int32_t rsh_sethostname(const uint8_t *name, size_t name_len) {
    if (name_len == 0 || name_len > 64) return -22;
    return (int32_t)sc2(SYS_sethostname, name, name_len);
}
