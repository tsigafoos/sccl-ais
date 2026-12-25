#[path = "../src/report.rt"]
mod report;
use std::collections::BTreeMap;

fn full() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for (k, v) in [("controller", "C"), ("sphere", "S"), ("agent", "A"), ("hq", "terminal"), ("provider", "ollama")] {
        m.insert(k.to_string(), v.to_string());
    }
    m
}
const ALL: report::VaultFacts = report::VaultFacts { orders: true, orders_has_sop: true, armoury: true, skills: true };

#[test]
fn limited_until_the_link_is_verified() {
    let mut m = full();
    assert_eq!(report::link(&m), "ollama, no model (not verified)");
    m.insert("model".into(), "llama3".into());
    m.insert("endpoint".into(), "http://user:pass@host".into());
    let (lines, overall) = report::readiness(&m, &ALL, true);
    assert_eq!(lines[4], ("Intelligence Link", "ollama, llama3 (not verified)".to_string()));
    assert_eq!(overall, "READY (LIMITED)");
    m.insert("link_verified".into(), "2026-12-25 10:00".into());
    let (lines, overall) = report::readiness(&m, &ALL, true);
    assert_eq!(lines[4].1, "ollama, llama3");
    assert_eq!(overall, "READY");
    m.insert("provider".into(), "none".into());
    let (lines, overall) = report::readiness(&m, &ALL, true);
    assert_eq!((lines[4].1.as_str(), overall.as_str()), ("NOT CONFIGURED", "READY (LIMITED)"));
}
#[test]
fn not_ready_when_something_missing() {
    let mut m = full();
    m.remove("agent");
    let (lines, overall) = report::readiness(&m, &ALL, true);
    assert_eq!(lines[3].1, "MISSING");
    assert_eq!(overall, "NOT READY");
}
#[test]
fn none_provider_is_not_configured() {
    let mut m = full();
    m.insert("provider".to_string(), "none".to_string());
    assert_eq!(report::readiness(&m, &ALL, true).0[4].1, "NOT CONFIGURED");
}
#[test]
fn render_lines_up() {
    let (lines, overall) = report::readiness(&full(), &ALL, true);
    let text = report::render(&lines, &overall);
    assert!(text.contains("  Controller Identity ............ VERIFIED\n"));
    assert!(text.contains("  OPERATIONAL STATUS ............. READY (LIMITED)\n"));
}
