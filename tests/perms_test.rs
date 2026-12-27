#[path = "../src/req.rt"]
mod req;
#[path = "../src/perms.rt"]
mod perms;
use perms::*;

fn row(p: &str) -> Perm { *TABLE.iter().find(|r| r.path == p).unwrap() }

/// Spec section 6 (with plan decisions D-T3-1..3): nothing the Agent may not read is readable by `agent`.
#[test]
fn the_section_6_table() {
    assert_eq!((row("/vault").owner, row("/vault").group, row("/vault").mode), (Who::Controller, Who::Ais, 0o2750));
    assert_eq!((row("/vault/ais.conf").group, row("/vault/ais.conf").mode), (Who::Ais, 0o640));
    assert_eq!((row("/vault/intel").owner, row("/vault/intel").mode), (Who::Controller, 0o700));
    assert_eq!((row("/vault/mail").owner, row("/vault/mail").group, row("/vault/mail").mode), (Who::Gate, Who::Gate, 0o700));
    assert_eq!((row("/vault/trail").owner, row("/vault/trail").group, row("/vault/trail").mode), (Who::Gate, Who::Ais, 0o750));
    let t = row("/vault/trail/papertrail.log");
    assert!(t.append_only && !t.dir && t.mode == 0o660);
    assert_eq!((row("/home/agent").owner, row("/home/agent").mode), (Who::Agent, 0o700));
    // no row gives "other" any bit, and none names ais-share except shared folders (made by aisd, not here)
    for r in TABLE.iter() {
        assert_eq!(r.mode & 0o007, 0, "{}", r.path);
        assert!(r.group != Who::AisShare, "{}", r.path);
    }
}

#[test]
fn tmpfiles_lines_for_a_controller() {
    let t = tmpfiles("tim");
    assert!(t.contains("d /vault 2750 tim ais -\n"));
    assert!(t.contains("z /vault/ais.conf 0640 tim ais -\n"));
    assert!(t.contains("d /vault/mail 0700 aisgate aisgate -\n"));
    assert!(t.contains("f /vault/trail/papertrail.log 0660 aisgate ais -\n"));
    assert!(t.contains("z /vault/trail/papertrail.log 0660 aisgate ais -\n"));
    assert!(t.contains("h /vault/trail/papertrail.log - - - - +a\n"));
    assert!(t.contains("d /home/agent 0700 agent agent -\n"));
    assert!(t.contains("z /.snapshots 0750 root root -\n"));
    assert!(!t.contains("f /vault/ais.conf")); // never created empty: an empty ais.conf would read as "configured"
}

const PASSWD: &str = "root:x:0:0::/root:/bin/bash\naisgate:x:961:961:AIS gate:/var/lib/aisgate:/usr/bin/nologin\n\
agent:x:1200:1200::/home/agent:/usr/bin/nologin\ntim:x:1000:1000::/home/tim:/usr/bin/rsh\n";

#[test]
fn passwd_lookups() {
    assert_eq!(passwd_uid(PASSWD, "aisgate"), Some(961));
    assert_eq!(passwd_uid(PASSWD, "nobody"), None);
    assert_eq!(passwd_name(PASSWD, 1000).as_deref(), Some("tim"));
    assert_eq!(passwd_home(PASSWD, 1000).as_deref(), Some("/home/tim"));
    assert_eq!(passwd_uid("bad:line\n", "bad"), None);
}

#[test]
fn shares_dropin_round_trips_and_drops_bad_paths() {
    let p = vec!["/home/tim/a".to_string(), "/home/tim/b/c".to_string()];
    let d = shares_dropin(&p);
    assert!(d.contains("[Service]\nBindPaths=-/home/tim/a\nReadOnlyPaths=-/home/tim/a/.git\nBindPaths=-/home/tim/b/c\n"));
    assert_eq!(shares_of(&d), p);
    assert_eq!(shares_of("[Service]\nBindPaths=-/etc\nBindPaths=-/home/tim/x y\nBindPaths=-/home/tim/x:/etc\nBindPaths=/home/tim/a\n"), Vec::<String>::new());
}

/// Fix round 2: the Mind (aisgate) reads skills, so their folder is the Controller's, group ais.
#[test]
fn skills_folder_is_group_ais() {
    let s = row("/vault/skills");
    assert!(s.dir && s.owner == Who::Controller && s.group == Who::Ais && s.mode == 0o2750);
    assert!(tmpfiles("tim").contains("d /vault/skills 2750 tim ais -\n"));
}
