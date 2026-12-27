#[path = "../src/req.rt"]
mod req;
#[path = "../src/perms.rt"]
mod perms;
#[path = "../src/install.rt"]
mod install;
use install::*;

const GIB: u64 = 1024 * 1024 * 1024;

const BYID: &str = "/dev/disk/by-id/nvme-QEMU_NVMe_Ctrl_AIST1";

fn disk(path: &str, gib: u64, model: &str) -> Disk {
    Disk { path: path.to_string(), bytes: gib * GIB, model: model.to_string(), serial: "AIST1".to_string(),
        wwn: String::new(), by_id: BYID.to_string() }
}

fn answers() -> Answers {
    Answers {
        controller: "tim".to_string(),
        hostname: "ais".to_string(),
        date: "2026-12-20".to_string(),
        packages: vec!["base".to_string(), "linux".to_string(), "ais".to_string()],
        units: vec!["iwd.service".to_string(), "snapper-cleanup.timer".to_string()],
        ais_pkg: "/usr/share/ais-install/ais-1-1-x86_64.pkg.tar.zst".to_string(),
        serial: false,
        seed: (0u8..36).collect(),
    }
}

fn runs(steps: &[Step]) -> Vec<String> {
    steps.iter().filter_map(|s| match s { Step::Run { argv, .. } => Some(argv.join(" ")), _ => None }).collect()
}

fn writes(steps: &[Step]) -> Vec<(String, String)> {
    steps.iter().filter_map(|s| match s { Step::Write { path, text } => Some((path.clone(), text.clone())), _ => None }).collect()
}

fn text(steps: &[Step], path: &str) -> String {
    writes(steps).into_iter().find(|(p, _)| p == path).map(|(_, t)| t).unwrap_or_else(|| panic!("no write to {path}"))
}

#[test]
fn refuses_the_boot_disk_small_disks_and_disks_without_a_model() {
    let ok = disk("/dev/nvme0n1", 64, "QEMU NVMe Ctrl");
    assert_eq!(check(&ok, "/dev/sr0"), Ok(()));
    let e = check(&ok, "/dev/nvme0n1").unwrap_err();
    assert!(e.contains("started from"), "{e}");
    let e = check(&ok, "").unwrap_err();
    assert!(e.contains("could not tell") && e.contains("copytoram"), "{e}");
    let mut no_serial = disk("/dev/nvme0n1", 64, "M");
    no_serial.serial = " ".to_string();
    assert!(check(&no_serial, "/dev/sr0").unwrap_err().contains("no serial"));
    for bad in ["", "/dev/nvme0n1", "/dev/disk/by-id/", "/dev/disk/by-id/../../sda", "/dev/disk/by-id/a b", "/dev/disk/by-id/x-part1"] {
        let mut d = disk("/dev/nvme0n1", 64, "M");
        d.by_id = bad.to_string();
        assert!(check(&d, "/dev/sr0").is_err(), "{bad:?}");
    }
    let e = check(&disk("/dev/vdb", 63, "X"), "/dev/sr0").unwrap_err();
    assert!(e.contains("63 GiB") && e.contains("64 GiB"), "{e}");
    let e = check(&disk("/dev/vda", 100, "  "), "/dev/sr0").unwrap_err();
    assert!(e.contains("no model"), "{e}");
    for bad in ["/dev/nvme0n1p1", "/dev/sda1", "nvme0n1", "/dev/../sda", "/dev/sda x", "/dev/mapper/root", "/dev/"] {
        assert!(check(&disk(bad, 100, "X"), "/dev/sr0").is_err(), "{bad}");
    }
    assert_eq!(check(&disk("/dev/sda", 100, "X"), "/dev/sdb"), Ok(()));
}

#[test]
fn only_the_exact_serial_confirms() {
    let d = disk("/dev/nvme0n1", 64, "QEMU NVMe Ctrl");
    assert!(confirmed("AIST1", &d));
    assert!(confirmed("  AIST1 \n", &d));
    // The model is not enough: another disk can have the same one.
    for typed in ["", "yes", "QEMU NVMe Ctrl", "AIST2", "aist1", "AIST", "/dev/nvme0n1", BYID] {
        assert!(!confirmed(typed, &d), "{typed:?}");
    }
    let mut blank = d;
    blank.serial = String::new();
    assert!(!confirmed("", &blank));
}

