#[path = "../src/verdict.rt"]
mod verdict;
#[path = "../src/policy.rt"]
mod policy;
#[path = "../src/req.rt"]
mod req;
use policy::*;

fn yes(_: &str) -> bool { true }
fn no(_: &str) -> bool { false }

/// Spec 7, "The gate": the Agent never runs a program that raises privilege; root needs go through aisd.
#[test]
fn privilege_programs_are_never_issued() {
    for p in ["sudo", "su", "doas", "pkexec", "run0", "systemd-run", "machinectl", "/usr/bin/sudo", "/usr/bin/pkexec"] {
        assert_eq!(classify(&[p, "true"], no, yes), Class::Unissued, "{p}");
        let ctx = Context::from_conf("discretion", "irreversible", "");
        assert_eq!(decide(classify(&[p], no, yes), ctx), Disposition::Requisition, "{p}");
    }
    // a near name is not caught by accident
    assert_eq!(classify(&["sudoku"], no, yes), Class::Irreversible);
}
