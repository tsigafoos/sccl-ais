#!/usr/bin/env python3
"""Milestone T1 acceptance in QEMU (traditional-base spec section 14), end to end:

  python3 -I tests/qemu/t1.py out/ais-installer-DATE-x86_64.iso

QEMU q35 + OVMF, 3 GiB RAM. Disks are image FILES under /tmp/ais-t1-qemu only: a 64 GiB qcow2 on an
emulated NVMe controller (the target; NVMe has a model name to confirm with, as the Surface's SSD) and
an 8 GiB virtio qcow2 (must be refused: too small). Nothing here opens a real drive.

Phase A, booted from the installer ISO: refusals, the plan-only mode writes nothing, a wrong typed model
name writes nothing, then a real install. Phase B, the installed disk: stock text LUKS prompt, tty login,
`ais drift` clean, `pacman -S` makes a pre/post pair and a Limine entry. Phase C: that entry boots (on
its RAM overlay) and the package is not there. Serial logs go to /tmp/ais-t1-qemu/serial-*.log.
"""
import os
import re
import shutil
import socket
import subprocess
import sys
import time

W = "/tmp/ais-t1-qemu"
CODE = "ais-test-code-1"
USER = "tim"
OVMF_CODE = "/usr/share/edk2/x64/OVMF_CODE.4m.fd"
OVMF_VARS = "/usr/share/edk2/x64/OVMF_VARS.4m.fd"
PS1 = "AISPS> "
PROXY_PORT = 8723
DATE = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "pkg", "archive.date")).read().strip()
results = []


def ok(name, cond, detail=""):
    results.append((name, bool(cond)))
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else "\n     " + detail[-1500:]), flush=True)
    return cond


class VM:
    def __init__(self, tag, iso=None, dup=False, extra=()):
        self.log = open(f"{W}/serial-{tag}.log", "wb")
        self.buf = b""
        ser, mon = f"{W}/serial.sock", f"{W}/monitor.sock"
        for s in (ser, mon):
            if os.path.exists(s):
                os.unlink(s)
        cmd = ["qemu-system-x86_64", "-enable-kvm", "-machine", "q35", "-cpu", "host", "-m", "3072", "-smp", "4",
               "-drive", f"if=pflash,format=raw,readonly=on,file={OVMF_CODE}",
               "-drive", f"if=pflash,format=raw,file={W}/vars.fd",
               "-drive", f"file={W}/target.qcow2,format=qcow2,if=none,id=target",
               "-device", "nvme,drive=target,serial=AIST1",
               # Same model, other serial: typing the model must not be enough, and it must stay untouched.
               "-drive", f"file={W}/twin.qcow2,format=qcow2,if=none,id=twin",
               "-device", "nvme,drive=twin,serial=AIST2",
               "-drive", f"file={W}/small.qcow2,format=qcow2,if=virtio",
               "-nic", "user,model=virtio-net-pci",
               "-serial", f"unix:{ser},server=on,wait=on", "-monitor", f"unix:{mon},server=on,wait=off",
               "-display", "none"]
        if iso:
            cmd += ["-drive", f"file={iso},media=cdrom,readonly=on"]
        if dup:
            # Reports the target's serial: ais must refuse while it is there. On a root port so the
            # test can unplug it (monitor `device_del dup`).
            cmd += ["-device", "pcie-root-port,id=rp1,chassis=1",
                    "-drive", f"file={W}/dup.qcow2,format=qcow2,if=none,id=dupdrive",
                    "-device", "virtio-blk-pci,drive=dupdrive,serial=AIST1,id=dup,bus=rp1"]
        cmd += list(extra)
        self.mon = mon
        self.proc = subprocess.Popen(cmd)
        for _ in range(100):
            try:
                self.sock = socket.socket(socket.AF_UNIX)
                self.sock.connect(ser)
                break
            except OSError:
                time.sleep(0.1)
        self.sock.settimeout(0.5)

    def expect(self, pattern, timeout):
        """Waits for `pattern` (regex, bytes) in output since the last match; gives the match."""
        rx = re.compile(pattern.encode() if isinstance(pattern, str) else pattern)
        end = time.time() + timeout
        while time.time() < end:
            m = rx.search(self.buf)
            if m:
                seen, self.buf = self.buf[:m.end()], self.buf[m.end():]
                return m, seen.decode(errors="replace")
            try:
                d = self.sock.recv(65536)
                if not d:
                    break
                self.log.write(d)
                self.log.flush()
                self.buf += d
            except socket.timeout:
                if self.proc.poll() is not None:
                    break
        return None, self.buf.decode(errors="replace")

    def monitor(self, line):
        m = socket.socket(socket.AF_UNIX)
        m.connect(self.mon)
        m.sendall((line + "\n").encode())
        time.sleep(1)
        m.close()

    def send(self, text):
        self.sock.sendall(text.encode())

    def line(self, text):
        self.send(text + "\r")

    def sh(self, cmd, timeout=120):
        """Runs `cmd` at the shell prompt; gives (status, output)."""
        self.line(f"{cmd}; echo RC=$?")
        m, seen = self.expect(r"RC=(\d+)\r?\n", timeout)
        self.expect(re.escape(PS1), 10)
        if not m:
            return -1, seen
        return int(m.group(1)), seen

    def shell_ready(self):
        self.line(f"PS1='{PS1}'; PROMPT_COMMAND=; bind 'set enable-bracketed-paste off' 2>/dev/null; stty cols 250 rows 50")
        self.expect(re.escape(PS1), 30)
        self.expect(re.escape(PS1), 2)

    def wait_off(self, timeout=180):
        try:
            self.proc.wait(timeout)
        except subprocess.TimeoutExpired:
            self.proc.kill()
        self.log.close()


