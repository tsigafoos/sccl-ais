#[path = "../src/session.rt"]
mod session;
use session::*;

#[test]
fn leaving_on_purpose_stops_and_forgets_crashes() {
    let (kept, next) = after_exit(&[100, 110], 120, 0);
    assert!(matches!(next, Next::Stop));
    assert!(kept.is_empty());
}

#[test]
fn a_crash_restarts() {
    let (kept, next) = after_exit(&[], 100, 1);
    assert!(matches!(next, Next::Restart));
    assert_eq!(kept, vec![100]);
    // Killed by a signal (128 + 9) is a crash too.
    let (kept, next) = after_exit(&kept, 105, 137);
    assert!(matches!(next, Next::Restart));
    assert_eq!(kept, vec![100, 105]);
}

#[test]
fn the_third_crash_in_a_minute_falls_back() {
    let (kept, next) = after_exit(&[100, 130], 159, 1);
    assert!(matches!(next, Next::Fallback));
    assert_eq!(kept, vec![100, 130, 159]);
}

#[test]
fn crashes_older_than_a_minute_do_not_count() {
    let (kept, next) = after_exit(&[100, 130], 160, 1);
    assert!(matches!(next, Next::Restart));
    assert_eq!(kept, vec![130, 160]);
}

#[test]
fn cannot_start_falls_back_at_once() {
    // aisui's UI_CANNOT (3): no compositor socket, no font. Trying again would not help.
    let (_, next) = after_exit(&[], 100, CANNOT);
    assert!(matches!(next, Next::Fallback));
}

#[test]
fn a_clock_going_back_keeps_the_rule_sane() {
    let (kept, next) = after_exit(&[500], 100, 1);
    assert!(matches!(next, Next::Restart));
    assert_eq!(kept, vec![100]);
}

#[test]
fn base_commands_belong_to_base_io() {
    for c in ["install", "drift", "snapboot", "session", "ui", "approve"] {
        assert!(base_command(c), "{c}");
    }
    for c in ["orient", "net", "status", "", "theme"] {
        assert!(!base_command(c), "{c}");
    }
}

#[test]
fn t3_base_commands() {
    for c in ["share", "unshare", "rollback", "update", "approve"] { assert!(base_command(c), "{c}"); }
    assert!(!base_command("ask"));
}

#[test]
fn stdin_approvals_only_from_a_terminal() {
    assert!(console_link_ok("/dev/pts/3"));
    assert!(console_link_ok("/dev/tty1"));
    assert!(!console_link_ok("pipe:[12345]"));
    assert!(!console_link_ok("/dev/null"));
    assert!(!console_link_ok("/home/tim/answers.txt"));
}
