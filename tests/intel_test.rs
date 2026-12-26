#[path = "../src/conf.rt"] mod conf;
#[path = "../src/zones.rt"] mod zones;
#[path = "../src/provider.rt"]
mod provider;
#[path = "../src/setup.rt"]
mod setup;
#[path = "../src/wizard.rt"] mod wizard;
#[path = "../src/verdict.rt"]
mod verdict;
#[path = "../src/policy.rt"] mod policy;
#[path = "../src/report.rt"] mod report;
#[path = "../src/intel.rt"] mod intel;
use std::collections::BTreeMap;

fn facts() -> intel::Facts {
    let mut c = BTreeMap::new();
    for (k, v) in [("agent", "Quill"), ("controller", "Tim"), ("sphere", "Langley"), ("provider", "ollama"),
                   ("autonomy", "report"), ("escalation", "destructive"), ("timezone", "pacific")] {
        c.insert(k.to_string(), v.to_string());
    }
    let orders = wizard::orders_md(&c);
    intel::Facts {
        conf: c, orders, armoury: intel::parse_armoury(&wizard::armoury_conf()),
        skills: vec![("recon".into(), "Survey a directory tree".into())],
        mission: Some(("20261220-01".into(), "Recon".into())), active_missions: 1, pending_approvals: 0,
        last_contact: Some("08:42".into()), hostname: "langley".into(), disks: vec![("/".into(), 1 << 30, 1 << 29)],
    }
}

#[test]
fn orient_block() {
    let o = intel::orient(&facts(), false);
    assert!(o.contains("Identity            : QUILL\n"));
    assert!(o.contains("Intelligence        : ollama, no model (not verified)\n"));
    assert!(o.contains("Clearance           : DELEGATED\n"));
    assert!(o.contains("Standing Orders     : 6 ACTIVE\n"));
    assert!(o.contains("Available Tools     : 4 OF 7\n"));
    assert!(o.contains("Last Contact        : 08:42\n"));
    assert!(o.contains("Operational status  : READY\n"));
    assert!(intel::orient(&facts(), true).contains("Current mission: Recon"));
}
#[test]
fn orders_numbered() {
    let f = facts();
    let o = intel::orders(&f.orders);
    assert_eq!(o.len(), 6);
    assert_eq!(o[0].1, "Primary objectives and responsibilities");
    assert!(intel::standing_orders(&f).starts_with("ORDER 001\n"));
    assert!(intel::controller(&f, "--directives").contains("ORDER 003  Levels of autonomy"));
}
#[test]
fn clearance_table_follows_orders() {
    let t = intel::clearance(&facts());
    assert!(t.contains("Overwrite (cp/mv onto existing data)         ESCALATE"));
    assert!(t.contains("Reversible change (mkdir, new files)         PROCEED"));
    assert!(t.contains("Unissued equipment (network, comms)          REQUISITION"));
}
#[test]
fn quartermaster_and_skills() {
    let f = facts();
    assert!(intel::quartermaster(&f, true).contains("Communications"));
    assert!(!intel::quartermaster(&f, true).contains("Shell and command execution"));
    assert!(intel::skills(&f, Some("SURVEY")).contains("recon"));
    assert!(intel::skills(&f, Some("zzz")).contains("know what they don't know"));
}
#[test]
fn whoami_and_sphere() {
    let f = facts();
    assert!(intel::whoami(&f, "--role").contains("Agent Quill, serving Controller Tim in Sphere Langley"));
    assert!(intel::whoami(&f, "--authority").contains("Act, then report"));
    assert!(intel::sphere(&f, "").contains("host langley"));
    assert!(intel::sphere(&f, "--map").contains("1024 MiB total"));
}
