#[path = "../src/req.rt"]
mod req;
#[path = "../src/token.rt"]
mod token;
use req::Kind;
use token::*;

const T: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const U: &str = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

#[test]
fn who_asks() {
    assert_eq!(asker(1000, Some(961)), Asker::Controller);
    assert_eq!(asker(961, Some(961)), Asker::Gate);
    assert_eq!(asker(1200, Some(961)), Asker::Other);
    assert_eq!(asker(961, None), Asker::Other);
    assert_eq!(asker(0, Some(0)), Asker::Other); // root is never the gate
}

#[test]
fn the_controller_goes_the_gate_needs_a_token_nobody_else_gets_in() {
    assert_eq!(admit(Asker::Controller, Kind::Reboot, false), Admit::Go);
    assert_eq!(admit(Asker::Controller, Kind::Grant, false), Admit::Go);
    assert_eq!(admit(Asker::Gate, Kind::Reboot, false), Admit::Refused);
    assert_eq!(admit(Asker::Gate, Kind::Reboot, true), Admit::Redeem);
    assert_eq!(admit(Asker::Gate, Kind::Grant, true), Admit::Refused); // the gate never grants itself
    // controller-only (D-T3-9): a model-chosen access code, or an update the approval cannot show
    assert_eq!(admit(Asker::Gate, Kind::Rekey, true), Admit::Refused);
    assert_eq!(admit(Asker::Gate, Kind::Update, true), Admit::Refused);
    assert_eq!(admit(Asker::Controller, Kind::Rekey, false), Admit::Go);
    assert_eq!(admit(Asker::Gate, Kind::UpdatePlan, true), Admit::Redeem);
    assert_eq!(admit(Asker::Other, Kind::Reboot, true), Admit::Refused);
}

#[test]
fn a_token_works_once_for_exactly_its_request() {
    let mut g = Grants::default();
    assert!(g.grant(T, b"net-up\0", 100));
    assert_eq!(g.redeem(T, b"net-up\0", 101), Redeemed::Ok);
    assert_eq!(g.redeem(T, b"net-up\0", 102), Redeemed::Unknown); // replay
}

#[test]
fn a_mismatched_or_late_token_is_burned() {
    let mut g = Grants::default();
    assert!(g.grant(T, b"net-up\0", 100));
    assert_eq!(g.redeem(T, b"reboot", 101), Redeemed::Mismatch);
    assert_eq!(g.redeem(T, b"net-up\0", 102), Redeemed::Unknown);
    assert!(g.grant(U, b"reboot", 100));
    assert_eq!(g.redeem(U, b"reboot", 100 + TTL), Redeemed::Expired);
}

#[test]
fn grants_refuse_bad_tokens_duplicates_and_overflow() {
    let mut g = Grants::default();
    assert!(!g.grant("abc", b"reboot", 0));
    assert!(!g.grant(T, b"", 0));
    assert!(g.grant(T, b"reboot", 0));
    assert!(!g.grant(T, b"reboot", 0)); // same token twice
    for i in 0..MAX_GRANTS - 1 {
        let t = format!("{:064x}", i + 1000);
        assert!(g.grant(&t, b"reboot", 0));
    }
    assert!(!g.grant(U, b"reboot", 0)); // full
    g.prune(TTL); // all expired
    assert!(g.grant(U, b"reboot", TTL));
}

#[test]
fn same_bytes_compares_everything() {
    assert!(same_bytes(b"abc", b"abc"));
    assert!(!same_bytes(b"abc", b"abd"));
    assert!(!same_bytes(b"abc", b"abcd"));
    assert!(same_bytes(b"", b""));
}