#[test]
fn the_by_id_link_is_the_one_naming_the_disk() {
    let links = |v: &[(&str, &str)]| -> Vec<(String, String)> { v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
    let l = links(&[
        ("nvme-eui.0001", "../../nvme0n1"),
        ("nvme-QEMU_NVMe_Ctrl_AIST1", "../../nvme0n1"),
        ("nvme-QEMU_NVMe_Ctrl_AIST1-part1", "../../nvme0n1p1"),
        ("nvme-QEMU_NVMe_Ctrl_AIST2", "../../nvme1n1"),
    ]);
    assert_eq!(pick_by_id("nvme0n1", "AIST1", &l), Some(BYID.to_string()));
    assert_eq!(pick_by_id("nvme1n1", "AIST2", &l), Some("/dev/disk/by-id/nvme-QEMU_NVMe_Ctrl_AIST2".to_string()));
    // No link with the serial: any whole-disk link but wwn-/eui ones; then those.
    assert_eq!(pick_by_id("nvme0n1", "X", &links(&[("wwn-0x5", "../../nvme0n1"), ("ata-Disk_X9", "../../nvme0n1")])),
        Some("/dev/disk/by-id/ata-Disk_X9".to_string()));
    assert_eq!(pick_by_id("nvme0n1", "X", &links(&[("wwn-0x5", "../../nvme0n1")])), Some("/dev/disk/by-id/wwn-0x5".to_string()));
    assert_eq!(pick_by_id("sda", "X", &l), None);
}

#[test]
fn the_disk_is_checked_again_before_anything_is_written() {
    let a = disk("/dev/nvme0n1", 64, "M");
    assert_eq!(same(&a, &disk("/dev/nvme0n1", 64, "M")), Ok(()));
    let mut b = disk("/dev/nvme1n1", 64, "M");
    assert!(same(&a, &b).unwrap_err().contains("changed"));
    b = disk("/dev/nvme0n1", 65, "M");
    assert!(same(&a, &b).is_err());
    b = disk("/dev/nvme0n1", 64, "M");
    b.serial = "AIST2".to_string();
    assert!(same(&a, &b).is_err());
    let steps = plan(&answers(), &a).unwrap();
    assert_eq!(steps.first(), Some(&Step::Verify { by_id: BYID.to_string(), serial: "AIST1".to_string(), bytes: 64 * GIB }));
}

#[test]
fn answers_are_checked() {
    let d = disk("/dev/nvme0n1", 64, "M");
    assert!(plan(&answers(), &d).is_ok());
    for name in ["", "root", "agent", "aisgate", "web", "app", "Tim", "1tim", "t m", "a234567890123456789012345678901234"] {
        let mut a = answers();
        a.controller = name.to_string();
        assert!(plan(&a, &d).is_err(), "{name:?}");
    }
    for host in ["", "-ais", "ais.local", "a b", "AIS!"] {
        let mut a = answers();
        a.hostname = host.to_string();
        assert!(plan(&a, &d).is_err(), "{host:?}");
    }
    for date in ["", "2026-13-01", "2026-12-32", "2026-1-01", "26-12-20", "2026/12/20", "2026-12-20x"] {
        let mut a = answers();
        a.date = date.to_string();
        assert!(plan(&a, &d).is_err(), "{date:?}");
    }
    let mut a = answers();
    a.packages = vec!["base".to_string(), "x; rm -rf /".to_string()];
    assert!(plan(&a, &d).is_err());
    let mut a = answers();
    a.packages.clear();
    assert!(plan(&a, &d).is_err());
    let mut a = answers();
    a.units = vec!["../x.service".to_string()];
    assert!(plan(&a, &d).is_err());
    let mut a = answers();
    a.seed.truncate(35);
    assert!(plan(&a, &d).is_err());
}

#[test]
fn the_plan_erases_partitions_encrypts_and_installs_in_order() {
    let steps = plan(&answers(), &disk("/dev/nvme0n1", 64, "M")).unwrap();
    let r = runs(&steps);
    let pos = |s: &str| r.iter().position(|x| x.starts_with(s)).unwrap_or_else(|| panic!("no step {s}\n{r:#?}"));
    assert_eq!(r.first().unwrap(), &format!("sgdisk --zap-all {BYID}"));
    assert!(r.contains(&format!("sgdisk -n 1:0:+2G -t 1:ef00 -c 1:AIS-ESP -n 2:0:0 -t 2:8309 -c 2:AIS-ROOT {BYID}")));
    let luks = r.iter().find(|x| x.starts_with("cryptsetup luksFormat")).unwrap();
    for w in ["--type luks2", "--cipher aes-xts-plain64", "--pbkdf argon2id", "--label AIS-ROOT", "--key-file /run/ais-install/key", "/dev/nvme0n1p2"] {
        assert!(luks.contains(w), "{w}: {luks}");
    }
    assert!(pos("sgdisk --zap-all") < pos("cryptsetup luksFormat"));
    assert!(pos("cryptsetup luksFormat") < pos("cryptsetup open"));
    assert!(pos("cryptsetup open") < pos("mkfs.btrfs"));
    for sv in ["@", "@home", "@vault", "@snapshots", "@log", "@pkg"] {
        assert!(r.contains(&format!("btrfs subvolume create /mnt/{sv}")), "{sv}");
    }
    assert!(r.contains(&"mount -o subvol=@vault,compress=zstd,noatime /dev/mapper/root /mnt/vault".to_string()));
    assert!(r.contains(&"mount -o subvol=@pkg,compress=zstd,noatime /dev/mapper/root /mnt/var/cache/pacman/pkg".to_string()));
    assert!(r.contains(&"mount -o umask=0077 /dev/nvme0n1p1 /mnt/boot".to_string()));
    // After partitioning: the disk again, then its partitions, before anything is formatted.
    let at = |want: &Step| steps.iter().position(|x| x == want).unwrap();
    let verify = Step::Verify { by_id: BYID.to_string(), serial: "AIST1".to_string(), bytes: 64 * GIB };
    let parts = Step::VerifyParts { disk: "/dev/nvme0n1".to_string(), parts: vec!["/dev/nvme0n1p1".to_string(), "/dev/nvme0n1p2".to_string()] };
    let settle = steps.iter().position(|x| matches!(x, Step::Run { argv, .. } if argv.first().map(|a| a.as_str()) == Some("udevadm"))).unwrap();
    let mkfs = steps.iter().position(|x| matches!(x, Step::Run { argv, .. } if argv.first().map(|a| a.as_str()) == Some("mkfs.fat"))).unwrap();
    assert_eq!(steps.iter().filter(|x| **x == verify).count(), 2);
    assert!(settle < at(&parts) && at(&parts) < mkfs);
    assert_eq!(steps.get(settle + 1), Some(&verify));
    // The declared list, without `ais` (a local package, installed from the file after).
    assert!(r.contains(&"pacstrap -K /mnt base linux".to_string()), "{r:#?}");
    assert!(r.contains(&"pacstrap -U /mnt /usr/share/ais-install/ais-1-1-x86_64.pkg.tar.zst".to_string()));
    assert!(pos("pacstrap -K") < pos("pacstrap -U"));
    assert!(pos("pacstrap -U") < pos("arch-chroot /mnt mkinitcpio -P"));
    // The controller's shell is rsh (D-9, tty2 rescue); spec 6's table, kept by tmpfiles, owns /vault.
    assert!(r.contains(&"arch-chroot /mnt useradd -m -U -u 1000 -G wheel,ais,ais-share -s /usr/bin/rsh tim".to_string()));
    let tf = steps.iter().position(|x| matches!(x, Step::Write { path, text } if path == "/mnt/etc/tmpfiles.d/ais-vault.conf" && *text == perms::tmpfiles("tim"))).unwrap();
    let argv = |a: &str| steps.iter().position(|x| matches!(x, Step::Run { argv, .. } if argv.join(" ") == a)).unwrap();
    assert!(argv("arch-chroot /mnt useradd -m -U -u 1000 -G wheel,ais,ais-share -s /usr/bin/rsh tim") < tf);
    assert!(tf < argv("arch-chroot /mnt systemd-tmpfiles --create /etc/tmpfiles.d/ais-vault.conf"));
    assert!(!r.iter().any(|l| l.contains("chmod 0700 /mnt/vault") || l.contains("chown tim:tim /vault")));
    // greetd logs the controller in once after the unlock (spec 3.3), after its package made /etc/greetd.
    let g = steps.iter().position(|x| matches!(x, Step::Write { path, text } if path == "/mnt/etc/greetd/config.toml" && *text == greetd("tim"))).unwrap();
    assert!(pos("pacstrap -K") < g);
    assert!(r.contains(&"arch-chroot /mnt passwd -l root".to_string()));
    assert!(r.contains(&"systemctl --root=/mnt enable iwd.service snapper-cleanup.timer".to_string()));
    assert!(pos("arch-chroot /mnt snapper --no-dbus -c root create") < pos("arch-chroot /mnt ais snapboot pre"));
    assert!(r.contains(&"cp /mnt/usr/share/limine/BOOTX64.EFI /mnt/boot/EFI/BOOT/BOOTX64.EFI".to_string()));
    assert_eq!(r.last().unwrap(), "cryptsetup close root");
    // Only cryptsetup and chpasswd read the secret files.
    for s in &steps {
        if let Step::Run { argv, input } = s {
            let all = argv.join(" ");
            if all.contains(KEY) || all.contains(PASSWD) || !input.is_empty() {
                assert!(all.starts_with("cryptsetup") || all == "arch-chroot /mnt chpasswd", "{all}");
            }
            if all == "arch-chroot /mnt chpasswd" {
                assert_eq!(input, PASSWD);
            }
        }
    }
    // Nothing touches another disk.
    for x in &r {
        for w in x.split(' ') {
            if w.starts_with("/dev/") && !w.starts_with("/dev/mapper/root") {
                assert!(w == BYID || w.starts_with("/dev/nvme0n1p"), "{x}");
            }
        }
    }
}

#[test]
fn the_written_files_match_the_layout() {
    let steps = plan(&answers(), &disk("/dev/sda", 100, "M")).unwrap();
    let luks = uuid(&answers().seed, 0).unwrap();
    let btrfs = uuid(&answers().seed, 16).unwrap();
    assert_ne!(luks, btrfs);
    assert_eq!(luks.len(), 36);
    assert_eq!(luks.chars().nth(14), Some('4'));
    let r = runs(&steps);
    assert!(r.iter().any(|x| x.contains(&format!("--uuid {luks}"))));
    assert!(r.iter().any(|x| x.starts_with("mkfs.btrfs") && x.contains(&format!("-U {btrfs}"))));
    let mirror = text(&steps, "/etc/pacman.d/mirrorlist");
    assert_eq!(mirror.trim(), "Server = https://archive.archlinux.org/repos/2026/12/20/$repo/os/$arch");
    let crypt = text(&steps, "/mnt/etc/crypttab.initramfs");
    assert!(crypt.contains(&format!("root UUID={luks} none")), "{crypt}");
    let fstab = text(&steps, "/mnt/etc/fstab");
    // `/` comes from the kernel command line, so a snapshot entry can mount another subvolume there.
    assert!(!fstab.lines().any(|l| l.split_whitespace().nth(1) == Some("/")), "{fstab}");
    for (sv, dir) in [("@home", "/home"), ("@vault", "/vault"), ("@snapshots", "/.snapshots"), ("@log", "/var/log"), ("@pkg", "/var/cache/pacman/pkg")] {
        assert!(fstab.contains(&format!("/dev/mapper/root {dir} btrfs subvol=/{sv},compress=zstd,noatime 0 0")), "{sv}\n{fstab}");
    }
    let fat = fat_id(&answers().seed, 32).unwrap();
    assert!(r.iter().any(|x| x.starts_with("mkfs.fat") && x.contains(&format!("-i {fat}"))));
    let (a, b) = fat.split_at(4);
    assert!(fstab.contains(&format!("UUID={a}-{b} /boot vfat umask=0077 0 2")), "{fstab}");
    assert_eq!(text(&steps, "/mnt/etc/kernel/cmdline").trim(), "root=/dev/mapper/root rootflags=subvol=@,compress=zstd,noatime rw");
    assert_eq!(text(&steps, "/mnt/etc/hostname"), "ais\n");
    // Owned by snapper and snap-pac, so written here, not by the ais package.
    assert_eq!(text(&steps, "/mnt/etc/conf.d/snapper"), "SNAPPER_CONFIGS=\"root home vault\"\n");
    let sp = text(&steps, "/mnt/etc/snap-pac.ini");
    assert!(sp.contains("[root]\nsnapshot = yes") && sp.contains("[home]\nsnapshot = no") && sp.contains("[vault]\nsnapshot = no"), "{sp}");
}

#[test]
fn serial_console_only_when_asked() {
    let mut a = answers();
    a.serial = true;
    let steps = plan(&a, &disk("/dev/sda", 100, "M")).unwrap();
    assert!(text(&steps, "/mnt/etc/kernel/cmdline").contains("console=tty0 console=ttyS0,115200"));
}

#[test]
fn the_shown_plan_names_the_disk_and_says_it_erases_it() {
    let d = disk("/dev/nvme0n1", 64, "QEMU NVMe Ctrl");
    let steps = plan(&answers(), &d).unwrap();
    let shown = show(&d, &steps);
    assert!(shown.contains("/dev/nvme0n1"), "{shown}");
    assert!(shown.contains("QEMU NVMe Ctrl"));
    assert!(shown.contains("serial AIST1") && shown.contains("WWN none") && shown.contains(BYID), "{shown}");
    assert!(shown.contains("64 GiB"));
    assert!(shown.contains("ERASES everything"), "{shown}");
    assert!(shown.contains(&format!("sgdisk --zap-all {BYID}")));
    assert!(shown.contains(&format!("check {BYID} is still serial AIST1, 64 GiB")), "{shown}");
    assert!(shown.contains("write /mnt/etc/fstab"));
    assert!(!shown.contains("access code: "));
}

#[test]
fn another_disk_with_the_same_serial_is_refused() {
    let d = disk("/dev/nvme0n1", 64, "M");
    let v = |x: &[(&str, &str)]| -> Vec<(String, String)> { x.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
    assert_eq!(clash(&d, &v(&[("/dev/nvme0n1", "AIST1"), ("/dev/nvme1n1", "AIST2"), ("/dev/sda", "")])), Ok(()));
    let e = clash(&d, &v(&[("/dev/nvme0n1", "AIST1"), ("/dev/sdb", " AIST1 ")])).unwrap_err();
    assert!(e.contains("/dev/sdb") && e.contains("same serial"), "{e}");
}

#[test]
fn partitions_are_named_as_the_kernel_names_them() {
    assert_eq!(part("/dev/nvme0n1", 1), "/dev/nvme0n1p1");
    assert_eq!(part("/dev/mmcblk0", 2), "/dev/mmcblk0p2");
    assert_eq!(part("/dev/sda", 2), "/dev/sda2");
}

#[test]
fn a_partition_must_belong_to_the_verified_disk() {
    assert_eq!(check_part("/dev/nvme0n1", "/dev/nvme0n1p2", "nvme0n1", "259:0", "259:2", true), Ok(()));
    assert!(check_part("/dev/nvme0n1", "/dev/nvme0n1p2", "sdb", "259:0", "259:2", true).unwrap_err().contains("not a partition of"));
    assert!(check_part("/dev/nvme0n1", "/dev/nvme0n1p2", "nvme0n1", "259:0", "8:18", true).is_err());
    assert!(check_part("/dev/nvme0n1", "/dev/nvme0n1p2", "nvme0n1", "259:0", "259:2", false).is_err());
    assert!(check_part("/dev/nvme0n1", "/dev/nvme0n1p2", "nvme0n1", "", "", true).is_err());
}

#[test]
fn greetd_logs_the_controller_in_once_then_asks() {
    let g = greetd("tim");
    assert!(g.contains("[initial_session]\ncommand = \"/usr/bin/ais session\"\nuser = \"tim\"\n"), "{g}");
    // Later logins (after logout) ask for the password: agreety as the greeter user.
    assert!(g.contains("[default_session]\ncommand = \"agreety --cmd '/usr/bin/ais session'\"\nuser = \"greeter\"\n"), "{g}");
    assert!(g.starts_with("[terminal]\nvt = 1\n"), "{g}");
}
