#[path = "../src/sha2.rt"]
mod sha2;
#[path = "../src/req.rt"]
mod req;
#[path = "../src/snapboot.rt"]
mod snapboot;
#[path = "../src/install.rt"]
mod install;
#[path = "../src/perms.rt"]
mod perms;
#[path = "../src/rollback.rt"]
mod rollback;
use rollback::*;
use snapboot::Snap;

fn snap(num: u32, kind: &str) -> Snap { Snap { num, kind: kind.into(), date: String::new(), desc: String::new() } }

#[test]
fn the_root_device_is_the_installers() {
    assert_eq!(ROOT_DEV, install::ROOT_DEV);
}

#[test]
fn booted_snapshot_from_the_command_line() {
    assert_eq!(booted("root=/dev/mapper/root rootflags=subvol=@snapshots/12/snapshot,compress=zstd rw systemd.volatile=overlay"), Some(12));
    assert_eq!(booted("root=/dev/mapper/root rootflags=subvol=@,compress=zstd rw"), None);
    assert_eq!(booted("rootflags=subvol=@snapshots/x/snapshot"), None);
}

#[test]
fn the_target_is_the_booted_snapshot_else_the_newest_pre() {
    let s = [snap(3, "pre"), snap(4, "post"), snap(7, "pre"), snap(8, "post"), snap(9, "single")];
    assert_eq!(target(&s, None), Some(7));
    assert_eq!(target(&s, Some(3)), Some(3));
    assert_eq!(target(&s, Some(5)), None); // booted from a snapshot snapper no longer has
    assert_eq!(target(&[], None), None);
}

fn cmd(st: &[Step]) -> Vec<String> { st.iter().map(|x| x.run.join(" ")).collect() }
#[test]
fn steps_swap_subvolumes_restore_the_kernel_and_drop_the_lock() {
    let st = steps(7, "k-0123abcd", "i-4567ef01", 1767000000, &[], false).unwrap();
    let lines = cmd(&st);
    let at = |s: &str| lines.iter().position(|l| l == s).unwrap_or_else(|| panic!("missing: {s}\n{lines:#?}"));
    let rw = at("mount -o remount,rw /boot");
    let top = at("mount -o subvolid=5 /dev/mapper/root /run/ais/top");
    let free_new = at("test ! -e /run/ais/top/@rollback-new");
    let free_kept = at("test ! -e /run/ais/top/@rollback-1767000000");
    let snapn = at("btrfs subvolume snapshot /run/ais/top/@snapshots/7/snapshot /run/ais/top/@rollback-new");
    let lock = at("rm -f /run/ais/top/@rollback-new/var/lib/pacman/db.lck");
    let old = at("cp /boot/vmlinuz-linux /boot/vmlinuz-linux.old");
    let swap = at("mv --exchange -T /run/ais/top/@rollback-new /run/ais/top/@");
    let keep = at("mv -T /run/ais/top/@rollback-new /run/ais/top/@rollback-1767000000");
    let k = at("mv /boot/vmlinuz-linux.new /boot/vmlinuz-linux");
    at("cp /boot/ais/k-0123abcd /boot/vmlinuz-linux.new");
    at("cp /boot/ais/i-4567ef01 /boot/initramfs-linux.img.new");
    let menu = at("ais snapboot");
    let sync = lines.iter().rposition(|l| l == "sync").unwrap();
    let early = at("sync");
    let gone = at("rm -f /boot/vmlinuz-linux.old /boot/initramfs-linux.img.old");
    assert!(rw < top && top < free_new && top < free_kept && free_new < snapn && free_kept < snapn);
    assert!(snapn < lock && lock < old && old < swap && swap < keep && keep < early && early < k && k < menu && menu < sync && sync < gone);
    assert_eq!(gone, lines.len() - 1);
    assert!(steps(7, "../etc", "i-4567ef01", 1, &[], false).is_none());
}

