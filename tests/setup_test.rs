#[path = "../src/zones.rt"]
mod zones;
#[path = "../src/provider.rt"]
mod provider;
#[path = "../src/setup.rt"]
mod setup;
use setup::*;

#[test]
fn text_takes_default_or_refuses_empty() {
    assert_eq!(text_answer("Smith", None), Ok("Smith".to_string()));
    assert_eq!(text_answer("", Some("x")), Ok("x".to_string()));
    assert_eq!(text_answer("", None), Err(REQUIRED));
}

#[test]
fn pick_by_number_random_or_typed() {
    assert_eq!(pick_answer("2", SPHERES, 0), Ok("Whitehall".to_string()));
    assert_eq!(pick_answer("?", CODENAMES, 3), Ok("Sable".to_string()));
    assert_eq!(pick_answer("Gliff", SPHERES, 0), Ok("Gliff".to_string()));
    assert_eq!(pick_answer("", SPHERES, 0), Err(REQUIRED));
    assert_eq!(pick_answer("?", &[], 3), Err(REQUIRED)); // the wizard used to divide by zero here
    assert_eq!(pick_answer("9", SPHERES, 0), Ok("9".to_string()));
}

#[test]
fn offsets_codes_models() {
    assert!(offset_ok("-12") && offset_ok("14") && offset_ok("0"));
    assert!(!offset_ok("15") && !offset_ok("-13") && !offset_ok("x") && !offset_ok(""));
    assert_eq!(code_check("short", "short"), Err(SHORT_CODE));
    assert_eq!(code_check("hunter2hunter2", "hunter2hunter3"), Err(CODE_MISMATCH));
    assert_eq!(code_check("hunter2hunter2", "hunter2hunter2"), Ok(()));
    assert_eq!(model_answer("1", models("ollama")), Ok("llama3.1:8b".to_string()));
    assert_eq!(model_answer("mine", &[]), Ok("mine".to_string()));
    assert!(model_answer("", models("ollama")).is_err());
}

#[test]
fn endpoints() {
    assert!(asks_address("ollama") && asks_address("custom") && !asks_address("anthropic"));
    assert!(endpoint_asked("anthropic") && !endpoint_asked("none"));
    assert_eq!(endpoint_answer("ollama", ""), "");
    assert_eq!(endpoint_answer("ollama", "100.1.2.3"), "http://100.1.2.3:11434/v1");
    assert_eq!(endpoint_answer("anthropic", ""), default_endpoint("anthropic"));
    assert_eq!(endpoint_answer("anthropic", "https://x/v1"), "https://x/v1");
    assert_eq!(endpoint_answer("none", ""), "");
}

#[test]
fn keys() {
    assert!(key_asked("anthropic", false).is_some());
    assert!(key_asked("anthropic", true).is_none());
    assert!(key_asked("ollama", false).is_none());
    let p = key_asked("anthropic", false).unwrap();
    assert!(key_check(p, "nonsense").is_err());
}

#[test]
fn choices() {
    let hq = [("terminal", "T"), ("bureau", "B")];
    assert_eq!(choice_at(0, &hq, &["bureau"]), Ok("terminal"));
    assert_eq!(choice_at(1, &hq, &["bureau"]), Err(LOCKED.to_string()));
    assert_eq!(choice_at(5, &hq, &[]), Err("Choose 1 to 2.".to_string()));
    assert_eq!(choice_answer("", &hq, &["bureau"], None), Ok("terminal"));
    assert_eq!(choice_answer("", THEMES, &[], Some(0)), Ok("teal"));
    assert_eq!(choice_answer("3", THEMES, &[], Some(0)), Ok("mono"));
    assert!(choice_answer("", THEMES, &[], None).is_err());
}

#[test]
fn zone_labels_and_wrap() {
    assert_eq!(zone_label("london"), "UK and Ireland: London, Dublin, Lisbon");
    assert_eq!(zone_label("other"), OTHER_ZONE);
    assert_eq!(zone_label("nowhere"), "");
    for (id, label) in zones::choices() { assert_eq!(zone_label(id), label); }
    assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
    assert_eq!(wrap("a\nb", 0), ["a", "b"]);
}

#[test]
fn themes_are_the_builtin_ones() {
    // theme::NAMES, in order (theme.rt is not linked here; checked by name).
    let ids: Vec<&str> = THEMES.iter().map(|t| t.0).collect();
    assert_eq!(ids, ["teal", "amber", "mono"]);
}
