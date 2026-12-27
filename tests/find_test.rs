#[path = "../src/verdict.rt"]
mod verdict;
#[path = "../src/policy.rt"]
mod policy;
#[path = "../src/req.rt"]
mod req;
use policy::*;

fn no(_: &str) -> bool { false }

#[test]
fn find_actions_need_approval() {
    for a in ["-exec", "-execdir", "-ok", "-okdir", "-delete", "-fprint", "-fprint0", "-fprintf", "-fls"] {
        assert_eq!(classify(&["find", ".", "-name", "x", a, "y"], no, no), Class::Irreversible, "{a}");
    }
    assert_eq!(classify(&["find", ".", "-name", "x"], no, no), Class::Observe);
}
