#[path = "../src/verdict.rt"]
mod verdict;
#[path = "../src/policy.rt"]
mod policy;
#[path = "../src/req.rt"]
mod req;
use policy::*;

fn no(_: &str) -> bool { false }
fn yes(_: &str) -> bool { true }

/// Privilege programs are never issued, even when installed and even by path (spec 2.3).
#[test]
fn privilege_programs_are_never_issued() {
    for p in ["sudo", "su", "doas", "pkexec", "run0", "systemd-run", "machinectl", "/usr/bin/sudo", "/bin/su"] {
        assert_eq!(classify(&[p, "id"], no, yes), Class::Unissued, "{p}");
        assert_eq!(
            decide(classify(&[p], no, yes), Context::from_conf("discretion", "irreversible", "")),
            Disposition::Requisition,
            "{p}"
        );
    }
    assert_eq!(classify(&["sudoku"], no, yes), Class::Irreversible);
}
