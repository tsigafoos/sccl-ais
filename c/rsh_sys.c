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
#define SYS_getppid 110
#define SYS_prctl 157
#define SYS_openat 257
#define SYS_mkdirat 258
#define SYS_pipe2 293
#define SYS_finit_module 313
#define SYS_statfs 137
#define SYS_clock_settime 227
#define SYS_close_range 436
#define SYS_flock 73
#define LOCK_EX 2
#define LOCK_NB 4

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

// rsh_set_env: the environment rsh's programs get when rsh is not PID 1 (its own, passed on), and
// the Terminal windows' copy with TERM=linux and AIS_PTY=1. Until set, ENVP and PTY_ENVP.
static char env_store[65536];
static const char *env_vec[257], *pty_vec[260];
static int env_set = 0;
#define RUN_ENVP (env_set ? env_vec : ENVP)

// `block` is NAME=VALUE entries each ending in NUL. Gives 0, or -7 (E2BIG) when it does not fit.
int32_t rsh_set_env(const uint8_t *block, size_t len) {
    if (len > sizeof env_store) return -7;
    size_t n = 0, p = 0, at = 0;
    for (size_t i = 0; i < len; i++) env_store[i] = (char)block[i];
    while (at < len && n < 256) {
        const char *e = env_store + at;
        size_t l = 0;
        while (at + l < len && e[l]) l++;
        if (at + l >= len) break;  // no NUL: dropped
        env_vec[n++] = e;
        if (!(l >= 5 && e[0] == 'T' && e[1] == 'E' && e[2] == 'R' && e[3] == 'M' && e[4] == '=') && p < 256) pty_vec[p++] = e;
        at += l + 1;
    }
    env_vec[n] = 0;
    pty_vec[p++] = "TERM=linux";
    pty_vec[p++] = "AIS_PTY=1";
    pty_vec[p] = 0;
    env_set = 1;
    return 0;
}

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

// In the child: closes every fd from `first` up, so a program gets only what it was given
// (systemd's fd 3 is not close-on-exec). close_range is Linux 5.9; before that, a loop.
static void close_from(long first) {
    if (sc3(SYS_close_range, first, ~0u, 0) == 0) return;
    // shortcut: the fallback stops at fd 4095, enough for rsh; raise it if RLIMIT_NOFILE grows.
    for (long fd = first; fd < 4096; fd++) sc1(SYS_close, fd);
}

