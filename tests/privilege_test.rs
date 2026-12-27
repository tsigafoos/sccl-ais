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

/// Review carry (T3 11b): a wrapper runs the command after it (`env`, `timeout 5`, `script -c`, `sh -c "..."`),
/// so it is classed like `sh -c` (at least Irreversible), and what it wraps is checked again: a privilege or
/// network program inside is never issued.
#[test]
fn wrappers_are_classed_like_sh_c_and_their_inner_command_is_checked() {
    let ctx = Context::from_conf("discretion", "irreversible", "");
    let unissued: &[&[&str]] = &[
        &["env", "sudo", "true"], &["timeout", "5", "sudo", "id"], &["nice", "-n", "5", "/usr/bin/su"],
        &["xargs", "curl"], &["script", "-qc", "sudo id", "/dev/null"], &["unbuffer", "ssh", "host"],
        &["expect", "-c", "spawn sudo id"], &["sh", "-c", "sudo id"], &["bash", "-c", "true; curl x"],
        &["stdbuf", "-oL", "wget", "x"], &["nohup", "env", "FOO=1", "pkexec", "id"], &["setsid", "doas", "id"],
        &["sh", "-c", "$(sudo id)"], &["/usr/bin/env", "run0", "id"], &["flock", "/tmp/l", "sudo", "id"],
    ];
    for w in unissued {
        assert_eq!(classify(w, no, yes), Class::Unissued, "{w:?}");
        assert_eq!(decide(classify(w, no, yes), ctx), Disposition::Requisition, "{w:?}");
    }
    // A harmless inner command: still a wrapper, so Control is asked, never PROCEED.
    for w in [&["env", "ls"][..], &["timeout", "5", "ls"], &["sh", "-c", "ls"], &["script", "-c", "ls"], &["xargs", "echo"]] {
        assert_eq!(classify(w, no, yes), Class::Irreversible, "{w:?}");
        assert_eq!(decide(classify(w, no, yes), ctx), Disposition::Escalate, "{w:?}");
    }
    // Not installed: unknown, as any program that is not there.
    assert_eq!(classify(&["unbuffer", "ls"], no, no), Class::Unknown);
    // Words that merely contain a name are not caught.
    assert_eq!(classify(&["env", "sudoku"], no, yes), Class::Irreversible);
}