def unlock_and_login(vm):
    m, seen = vm.expect(r"[Pp]assphrase for", 300)
    if not ok("stock text LUKS prompt", m, seen):
        return False
    time.sleep(1)
    vm.line(CODE)
    m, seen = vm.expect(r"login: ", 300)
    if not ok("tty login prompt after unlock", m, seen):
        return False
    vm.line(USER)
    vm.expect(r"Password: ", 30)
    vm.line(CODE)
    m, seen = vm.expect(r"\$ ", 60)
    if not ok("controller logs in with the access code", m, seen):
        return False
    vm.shell_ready()
    return True


def sudo(cmd):
    return f"printf '%s\\n' '{CODE}' | sudo -S -p '' {cmd}"


def phase_a(iso):
    vm = VM("a-installer", iso, dup=True)
    m, seen = vm.expect(r"archiso login: root \(automatic login\)", 600)
    if not ok("installer ISO boots to a root shell (serial)", m, seen):
        vm.proc.kill()
        return False
    time.sleep(3)
    vm.line("exec bash")  # the live shell is zsh with a coloured prompt
    time.sleep(1)
    vm.shell_ready()
    target, twin = "/dev/disk/by-id/nvme-QEMU_NVMe_Ctrl_AIST1", "/dev/disk/by-id/nvme-QEMU_NVMe_Ctrl_AIST2"
    _, models = vm.sh(f"for d in {target} {twin}; do echo \"MODEL=$(cat /sys/block/$(basename $(readlink -f $d))/device/model)\"; done")
    models = [m.strip() for m in re.findall(r"^MODEL=(.+)$", models, re.M)]
    model = models[0] if models else ""
    ok("two disks with the same model", len(models) == 2 and models[0] == models[1] and model, str(models))
    # Test only: the live system's pacman tries the host's caching proxy first (the plan's archive
    # mirrorlist, which the installed system gets, is unchanged).
    date = DATE
    vm.sh(f"sed -i 's|^Include = /etc/pacman.d/mirrorlist|Server = http://10.0.2.2:{PROXY_PORT}/repos/{date.replace('-', '/')}/$repo/os/$arch\\n&|' /etc/pacman.conf")
    st, out = vm.sh("ais install --plan /dev/vda")
    ok("refuses a disk under 64 GiB", st == 1 and "AIS needs at least 64 GiB" in out, out)
    st, out = vm.sh("ais install --plan /dev/sr0")
    ok("refuses the installer's own medium", st == 1 and "not a whole disk" in out, out)
    st, out = vm.sh(f"ais install --plan --serial --user {USER} --host ais {target}")
    ok("a second disk reporting the same serial is refused", st == 1 and "reports the same serial" in out, out)
    vm.monitor("device_del dup")
    for _ in range(30):
        st, out = vm.sh("lsblk -dno SERIAL | grep -c '^AIST1$'")
        if re.search(r"^1\r?$", out, re.M):
            break
        time.sleep(1)
    st, out = vm.sh(f"ais install --plan --serial --user {USER} --host ais {target}")
    ok("plan mode shows the plan", st == 0 and "ERASES everything on /dev/nvme" in out and "Plan only: nothing was written." in out, out)
    # The by-id link ais picks may be another link to the same disk (udev makes several).
    link = re.search(r"check (/dev/disk/by-id/\S+) is still serial AIST1, 64 GiB", out)
    ok("the plan shows serial, WWN and the by-id path", "serial AIST1" in out and "WWN " in out and link
       and f"sgdisk --zap-all {link.group(1)}" in out and "AIST1" in link.group(1), out)
    zero = f"cmp -n 4194304 {target} /dev/zero && cmp -n 4194304 {twin} /dev/zero && echo DISK-ZERO"
    st, out = vm.sh(zero)
    ok("plan mode wrote nothing", "DISK-ZERO" in out, out)

    def start_install(typed):
        vm.line(f"ais install --serial --user {USER} --host ais {target}; echo RC=$?")
        vm.expect(r"Access code \(", 60)
        vm.line(CODE)
        vm.expect(r"Access code again: ", 30)
        vm.line(CODE)
        m, seen = vm.expect(r"type the disk's serial number \([^)]*\): ", 30)
        vm.line(typed)
        return m, seen

    for wrong, what in [(model, "the model name"), ("AIST2", "the other disk's serial")]:
        start_install(wrong)
        m, out = vm.expect(r"RC=(\d+)\r?\n", 60)
        vm.expect(re.escape(PS1), 10)
        ok(f"typing {what} is refused", m and m.group(1) == b"1" and "Not confirmed. Nothing was written." in out, out)
    st, out = vm.sh(zero)
    ok("refused confirmations wrote nothing", "DISK-ZERO" in out, out)

    m, seen = start_install("AIST1")
    ok("the confirmation prompt names model and serial", m and model in seen and "(AIST1)" in seen, seen)
    m, out = vm.expect(r"RC=(\d+)\r?\n", 5400)
    vm.expect(re.escape(PS1), 10)
    installed = ok("install runs to the end", m and m.group(1) == b"0" and "AIS is installed on /dev/nvme" in out, out)
    ok("the disk was checked again before step 1", "] check /dev/disk/by-id/" in out, out)
    ok("the disk is checked again after partitioning, and its partitions are its own",
       out.count("] check /dev/disk/by-id/") == 2 and re.search(r"\] check (/dev/nvme\d+n1)p1 and \1p2 are partitions of \1\b", out), out)
    st, out = vm.sh(f"cmp -n 4194304 {twin} /dev/zero && echo TWIN-ZERO; ls /run/ais-install 2>&1")
    ok("the other disk is untouched; no secret files left", "TWIN-ZERO" in out and "No such file" in out, out)
    vm.line("poweroff")
    vm.wait_off()
    return installed


