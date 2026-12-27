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

#[test]
fn only_a_fresh_super_return_from_the_compositor_approves() {
    let ok = |shown, tty, sup| approve_check(true, shown, 1000, 1000, tty, sup);
    assert_eq!(ok(2000, Some(0), 120), Approve::Yes);
    // Super was pressed before the approval appeared: a key already held cannot approve what just appeared
    assert_eq!(ok(2000, Some(0), 2500), Approve::NoSuperKey);
    // no Super at all, or too long ago (niri IPC spawn; a script)
    assert_eq!(ok(5000, Some(0), -1), Approve::NoSuperKey);
    assert_eq!(ok(5000, Some(0), SUPER_WINDOW_MS + 1), Approve::NoSuperKey);
    // typed in a Terminal window: it has a controlling terminal
    assert_eq!(ok(2000, Some(34817), 120), Approve::FromTerminal);
    assert_eq!(ok(2000, None, 120), Approve::FromTerminal); // unknown: refused
    assert_eq!(ok(100, Some(0), 50), Approve::TooSoon);
    assert_eq!(approve_check(true, 2000, 1000, 1200, Some(0), 120), Approve::WrongUser);
    assert_eq!(approve_check(false, 0, 1000, 1000, Some(0), 120), Approve::NothingPending);
    assert!(Approve::NoSuperKey.cancels() && Approve::FromTerminal.cancels() && !Approve::NothingPending.cancels());
}

#[test]
fn tty_from_proc_stat() {
    assert_eq!(stat_tty("4242 (ais) S 1 4242 4242 0 -1 4194560 ..."), Some(0));
    assert_eq!(stat_tty("4242 (a (b) c) S 1 4242 4242 34817 4242 ..."), Some(34817));
    assert_eq!(stat_tty("garbage"), None);
}

#[test]
fn the_first_refused_attempt_cancels_so_a_good_one_after_it_finds_nothing() {
    // As aisui's ui_control: a refusal that cancels clears the pending approval.
    for bad in [(1200, Some(0), 120, 2000), (1000, Some(34817), 120, 2000), (1000, Some(0), 50, 100), (1000, Some(0), -1, 2000)] {
        let (uid, tty, sup, shown) = bad;
        let v = approve_check(true, shown, 1000, uid, tty, sup);
        assert!(v != Approve::Yes && v.cancels(), "{v:?}");
        let pending = !v.cancels();
        // A proper Super+Return right after: nothing is waiting any more.
        assert_eq!(approve_check(pending, 2000, 1000, 1000, Some(0), 120), Approve::NothingPending);
    }
    for v in [Approve::Yes, Approve::NothingPending, Approve::WrongUser, Approve::FromTerminal, Approve::TooSoon, Approve::NoSuperKey] {
        assert_eq!(v.cancels(), !matches!(v, Approve::Yes | Approve::NothingPending));
        assert!(!v.text().is_empty());
    }
    assert_eq!(Approve::Yes.text(), "approved");
}

#[test]
fn an_aisui_whose_binary_was_replaced_is_still_aisui() {
    // After `ais update` replaces /usr/bin/rsh, the running aisui's /proc/PID/exe ends in " (deleted)".
    assert_eq!(exe_link("/usr/bin/rsh (deleted)"), "/usr/bin/rsh");
    assert_eq!(exe_link("/usr/bin/rsh"), "/usr/bin/rsh");
    assert_eq!(exe_link("/usr/bin/foot"), "/usr/bin/foot");
    assert_ne!(exe_link("/usr/bin/foot (deleted)"), exe_link("/usr/bin/rsh"));
}
