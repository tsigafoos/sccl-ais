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
    let st = steps(7, "k-0123abcd", "i-4567ef01", 1767000000, &[]).unwrap();
    let lines = cmd(&st);
    let at = |s: &str| lines.iter().position(|l| l == s).unwrap_or_else(|| panic!("missing: {s}\n{lines:#?}"));
    let rw = at("mount -o remount,rw /boot");
    let top = at("mount -o subvolid=5 /dev/mapper/root /run/ais/top");
    let snapn = at("btrfs subvolume snapshot /run/ais/top/@snapshots/7/snapshot /run/ais/top/@rollback-new");
    let lock = at("rm -f /run/ais/top/@rollback-new/var/lib/pacman/db.lck");
    let old = at("cp /boot/vmlinuz-linux /boot/vmlinuz-linux.old");
    let keep = at("mv /run/ais/top/@ /run/ais/top/@rollback-1767000000");
    let swap = at("mv /run/ais/top/@rollback-new /run/ais/top/@");
    let k = at("mv /boot/vmlinuz-linux.new /boot/vmlinuz-linux");
    at("cp /boot/ais/k-0123abcd /boot/vmlinuz-linux.new");
    at("cp /boot/ais/i-4567ef01 /boot/initramfs-linux.img.new");
    let menu = at("ais snapboot");
    let gone = at("rm -f /boot/vmlinuz-linux.old /boot/initramfs-linux.img.old");
    assert!(rw < top && top < snapn && snapn < lock && lock < old && old < keep && keep < swap && swap < k && k < menu && menu < gone);
    assert!(steps(7, "../etc", "i-4567ef01", 1, &[]).is_none());
}

/// Review C4: a failure after `@` was renamed must leave an `@` and a matching kernel and initramfs.
#[test]
fn a_failure_in_the_middle_is_undone_newest_first() {
    let st = steps(7, "k-0123abcd", "i-4567ef01", 1767000000, &[]).unwrap();
    let swap = cmd(&st).iter().position(|l| l == "mv /run/ais/top/@rollback-new /run/ais/top/@").unwrap();
    // the swap itself failed: undo everything before it
    let u: Vec<String> = unwind(&st, swap).iter().map(|w| w.join(" ")).collect();
    assert_eq!(u.first().map(|s| s.as_str()), Some("mv /run/ais/top/@rollback-1767000000 /run/ais/top/@"));
    let del = u.iter().position(|l| l == "btrfs subvolume delete /run/ais/top/@rollback-new").unwrap();
    let um = u.iter().position(|l| l == "umount /run/ais/top").unwrap();
    assert!(del < um);
    // a failure between the kernel and the initramfs: both go back to the .old copies
    let k = cmd(&st).iter().position(|l| l == "mv /boot/vmlinuz-linux.new /boot/vmlinuz-linux").unwrap();
    let u: Vec<String> = unwind(&st, k + 1).iter().map(|w| w.join(" ")).collect();
    assert_eq!(u.first().map(|s| s.as_str()), Some("cp /boot/vmlinuz-linux.old /boot/vmlinuz-linux"));
    assert!(u.contains(&"mv /run/ais/top/@ /run/ais/top/@rollback-new".to_string()));
    assert!(unwind(&st, 0).is_empty());
}

#[test]
fn old_rollbacks_beyond_two_are_deleted() {
    let list = "ID 256 gen 9 top level 5 path @\nID 300 gen 9 top level 5 path @rollback-100\n\
ID 301 gen 9 top level 5 path @rollback-300\nID 302 gen 9 top level 5 path @rollback-200\nID 303 gen 9 top level 5 path @snapshots\n";
    let r = rollbacks_in(list);
    assert_eq!(r, vec!["@rollback-100", "@rollback-200", "@rollback-300"]);
    // a new one is about to be made: keep the newest one, so two remain
    assert_eq!(stale(&r, 1), vec!["@rollback-100", "@rollback-200"]);
    let st = steps(7, "k-0123abcd", "i-4567ef01", 1767000000, &stale(&r, 1)).unwrap();
    assert!(cmd(&st).contains(&"btrfs subvolume delete /run/ais/top/@rollback-100".to_string()));
}

#[test]
fn update_plans_name_the_kernel_and_have_a_stable_id() {
    let qu = "linux 6.17.1.arch1-1 -> 6.17.4.arch1-1\nniri 26.04-1 -> 26.04-2\nfoo 1-1 -> 2-1 [ignored]\n";
    let p = update_plan(qu, &["nftables".to_string()]);
    assert_eq!(p, "install nftables\nkernel linux 6.17.1.arch1-1 -> 6.17.4.arch1-1\nupgrade niri 26.04-1 -> 26.04-2\n");
    assert!(kernel_change(&p));
    assert_eq!(plan_id(&p).len(), 64);
    assert_eq!(plan_id(&p), plan_id(&p.clone()));
    assert_ne!(plan_id(&p), plan_id("nothing to do\n"));
    assert_eq!(update_plan("", &[]), "nothing to do\n");
}
