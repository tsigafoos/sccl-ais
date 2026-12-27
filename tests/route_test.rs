#[path = "../src/verdict.rt"]
mod verdict;
#[path = "../src/policy.rt"]
mod policy;
#[path = "../src/req.rt"]
mod req;
#[path = "../src/route.rt"]
mod route;
use route::*;

fn yes(_: &str) -> bool { true }

#[test]
fn root_requests_go_to_aisd() {
    assert!(matches!(place(&["ais", "net", "up"]), Place::Root(r) if r.kind == req::Kind::NetUp));
    assert!(matches!(place(&["reboot"]), Place::Root(r) if r.kind == req::Kind::Reboot));
    assert!(matches!(place(&["ais", "share", "/home/tim/p"]), Place::Root(_)));
}

const VIEWS: [&[&str]; 14] = [&["ais", "status"], &["ais", "orient"], &["ais", "whoami"], &["ais", "controller"],
    &["ais", "sphere"], &["ais", "standing-orders"], &["ais", "clearance"], &["ais", "papertrail"], &["ais", "sitrep"],
    &["ais", "skills"], &["ais", "discretion"], &["ais", "role", "list"], &["ais", "role", "show", "scout"], &["ais", "orders"]];

/// D-T3-8: the mind holds the keys and the network, so it runs only views that change nothing.
#[test]
fn every_mind_view_is_observe_in_the_gate() {
    for w in VIEWS {
        assert_eq!(place(w), Place::Mind, "{w:?}");
        assert_eq!(policy::classify(w, yes, yes), policy::Class::Observe, "{w:?}");
    }
}

#[test]
fn mail_and_memory_run_in_the_mind() {
    for w in [&["ais", "mail"][..], &["ais", "mail", "read", "3"], &["ais", "mail", "send", "a@b", "--subject", "s", "--body", "b"],
              &["remember", "k", "v"], &["recall"], &["forget", "k"]] {
        assert_eq!(place(w), Place::Mind, "{w:?}");
    }
}

#[test]
fn changes_from_the_mind_are_not_here() {
    for w in [&["ais", "mail", "save", "1", "2", "/home/agent/x"][..], &["ais", "link"], &["ais", "link", "pair", "--tailscale"],
              &["ais", "link", "verify"], &["ais", "link", "setup"], &["ais", "role", "set", "x"], &["ais", "orders", "autonomy", "full"],
              &["ais", "status", "extra"], &["ais", "secret", "list"], &["ais", "mail", "delete", "3"]] {
        assert!(matches!(place(w), Place::NotHere(_)), "{w:?}");
    }
}

#[test]
fn everything_else_runs_as_agent() {
    for w in [&["ls", "/home/agent"][..], &["cat", "/run/ais/log/browser.log"], &["ais", "query", "x.csv"],
              &["ais", "inspect", "a", "|", "ais", "transform", "b"], &["bash", "-c", "true"], &["ais", "update"]] {
        assert_eq!(place(w), Place::Exec, "{w:?}");
    }
}
