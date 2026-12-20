# AIS First-Boot Onboarding Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** rsh boots into Tim's 13-screen AIS wizard on first boot, saves to an ext4 vault partition, and asks for the access code on later boots.

**Architecture:** Pure Rattle modules (`conf`, `seal`, `report`, `wizard`) hold all logic and run in host tests. `vault` and `ais` do I/O. Three small trusted C calls (`mount`, `echo`, `sethostname`) join the existing `rsh_sys.c` edge. The USB image gains partition 2, `AIS-VAULT`.

**Tech Stack:** Rattle (Rust dialect), with the rustc stand-in build for tests and boot. Also C (raw syscalls), bash, sgdisk, e2fsprogs, QEMU with OVMF.

**Working tree:** `/mnt/project-files/rattle_samples/shell-ais/`, a copy of `shell/` with the AIS changes. `shell/` is left untouched until Tim accepts AIS, so the build on his laptop keeps working.

## Global Constraints
- Screen copy is Tim's, verbatim (spec Appendix A). Additions limited to: UTC offset (05), `?` codename (06), choices on 08/09/12.
- Vault: ext4, label `AIS-VAULT`, 32 MiB, mounted at `/vault`, noatime.
- Seal format: `sha256i$<rounds>$<salt hex>$<hash hex>`, 100,000 rounds, 16-byte salt from /dev/urandom.
- Access code: min 8 chars; 3 failed logins at boot → "Clearance denied." → power off after 5 s.
- Readiness report is truthful: Intelligence Link is never SECURE in v1.
- Never write a real drive without Tim confirming the device.

## File map

| File | Status | Responsibility |
|------|--------|----------------|
| `src/conf.rt` | new | `parse(&str) -> BTreeMap`, `render(&BTreeMap) -> String` |
| `src/seal.rt` | new | `sha256`, `hex`, `unhex`, `seal_with(code, salt, rounds)`, `check(code, stored)`, `is_seal`, `ROUNDS` |
| `src/report.rt` | new | `VaultFacts`, `readiness(conf, facts, seal_ok) -> (lines, overall)`, `render` |
| `src/wizard.rt` | new | `SCREENS`, `Field`, `Io`, `run(io, unix_now) -> Option<answers>`, `orders_md`, `armoury_conf`, `signoff`, `part_of_day`, `local_hour`, `default_endpoint` |
| `src/vault.rt` | new | `ext4_label`, `find_and_mount`, `write_atomic`, `read_conf`, `write_conf`, `exists`, `salt` |
| `src/ais.rt` | new | `Session`, `boot(pid1) -> Session`, `command(args, &mut Session)` |
| `src/main.rt` | modified | `mod` lines, `Shell.ais`, boot call, `<agent>@<sphere>` prompt, `ais` builtin, help, SCHEMA (27) |
| `src/sys.rt`, `standin/sys_rustc.rs` | modified | `mount`, `echo`, `set_hostname` |
| `c/rsh_sys.c` | modified | `rsh_mount`, `rsh_echo`, `rsh_sethostname` |
| `boot/build-standin.sh` | modified | copies every `src/*.rt` module |
| `boot/build-initramfs.sh` | modified | ships storage drivers (scsi, sd_mod, usb-storage, uas, ahci, nvme), ext4 if modular |
| `boot/make-usb-image.sh` | modified | partition 2 `AIS-VAULT`, `--keep-vault OLD.img` |
| `tests/*_test.rs`, `tests/run.sh` | new | host tests |

---

### Task 1: Pure modules + host tests ✅ done in the cloud container
**Files:** `src/conf.rt`, `src/seal.rt`, `src/report.rt`, `src/wizard.rt`, `src/vault.rt`, `tests/*`

- [x] Write tests first: SHA-256 NIST vectors, seal round trip, conf round trip, readiness states, full wizard script (happy path, short or mismatched code, locked layout, `back`, `?` codename, EOF), ext4 label from a real `mkfs.ext4` image, atomic write.
- [x] Implement the modules.
- [x] Run: `tests/run.sh` → 5 suites, 24 tests, all `ok`. 100,000-round seal takes about 60 ms (rustc -O).

### Task 2: Trusted C + boot glue ✅ compiled in the cloud container
**Files:** `c/rsh_sys.c`, `src/sys.rt`, `standin/sys_rustc.rs`, `src/ais.rt`, `src/main.rt`, `boot/build-standin.sh`