def phase_b():
    vm = VM("b-installed")
    if not unlock_and_login(vm):
        vm.proc.kill()
        return None
    st, out = vm.sh(sudo("ais drift"), 120)
    ok("ais drift is clean on the fresh install", st == 0 and "drift: clean" in out, out)
    st, out = vm.sh("systemctl show -p ConditionResult --value ais-snapshot-boot")
    ok("ais-snapshot-boot.service is skipped on a normal boot", re.search(r"^no\r?$", out, re.M), out)
    st, out = vm.sh(sudo("snapper list"), 60)
    ok("first snapshot `install` exists", "install" in out, out)
    st, out = vm.sh(sudo("pacman -S --noconfirm tree"), 900)
    ok("pacman -S tree", st == 0, out)
    st, out = vm.sh(sudo("snapper --csvout list --columns number,type,description"), 60)
    pre = re.search(r"^(\d+),pre,.*tree", out, re.M)
    post = re.search(r"^(\d+),post,.*tree", out, re.M)
    ok("pacman -S made a pre/post snapshot pair", pre and post, out)
    num = pre.group(1) if pre else "0"
    st, out = vm.sh(sudo("cat /boot/limine.conf"), 30)
    ok("Limine has an entry for the pre snapshot", f"//{num} " in out and f"subvol=@snapshots/{num}/snapshot" in out, out)
    st, out = vm.sh(sudo("ais drift"), 120)
    ok("ais drift reports the extra package", st == 1 and "drift: extra package: tree" in out, out)
    # Pick the snapshot entry for the next boot: menu order is AIS, Snapshots, newest snapshot.
    vm.sh(sudo("sed -i 's/^timeout: 5$/timeout: 5\\ndefault_entry: 3/' /boot/limine.conf"), 30)
    vm.line(sudo("systemctl reboot"))
    return vm, num