// In the child: try argv[0] as given, or along SEARCH. Never returns.
static __attribute__((noreturn)) void exec_stage(char **argv) {
    const char *name = argv[0];
    int has_slash = 0;
    for (const char *p = name; *p; p++)
        if (*p == '/') has_slash = 1;

    long err = -ENOENT;
    if (has_slash) {
        err = sc3(SYS_execve, name, argv, RUN_ENVP);
    } else {
        char path[PATH_MAX_LEN];
        size_t nlen = len_of(name);
        for (int i = 0; SEARCH[i]; i++) {
            size_t plen = len_of(SEARCH[i]);
            if (plen + nlen + 1 > sizeof path) break;
            for (size_t k = 0; k < plen; k++) path[k] = SEARCH[i][k];
            for (size_t k = 0; k <= nlen; k++) path[plen + k] = name[k];
            long e = sc3(SYS_execve, path, argv, RUN_ENVP);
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
            close_from(3);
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
    // aisui's Terminal windows open /dev/ptmx, which needs devpts at /dev/pts.
    sc3(SYS_mkdirat, AT_FDCWD, "/dev/pts", 0755);
    sc5(SYS_mount, "devpts", "/dev/pts", "devpts", 0, "ptmxmode=0666,mode=0620");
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

// The running aisui (rsh_ui_spawn, further down; 0 when none) and how it ended (-1 until read).
static long ui_pid = 0;
static int32_t ui_end = -1;
// PID 1's end of aisui's request channel (rsh_ui_spawn; close-on-exec), or -1. Closed when aisui ends.
static long ui_req = -1;

// The console paste child still running (rsh_console_paste), or 0. Cleared when it is collected,
// so rsh_paste_end never signals a pid that was reused.
static long paste_pid = 0;

static void jail_reaped(long p, int status);

// Collects orphans that the kernel handed to PID 1.
void rsh_reap(void) {
    int status;
    long p;
    while ((p = sc4(SYS_wait4, -1, &status, WNOHANG, 0)) > 0) {
        if (p == paste_pid) paste_pid = 0;
        jail_reaped(p, status);
        if (p == ui_pid) {
            ui_pid = 0;
            ui_end = (status & 0x7f) == 0 ? (status >> 8) & 0xff : 128 + (status & 0x7f);
            if (ui_req >= 0) sc1(SYS_close, ui_req);
            ui_req = -1;
        }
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

// Appends `n` in base `base` (8 or 10) to `dst` at *i (kept below `cap`).
static void put_num(char *dst, size_t *i, size_t cap, uint64_t n, unsigned base) {
    char d[24];
    int k = 0;
    do { d[k++] = (char)('0' + n % base); n /= base; } while (n && k < 24);
    while (k > 0 && *i + 1 < cap) dst[(*i)++] = d[--k];
    dst[*i] = 0;
}

static void put_str(char *dst, size_t *i, size_t cap, const char *src) {
    for (size_t k = 0; src[k] && *i + 1 < cap; k++) dst[(*i)++] = src[k];
    dst[*i] = 0;
}

// Mounts a tmpfs of at most `kib` KiB at `target`, nosuid, nodev, noexec, with root mode `mode`.
// Gives 0, or -errno.
int32_t rsh_mount_tmpfs(const uint8_t *target, size_t target_len, uint64_t kib, uint32_t mode) {
    char t[PATH_MAX_LEN], data[64];
    size_t i = 0;
    if (!to_path(t, target, target_len) || kib == 0) return -22;
    put_str(data, &i, sizeof data, "size=");
    put_num(data, &i, sizeof data, kib, 10);
    put_str(data, &i, sizeof data, "k,mode=0");
    put_num(data, &i, sizeof data, mode & 07777, 8);
    return (int32_t)sc5(SYS_mount, "tmpfs", t, "tmpfs", MS_NOATIME | 14 /* MS_NOSUID | MS_NODEV | MS_NOEXEC */, data);
}

#define SYS_umount2 166
#define BLKRRPART 0x125F

// Unmounts `target`; with `detach`, lazily (MNT_DETACH: gone from the tree now, the filesystem stays
// while something, such as a loop device, still uses it). Gives 0, or -errno.
int32_t rsh_umount(const uint8_t *target, size_t target_len, uint32_t detach) {
    char t[PATH_MAX_LEN];
    if (!to_path(t, target, target_len)) return -22;
    return (int32_t)sc2(SYS_umount2, t, detach ? 2 /* MNT_DETACH */ : 0);
}

#define SYS_renameat2 316
#define AT_CWD (-100)
#define RENAME_NOREPLACE 1

// Renames `from` to `to` only if nothing has that name (std's rename replaces it). Gives 0, or
// -errno (-17 EEXIST; -22 EINVAL if the file system can't do this).
int32_t rsh_rename_new(const uint8_t *from, size_t from_len, const uint8_t *to, size_t to_len) {
    char f[PATH_MAX_LEN], t[PATH_MAX_LEN];
    if (!to_path(f, from, from_len) || !to_path(t, to, to_len)) return -36;
    return (int32_t)sc6(SYS_renameat2, AT_CWD, (long)f, AT_CWD, (long)t, RENAME_NOREPLACE, 0);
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
// aisui under Wayland (ais_wl.c): fd 0 is its key pipe, already raw; the VT calls are no-ops and
// rsh_fb_flush draws into the window.
extern int ais_wl_on;
int32_t ais_wl_flush(const uint32_t *px, size_t px_len, uint32_t w, uint32_t h, const int32_t *rects, size_t rects_len);

int32_t rsh_raw(uint32_t on) {
    if (ais_wl_on) return 0;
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
#define SYS_clock_gettime 228

// Milliseconds on the monotonic clock.
static long mono_ms(void) {
    struct { long sec, nsec; } t = {0, 0};
    sc2(SYS_clock_gettime, 1 /* CLOCK_MONOTONIC */, &t);
    return t.sec * 1000 + t.nsec / 1000000;
}

// poll(2) for up to `ms`, going on after a signal (EINTR) with the time that is left.
static long poll_ms(void *p, long n, uint32_t ms) {
    long left = ms > 0x7fffffffu ? 0x7fffffffL : (long)ms;  // poll takes an int; negative waits forever
    long end = mono_ms() + left;
    for (;;) {
        long r = sc3(SYS_poll, p, n, left);
        if (r != -EINTR) return r;
        left = end - mono_ms();
        if (left < 0) left = 0;
    }
}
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
    long n = poll_ms(&p, 1, ms);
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

static int32_t spawn_with(const uint8_t *words, size_t words_len, const uint8_t *log, size_t log_len, int32_t keep);

// Starts one program in the background (a daemon such as tailscaled) and does not wait.
// `words`: as for rsh_run, one stage. Its stdin is /dev/null; stdout and stderr go to
// `log` (appended). It gets its own session, so it outlives the command that started it;
// PID 1's reaper collects it if it exits. Gives its pid, or -errno / -1.
int32_t rsh_spawn(const uint8_t *words, size_t words_len, const uint8_t *log, size_t log_len) {
    return spawn_with(words, words_len, log, log_len, -1);
}

// As rsh_spawn, and the child gets `fd` as its fd 3 (aisd's long jobs, D-T3-18).
int32_t rsh_spawn_fd(const uint8_t *words, size_t words_len, const uint8_t *log, size_t log_len, int32_t fd) {
    if (fd < 0) return -9;  // EBADF
    return spawn_with(words, words_len, log, log_len, fd);
}

// `keep` >= 0: put it at fd 3 (open across exec) before anything else can take 3.
static int32_t spawn_with(const uint8_t *words, size_t words_len, const uint8_t *log, size_t log_len, int32_t keep) {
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
    if (keep >= 0) {
        // dup2 clears close-on-exec, but dup2(3, 3) does nothing: clear it by hand then.
        long k = keep == 3 ? sc3(SYS_fcntl, 3, 2 /* F_SETFD */, 0) : sc2(SYS_dup2, keep, 3);
        if (k < 0) sc1(SYS_exit_group, 127);  // never run a job without its socket
    }
    long null = sc4(SYS_openat, AT_FDCWD, "/dev/null", O_RDONLY | O_CLOEXEC, 0);
    if (null >= 0) sc2(SYS_dup2, null, 0);
    long fd = sc4(SYS_openat, AT_FDCWD, log_path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
    if (fd >= 0) {
        sc2(SYS_dup2, fd, 1);
        sc2(SYS_dup2, fd, 2);
    }
    close_from(keep >= 0 ? 4 : 3);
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
    long n = poll_ms(&p, 1, ms);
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
    long n = poll_ms(&p, 1, ms);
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
        long n = poll_ms(&p, 1, ms);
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
    r = poll_ms(p, (long)n + 1, ms);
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
    // aisui's Terminal windows: Ctrl+Shift+Q, O, W, P, X and Ctrl+Shift+arrows are the station's keys
    // even while a full-screen program has the plain Ctrl ones (xterm's modifyOtherKeys and
    // modifier forms), and Shift+PgUp/PgDn scroll back (the shift keymap, table 1, otherwise has the
    // console's own scrollback there, which this kernel no longer keeps).
    if (r >= 0) r = bind_key(1 | 4, 16, 239, "\x1b[27;6;113~");
    if (r >= 0) r = bind_key(1 | 4, 24, 240, "\x1b[27;6;111~");
    if (r >= 0) r = bind_key(1 | 4, 17, 241, "\x1b[27;6;119~");
    if (r >= 0) r = bind_key(1 | 4, 25, 242, "\x1b[27;6;112~");
    if (r >= 0) r = bind_key(1 | 4, 45, 243, "\x1b[27;6;120~");
    if (r >= 0) r = bind_key(1 | 4, 48, 230, "\x1b[27;6;98~");  // Ctrl+Shift+B: the browser
    if (r >= 0) r = bind_key(1 | 4, 103, 244, "\x1b[1;6A");
    if (r >= 0) r = bind_key(1 | 4, 108, 245, "\x1b[1;6B");
    if (r >= 0) r = bind_key(1 | 4, 106, 246, "\x1b[1;6C");
    if (r >= 0) r = bind_key(1 | 4, 105, 247, "\x1b[1;6D");
    if (r >= 0) r = bind_key(1, 104, 248, "\x1b[5;2~");
    if (r >= 0) r = bind_key(1, 109, 249, "\x1b[6;2~");
    // Alt+arrows (the alt keymap, table KG_ALT = 8, has the console's own switching and spawning
    // there) focus, and Alt+Shift+arrows (table 9) swap: xterm's modifier forms.
    if (r >= 0) r = bind_key(8, 103, 231, "\x1b[1;3A");
    if (r >= 0) r = bind_key(8, 108, 232, "\x1b[1;3B");
    if (r >= 0) r = bind_key(8, 106, 233, "\x1b[1;3C");
    if (r >= 0) r = bind_key(8, 105, 234, "\x1b[1;3D");
    // The default keymap has no table 9: it is made here, with holes. The modifier keys go in first,
    // or letting go of one while both are down would be missed and it would stay down.
    static const uint8_t mods[][2] = {{42, 0}, {54, 0}, {29, 2}, {97, 2}, {56, 3}, {100, 1}};
    for (size_t i = 0; r >= 0 && i < sizeof mods / sizeof mods[0]; i++) {
        // K(KT_SHIFT 7, KG_SHIFT 0, KG_ALTGR 1, KG_CTRL 2 or KG_ALT 3).
        struct { uint8_t table, index; uint16_t value; } ke = {9, mods[i][0], (uint16_t)((7 << 8) | mods[i][1])};
        r = (int32_t)sc3(SYS_ioctl, tty0, KDSKBENT, &ke);
    }
    if (r >= 0) r = bind_key(9, 103, 235, "\x1b[1;4A");
    if (r >= 0) r = bind_key(9, 108, 236, "\x1b[1;4B");
    if (r >= 0) r = bind_key(9, 106, 237, "\x1b[1;4C");
    if (r >= 0) r = bind_key(9, 105, 238, "\x1b[1;4D");
    return r;
}

// The terminal's height in rows, or <= 0 if unknown.
int32_t rsh_rows(void) {
    struct { unsigned short rows, cols, xpixel, ypixel; } size = {0, 0, 0, 0};
    if (sc3(SYS_ioctl, 1, 0x5413 /* TIOCGWINSZ */, &size) < 0) return -1;
    return size.rows;
}

// ---- aisui: the framebuffer, the virtual terminals, and PID 1's supervision ----------------

#define SYS_mmap 9
#define FBIOGET_VSCREENINFO 0x4600
#define FBIOGET_FSCREENINFO 0x4602
#define FBIOPAN_DISPLAY 0x4606
#define KDSETMODE 0x4B3A
#define VT_GETSTATE 0x5603
#define VT_ACTIVATE 0x5606
#define TIOCNOTTY 0x5422

#define VT_SETMODE 0x5602
#define VT_RELDISP 0x5605
// aisui's own copy of tty1 for the VT handlers, and the flush in progress (rsh_vt_graphics below).
static long vt_fd = -1;
static volatile int vt_flushing = 0, vt_release_due = 0, vt_released = 0;
// Set when the console comes back (SIGUSR2); rsh_vt_back reads and clears it. While it is set, aisui's
// wait (rsh_wait3) ends at once, so the screen is repainted without waiting for the next tick.
static volatile int vt_back = 0;

// The mapped /dev/fb0 (rsh_fb_open): its size, bytes per row, and whether red is the low byte.
static uint8_t *fb_mem = 0;
static uint32_t fb_w = 0, fb_h = 0, fb_line = 0, fb_bgr = 0;
static long fb_fd = -1;          // kept open for FBIOPAN_DISPLAY after each flush
static uint32_t fb_var[40];      // struct fb_var_screeninfo as the kernel gave it

// struct fb_fix_screeninfo (linux/fb.h), x86-64 layout.
struct fb_fix {
    char id[16];
    unsigned long smem_start;
    uint32_t smem_len, type, type_aux, visual;
    uint16_t xpanstep, ypanstep, ywrapstep;
    uint32_t line_length;
    unsigned long mmio_start;
    uint32_t mmio_len, accel;
    uint16_t capabilities, reserved[2];
};

// Opens and maps /dev/fb0. out = [w, h, bytes per row, bits per pixel]. Gives 0, -95 (EOPNOTSUPP)
// for anything but 32 bits per pixel in XRGB or XBGR order, or -errno.
int32_t rsh_fb_open(uint32_t *out, size_t out_len) {
    if (out_len < 4) return -22;
    if (fb_mem) return -16;  // EBUSY: once per process
    long fd = sc4(SYS_openat, AT_FDCWD, "/dev/fb0", O_RDWR | O_CLOEXEC, 0);
    if (fd < 0) return (int32_t)fd;
    uint32_t var[40];
    zero(var, sizeof var);
    struct fb_fix fix;
    zero(&fix, sizeof fix);
    long r = sc3(SYS_ioctl, fd, FBIOGET_VSCREENINFO, var);
    if (r >= 0) r = sc3(SYS_ioctl, fd, FBIOGET_FSCREENINFO, &fix);
    if (r < 0) { sc1(SYS_close, fd); return (int32_t)r; }
    // var: xres 0, yres 1, xres_virtual 2, yres_virtual 3, xoffset 4, yoffset 5, bits_per_pixel 6,
    // grayscale 7, red {offset 8, length 9, msb_right 10}.
    out[0] = var[0]; out[1] = var[1]; out[2] = fix.line_length; out[3] = var[6];
    if (var[6] != 32 || (var[8] != 16 && var[8] != 0) || var[0] == 0 || var[1] == 0
        || fix.line_length < var[0] * 4) {
        sc1(SYS_close, fd);
        return -95;
    }
    unsigned long len = (unsigned long)fix.line_length * (var[1] + var[5]);
    if (fix.smem_len && len > fix.smem_len) { sc1(SYS_close, fd); return -22; }  // the screen does not fit
    long p = sc6(SYS_mmap, 0, (long)len, 3 /* PROT_READ|PROT_WRITE */, 1 /* MAP_SHARED */, fd, 0);
    if (p < 0 && p > -4096) { sc1(SYS_close, fd); return (int32_t)p; }
    fb_fd = fd;
    for (int i = 0; i < 40; i++) fb_var[i] = var[i];
    fb_mem = (uint8_t *)p + (unsigned long)fix.line_length * var[5];
    fb_w = var[0]; fb_h = var[1]; fb_line = fix.line_length; fb_bgr = var[8] == 0;
    return 0;
}

// Copies rectangles (x, y, w, h quads, already clipped by the caller and clipped again here) of the
// w x h back buffer `px` (0x00RRGGBB, w per row) to the mapped screen. Gives 0, or -9 when not open.
int32_t rsh_fb_flush(const uint32_t *px, size_t px_len, uint32_t w, uint32_t h, const int32_t *rects, size_t rects_len) {
    if (ais_wl_on) return ais_wl_flush(px, px_len, w, h, rects, rects_len);
    if (!fb_mem) return -9;
    if ((size_t)w * h > px_len) return -22;
    vt_flushing = 1;  // before the check, so a release from here on waits for the end
    if (vt_released) {  // another console is in front: draw nothing
        vt_flushing = 0;
        if (vt_release_due) { vt_release_due = 0; sc3(SYS_ioctl, vt_fd, VT_RELDISP, 1); }
        return 0;
    }
    uint32_t cw = w < fb_w ? w : fb_w, ch = h < fb_h ? h : fb_h;
    for (size_t i = 0; i + 3 < rects_len; i += 4) {
        long x0 = rects[i], y0 = rects[i + 1];
        long x1 = x0 + (uint32_t)rects[i + 2], y1 = y0 + (uint32_t)rects[i + 3];
        if (x0 < 0) x0 = 0;
        if (y0 < 0) y0 = 0;
        if (x1 > cw) x1 = cw;
        if (y1 > ch) y1 = ch;
        for (long y = y0; y < y1; y++) {
            const uint32_t *src = px + (size_t)y * w;
            uint32_t *dst = (uint32_t *)(fb_mem + (size_t)y * fb_line);
            if (fb_bgr) {
                for (long x = x0; x < x1; x++) {
                    uint32_t v = src[x];
                    dst[x] = (v & 0xff00) | ((v >> 16) & 0xff) | ((v & 0xff) << 16);
                }
            } else {
                for (long x = x0; x < x1; x++) dst[x] = src[x];
            }
        }
    }
    // i915 does not see writes to the mapping: with panel self-refresh or framebuffer compression on,
    // the panel keeps the old picture. A pan to the same place makes it refresh. Errors do not matter:
    // drivers without this need no refresh.
    if (rects_len >= 4) sc3(SYS_ioctl, fb_fd, FBIOPAN_DISPLAY, fb_var);
    vt_flushing = 0;
    if (vt_release_due) {
        vt_release_due = 0;
        sc3(SYS_ioctl, vt_fd, VT_RELDISP, 1);
    }
    return 0;
}

#define SA_RESTORER 0x04000000
#define SA_RESTART 0x10000000

// The kernel ignores Ctrl+Alt+Fn on a KD_GRAPHICS console in VT_AUTO mode (vt_ioctl.c,
// change_console), so aisui's console is in VT_PROCESS mode: the kernel asks with SIGUSR1 before
// switching away and says with SIGUSR2 that it is back. The handlers answer on vt_fd, aisui's own
// copy of tty1 (fd 0 may be /dev/null while a command runs). A release that comes during a flush
// is answered when the flush ends, so aisui never draws over the other console; any other at once.
// aisui notices the switch itself (rsh_vt_active).
static void vt_release(int sig) {
    (void)sig;
    vt_released = 1;  // no flush starts until the console is back
    if (vt_flushing) { vt_release_due = 1; return; }
    sc3(SYS_ioctl, vt_fd, VT_RELDISP, 1);
}
static void vt_acquire(int sig) {
    (void)sig;
    vt_released = 0;
    vt_back = 1;
    sc3(SYS_ioctl, vt_fd, VT_RELDISP, 2 /* VT_ACKACQ */);
}

// 1 once after tty1 came back to the front (another console, such as the browser's KMS, may have
// drawn the screen meanwhile): the caller repaints everything; its flush pans, which makes the
// DRM fbdev helper put its own framebuffer back on the display.
int32_t rsh_vt_back(void) {
    int32_t b = vt_back;
    vt_back = 0;
    return b;
}
// A handler returns through rt_sigreturn (no libc here to provide the restorer).
void rsh_sigreturn(void);
__asm__(".text\n.globl rsh_sigreturn\nrsh_sigreturn:\n\tmov $15, %rax\n\tsyscall\n");

// ais install: SIGTERM and SIGHUP (a closed session) only note the signal, so the installer stops
// between steps and removes its secret files; the tool running then gets them as usual (reset in
// the child). rsh_stop_signal gives the signal noted, or 0.
static volatile int stop_sig = 0;
static void note_stop(int sig) { stop_sig = sig; }
void rsh_stop_signals(void) {
    struct { void *handler; unsigned long flags; void *restorer; unsigned long mask; } sa = {
        (void *)note_stop, SA_RESTORER | SA_RESTART, (void *)rsh_sigreturn, 0};
    sc4(SYS_rt_sigaction, 1 /* SIGHUP */, &sa, 0, 8);
    sc4(SYS_rt_sigaction, 15 /* SIGTERM */, &sa, 0, 8);
}
int32_t rsh_stop_signal(void) { return stop_sig; }

// KD_GRAPHICS (1) or KD_TEXT (0) on stdin's virtual terminal: fbcon stops or starts drawing there.
// With 1 the terminal also goes to VT_PROCESS mode (above) so Ctrl+Alt+Fn still switches; with 0
// back to VT_AUTO. Gives 0, or -errno.
int32_t rsh_vt_graphics(uint32_t on) {
    if (ais_wl_on) return 0;
    struct { void *handler; unsigned long flags; void *restorer; unsigned long mask; } sa = {
        (void *)vt_release, SA_RESTORER | SA_RESTART, (void *)rsh_sigreturn, 0};
    struct { char mode, waitv; short relsig, acqsig, frsig; } vm = {on ? 1 : 0, 0, 10, 12, 0};
    if (on) {
        if (vt_fd < 0) vt_fd = sc3(SYS_fcntl, 0, F_DUPFD_CLOEXEC, 3);
        if (vt_fd < 0) return (int32_t)vt_fd;
        sc4(SYS_rt_sigaction, 10 /* SIGUSR1 */, &sa, 0, 8);
        sa.handler = (void *)vt_acquire;
        sc4(SYS_rt_sigaction, 12 /* SIGUSR2 */, &sa, 0, 8);
    }
    long fd = vt_fd >= 0 ? vt_fd : 0;
    long r = sc3(SYS_ioctl, fd, VT_SETMODE, &vm);
    long k = sc3(SYS_ioctl, fd, KDSETMODE, on ? 1 : 0);
    return (int32_t)(r < 0 ? r : k);
}

// The number of the foreground virtual terminal (1 = tty1), or -errno.
int32_t rsh_vt_active(void) {
    if (ais_wl_on) return 1;
    struct { uint16_t active, signal, state; } s = {0, 0, 0};
    if (open_tty0() < 0) return (int32_t)tty0;
    long r = sc3(SYS_ioctl, tty0, VT_GETSTATE, &s);
    return r < 0 ? (int32_t)r : (int32_t)s.active;
}

// Switches to virtual terminal n (as Ctrl+Alt+Fn does). Gives 0, or -errno.
int32_t rsh_vt_activate(uint32_t n) {
    if (open_tty0() < 0) return (int32_t)tty0;
    return (int32_t)sc3(SYS_ioctl, tty0, VT_ACTIVATE, n);
}

// /dev/ttyN as stdin, stdout and stderr, and as the controlling terminal (the old one is given up
// first). PID 1 moves its prompt to tty2 this way while aisui has tty1. Gives 0, or -errno.
int32_t rsh_console_to(uint32_t n) {
    char path[] = "/dev/ttyN";
    if (n < 1 || n > 9) return -22;
    path[8] = (char)('0' + n);
    long fd = sc4(SYS_openat, AT_FDCWD, path, O_RDWR | O_NOCTTY, 0);
    if (fd < 0) return (int32_t)fd;
    sc3(SYS_ioctl, 0, TIOCNOTTY, 0);
    sc2(SYS_dup2, fd, 0);
    sc2(SYS_dup2, fd, 1);
    sc2(SYS_dup2, fd, 2);
    if (fd > 2) sc1(SYS_close, fd);
    return (int32_t)sc3(SYS_ioctl, 0, TIOCSCTTY, 1);
}

#define SYS_socketpair 53
#define SOCK_SEQPACKET 5

// Starts this program again (/bin/aisui) as `aisui --ui` in its own session with /dev/tty1 as its terminal.
// Gives the pid, or -errno. PID 1's rsh_reap notes when it ends (rsh_ui_ended).
int32_t rsh_ui_spawn(uint32_t tty2) {
    if (ui_pid > 0) return -16;  // EBUSY
    // The request channel (rsh_req_*): PID 1 keeps sv[0], aisui gets sv[1] as fd 3. Without one
    // aisui still starts; its windows then cannot ask.
    int sv[2] = {-1, -1};
    if (sc4(SYS_socketpair, 1 /* AF_UNIX */, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, sv) < 0) sv[0] = sv[1] = -1;
    long pid = sc0(SYS_fork);
    if (pid < 0) {
        if (sv[0] >= 0) { sc1(SYS_close, sv[0]); sc1(SYS_close, sv[1]); }
        return (int32_t)pid;
    }
    if (pid > 0) {
        ui_pid = pid;
        ui_end = -1;
        if (ui_req >= 0) sc1(SYS_close, ui_req);
        ui_req = sv[0];
        if (sv[1] >= 0) sc1(SYS_close, sv[1]);
        return (int32_t)pid;
    }
    if (sv[0] >= 0) sc1(SYS_close, sv[0]);  // PID 1's end is PID 1's alone
    // The middle process: it waits for aisui and ends with aisui's status, so aisui is collected
    // the moment it ends even while PID 1 is busy. Until then the kernel would see a zombie still
    // owning tty1 (VT_PROCESS) and wait forever for it to allow a switch.
    reset_signals();
    sc0(SYS_setsid);  // out of PID 1's session: Ctrl+C on tty2 does not reach it
    // Nor a stray SIGTERM, SIGINT or SIGHUP: if the middle ended while aisui ran, PID 1 would start a
    // second aisui. Only SIGKILL can end it, and then aisui ends too (PR_SET_PDEATHSIG below).
    struct { void *handler; unsigned long flags; void *restorer; unsigned long mask; } ign = {(void *)1, 0, 0, 0};
    sc4(SYS_rt_sigaction, 1, &ign, 0, 8);
    sc4(SYS_rt_sigaction, 2, &ign, 0, 8);
    sc4(SYS_rt_sigaction, 15, &ign, 0, 8);
    long middle = sc0(SYS_getpid);
    long ui = sc0(SYS_fork);
    if (ui < 0) die(126);
    if (ui > 0) {
        if (sv[1] >= 0) sc1(SYS_close, sv[1]);
        int status = 0;
        long r;
        do r = sc4(SYS_wait4, ui, &status, 0, 0); while (r == -EINTR);
        if (r < 0) die(126);
        // An aisui that did not end cleanly left tty1 in graphics and VT_PROCESS mode: the kernel
        // would then switch consoles but keep the screen blanked (it unblanks only on a change of
        // mode at the switch). Put tty1 back to text and automatic switching (no-ops after a clean end).
        long t = sc4(SYS_openat, AT_FDCWD, "/dev/tty1", O_RDWR | 0400 /* O_NOCTTY */ | O_CLOEXEC, 0);
        if (t >= 0) {
            struct { char mode, waitv; short relsig, acqsig, frsig; } vm = {0, 0, 0, 0, 0};
            sc3(SYS_ioctl, t, VT_SETMODE, &vm);
            sc3(SYS_ioctl, t, KDSETMODE, 0 /* KD_TEXT */);
            sc1(SYS_close, t);
        }
        die((status & 0x7f) == 0 ? (status >> 8) & 0xff : 128 + (status & 0x7f));
    }
    reset_signals();  // the middle's ignored signals are not aisui's
    // aisui ends with the middle (SIGKILL), so a killed middle never leaves an aisui PID 1 can't see.
    sc2(SYS_prctl, 1 /* PR_SET_PDEATHSIG */, 9);
    if (sc0(SYS_getppid) != middle) die(126);  // the middle ended before prctl
    sc0(SYS_setsid);
    long fd = sc4(SYS_openat, AT_FDCWD, "/dev/tty1", O_RDWR, 0);
    if (fd < 0) die(126);
    sc3(SYS_ioctl, fd, TIOCSCTTY, 1);
    sc2(SYS_dup2, fd, 0);
    sc2(SYS_dup2, fd, 1);
    sc2(SYS_dup2, fd, 2);
    if (fd > 2) sc1(SYS_close, fd);
    // The channel as fd 3, kept across execve; aisui makes it close-on-exec again (rsh_req_take).
    if (sv[1] == 3) sc3(SYS_fcntl, 3, 2 /* F_SETFD */, 0);
    else if (sv[1] >= 0) { sc2(SYS_dup2, sv[1], 3); sc1(SYS_close, sv[1]); }
    close_from(4);  // aisui gets the channel and nothing else PID 1 held
    // --tty2: PID 1's prompt is on tty2, so aisui shows it when it is left (not on a serial console).
    char *argv[] = {"aisui", "--ui", tty2 ? "--tty2" : 0, 0};
    sc3(SYS_execve, "/bin/aisui", argv, ENVP);     // the initramfs's link to /init
    sc3(SYS_execve, "/proc/self/exe", argv, ENVP);
    die(126);
}


// Starts this program again as `aisui --login`, the process that draws the login page, or with out[0]
// 1 on entry as `aisui --setup`, first-boot setup's: stdin is its end of a socket pair, stdout and
// stderr are /dev/null, and it has no terminal. out[0] gets PID 1's end (close-on-exec). Gives the
// pid, or -errno; the caller collects it (rsh_waitpid).
int32_t rsh_login_spawn(int32_t *out, size_t out_len) {
    if (out_len < 1) return -22;
    char *mode = out[0] == 1 ? "--setup" : "--login";
    int sv[2] = {-1, -1};
    long r = sc4(SYS_socketpair, 1 /* AF_UNIX */, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, sv);
    if (r < 0) return (int32_t)r;
    long pid = sc0(SYS_fork);
    if (pid < 0) {
        sc1(SYS_close, sv[0]);
        sc1(SYS_close, sv[1]);
        return (int32_t)pid;
    }
    if (pid == 0) {
        reset_signals();
        sc0(SYS_setsid);
        long null = sc4(SYS_openat, AT_FDCWD, "/dev/null", O_WRONLY | O_CLOEXEC, 0);
        if (null < 0 || sc2(SYS_dup2, sv[1], 0) < 0 || sc2(SYS_dup2, null, 1) < 0 || sc2(SYS_dup2, null, 2) < 0) die(126);
        close_from(3);
        char *argv[] = {"aisui", mode, 0};
        sc3(SYS_execve, "/bin/aisui", argv, ENVP);
        sc3(SYS_execve, "/proc/self/exe", argv, ENVP);
        die(126);
    }
    sc1(SYS_close, sv[1]);
    out[0] = sv[0];
    return (int32_t)pid;
}

// ---- the request channel: aisui's Terminal windows ask PID 1 (src/req.rt) ---------------------
//
// PID 1 makes a socket pair when it starts aisui (rsh_ui_spawn). aisui, and each window's shell
// (rsh_pty_spawn), get it as fd 3 and move it to a close-on-exec fd (rsh_req_take), so no program they
// run holds it. A request is one message carrying two descriptors: a reply socket of its own and the
// window's terminal, which PID 1's child for the request writes to (rsh_req_spawn).

#define SYS_sendmsg 46
#define SYS_recvmsg 47
#define MSG_DONTWAIT 0x40
#define MSG_NOSIGNAL 0x4000
#define MSG_CMSG_CLOEXEC 0x40000000
#define SCM_RIGHTS 1

struct req_iov { void *base; size_t len; };
struct req_msg { void *name; uint32_t namelen; struct req_iov *iov; size_t iovlen; void *control; size_t controllen; int flags; };

// This process's end of the channel once taken (aisui's, or a window shell's), or -1.
static long req_fd = -1;

// Takes fd 3 as the channel when it is a SOCK_SEQPACKET socket: moved to a close-on-exec fd (>= 10),
// fd 3 closed. Gives that fd, or -1 when there is none.
int32_t rsh_req_take(void) {
    int type = 0;
    uint32_t len = sizeof type;
    if (sc5(SYS_getsockopt, 3, SOL_SOCKET, 3 /* SO_TYPE */, &type, &len) < 0 || type != SOCK_SEQPACKET) return -1;
    long fd = sc3(SYS_fcntl, 3, F_DUPFD_CLOEXEC, 10);
    sc1(SYS_close, 3);
    if (fd < 0) return -1;
    req_fd = fd;
    return (int32_t)fd;
}

// This process's end of the channel (rsh_req_take), or -1.
int32_t rsh_req_fd(void) { return (int32_t)req_fd; }

// PID 1: its end of the running aisui's channel, or -1.
int32_t rsh_ui_req(void) { return (int32_t)ui_req; }

// PID 1: closes the channel (it ended: every other end is closed).
void rsh_ui_req_close(void) {
    if (ui_req >= 0) sc1(SYS_close, ui_req);
    ui_req = -1;
}

// Sends `msg` on channel `fd` with a new reply socket and `out_fd` (the terminal PID 1's child writes to).
// Gives this side's end of the reply socket (close-on-exec), or -errno.
int32_t rsh_req_send(int32_t fd, const uint8_t *msg, size_t len, int32_t out_fd) {
    int sv[2] = {-1, -1};
    long r = sc4(SYS_socketpair, 1 /* AF_UNIX */, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, sv);
    if (r < 0) return (int32_t)r;
    struct req_iov v = {(void *)msg, len};
    union { char b[24]; uint64_t align; } c;
    for (int i = 0; i < 24; i++) c.b[i] = 0;
    *(uint64_t *)c.b = 16 + 2 * sizeof(int);  // cmsg_len
    *(int *)(c.b + 8) = SOL_SOCKET;
    *(int *)(c.b + 12) = SCM_RIGHTS;
    *(int *)(c.b + 16) = sv[1];
    *(int *)(c.b + 20) = out_fd;
    struct req_msg h = {0, 0, &v, 1, c.b, 24, 0};
    do r = sc3(SYS_sendmsg, fd, &h, MSG_NOSIGNAL); while (r == -EINTR);
    sc1(SYS_close, sv[1]);
    if (r < 0) { sc1(SYS_close, sv[0]); return (int32_t)r; }
    return sv[0];
}

// PID 1: one waiting request on channel `fd`, without waiting. buf gets the message; out[0] the reply
// socket and out[1] the terminal (close-on-exec; -1 when missing; any more are closed). Gives the
// message's length (0: the channel ended), or -errno (-11: nothing waits; -74: an empty message, its
// descriptors closed: SEQPACKET reads one as 0 too, so only a hung-up socket counts as the end).
int32_t rsh_req_recv(int32_t fd, uint8_t *buf, size_t len, int32_t *out, size_t out_len) {
    if (out_len < 2) return -22;
    out[0] = out[1] = -1;
    struct req_iov v = {buf, len};
    union { char b[64]; uint64_t align; } c;
    for (int i = 0; i < 64; i++) c.b[i] = 0;
    struct req_msg h = {0, 0, &v, 1, c.b, sizeof c.b, 0};
    long r;
    do r = sc3(SYS_recvmsg, fd, &h, MSG_DONTWAIT | MSG_CMSG_CLOEXEC); while (r == -EINTR);
    if (r < 0) return (int32_t)r;
    size_t at = 0;
    int k = 0;
    while (at + 16 <= h.controllen) {
        uint64_t clen = *(uint64_t *)(c.b + at);
        if (clen < 16 || clen > h.controllen - at) break;
        if (*(int *)(c.b + at + 8) == SOL_SOCKET && *(int *)(c.b + at + 12) == SCM_RIGHTS) {
            for (size_t i = 16; i + sizeof(int) <= clen; i += sizeof(int)) {
                int f = *(int *)(c.b + at + i);
                if (k < 2) out[k++] = f; else sc1(SYS_close, f);
            }
        }
        at += (clen + 7) & ~(uint64_t)7;
    }
    if (r == 0) {
        struct { int32_t fd; int16_t events, revents; } p = {fd, 1 /* POLLIN */, 0};
        long q = sc3(SYS_poll, &p, 1, 0);
        if (k == 0 && q > 0 && (p.revents & 0x10 /* POLLHUP */)) return 0;
        for (int i = 0; i < k; i++) { sc1(SYS_close, out[i]); out[i] = -1; }
        return -74;  // EBADMSG
    }
    return (int32_t)r;
}

static long pty_open(uint32_t cols, uint32_t rows, long flags, long *slave);

// PID 1: starts `aisui --req NAME` in its own session to carry out a request: stdin /dev/null, fd 3
// `reply_fd`, stdout and stderr a pseudo-terminal the size of `out_fd` (the window's terminal; 80x24
// if it has none), whose master a relay process copies to `out_fd`. A terminal, so tailscale draws
// its compact QR code. The request's process gets no controlling tty: nothing it leaves running is
// hung up when it ends. The relay drops what it cannot write, so a window closed meanwhile (EIO)
// never stops the request half done. Gives the relay's pid, or -errno; rsh_reap collects it, and it
// collects the request's process.
int32_t rsh_req_spawn(const uint8_t *name, size_t len, int32_t out_fd, int32_t reply_fd) {
    char k[16];
    if (len == 0 || len >= sizeof k) return -22;
    for (size_t i = 0; i < len; i++) k[i] = (char)name[i];
    k[len] = 0;
    long pid = sc0(SYS_fork);
    if (pid != 0) return (int32_t)pid;
    reset_signals();
    sc0(SYS_setsid);
    struct { unsigned short rows, cols, xpixel, ypixel; } ws = {24, 80, 0, 0};
    if (sc3(SYS_ioctl, out_fd, 0x5413 /* TIOCGWINSZ */, &ws) < 0 || ws.cols == 0 || ws.rows == 0) { ws.rows = 24; ws.cols = 80; }
    long pp[2] = {-1, -1};  // master (the relay reads it), slave (the request's stdout and stderr)
    pp[0] = pty_open(ws.cols, ws.rows, 0, &pp[1]);
    if (pp[0] < 0) die(126);
    long work = sc0(SYS_fork);
    if (work < 0) die(126);
    if (work > 0) {
        // The relay: until every writer is gone, copy what comes; once the window fails, drop it.
        struct { void *handler; unsigned long flags; void *restorer; unsigned long mask; } ign = {(void *)1, 0, 0, 0};
        sc4(SYS_rt_sigaction, 13 /* SIGPIPE */, &ign, 0, 8);
        sc1(SYS_close, pp[1]);
        sc1(SYS_close, reply_fd);
        char b[4096];
        int ok = 1;
        for (;;) {
            long n = sc3(SYS_read, pp[0], b, sizeof b);
            if (n == -EINTR) continue;
            if (n <= 0) break;  // EIO: every slave is closed
            for (long at = 0; ok && at < n;) {
                long w = sc3(SYS_write, out_fd, b + at, n - at);
                if (w == -EINTR) continue;
                if (w <= 0) ok = 0; else at += w;
            }
        }
        int status = 0;
        long r;
        do r = sc4(SYS_wait4, work, &status, 0, 0); while (r == -EINTR);
        die(r < 0 ? 126 : ((status & 0x7f) == 0 ? (status >> 8) & 0xff : 128 + (status & 0x7f)));
    }
    sc1(SYS_close, pp[0]);
    long null = sc4(SYS_openat, AT_FDCWD, "/dev/null", O_RDONLY | O_CLOEXEC, 0);
    if (null < 0 || sc2(SYS_dup2, null, 0) < 0 || sc2(SYS_dup2, pp[1], 1) < 0 || sc2(SYS_dup2, pp[1], 2) < 0) die(126);
    if (reply_fd == 3) sc3(SYS_fcntl, 3, 2 /* F_SETFD */, 0);
    else if (sc2(SYS_dup2, reply_fd, 3) < 0) die(126);
    close_from(4);
    char *argv[] = {"aisui", "--req", k, 0};
    sc3(SYS_execve, "/bin/aisui", argv, ENVP);
    sc3(SYS_execve, "/proc/self/exe", argv, ENVP);
    die(126);
}

// KD_GRAPHICS (1) or KD_TEXT (0) on tty1, for the login page. The console stays in VT_AUTO mode, where
// the kernel ignores Ctrl+Alt+Fn while it is in graphics mode. Gives 0, or -errno.
int32_t rsh_tty1_graphics(uint32_t on) {
    long t = sc4(SYS_openat, AT_FDCWD, "/dev/tty1", O_RDWR | O_NOCTTY | O_CLOEXEC, 0);
    if (t < 0) return (int32_t)t;
    long r = sc3(SYS_ioctl, t, KDSETMODE, on ? 1 : 0);
    sc1(SYS_close, t);
    return (int32_t)r;
}

// aisui itself ignores Ctrl+C and Ctrl+\ (SIGINT, SIGQUIT): it leads tty1's foreground group, so
// they would end it along with the command it runs; that command gets them (its signals are reset
// before exec).
void rsh_ui_signals(void) {
    struct { void *handler; unsigned long flags; void *restorer; unsigned long mask; } ign = {(void *)1, 0, 0, 0};
    sc4(SYS_rt_sigaction, 2, &ign, 0, 8);
    sc4(SYS_rt_sigaction, 3, &ign, 0, 8);
}

// 1 if fd 0 is a virtual terminal (not a serial line): the PID 1 prompt may move to tty2.
int32_t rsh_stdin_vt(void) {
    struct { uint16_t active, signal, state; } st = {0, 0, 0};
    return sc3(SYS_ioctl, 0, VT_GETSTATE, &st) >= 0;
}

// 1 while aisui runs.
int32_t rsh_ui_running(void) { return ui_pid > 0; }

// How aisui ended, once: its exit status, 128 + the signal that killed it, or -1 (still running, or
// already read).
int32_t rsh_ui_ended(void) {
    int32_t e = ui_end;
    ui_end = -1;
    return e;
}

// kill(2): signal `sig` to process `pid` (pid > 1 only: never PID 1 itself, nor a group). Gives 0, or -errno.
int32_t rsh_kill(int32_t pid, int32_t sig) {
    if (pid <= 1) return -1;  // EPERM
    return (int32_t)sc2(SYS_kill, pid, sig);
}

// ---- aisui: Terminal windows (pseudo-terminals) ------------------------------------------------

#define TIOCSPTLCK 0x40045431
#define TIOCGPTN 0x80045430
#define TIOCGPTPEER 0x5441
#define TIOCSWINSZ 0x5414
#define O_NONBLOCK 04000
#define O_NOCTTY 0400

// The Terminal window's rsh: not PID 1, and it knows it runs in a window (AIS_PTY: it logs what
// Tim types as the Controller and leaves the mice to aisui).
static const char *const PTY_ENVP[] = {"PATH=/bin:/sbin:/usr/bin:/usr/sbin", "HOME=/root", "TERM=linux",
                                       "DM_DISABLE_UDEV=1", "AIS_PTY=1", 0};

// A new pseudo-terminal of `cols` x `rows` running this program again (/bin/rsh, else /proc/self/exe; no --ui)
// as its own session leader with the terminal as its controlling tty and stdio, signals reset.
// No file size limit here: the shell's own builtins copy and log (it limits the programs it runs,
// rsh_child_fsize). out[0] gets the master (non-blocking, close-on-exec). Gives the
// child's pid, or -errno. The caller reaps it (rsh_waitpid).
// A new pseudo-terminal of `cols` x `rows`: gives the master (close-on-exec, plus `flags`) and puts
// the slave (close-on-exec, not a controlling tty) in *slave; or -errno.
static long pty_open(uint32_t cols, uint32_t rows, long flags, long *slave) {
    long m = sc4(SYS_openat, AT_FDCWD, "/dev/ptmx", O_RDWR | O_NOCTTY | O_CLOEXEC | flags, 0);
    if (m < 0) return m;
    int unlock = 0;
    long r = sc3(SYS_ioctl, m, TIOCSPTLCK, &unlock);
    if (r < 0) { sc1(SYS_close, m); return r; }
    struct { unsigned short rows, cols, xpixel, ypixel; } ws = {(unsigned short)rows, (unsigned short)cols, 0, 0};
    sc3(SYS_ioctl, m, TIOCSWINSZ, &ws);
    // The slave without a path (Linux 4.13); else /dev/pts/N.
    long s = sc3(SYS_ioctl, m, TIOCGPTPEER, O_RDWR | O_NOCTTY | O_CLOEXEC);
    if (s < 0) {
        uint32_t n = 0;
        r = sc3(SYS_ioctl, m, TIOCGPTN, &n);
        if (r < 0) { sc1(SYS_close, m); return r; }
        char path[24] = "/dev/pts/";
        char digits[12];
        int k = 0;
        do { digits[k++] = (char)('0' + n % 10); n /= 10; } while (n && k < 11);
        int at = 9;
        while (k > 0) path[at++] = digits[--k];
        path[at] = 0;
        s = sc4(SYS_openat, AT_FDCWD, path, O_RDWR | O_NOCTTY | O_CLOEXEC, 0);
        if (s < 0) { sc1(SYS_close, m); return s; }
    }
    *slave = s;
    return m;
}

int32_t rsh_pty_spawn(uint32_t cols, uint32_t rows, int32_t *out, size_t out_len) {
    if (out_len < 1) return -22;
    long s = -1;
    long m = pty_open(cols, rows, O_NONBLOCK, &s);
    if (m < 0) return (int32_t)m;
    long pid = sc0(SYS_fork);
    if (pid < 0) {
        sc1(SYS_close, s);
        sc1(SYS_close, m);
        return (int32_t)pid;
    }
    if (pid == 0) {
        reset_signals();  // aisui ignores SIGINT and SIGQUIT; the window's shell starts clean
        sc0(SYS_setsid);
        if (sc3(SYS_ioctl, s, TIOCSCTTY, 0) < 0) die(126);
        sc2(SYS_dup2, s, 0);
        sc2(SYS_dup2, s, 1);
        sc2(SYS_dup2, s, 2);
        if (s > 2) sc1(SYS_close, s);
        // The window's shell may ask PID 1 (rsh_req_send): aisui's channel as its fd 3.
        if (req_fd >= 0) sc2(SYS_dup2, req_fd, 3);
        close_from(req_fd >= 0 ? 4 : 3);  // the window's shell gets no other fd of aisui's
        char *argv[] = {"rsh", 0};
        sc3(SYS_execve, "/bin/rsh", argv, env_set ? pty_vec : PTY_ENVP);  // the initramfs's link to /init (ps shows rsh)
        sc3(SYS_execve, "/proc/self/exe", argv, env_set ? pty_vec : PTY_ENVP);
        die(126);
    }
    sc1(SYS_close, s);
    out[0] = (int32_t)m;
    return (int32_t)pid;
}

// TIOCSWINSZ on a Terminal window's master: the kernel tells its programs (SIGWINCH). 0, or -errno.
int32_t rsh_pty_resize(int32_t fd, uint32_t cols, uint32_t rows) {
    struct { unsigned short rows, cols, xpixel, ypixel; } ws = {(unsigned short)rows, (unsigned short)cols, 0, 0};
    return (int32_t)sc3(SYS_ioctl, fd, TIOCSWINSZ, &ws);
}

// Whether something runs in a Terminal window: 1 while its terminal is in line mode. rsh's prompt
// (and its editor, which is full-screen) reads in raw mode and sets line mode for every command, a
// built-in one too, so this also sees a long cp, which TIOCGPGRP would not: commands stay in the
// shell's process group. The master's TCGETS gives the terminal's settings. 0 at the prompt, or -errno.
int32_t rsh_pty_busy(int32_t fd) {
    uint32_t t[15] = {0};
    long r = sc3(SYS_ioctl, fd, TCGETS, t);
    if (r < 0) return (int32_t)r;
    return (t[3] & ICANON_FLAG) ? 1 : 0;
}

// One write to a (non-blocking) fd: bytes written, or -errno (-11 when it is full).
int32_t rsh_pty_write(int32_t fd, const uint8_t *data, size_t len) {
    long r;
    do r = sc3(SYS_write, fd, data, len); while (r == -EINTR);
    return (int32_t)r;
}

// waitpid(pid, WNOHANG) for a child of this process (pid > 1): its exit status or 128 + signal once
// it has ended, -1 while it runs, or -2 when it is not this process's child (already collected).
int32_t rsh_waitpid(int32_t pid) {
    if (pid <= 1) return -2;
    int status = 0;
    long r;
    do r = sc4(SYS_wait4, pid, &status, WNOHANG, 0); while (r == -EINTR);
    if (r == 0) return -1;
    if (r < 0) return -2;
    return (status & 0x7f) == 0 ? (status >> 8) & 0xff : 128 + (status & 0x7f);
}

// As rsh_wait2, also waiting on up to 8 pseudo-terminal masters. Gives -1 on error, 0 on
// timeout, else bits: 1 fd_a is readable (or closed), 2 a mouse is, 4 a master is; or 8 alone:
// aisui's console came back to the front (rsh_vt_back has not been called since).
int32_t rsh_wait3(int32_t fd_a, const int32_t *mice, size_t n, const int32_t *ptys, size_t k, uint32_t ms) {
    struct { int32_t fd; int16_t events, revents; } p[17];
    if (n > 8) n = 8;
    if (k > 8) k = 8;
    p[0].fd = fd_a; p[0].events = 1; p[0].revents = 0;
    for (size_t i = 0; i < n; i++) { p[1 + i].fd = mice[i]; p[1 + i].events = 1; p[1 + i].revents = 0; }
    for (size_t i = 0; i < k; i++) { p[1 + n + i].fd = ptys[i]; p[1 + n + i].events = 1; p[1 + n + i].revents = 0; }
    // As poll_ms, but a console coming back (vt_back) ends the wait at once with 8.
    long end = mono_ms() + (long)ms, left = (long)ms, r;
    for (;;) {
        if (vt_back) return 8;
        r = sc3(SYS_poll, p, (long)(1 + n + k), left);
        if (r != -EINTR) break;
        left = end - mono_ms();
        if (left < 0) left = 0;
    }
    if (r < 0) return -1;
    if (r == 0) return 0;
    int32_t bits = p[0].revents ? 1 : 0;
    for (size_t i = 0; i < n; i++) if (p[1 + i].revents) bits |= 2;
    for (size_t i = 0; i < k; i++) if (p[1 + n + i].revents) bits |= 4;
    return bits;
}

// ---- the browser (docs/superpowers/specs/2026-12-26-browser-design.md, milestone 1) -------------

#define SYS_chdir 80
#define SYS_umask 95
#define SYS_setgroups 116
#define SYS_setresuid 117
#define SYS_setresgid 119
#define SYS_chroot 161
#define SYS_mknodat 259
#define SYS_fchownat 260
#define SYS_fchmodat 268
#define SYS_fchmodat2 452
#define AT_SYMLINK_NOFOLLOW 0x100
#define SYS_close_range 436
#define SYS_clone 56
#define SYS_pivot_root 155
#define MNT_DETACH 2
#define PR_CAPBSET_DROP 24
#define CAP_CHOWN 0
#define CAP_SYS_TTY_CONFIG 26
#define MS_RDONLY 1
#define MS_NOSUID 2
#define MS_NODEV 4
#define MS_NOEXEC 8
#define MS_REMOUNT 32
#define MS_BIND 4096
#define MS_MOVE 8192
#define MS_REC 16384
#define MS_PRIVATE (1 << 18)
#define CLONE_NEWNS 0x00020000
#define CLONE_NEWUTS 0x04000000
#define CLONE_NEWIPC 0x08000000
#define CLONE_NEWPID 0x20000000
#define PR_SET_NO_NEW_PRIVS 38
#define LOOP_CTL_GET_FREE 0x4C82
#define LOOP_CONFIGURE 0x4C0A

// Attaches `file` read-only to a free loop device and mounts it at `target` as squashfs, read-only,
// nodev, nosuid. The loop device goes away by itself when it is unmounted (autoclear). Gives 0, or -errno.
int32_t rsh_loop_mount(const uint8_t *file, size_t file_len, const uint8_t *target, size_t target_len) {
    char f[PATH_MAX_LEN], t[PATH_MAX_LEN], dev[32] = "/dev/loop";
    if (!to_path(f, file, file_len) || !to_path(t, target, target_len)) return -22;
    long ffd = sc4(SYS_openat, AT_FDCWD, f, O_RDONLY | O_CLOEXEC, 0);
    if (ffd < 0) return (int32_t)ffd;
    long ctl = sc4(SYS_openat, AT_FDCWD, "/dev/loop-control", O_RDWR | O_CLOEXEC, 0);
    long n = ctl < 0 ? ctl : sc2(SYS_ioctl, ctl, LOOP_CTL_GET_FREE);
    if (ctl >= 0) sc1(SYS_close, ctl);
    if (n < 0) { sc1(SYS_close, ffd); return (int32_t)n; }
    // "/dev/loop" + the number.
    char num[12];
    int k = 0;
    do { num[k++] = (char)('0' + n % 10); n /= 10; } while (n && k < 11);
    int at = 9;
    while (k) dev[at++] = num[--k];
    dev[at] = 0;
    long lfd = sc4(SYS_openat, AT_FDCWD, dev, O_RDONLY | O_CLOEXEC, 0);
    if (lfd < 0) { sc1(SYS_close, ffd); return (int32_t)lfd; }
    // struct loop_config: fd, block_size, struct loop_info64 (lo_flags at byte 52 of it), reserved.
    uint8_t cfg[8 + 232 + 64];
    zero(cfg, sizeof cfg);
    *(uint32_t *)cfg = (uint32_t)ffd;
    *(uint32_t *)(cfg + 8 + 52) = 1 /* LO_FLAGS_READ_ONLY */ | 4 /* LO_FLAGS_AUTOCLEAR */;
    long r = sc3(SYS_ioctl, lfd, LOOP_CONFIGURE, cfg);
    sc1(SYS_close, ffd);
    if (r < 0) { sc1(SYS_close, lfd); return (int32_t)r; }
    r = sc5(SYS_mount, dev, t, "squashfs", MS_RDONLY | MS_NODEV | MS_NOSUID, 0);
    sc1(SYS_close, lfd);  // autoclear: the device stays while it is mounted
    return (int32_t)r;
}

// chown and chmod one path (the DRM render node for the browser's group; no udev here). 0 or -errno.
int32_t rsh_chown(const uint8_t *path, size_t path_len, uint32_t uid, uint32_t gid, uint32_t mode) {
    char p[PATH_MAX_LEN];
    if (!to_path(p, path, path_len)) return -22;
    // Never through a symbolic link (fix3 review M1): the web user owns the profile, and could leave a
    // link where a folder was for PID 1 to hand the target over. On a link: lchown, then EOPNOTSUPP.
    long r = sc5(SYS_fchownat, AT_FDCWD, p, uid, gid, AT_SYMLINK_NOFOLLOW);
    if (r == 0) r = sc4(SYS_fchmodat2, AT_FDCWD, p, mode, AT_SYMLINK_NOFOLLOW);
    return (int32_t)r;
}

// The jail's processes, by slot (0 seatd, 1 cage): pid while running, and how each ended, read once
// (rsh_reap fills it in, as for aisui).
#define JAIL_SLOTS 2
static long jail_pid[JAIL_SLOTS] = {0, 0};
static int32_t jail_end[JAIL_SLOTS] = {-1, -1};

// Chromium's CDP pipe (--remote-debugging-pipe), PID 1's ends: it writes to cdp_w (Chromium's fd 3)
// and holds cdp_r (Chromium's fd 4) open so Chromium's replies never hit a closed pipe. Both are
// close-on-exec, so no other child of PID 1 gets them.
static long cdp_w = -1, cdp_r = -1;

void rsh_cdp_close(void) {
    if (cdp_w >= 0) sc1(SYS_close, cdp_w);
    if (cdp_r >= 0) sc1(SYS_close, cdp_r);
    cdp_w = cdp_r = -1;
}

// Writes `msg` to Chromium's pipe without blocking. Gives the bytes written, or -errno (-9 EBADF: no
// pipe).
int32_t rsh_cdp_send(const uint8_t *msg, size_t len) {
    if (cdp_w < 0) return -9;
    return (int32_t)sc3(SYS_write, cdp_w, msg, len);
}

static void jail_reaped(long p, int status) {
    for (int i = 0; i < JAIL_SLOTS; i++) {
        if (p == jail_pid[i]) {
            jail_pid[i] = 0;
            jail_end[i] = (status & 0x7f) == 0 ? (status >> 8) & 0xff : 128 + (status & 0x7f);
        }
    }
}

int32_t rsh_jail_pid(uint32_t slot) { return slot < JAIL_SLOTS ? (int32_t)jail_pid[slot] : 0; }

int32_t rsh_jail_ended(uint32_t slot) {
    if (slot >= JAIL_SLOTS) return -1;
    int32_t e = jail_end[slot];
    jail_end[slot] = -1;
    return e;
}

// In the jail's child: says what failed (to the log) and ends.
static __attribute__((noreturn)) void jail_fail(const char *what, long err) {
    say("rsh jail: ");
    say(what);
    say(err == -2 ? ": not found\n" : err == -13 || err == -1 ? ": not permitted\n" : ": failed\n");
    die(127);
}

static void jail_path(char *dst, const char *root, const char *rel) {
    size_t i = 0;
    for (; root[i] && i < PATH_MAX_LEN - 1; i++) dst[i] = root[i];
    for (size_t k = 0; rel[k] && i < PATH_MAX_LEN - 1; k++) dst[i++] = rel[k];
    dst[i] = 0;
}

static void jail_mount(const char *root, const char *src, const char *rel, const char *type, unsigned long fl, const char *data) {
    char p[PATH_MAX_LEN];
    jail_path(p, root, rel);
    long r = sc5(SYS_mount, src, p, type, fl, data);
    if (r < 0) jail_fail(rel, r);
}

// The jail's /dev is nodev: PID 1 makes each device node in /run/ais/jaildev (on the rootfs, where
// nodes work) and binds that one node over an empty file in the jail's /dev.
static void jail_node(const char *root, const char *rel, unsigned mode, unsigned major, unsigned minor) {
    char src[PATH_MAX_LEN], p[PATH_MAX_LEN];
    sc3(SYS_mkdirat, AT_FDCWD, "/run/ais/jaildev", 0700);
    jail_path(src, "/run/ais/jaildev", rel + 4);  // rel is "/dev/NAME"
    long r = sc4(SYS_mknodat, AT_FDCWD, src, 0020000 /* S_IFCHR */ | mode, (major << 8) | (minor & 0xff) | ((minor & ~0xffu) << 12));
    if (r < 0 && r != -17) jail_fail(rel, r);  // EEXIST: made by an earlier start
    jail_path(p, root, rel);
    long f = sc4(SYS_openat, AT_FDCWD, p, O_WRONLY | O_CREAT | O_CLOEXEC, 0600);
    if (f < 0) jail_fail(rel, f);
    sc1(SYS_close, f);
    if ((r = sc5(SYS_mount, src, p, 0, MS_BIND, 0)) < 0) jail_fail(rel, r);
}

// Binds the host's /sys/NAME read-only into the jail's /sys.
static void jail_sys(const char *root, const char *rel) {
    char p[PATH_MAX_LEN];
    jail_path(p, root, rel);
    sc3(SYS_mkdirat, AT_FDCWD, p, 0755);
    long r = sc5(SYS_mount, rel, p, 0, MS_BIND | MS_REC, 0);
    if (r >= 0) r = sc5(SYS_mount, 0, p, 0, MS_REMOUNT | MS_BIND | MS_RDONLY | MS_NOSUID | MS_NODEV | MS_NOEXEC, 0);
    if (r < 0) jail_fail(rel, r);
}

static void jail_dir(const char *root, const char *rel, unsigned mode) {
    char p[PATH_MAX_LEN];
    jail_path(p, root, rel);
    sc3(SYS_mkdirat, AT_FDCWD, p, mode);
}

// Splits NUL-separated words (ended by an empty word, as rsh_spawn takes them) into list[]. Gives the
// count, or -1.
static int split_words(const uint8_t *w, size_t len, char **list, int max) {
    if (len == 1 && w[0] == 0) { list[0] = 0; return 0; }
    if (len < 2 || w[len - 1] != 0 || w[len - 2] != 0) return -1;
    int n = 0;
    size_t i = 0;
    while (i < len && w[i] != 0) {
        if (n >= max) return -1;
        list[n++] = (char *)&w[i];
        while (i < len && w[i] != 0) i++;
        i++;
    }
    list[n] = 0;
    return n;
}

// The browser's own vault folders, bound into the web jail (spec section 5).
#define WEB_PROFILE "/vault/browser/profile"
#define WEB_DOWNLOADS "/vault/downloads"
#define WEB_UPLOADS "/vault/uploads"

// Binds `src` over `rel` in the jail, then remounts the bind with `fl` (nosuid, nodev, ...).
static void jail_bind(const char *root, const char *src, const char *rel, unsigned long fl) {
    char p[PATH_MAX_LEN];
    jail_path(p, root, rel);
    long r = sc5(SYS_mount, src, p, 0, MS_BIND, 0);
    if (r >= 0) r = sc5(SYS_mount, 0, p, 0, MS_REMOUNT | MS_BIND | fl, 0);
    if (r < 0) jail_fail(rel, r);
}

#define SYS_rt_sigtimedwait 128

// The jail's PID 1 stays a tiny init (fix3): cage reaps only its own child, so whatever else ends
// in the namespace (Chromium's double-forked helpers) would stay a zombie under it. This forks; the
// child returns (and execs the program), and the parent never does: it reaps every process that
// ends in the namespace, passes SIGTERM, SIGINT and SIGHUP from PID 1 on to the program (a
// namespace's init gets signals from outside only while it waits for them, as here) and ends with
// the program's status (128 + signal for a signal), which ends the namespace too.
void rsh_jail_init(void) {
    unsigned long set = (1UL << (1 - 1)) | (1UL << (2 - 1)) | (1UL << (15 - 1)) | (1UL << (17 - 1));
    sc4(SYS_rt_sigprocmask, 0 /* SIG_BLOCK */, &set, 0, 8);
    long child = sc5(SYS_clone, 17 /* SIGCHLD */, 0, 0, 0, 0);
    if (child < 0) jail_fail("jail init", child);
    if (child == 0) {
        unsigned long none = 0;
        sc4(SYS_rt_sigprocmask, 2 /* SIG_SETMASK */, &none, 0, 8);
        return;
    }
    sc3(SYS_close_range, 3, ~0u, 0);  // the CDP pipe is the program's alone
    for (;;) {
        uint8_t info[128];
        long sig = sc4(SYS_rt_sigtimedwait, &set, info, 0, 8);
        if (sig == 17) {
            int status = 0;
            long p;
            while ((p = sc4(SYS_wait4, -1, &status, 1 /* WNOHANG */, 0)) > 0) {
                if (p == child) die((status & 0x7f) == 0 ? (status >> 8) & 0xff : 128 + (status & 0x7f));
            }
        } else if (sig > 0) {
            sc2(SYS_kill, child, sig);
        }
    }
}

// Starts `argv` (absolute path in the squashfs) in a jail (spec section 3): new mount, PID, IPC and UTS
// namespaces (the network is shared); root = the squashfs mounted at /run/ais/browser, by pivot_root;
// /run = PID 1's /run/ais/web; a new nodev /dev with only null, zero, full, random, urandom, tty, pts
// and dri (and with `seat`, tty0, tty3 and input, for seatd); a new /proc (only its pid entries for
// seatd); /sys = read-only binds of
// /sys/devices, /sys/class and /sys/dev only (what libudev, libinput and mesa read); tmpfs /tmp (64 MiB)
// and /dev/shm (512 MiB). It joins the cgroup /sys/fs/cgroup/browser. For uid != 0 it takes uid and gid
// `uid` with the one supplementary group 1101 (render). For uid 0 (seatd) it keeps root but drops every
// capability from the bounding set except CAP_SYS_TTY_CONFIG (VT ioctls on tty3) and CAP_CHOWN (seatd
// gives its socket to group web). Both get no_new_privs. For uid != 0 (cage and Chromium, milestone 2)
// the jail also has /home/web = /vault/browser/profile, /home/web/Downloads = /vault/downloads and
// /home/web/Uploads = /vault/uploads (read-only)
// (read-write, nosuid, nodev), /etc/resolv.conf = the host's (read-only), and a fresh CDP pipe on fds 3
// (Chromium reads) and 4 (Chromium writes), whose other ends PID 1 keeps (rsh_cdp_send). seatd's
// /dev/input is read-only (it opens nodes, it must not chown them). Every other descriptor is closed;
// stdout and stderr go to `log` (appended). `env`: NUL-separated, like argv. Recorded in `slot`. Gives
// the pid, or -errno.
int32_t rsh_jail_spawn(const uint8_t *words, size_t words_len, const uint8_t *env, size_t env_len,
                       uint32_t uid, uint32_t seat, const uint8_t *log, size_t log_len, uint32_t slot) {
    char *argv[MAX_ARGS + 1], *envp[MAX_ARGS + 1];
    char log_path[PATH_MAX_LEN];
    if (slot >= JAIL_SLOTS || jail_pid[slot] > 0) return -16;  // EBUSY
    if (split_words(words, words_len, argv, MAX_ARGS) < 1 || argv[0][0] != '/') return -22;
    if (split_words(env, env_len, envp, MAX_ARGS) < 0) return -22;
    if (!to_path(log_path, log, log_len)) return -22;
    int to[2] = {-1, -1}, from[2] = {-1, -1};
    if (uid != 0) {
        rsh_cdp_close();
        long e = sc2(SYS_pipe2, to, O_CLOEXEC);
        if (e >= 0) e = sc2(SYS_pipe2, from, O_CLOEXEC);
        if (e < 0) {
            if (to[0] >= 0) { sc1(SYS_close, to[0]); sc1(SYS_close, to[1]); }
            return (int32_t)e;
        }
    }
    long pid = sc5(SYS_clone, 17 /* SIGCHLD */ | CLONE_NEWNS | CLONE_NEWPID | CLONE_NEWIPC | CLONE_NEWUTS, 0, 0, 0, 0);
    if (pid != 0 && uid != 0) {
        sc1(SYS_close, to[0]);
        sc1(SYS_close, from[1]);
        if (pid < 0) {
            sc1(SYS_close, to[1]);
            sc1(SYS_close, from[0]);
        } else {
            cdp_w = to[1];
            cdp_r = from[0];
            sc3(SYS_fcntl, cdp_w, 4 /* F_SETFL */, O_NONBLOCK);  // PID 1 never waits on Chromium
        }
    }
    if (pid < 0) return (int32_t)pid;
    if (pid > 0) {
        jail_pid[slot] = pid;
        jail_end[slot] = -1;
        return (int32_t)pid;
    }
    // The child: PID 1 of its own PID namespace.
    reset_signals();
    sc0(SYS_setsid);
    long null = sc4(SYS_openat, AT_FDCWD, "/dev/null", O_RDONLY | O_CLOEXEC, 0);
    if (null >= 0) sc2(SYS_dup2, null, 0);
    long lf = sc4(SYS_openat, AT_FDCWD, log_path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
    if (lf >= 0) { sc2(SYS_dup2, lf, 1); sc2(SYS_dup2, lf, 2); }
    long cg = sc4(SYS_openat, AT_FDCWD, "/sys/fs/cgroup/browser/cgroup.procs", O_WRONLY | O_CLOEXEC, 0);
    if (cg < 0 || sc3(SYS_write, cg, "0", 1) != 1) jail_fail("cgroup browser", cg < 0 ? cg : -1);
    sc1(SYS_close, cg);
    sc1(SYS_umask, 022);
    const char *R = "/run/ais/browser";
    long r = sc5(SYS_mount, 0, "/", 0, MS_REC | MS_PRIVATE, 0);
    if (r < 0) jail_fail("private mounts", r);
    // 256m: Chromium's HTTP cache (160 MB) lives here (fix3).
    jail_mount(R, "tmpfs", "/tmp", "tmpfs", MS_NOSUID | MS_NODEV, "size=256m,mode=1777");
    jail_mount(R, "tmpfs", "/dev", "tmpfs", MS_NOSUID | MS_NODEV | MS_NOEXEC, "size=64k,mode=0755");
    jail_node(R, "/dev/null", 0666, 1, 3);
    jail_node(R, "/dev/zero", 0666, 1, 5);
    jail_node(R, "/dev/full", 0666, 1, 7);
    jail_node(R, "/dev/random", 0666, 1, 8);
    jail_node(R, "/dev/urandom", 0666, 1, 9);
    jail_node(R, "/dev/tty", 0666, 5, 0);
    jail_dir(R, "/dev/shm", 01777);
    jail_mount(R, "tmpfs", "/dev/shm", "tmpfs", MS_NOSUID | MS_NODEV, "size=512m,mode=1777");
    jail_dir(R, "/dev/pts", 0755);
    jail_mount(R, "devpts", "/dev/pts", "devpts", MS_NOSUID | MS_NOEXEC, "newinstance,ptmxmode=0666,mode=0620");
    {
        char p[PATH_MAX_LEN];
        jail_path(p, R, "/dev/ptmx");
        sc3(266 /* SYS_symlinkat */, "pts/ptmx", AT_FDCWD, p);
    }
    jail_dir(R, "/dev/dri", 0755);
    jail_mount(R, "/dev/dri", "/dev/dri", 0, MS_BIND, 0);
    if (seat) {
        jail_node(R, "/dev/tty0", 0600, 4, 0);
        jail_node(R, "/dev/tty3", 0600, 4, 3);
        jail_dir(R, "/dev/input", 0755);
        jail_bind(R, "/dev/input", "/dev/input", MS_RDONLY | MS_NOSUID | MS_NOEXEC);
    } else {
        jail_bind(R, WEB_PROFILE, "/home/web", MS_NOSUID | MS_NODEV);
        jail_bind(R, WEB_DOWNLOADS, "/home/web/Downloads", MS_NOSUID | MS_NODEV);
        // Files to attach in a web page (fix3): Chromium may read them, never change them.
        jail_bind(R, WEB_UPLOADS, "/home/web/Uploads", MS_RDONLY | MS_NOSUID | MS_NODEV | MS_NOEXEC);
        jail_bind(R, "/etc/resolv.conf", "/etc/resolv.conf", MS_RDONLY | MS_NOSUID | MS_NODEV | MS_NOEXEC);
    }
    // seatd is root: subset=pid hides /proc/sys, /proc/sysrq-trigger and the like, which root may
    // write with no capability at all.
    jail_mount(R, "proc", "/proc", "proc", MS_NOSUID | MS_NODEV | MS_NOEXEC, seat ? "subset=pid" : 0);
    jail_mount(R, "tmpfs", "/sys", "tmpfs", MS_NOSUID | MS_NODEV | MS_NOEXEC, "size=16k,mode=0755");
    jail_sys(R, "/sys/devices");
    jail_sys(R, "/sys/class");
    jail_sys(R, "/sys/dev");
    jail_mount(R, 0, "/sys", 0, MS_REMOUNT | MS_RDONLY | MS_NOSUID | MS_NODEV | MS_NOEXEC, 0);
    jail_mount(R, "/run/ais/web", "/run", 0, MS_BIND, 0);
    // The squashfs becomes / by pivot_root. pivot_root refuses while / is the initramfs's rootfs (it has
    // no parent mount), so first a small tmpfs is moved over / and chrooted into, with the squashfs (and
    // everything mounted in it) bound at /root; then pivot_root(".", ".") from /root and a detach of the
    // old root leave the squashfs as / with nothing else above it.
    const char *T = "/run/ais/jail";
    sc3(SYS_mkdirat, AT_FDCWD, T, 0700);
    jail_mount(T, "tmpfs", "", "tmpfs", MS_NOSUID | MS_NODEV | MS_NOEXEC, "size=4k,mode=0700");
    jail_dir(T, "/root", 0755);
    jail_mount(T, R, "/root", 0, MS_BIND | MS_REC, 0);
    if ((r = sc1(SYS_chdir, T)) < 0) jail_fail("chdir", r);
    if ((r = sc5(SYS_mount, T, "/", 0, MS_MOVE, 0)) < 0) jail_fail("move root", r);
    if ((r = sc1(SYS_chroot, ".")) < 0) jail_fail("chroot", r);
    if ((r = sc1(SYS_chdir, "/root")) < 0) jail_fail("chdir", r);
    if ((r = sc2(SYS_pivot_root, ".", ".")) < 0) jail_fail("pivot_root", r);
    if ((r = sc2(SYS_umount2, ".", MNT_DETACH)) < 0) jail_fail("detach old root", r);
    sc1(SYS_chdir, "/");
    if (uid != 0) {
        uint32_t groups[1] = {1101};
        if ((r = sc2(SYS_setgroups, 1, groups)) < 0) jail_fail("setgroups", r);
        if ((r = sc3(SYS_setresgid, uid, uid, uid)) < 0) jail_fail("setresgid", r);
        if ((r = sc3(SYS_setresuid, uid, uid, uid)) < 0) jail_fail("setresuid", r);
        if ((r = sc5(SYS_prctl, PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0)) < 0) jail_fail("no_new_privs", r);
    } else {
        if ((r = sc2(SYS_setgroups, 0, 0)) < 0) jail_fail("setgroups", r);
        for (long c = 0; c < 64; c++) {
            if (c == CAP_CHOWN || c == CAP_SYS_TTY_CONFIG) continue;
            r = sc5(SYS_prctl, PR_CAPBSET_DROP, c, 0, 0, 0);
            if (r == -22) break;  // past the kernel's last capability
            if (r < 0) jail_fail("drop capabilities", r);
        }
        if ((r = sc5(SYS_prctl, PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0)) < 0) jail_fail("no_new_privs", r);
    }
    if (uid != 0) {
        // The CDP pipe to fds 3 and 4 (dup2 clears close-on-exec); first above 10, so neither end is
        // already 3 or 4 when the other is moved.
        long a = sc3(SYS_fcntl, to[0], 0 /* F_DUPFD */, 10), b = sc3(SYS_fcntl, from[1], 0 /* F_DUPFD */, 10);
        if (a < 0 || b < 0 || sc2(SYS_dup2, a, 3) < 0 || sc2(SYS_dup2, b, 4) < 0) jail_fail("cdp pipe", a < 0 ? a : b);
        sc3(SYS_close_range, 5, ~0u, 0);
    } else {
        sc3(SYS_close_range, 3, ~0u, 0);
    }
    rsh_jail_init();
    r = sc3(SYS_execve, argv[0], argv, envp);
    jail_fail(argv[0], r);
}

// Mounts `source` at `target` as `fstype`, read-only, nosuid, nodev, noexec (a USB stick that only
// gives a file). With `shared`, only this mount is read-only and the filesystem itself stays
// writable, so another read-write mount of it (link.rt's key file, on the boot partition) still
// works. Gives 0, or -errno.
int32_t rsh_mount_ro(const uint8_t *source, size_t source_len, const uint8_t *target, size_t target_len,
                     const uint8_t *fstype, size_t fstype_len, uint32_t shared) {
    char s[PATH_MAX_LEN], t[PATH_MAX_LEN], f[PATH_MAX_LEN];
    if (!to_path(s, source, source_len) || !to_path(t, target, target_len) || !to_path(f, fstype, fstype_len))
        return -22;
    if (!shared) return (int32_t)sc5(SYS_mount, s, t, f, MS_RDONLY | MS_NOSUID | MS_NODEV | MS_NOEXEC, 0);
    long r = sc5(SYS_mount, s, t, f, MS_NOSUID | MS_NODEV | MS_NOEXEC, 0);
    if (r < 0) return (int32_t)r;
    r = sc5(SYS_mount, 0, t, 0, MS_REMOUNT | MS_BIND | MS_RDONLY | MS_NOSUID | MS_NODEV | MS_NOEXEC, 0);
    if (r < 0) sc2(SYS_umount2, t, 0);
    return (int32_t)r;
}

// ---- Unix SEQPACKET sockets: aisd, ais-agent, ais-exec and aisui's approval socket (traditional-base
// spec 2.2, 2.3). One message per record; the peer's uid and pid come from SO_PEERCRED. ----
#define SYS_unlink 87
#define SYS_chmod_ 90
#define AF_UNIX_ 1
#define SOCK_SEQPACKET_ 5
#define SO_PEERCRED_ 17
#define MSG_TRUNC_ 0x20
#define MSG_DONTWAIT_ 0x40
#define MSG_MAX_ 0x7fffffff  // a length must fit the int32_t it is returned in
struct sun_ { uint16_t family; char path[108]; };
static int sun_fill(struct sun_ *a, const uint8_t *path, size_t len) {
    if (len == 0 || len >= sizeof a->path) return -36;  // ENAMETOOLONG
    a->family = AF_UNIX_;
    for (size_t i = 0; i < len; i++) { if (!path[i]) return -22; a->path[i] = (char)path[i]; }
    a->path[len] = 0;
    return 0;
}
static int poll1(int fd, uint32_t ms) {
    struct { int32_t fd; int16_t ev, rev; } p = { fd, 1 /* POLLIN */, 0 };
    long r = poll_ms(&p, 1, ms);
    return r < 0 ? (int)r : r == 0 ? -110 : 0;
}
// Only in a folder no other user can write: it replaces whatever is at `path`, and chmod follows links.
// Non-blocking, so accept after poll can't hang on a connection that went away.
int32_t rsh_unix_listen(const uint8_t *path, size_t len, uint32_t mode) {
    struct sun_ a; int r = sun_fill(&a, path, len);
    if (r < 0) return r;
    long s = sc3(SYS_socket, AF_UNIX_, SOCK_SEQPACKET_ | SOCK_CLOEXEC | 04000 /* SOCK_NONBLOCK */, 0);
    if (s < 0) return (int32_t)s;
    sc1(SYS_unlink, a.path);  // a stale socket from a crash
    long old = sc1(SYS_umask, 0777);  // born with no access: no one connects before the chmod
    long e = sc3(SYS_bind, s, &a, sizeof a);
    sc1(SYS_umask, old);
    if (e >= 0) e = sc2(SYS_chmod_, a.path, mode & 07777);  // a socket's mode is its path's
    if (e >= 0) e = sc2(SYS_listen, s, 16);
    if (e < 0) { sc1(SYS_close, s); return (int32_t)e; }
    return (int32_t)s;
}
int32_t rsh_peer_cred(int32_t fd, uint32_t *cred, size_t cred_len) {
    struct { int32_t pid; uint32_t uid, gid; } uc = {0, 0, 0};
    uint32_t sl = sizeof uc;
    if (cred_len < 2 || sc5(SYS_getsockopt, fd, SOL_SOCKET, SO_PEERCRED_, &uc, &sl) < 0) return -13;
    cred[0] = uc.uid; cred[1] = (uint32_t)uc.pid;
    return 0;
}
int32_t rsh_unix_accept(int32_t fd, uint32_t ms, uint32_t *cred, size_t cred_len) {
    int r = poll1(fd, ms);
    if (r < 0) return r;
    long c = sc4(SYS_accept4, fd, 0, 0, SOCK_CLOEXEC);
    if (c < 0) return (int32_t)c;
    if (rsh_peer_cred((int32_t)c, cred, cred_len) < 0) { sc1(SYS_close, c); return -13; }
    return (int32_t)c;
}
// Opens (creating, 0600) `path` and takes an exclusive flock without waiting: the fd (held until
// exit; close-on-exec), -11 (EAGAIN) if another process holds it, or -errno.
int32_t rsh_lock(const uint8_t *path, size_t len) {
    char p[256];
    if (len == 0 || len >= sizeof p) return -36;
    for (size_t i = 0; i < len; i++) { if (!path[i]) return -22; p[i] = (char)path[i]; }
    p[len] = 0;
    long fd = sc4(SYS_openat, AT_FDCWD, p, O_RDWR | O_CREAT | O_CLOEXEC, 0600);
    if (fd < 0) return (int32_t)fd;
    long r = sc2(SYS_flock, fd, LOCK_EX | LOCK_NB);
    if (r < 0) { sc1(SYS_close, fd); return (int32_t)r; }
    return (int32_t)fd;
}
int32_t rsh_unix_connect(const uint8_t *path, size_t len) {
    struct sun_ a; int r = sun_fill(&a, path, len);
    if (r < 0) return r;
    long s = sc3(SYS_socket, AF_UNIX_, SOCK_SEQPACKET_ | SOCK_CLOEXEC, 0);
    if (s < 0) return (int32_t)s;
    long e = sc3(SYS_connect, s, &a, sizeof a);
    if (e < 0) { sc1(SYS_close, s); return (int32_t)e; }
    return (int32_t)s;
}
int32_t rsh_msg_send(int32_t fd, const uint8_t *msg, size_t len) {
    if (len > MSG_MAX_) return -90;  // EMSGSIZE
    return (int32_t)sc6(SYS_sendto, fd, (long)msg, (long)len, 0x4000 /* MSG_NOSIGNAL */, 0, 0);
}
int32_t rsh_msg_recv(int32_t fd, uint8_t *buf, size_t len, uint32_t ms) {
    if (len > MSG_MAX_) len = MSG_MAX_;
    int r = poll1(fd, ms);
    if (r < 0) return r;
    // MSG_TRUNC: the record's real length, so a too-long one is refused (and consumed), not cut.
    long n = sc6(SYS_recvfrom, fd, (long)buf, (long)len, MSG_TRUNC_ | MSG_DONTWAIT_, 0, 0);
    if (n < 0) return (int32_t)n;
    return (size_t)n > len ? -90 : (int32_t)n;
}
int32_t rsh_wait_any(const int32_t *fds, size_t n, uint32_t ms) {
    struct { int32_t fd; int16_t ev, rev; } p[16];
    if (n == 0 || n > 16) return -22;
    for (size_t i = 0; i < n; i++) { p[i].fd = fds[i]; p[i].ev = 1; p[i].rev = 0; }
    long r = poll_ms(p, (long)n, ms);
    if (r < 0) return (int32_t)r;
    if (r == 0) return -110;
    for (size_t i = 0; i < n; i++) if (p[i].rev) return (int32_t)i;
    return -110;
}

// Marks `fd` close-on-exec (systemd's passed fd 3 is not). 0, or -errno.
int32_t rsh_cloexec(int32_t fd) {
    long r = sc3(SYS_fcntl, fd, 2 /* F_SETFD */, 1 /* FD_CLOEXEC */);
    return r < 0 ? (int32_t)r : 0;
}