- [x] Add `rsh_mount`, `rsh_echo` (TCGETS/TCSETS, ECHO bit in `c_lflag`), `rsh_sethostname`.
- [x] `ais::boot`: mount vault → wizard (seal, write orders/armoury/skills, then `ais.conf` last) or login → greeting → hostname.
- [x] Run: `boot/build-standin.sh out/rsh-standin` → `wrote out/rsh-standin`, no warnings.

### Task 3: Image + initramfs ✅ syntax checked; mkfs offset verified
**Files:** `boot/make-usb-image.sh`, `boot/build-initramfs.sh`

- [x] Verified `mkfs.ext4 -E offset=` writes the label at the right spot without truncating the image.
- [ ] Not yet run end to end (no sgdisk/ukify/QEMU in the cloud container). Covered by Task 4.

### Task 4: QEMU boot test on the laptop (Remote Control)
Run in `~/Work/rattle_sample/shell-ais` after copying `/mnt/project-files/rattle_samples/shell-ais/` there.

- [ ] **Step 1: Check ext4 is built into the kernel**
  Run: `grep -E '^CONFIG_EXT4_FS=' /boot/config-$KVER` (KVER = the Ubuntu 6.8 kernel used by `build-initramfs.sh`)
  Expected: `CONFIG_EXT4_FS=y` (if `=m`, Task 3's module list ships it; confirm "modules: N of 22 found").
- [ ] **Step 2: Build**
  ```bash
  bash boot/build-standin.sh out/rsh-standin
  bash boot/build-initramfs.sh out/rsh-standin out/initramfs.cpio.gz --modules $KVER
  bash boot/make-usb-image.sh $KERNEL out/initramfs.cpio.gz out/ais.img
  sgdisk -p out/ais.img
  ```
  Expected: two partitions, `RSH` (EF00) and `AIS-VAULT` (8300, 32.0 MiB).
- [ ] **Step 3: First boot**: `bash boot/run-qemu-uefi.sh out/ais.img`
  Expected: screens 01–12, typewriter text; screen 07 greets by local time; screen 13 report ends `READY (LIMITED)`; prompt `<Agent>@<Sphere>:/#`. `ais status` repeats the report. `exit`.
- [ ] **Step 4: Second boot**, same image
  Expected: `AIS // Clearance required.`; typing is hidden; wrong code ×3 → `Clearance denied.` then power off. Boot again, right code → `Good <part>, <Controller>. Agent <Codename>, standing by.`
- [ ] **Step 5: No vault**: `bash boot/run-qemu-uefi.sh standin/rsh-usb-standin.img` (the old one-partition image)
  Expected: about 5 s pause, `AIS: no vault found, running unconfigured.`, normal `rsh:/#` prompt.
- [ ] **Step 6: Keep vault**: `bash boot/make-usb-image.sh --keep-vault out/ais.img $KERNEL out/initramfs.cpio.gz out/ais2.img`, then boot `out/ais2.img`
  Expected: `kept the vault from out/ais.img`, then a login prompt, not the wizard.
- [ ] **Step 7: Reset**: `ais reset` with the wrong code → `rsh: ais: reset refused`; with the right code → wizard reruns; `/vault/ais.conf.bak` exists.

Failure in any step: use superpowers:systematic-debugging, fix in `shell-ais/`, rerun `tests/run.sh` (only the affected suite), and repeat that step.

### Task 5: Rattle compile on OMEN
- [ ] Copy `shell-ais/` to OMEN and run `bazel build //…:rsh` the way the other samples build (`PATH=gnubin:~/.local/bin:$PATH`).
- [ ] Expected risk: Rattle std gaps (`fs::rename`, `Seek`, generic `BufRead`/`Write` bounds in `wizard::Io`). Fix by replacing the missing piece in the module that uses it, keeping the host tests green.
- [ ] Rattle's verdict should list only `rsh::sys::*` as assumptions.

### Task 6: Promote
- [ ] After Tim accepts the QEMU run, copy `shell-ais/` over `shell/` (keep `standin/` images), rebuild the standin image, and update project memory.

## Deviations from the spec (for Tim to confirm)
- "Any key finishes the typing at once" needs raw keyboard input. Instead, each screen types its first 160 characters, about 2 s, then prints the rest at once.
- `build-initramfs.sh` also ships USB-storage, SCSI disk, AHCI and NVMe drivers. Without them the kernel may not see the stick's vault partition.