def phase_c(vm, num):
    # Same VM: the reboot goes through OVMF and Limine again.
    if not unlock_and_login(vm):
        vm.proc.kill()
        return
    st, out = vm.sh("cat /proc/cmdline; findmnt -no FSTYPE /")
    ok("the snapshot entry booted, on an overlay root",
       f"subvol=@snapshots/{num}/snapshot" in out and re.search(r"^overlay\r?$", out, re.M), out)
    st, out = vm.sh("systemctl show -p ConditionResult --value ais-snapshot-boot")
    ok("ais-snapshot-boot.service ran on the snapshot boot", re.search(r"^yes\r?$", out, re.M), out)
    st, out = vm.sh("pacman -Q tree")
    ok("the snapshot is from before the install of tree", st == 1, out)
    # The pre snapshot holds pacman's db.lck; ais-snapshot-boot.service drops it and turns snap-pac off.
    st, out = vm.sh(sudo("pacman -Sy"), 300)
    ok("pacman -Sy works on the snapshot boot (no stale db.lck)", st == 0, out)
    # Every file on the ESP: limine.conf, kernel, initramfs, and loader/random-seed if there is one.
    esp = sudo("find /boot -type f -exec sha256sum {} +") + " | sort -k2"
    _, before = vm.sh(esp)
    st, out = vm.sh(sudo("pacman -S --noconfirm tree"), 900)
    ok("pacman -S on the snapshot boot: no snap-pac snapshot, no snapper error",
       st == 0 and "==> root" not in out and "Invalid snapshot" not in out, out)
    _, after = vm.sh(esp)
    # sudo may start its output with an OSC 3008 context sequence on the first hash's line.
    sums = lambda o: re.findall(r"^[0-9a-f]{64} ", re.sub(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)", "", o), re.M)
    ok("the snapshot boot leaves the real ESP unchanged (/boot read-only)",
       len(sums(before)) >= 3 and sums(before) == sums(after), before + after)
    st, out = vm.sh("systemctl --failed --no-legend --no-pager")
    print("failed units in the snapshot boot:\n" + out, flush=True)
    vm.line(sudo("poweroff"))
    vm.wait_off()


def main():
    iso = os.path.abspath(sys.argv[1])
    os.makedirs(W, exist_ok=True)
    for f in ("target.qcow2", "twin.qcow2", "small.qcow2", "dup.qcow2"):
        if os.path.exists(f"{W}/{f}"):
            os.unlink(f"{W}/{f}")
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", f"{W}/target.qcow2", "64G"], check=True)
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", f"{W}/twin.qcow2", "64G"], check=True)
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", f"{W}/small.qcow2", "8G"], check=True)
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", f"{W}/dup.qcow2", "64G"], check=True)
    shutil.copy(OVMF_VARS, f"{W}/vars.fd")
    proxy = subprocess.Popen([sys.executable, "-I", os.path.join(os.path.dirname(os.path.abspath(__file__)), "archive_proxy.py"),
                              str(PROXY_PORT), f"{W}/cache"])
    if phase_a(iso):
        b = phase_b()
        if b:
            phase_c(*b)
    proxy.kill()
    failed = [n for n, good in results if not good]
    print(f"\n{len(results) - len(failed)}/{len(results)} checks passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
