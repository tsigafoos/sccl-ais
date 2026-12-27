#[path = "../src/json.rt"] mod json;
#[path = "../src/agent.rt"] mod agent;
#[path = "../src/link.rt"] mod link;
#[path = "../src/provider.rt"] mod provider;
// Stand-ins: link.rt's key-file search needs no system calls.
mod sys {
    pub fn run_to(_: &[u8], _: &str) -> i32 { -1 }
    pub fn mount(_: &str, _: &str, _: &str) -> i32 { -1 }
    pub fn umount(_: &str) -> i32 { 0 }
}
mod net {
    pub fn sync_clock() -> Result<(String, i64), String> { Err("stand-in".into()) }
    pub fn now_secs() -> u64 { 1_900_000_000 }
    thread_local! {
        /// (method, url, headers) of each fetch, for the test to check.
        pub static SEEN: std::cell::RefCell<Vec<(String, String, String)>> = std::cell::RefCell::new(Vec::new());
    }
    pub fn fetch(m: &str, u: &str, h: &str, _: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
        SEEN.with(|s| s.borrow_mut().push((m.to_string(), u.to_string(), h.to_string())));
        if u.starts_with("http://good") { return Ok((200, br#"{"data":[{"id":"m1"}]}"#.to_vec())); }
        if u.starts_with("http://page") { return Ok((200, b"{}".to_vec())); }
        Ok((401, br#"{"error":"x"}"#.to_vec()))
    }
}
mod ais {
    pub fn local_now() -> String { "now".into() }
}
mod tls {
    pub const TIME_FLOOR: i64 = 1_797_897_600;
}
mod vault {
    pub const ROOT: &str = "/nonexistent-vault";
    pub enum Found { Plain(String), Sealed(String), Missing }
    pub const CONF: &str = "/nonexistent-vault/ais.conf";
    thread_local! {
        /// ais.conf, for the tests to set and check.
        pub static MAP: std::cell::RefCell<std::collections::BTreeMap<String, String>> = std::cell::RefCell::new(Default::default());
    }
    thread_local! { pub static BROKEN: std::cell::Cell<bool> = std::cell::Cell::new(false); }
    pub fn unverified_then(p: &str, id: &str, then: &dyn Fn() -> Result<(), String>) -> Result<(), String> {
        update_conf_if(p, &|c| c.get("provider").map(|x| x == id).unwrap_or(false), &[("link_verified", None)])?;
        then()
    }
    pub fn read_conf() -> Option<std::collections::BTreeMap<String, String>> { Some(MAP.with(|m| m.borrow().clone())) }
    pub fn update_conf_if(_: &str, ok: &dyn Fn(&std::collections::BTreeMap<String, String>) -> bool, keys: &[(&str, Option<&str>)]) -> Result<(), String> {
        if BROKEN.with(|b| b.get()) { return Err("read-only".into()); }
        MAP.with(|m| {
            if !ok(&m.borrow()) { return; }
            for (k, v) in keys {
                match v { Some(v) => { m.borrow_mut().insert(k.to_string(), v.to_string()); } None => { m.borrow_mut().remove(*k); } }
            }
        });
        Ok(())
    }
    pub fn find() -> Found { Found::Missing }
    pub fn partitions() -> Vec<String> { Vec::new() }
}
use std::fs;
use link::key;

fn dir(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("ais-link-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().to_string()
}

#[test]
fn finds_a_key_in_any_small_txt_file() {
    let d = dir("any");
    fs::write(format!("{d}/notes.txt"), "nothing here").unwrap();
    fs::write(format!("{d}/My Key.TXT"), "my key:\r\n  sk-ant-api03-abcdefghijklmnop  \r\n").unwrap();
    fs::write(format!("{d}/key.md"), "sk-ant-api03-zzzzzzzzzzzzzzzz").unwrap(); // not .txt
    let (path, key) = link::find_key_in(&d).unwrap();
    assert!(path.ends_with("My Key.TXT"));
    assert_eq!(key, vec![("anthropic", "sk-ant-api03-abcdefghijklmnop".to_string())]);
}

#[test]
fn ais_key_txt_comes_first_and_big_files_are_skipped() {
    let d = dir("first");
    fs::write(format!("{d}/a.txt"), "sk-ant-api03-aaaaaaaaaaaaaaaa").unwrap();
    fs::write(format!("{d}/AIS-KEY.txt"), "sk-ant-api03-bbbbbbbbbbbbbbbb\n").unwrap();
    assert_eq!(link::find_key_in(&d).unwrap().1[0].1, "sk-ant-api03-bbbbbbbbbbbbbbbb");
    let e = dir("big");
    fs::write(format!("{e}/big.txt"), format!("{}sk-ant-api03-cccccccccccccccc", "x ".repeat(3000))).unwrap();
    assert!(link::find_key_in(&e).is_none());
}

#[test]
fn disk_prefix_by_name() {
    assert_eq!(link::disk_prefix("/dev/sda2"), "/dev/sda");
    assert_eq!(link::disk_prefix("/dev/nvme0n1p2"), "/dev/nvme0n1p");
    assert_eq!(link::disk_prefix("/dev/mmcblk0p12"), "/dev/mmcblk0p");
}

#[test]
fn blank_template_is_left_alone_and_model_lists_parse() {
    let d = dir("tmpl");
    fs::write(format!("{d}/ais-key.txt"), provider::KEY_TEMPLATE).unwrap();
    assert!(link::find_key_in(&d).is_none());
    fs::write(format!("{d}/ais-key.txt"), provider::KEY_TEMPLATE.replace("XAI_API_KEY=", "XAI_API_KEY=xai-abcdefghijklmnop")).unwrap();
    assert_eq!(link::find_key_in(&d).unwrap().1, vec![("xai", "xai-abcdefghijklmnop".to_string())]);
    assert_eq!(link::model_ids(r#"{"object":"list","data":[{"id":"grok-a"},{"id":"grok-b","x":1}]}"#), vec!["grok-a", "grok-b"]);
    assert!(link::model_ids("nope").is_empty());
}

#[test]
fn http_endpoints_use_the_native_client_and_write_no_files() {
    let files = ["/tmp/.ais-hdr", "/tmp/.ais-req.json"];
    assert!(files.iter().all(|f| fs::metadata(f).is_err()), "left over from an earlier run");
    let link = link::Link { p: provider::get("openai").unwrap(), endpoint: "http://h:11434/v1".into(),
                            model: "m".into(), key: Some("sk-test".into()) };
    let post = link::call(&link, "/chat/completions", Some("{}")).unwrap();
    assert_eq!(post, (401, r#"{"error":"x"}"#.to_string()));
    let get = link::call(&link, "/models", None).unwrap();
    assert_eq!(get.0, 401);
    let seen = net::SEEN.with(|s| s.borrow().clone());
    assert_eq!(seen.len(), 2);
    assert_eq!((seen[0].0.as_str(), seen[0].1.as_str()), ("POST", "http://h:11434/v1/chat/completions"));
    assert_eq!((seen[1].0.as_str(), seen[1].1.as_str()), ("GET", "http://h:11434/v1/models"));
    assert!(seen.iter().all(|(_, _, h)| h.lines().any(|l| l == "authorization: Bearer sk-test")));
    assert!(files.iter().all(|f| fs::metadata(f).is_err()));
}

#[test]
fn https_endpoints_use_the_native_client_too() {
    let link = link::Link { p: provider::get("anthropic").unwrap(), endpoint: "https://api.anthropic.com".into(),
                            model: "m".into(), key: None };
    assert_eq!(link::call(&link, "/v1/models", None).unwrap().0, 401);
    let seen = net::SEEN.with(|s| s.borrow().clone());
    assert_eq!((seen[0].0.as_str(), seen[0].1.as_str()), ("GET", "https://api.anthropic.com/v1/models"));
}

#[test]
fn from_conf_refuses_http_for_https_providers() {
    let c = |p: &str, e: &str| {
        let mut conf = std::collections::BTreeMap::new();
        for (k, v) in [("provider", p), ("endpoint", e), ("model", "m")] { conf.insert(k.to_string(), v.to_string()); }
        link::from_conf(&conf).map(|_| ())
    };
    assert!(c("anthropic", "http://api.anthropic.com").unwrap_err().contains("https://"));
    // No key exists in the test sandbox, so a passing endpoint ends at "no key yet", never at the https rule.
    assert!(c("anthropic", "https://proxy.example").unwrap_err().contains("key yet"));
    assert!(c("custom", "http://10.0.0.5:8080/v1").is_ok());
    assert!(c("ollama", "http://localhost:11434").is_ok());
}

#[test]
fn from_conf_ignores_link_transport() {
    let mut conf = std::collections::BTreeMap::new();
    conf.insert("provider".to_string(), "ollama".to_string());
    conf.insert("endpoint".to_string(), "http://h:11434/v1".to_string());
    conf.insert("model".to_string(), "m".to_string());
    conf.insert("link_transport".to_string(), "curl".to_string());
    assert!(link::from_conf(&conf).is_ok(), "an old link_transport is ignored");
}

/// A listing or a chat that works marks the link verified, but only the link ais.conf still has.
#[test]
fn a_working_call_verifies_the_link() {
    let set = |provider: &str, endpoint: &str, verified: &str| vault::MAP.with(|m| {
        *m.borrow_mut() = [("provider", provider), ("endpoint", endpoint), ("link_verified", verified), ("model", "m1")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    });
    let verified = || vault::MAP.with(|m| m.borrow().get("link_verified").cloned().unwrap_or_default());
    let to = |endpoint: &str| link::Link { p: provider::get("ollama").unwrap(), endpoint: endpoint.into(), model: "m1".into(), key: None };
    set("ollama", "http://good", "");
    link::models(&to("http://good")).unwrap();
    assert_eq!(verified(), "now");
    set("ollama", "http://good", "");
    link::chat(&to("http://good"), "{}").unwrap();
    assert_eq!(verified(), "now");
    set("ollama", "http://good", "earlier");
    link::models(&to("http://good")).unwrap();
    assert_eq!(verified(), "earlier");
    // Refused, no model list, or the settings changed while the call ran.
    for (provider, endpoint, call) in [("ollama", "http://bad", "http://bad"), ("ollama", "http://page", "http://page"),
        ("ollama", "http://other", "http://good"), ("custom", "http://good", "http://good")] {
        set(provider, endpoint, "");
        let _ = link::models(&to(call));
        assert_eq!(verified(), "", "{provider} {endpoint} {call}");
    }
    let c = vault::read_conf().unwrap();
    assert!(!link::current(&c, &to("http://good"), Some("new key".into())));
}

/// `ais link verify` succeeds, and marks the link, only on a list that has the model; any failure clears
/// the mark, but not that of a link set up meanwhile.
#[test]
fn a_failed_verify_clears_the_mark() {
    let set = |endpoint: &str, verified: &str, model: &str| vault::MAP.with(|m| {
        *m.borrow_mut() = [("provider", "ollama"), ("endpoint", endpoint), ("link_verified", verified), ("model", model)].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    });
    let verified = || vault::MAP.with(|m| m.borrow().get("link_verified").cloned().unwrap_or_default());
    let to = |endpoint: &str, model: &str| link::Link { p: provider::get("ollama").unwrap(), endpoint: endpoint.into(), model: model.into(), key: None };
    set("http://good", "", "m1");
    assert!(link::verify(&to("http://good", "m1")).is_ok());
    assert_eq!(verified(), "now");
    // 401, no model list, a model it does not offer (`ais link model` with a typed name).
    for (endpoint, model) in [("http://bad", "m1"), ("http://page", "m1"), ("http://good", "typed")] {
        for before in ["earlier", ""] {
            set(endpoint, before, model);
            assert!(link::verify(&to(endpoint, model)).is_err());
            assert_eq!(verified(), "", "{endpoint} {model}");
        }
    }
    set("http://new", "earlier", "m1");
    assert!(link::verify(&to("http://bad", "m1")).is_err());
    assert_eq!(verified(), "earlier");
    // An answer for the old model does not verify the new one.
    set("http://good", "", "typed");
    link::chat(&to("http://good", "m1"), "{}").unwrap();
    assert_eq!(verified(), "");
    set("http://bad", "earlier", "m1");
    vault::BROKEN.with(|b| b.set(true));
    assert!(link::verify(&to("http://bad", "m1")).unwrap_err().contains("may still show"));
}

#[test]
fn a_key_is_not_saved_when_the_mark_cannot_be_cleared() {
    let d = dir("mark");
    let path = format!("{d}/ollama.key");
    std::fs::write(&path, "old").unwrap();
    vault::MAP.with(|m| *m.borrow_mut() = [("provider", "ollama"), ("link_verified", "x")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
    vault::BROKEN.with(|b| b.set(true));
    assert!(link::save_key_at("conf", &path, "ollama", "new").unwrap_err().contains("not saved"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
    assert!(!std::path::Path::new(&format!("{path}.tmp")).exists());
    vault::BROKEN.with(|b| b.set(false));
    link::save_key_at("conf", &path, "ollama", "new").unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("new"));
    assert!(vault::MAP.with(|m| !m.borrow().contains_key("link_verified")));
}

#[test]
fn keys_come_from_credentials_first() {
    let d = std::env::temp_dir().join(format!("ais-cred-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("intel_custom.key"), "t3-fake-key\n").unwrap();
    // Edition 2024: the environment is shared with the other test threads; their ids have no file here.
    unsafe { std::env::set_var("CREDENTIALS_DIRECTORY", &d); }
    assert_eq!(key("custom").as_deref(), Some("t3-fake-key"));
    unsafe { std::env::remove_var("CREDENTIALS_DIRECTORY"); }
    let _ = std::fs::remove_dir_all(&d);
}