/// Review C4: a failure after `@` was swapped must leave an `@` and a matching kernel and initramfs.
#[test]
fn a_failure_in_the_middle_is_undone_newest_first() {
    let st = steps(7, "k-0123abcd", "i-4567ef01", 1767000000, &[], false).unwrap();
    let pos = |s: &str| cmd(&st).iter().position(|l| l == s).unwrap();
    let swap = pos("mv --exchange -T /run/ais/top/@rollback-new /run/ais/top/@");
    // the swap itself failed: undo everything before it
    let u: Vec<String> = unwind(&st, swap).iter().map(|w| w.join(" ")).collect();
    assert_eq!(u.first().map(|s| s.as_str()), Some("rm -f /boot/initramfs-linux.img.old"));
    let del = u.iter().position(|l| l == "btrfs subvolume delete /run/ais/top/@rollback-new").unwrap();
    let um = u.iter().position(|l| l == "umount /run/ais/top").unwrap();
    assert!(del < um);
    assert!(!u.iter().any(|l| l.contains("remount,ro")), "a normal boot keeps /boot rw");
    // keeping the old root failed: swap back first
    let keep = pos("mv -T /run/ais/top/@rollback-new /run/ais/top/@rollback-1767000000");
    let u: Vec<String> = unwind(&st, keep).iter().map(|w| w.join(" ")).collect();
    assert_eq!(u.first().map(|s| s.as_str()), Some("mv --exchange -T /run/ais/top/@rollback-new /run/ais/top/@"));
    // a failure between the kernel and the initramfs: both go back to the .old copies
    let k = pos("mv /boot/vmlinuz-linux.new /boot/vmlinuz-linux");
    let u: Vec<String> = unwind(&st, k + 1).iter().map(|w| w.join(" ")).collect();
    assert_eq!(u.first().map(|s| s.as_str()), Some("cp /boot/vmlinuz-linux.old /boot/vmlinuz-linux"));
    let back = u.iter().position(|l| l == "mv -T /run/ais/top/@rollback-1767000000 /run/ais/top/@rollback-new").unwrap();
    let xchg = u.iter().position(|l| l == "mv --exchange -T /run/ais/top/@rollback-new /run/ais/top/@").unwrap();
    let del = u.iter().position(|l| l == "btrfs subvolume delete /run/ais/top/@rollback-new").unwrap();
    assert!(back < xchg && xchg < del);
    assert!(unwind(&st, 0).is_empty());
    assert!(st.iter().take(k + 2).all(|s| !s.after_commit));
}

/// A snapshot boot keeps /boot read-only: unwinding puts it back.
#[test]
fn a_snapshot_boot_gets_a_read_only_boot_back() {
    let st = steps(7, "k-0123abcd", "i-4567ef01", 1767000000, &[], true).unwrap();
    let swap = cmd(&st).iter().position(|l| l == "mv --exchange -T /run/ais/top/@rollback-new /run/ais/top/@").unwrap();
    let u: Vec<String> = unwind(&st, swap).iter().map(|w| w.join(" ")).collect();
    assert_eq!(u.last().map(|s| s.as_str()), Some("mount -o remount,ro /boot"));
}

/// Review I2: after the swap and the kernel are in place, a failure is logged, never unwound.
#[test]
fn failures_after_the_commit_point_are_not_undone() {
    let st = steps(7, "k-0123abcd", "i-4567ef01", 1767000000, &["@rollback-100".to_string()], false).unwrap();
    let initrd = cmd(&st).iter().position(|l| l == "mv /boot/initramfs-linux.img.new /boot/initramfs-linux.img").unwrap();
    let after: Vec<String> = cmd(&st).into_iter().skip(initrd + 1).collect();
    assert_eq!(after, vec![
        "btrfs subvolume delete /run/ais/top/@rollback-100", "umount /run/ais/top", "ais snapboot", "sync",
        "rm -f /boot/vmlinuz-linux.old /boot/initramfs-linux.img.old",
    ]);
    for j in initrd + 1..st.len() {
        assert!(st[j].after_commit, "step {j}");
        assert!(unwind(&st, j).is_empty(), "step {j}");
    }
    assert!(!unwind(&st, initrd).is_empty());
}

