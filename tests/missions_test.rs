#[path = "../src/conf.rt"] mod conf;
#[path = "../src/missions.rt"] mod missions;
#[path = "../src/trail.rt"] mod trail;

fn tmp(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("ais-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_str().unwrap().to_string()
}

#[test]
fn lifecycle() {
    let r = tmp("m");
    assert!(missions::active(&r).is_none());
    let a = missions::create(&r, "Recon", "map the Sphere", "20261220", 1, "").unwrap();
    assert_eq!(a.id, "20261220-01");
    let b = missions::create(&r, "Second", "", "20261220", 2, "accountant").unwrap();
    assert_eq!(b.id, "20261220-02");
    assert_eq!(b.get("role"), "accountant");
    assert_eq!(a.get("role"), "");
    assert_eq!(missions::active(&r).unwrap().id, "20261220-02");
    missions::resume(&r, "20261220-01").unwrap();
    assert_eq!(missions::active(&r).unwrap().get("name"), "Recon");
    let id = missions::debrief(&r, "mapped", "check mounts first", 3).unwrap();
    assert_eq!(id, "20261220-01");
    assert!(missions::active(&r).is_none());
    let d = std::fs::read_to_string(format!("{r}/missions/20261220-01/debrief.md")).unwrap();
    assert!(d.contains("## Lessons\ncheck mounts first"));
    assert!(missions::resume(&r, "20261220-01").is_err());
    missions::close(&r, "20261220-02", "aborted", 4).unwrap();
    assert_eq!(missions::list(&r)[1].get("status"), "aborted");
    assert!(missions::create(&r, " ", "", "20261220", 5, "").is_err());
}

#[test]
fn trail_round_trip() {
    let r = tmp("t");
    let p = format!("{r}/papertrail.log");
    trail::append(&p, &trail::Entry { time: 3600 * 7 + 60 * 5, actor: "agent".into(), mission: "m1".into(),
        disposition: "PROCEED".into(), status: "0".into(), command: "ls\t/".into() }).unwrap();
    trail::append(&p, &trail::Entry { time: 1, actor: "controller".into(), mission: "".into(),
        disposition: "".into(), status: "1".into(), command: "cp a b".into() }).unwrap();
    std::fs::write(&p, std::fs::read_to_string(&p).unwrap() + "garbage\n").unwrap();
    let e = trail::read(&p);
    assert_eq!(e.len(), 2);
    assert_eq!(e[0].command, "ls /");
    assert_eq!(e[1].actor, "controller");
    assert_eq!(trail::hhmm(e[0].time), "07:05");
}

/// What the station asks on every key agrees with `active`, and a tampered pointer names no path.
#[test]
fn current_reads_only_the_pointer() {
    let r = tmp("c");
    assert_eq!(missions::current(&r), None);
    missions::create(&r, "One", "", "20261220", 1, "").unwrap();
    assert_eq!(missions::current(&r).as_deref(), Some("20261220-01"));
    std::fs::create_dir_all(format!("{r}/other")).unwrap();
    std::fs::write(format!("{r}/other/mission.conf"), "status=active\n").unwrap();
    for bad in ["", "../other", "/etc", ".", "nope", "20261220-09"] {
        std::fs::write(format!("{r}/missions/active"), bad).unwrap();
        assert_eq!(missions::current(&r), None, "{bad}");
    }
    missions::resume(&r, "20261220-01").unwrap();
    assert!(missions::current(&r).is_some());
    missions::close(&r, "20261220-01", "done", 2).unwrap();
    assert_eq!(missions::current(&r), None);
}