#[test]
fn leftover_names_stop_it_and_stamps_do_not_collide() {
    let st = steps(7, "k-0123abcd", "i-4567ef01", 5, &[], false).unwrap();
    let lines = cmd(&st);
    let snapn = lines.iter().position(|l| l.starts_with("btrfs subvolume snapshot")).unwrap();
    assert!(lines.iter().take(snapn).any(|l| l == "test ! -e /run/ais/top/@rollback-new"));
    assert!(lines.iter().take(snapn).any(|l| l == "test ! -e /run/ais/top/@rollback-5"));
    // the swap and the keep never move a subvolume into a directory
    assert!(lines.iter().filter(|l| l.starts_with("mv ") && l.contains("/run/ais/top")).all(|l| l.contains(" -T ")));
    assert!(st.iter().filter(|s| s.undo.first().map(|c| c == "mv").unwrap_or(false)).all(|s| s.undo.contains(&"-T".to_string())));
    let r = vec!["@rollback-100".to_string(), "@rollback-300".to_string()];
    assert_eq!(fresh_stamp(5, &r), 301); // the RTC read 1970
    assert_eq!(fresh_stamp(1767000000, &r), 1767000000);
    assert_eq!(fresh_stamp(300, &r), 301);
    assert_eq!(fresh_stamp(7, &[]), 7);
}

#[test]
fn old_rollbacks_beyond_two_are_deleted() {
    let list = "ID 256 gen 9 top level 5 path @\nID 300 gen 9 top level 5 path @rollback-100\n\
ID 301 gen 9 top level 5 path @rollback-300\nID 302 gen 9 top level 5 path @rollback-200\nID 303 gen 9 top level 5 path @snapshots\n";
    let r = rollbacks_in(list);
    assert_eq!(r, vec!["@rollback-100", "@rollback-200", "@rollback-300"]);
    // a new one is about to be made: keep the newest one, so two remain
    assert_eq!(stale(&r, 1), vec!["@rollback-100", "@rollback-200"]);
    let st = steps(7, "k-0123abcd", "i-4567ef01", 1767000000, &stale(&r, 1), false).unwrap();
    assert!(cmd(&st).contains(&"btrfs subvolume delete /run/ais/top/@rollback-100".to_string()));
}

/// Review minor: the plan lists everything `pacman -Su` installs, new dependencies included.
#[test]
fn update_plans_name_the_kernel_and_have_a_stable_id() {
    let sup = ":: Starting full system upgrade...\nlinux 6.17.4.arch1-1\nniri 26.04-2\nlibnew 1.0-1\nbash 5.3-1\n";
    let q = "bash 5.3-1\nlinux 6.17.1.arch1-1\nniri 26.04-1\nfoo 1-1\n";
    let p = update_plan(sup, q, &["nftables".to_string(), "libnew".to_string()], &[]);
    // By risk, not alphabet (review 9c I1): remove, kernel, install, upgrade.
    assert_eq!(p, "kernel linux 6.17.1.arch1-1 -> 6.17.4.arch1-1\ninstall libnew 1.0-1\ninstall nftables\nupgrade niri 26.04-1 -> 26.04-2\n");
    assert!(kernel_change(&p));
    assert!(!kernel_change(&update_plan("niri 26.04-2\n", q, &[], &[])));
    assert_eq!(plan_id(&p).len(), 64);
    assert_eq!(plan_id(&p), plan_id(&p.clone()));
    assert_ne!(plan_id(&p), plan_id("nothing to do\n"));
    assert_eq!(update_plan("", "", &[], &[]), "nothing to do\n");
    assert_eq!(update_plan(" there is nothing to do\n", q, &[], &[]), "nothing to do\n");
}

/// Review round 2: `--noconfirm` removes a replaced package silently; the plan (and its id) names it.
#[test]
fn replaced_packages_are_named_in_the_plan() {
    let sup = "pipewire-jack 1.4-1\n";
    let q = "jack2 1.9-1\nniri 26.04-1\n";
    let r = vec![("jack2".to_string(), "pipewire-jack".to_string()), ("notinstalled".to_string(), "pipewire-jack".to_string())];
    let p = update_plan(sup, q, &[], &r);
    assert_eq!(p, "remove jack2 (replaced by pipewire-jack)\ninstall pipewire-jack 1.4-1\n");
    assert_ne!(plan_id(&p), plan_id(&update_plan(sup, q, &[], &[])));
}

/// Carry: plan() reads `pacman -Si`'s Replaces; constraints dropped, `None` skipped, N one of sup's.
#[test]
fn replaces_come_from_pacman_si() {
    let si = "Repository      : extra\nName            : pipewire-jack\nVersion         : 1.4-1\n\
URL             : https://pipewire.org\nReplaces        : jack2<1.9  jack>=0.1\n                  oldjack\n\
Depends On      : None\n\nRepository      : extra\nName            : libnew\nReplaces        : None\n\n\
Name            : notinsup\nReplaces        : bash\n\nName            : bad\nReplaces        : x/y\n";
    let sup = "pipewire-jack 1.4-1\nlibnew 1.0-1\nbad 1-1\n";
    assert_eq!(replaces(si, sup), vec![
        ("jack2".to_string(), "pipewire-jack".to_string()),
        ("jack".to_string(), "pipewire-jack".to_string()),
        ("oldjack".to_string(), "pipewire-jack".to_string()),
    ]);
    assert!(replaces("", sup).is_empty());
    assert!(replaces("Replaces        : bash\n", sup).is_empty()); // no Name before it
}

/// Review 9c I1: the plan is what is shown (at most PLAN_MAX bytes), removes first; the rest is counted.
#[test]
fn a_long_plan_is_capped_removes_first_and_counted() {
    let mut sup = String::from("pipewire-jack 1.4-1 1048576\n");
    let mut q = String::from("jack2 1.9-1\n");
    for i in 0..200 {
        sup.push_str(&format!("libzz{i:03} 2.0-1 1048576\n"));
        q.push_str(&format!("libzz{i:03} 1.0-1\n"));
    }
    let r = vec![("jack2".to_string(), "pipewire-jack".to_string())];
    let p = update_plan(&sup, &q, &[], &r);
    assert!(p.len() <= PLAN_MAX, "{}", p.len());
    let lines: Vec<&str> = p.lines().collect();
    assert_eq!(lines[0], "remove jack2 (replaced by pipewire-jack)");
    assert_eq!(lines[1], "install pipewire-jack 1.4-1");
    let shown = lines.iter().filter(|l| l.starts_with("upgrade ")).count();
    assert!(shown > 10 && shown < 200);
    assert_eq!(lines[lines.len() - 2], format!("\u{2026} and {} more upgrades", 200 - shown));
    assert_eq!(lines[lines.len() - 1], "download size: 201.0 MiB");
    // deterministic: the same inputs, the same text and id
    assert_eq!(plan_id(&p), plan_id(&update_plan(&sup, &q, &[], &r)));
}

/// Review 9c M6: the download size (pacman's %s, bytes) is part of the plan.
#[test]
fn the_plan_names_the_download_size() {
    let p = update_plan("niri 26.04-2 3670016\n", "niri 26.04-1\n", &[], &[]);
    assert_eq!(p, "upgrade niri 26.04-1 -> 26.04-2\ndownload size: 3.5 MiB\n");
    assert_eq!(update_plan("niri 26.04-2 x\n", "niri 26.04-1\n", &[], &[]), "nothing to do\n");
}
