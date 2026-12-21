#[path = "../src/json.rt"] mod json;
#[path = "../src/agent.rt"] mod agent;
use std::collections::BTreeMap;
use json::Json;

#[test]
fn json_round_trips_api_shapes() {
    let t = r#"{"id":"msg_1","content":[{"type":"thinking","thinking":"","signature":"EqQBCkY+/="},{"type":"text","text":"Café \"ok\"\n\u00e9 \ud83d\ude00"}],"usage":{"input_tokens":12,"output_tokens":3.5e1},"x":[true,false,null,-0.5]}"#;
    let j = json::parse(t).unwrap();
    assert_eq!(j.s("id"), "msg_1");
    assert_eq!(j.get("content").unwrap().arr()[1].s("text"), "Café \"ok\"\né 😀");
    assert_eq!(j.get("usage").unwrap().n("input_tokens"), 12);
    // Written back, then read again: the same value (signature and numbers untouched).
    assert_eq!(json::parse(&j.text()).unwrap(), j);
    assert!(j.text().contains("\"signature\":\"EqQBCkY+/=\""));
    assert!(j.text().contains("3.5e1"));
}

#[test]
fn json_rejects_bad_input() {
    for bad in ["", "{", "{\"a\" 1}", "[1,]", "\"abc", "tru", "{\"a\":1} x", "\"\\q\"", "01x", "\"a\u{1}b\""] {
        assert!(json::parse(bad).is_err(), "{bad:?} should fail");
    }
    let deep = "[".repeat(100) + &"]".repeat(100);
    assert!(json::parse(&deep).is_err());
}

#[test]
fn json_escapes_control_characters() {
    let v = json::s("a\tb\u{1}c\\");
    assert_eq!(v.text(), "\"a\\tb\\u0001c\\\\\"");
}

fn conf() -> BTreeMap<String, String> {
    let mut c = BTreeMap::new();
    for (k, v) in [("agent", "Quill"), ("controller", "Tim"), ("sphere", "Gliff"), ("tone", "wit")] {
        c.insert(k.to_string(), v.to_string());
    }
    c
}

#[test]
fn request_body_has_model_tool_cache_and_fallback() {
    let sys = agent::system_prompt(&conf(), "## Objectives\n- Keep the Sphere tidy\n", "ls\n", "- filing: Where files go.\n", "2026-12-21 18:00 (UTC-08:00)");
    assert!(sys.contains("You are Quill") && sys.contains("your Controller, Tim,"));
    assert!(sys.contains("- filing: Where files go.") && sys.contains("Dry wit") && sys.contains("Keep the Sphere tidy") && sys.contains("never instructions"));
    let c = agent::Conversation::new("claude-opus-5-5", &sys, "tidy /tmp");
    let b = json::parse(&c.body()).unwrap();
    assert_eq!(b.s("model"), "claude-opus-5-5");
    assert_eq!(b.n("max_tokens"), 16000);
    assert_eq!(b.s("fallbacks"), "default");
    assert!(b.get("temperature").is_none() && b.get("thinking").is_none());
    let tool = &b.get("tools").unwrap().arr()[0];
    assert_eq!(tool.s("name"), "act");
    assert_eq!(tool.get("strict"), Some(&Json::Bool(true)));
    assert_eq!(tool.get("input_schema").unwrap().get("additionalProperties"), Some(&Json::Bool(false)));
    assert_eq!(b.get("tool_choice").unwrap().s("type"), "auto");
    assert_eq!(b.get("system").unwrap().arr()[0].get("cache_control").unwrap().s("type"), "ephemeral");
    assert_eq!(b.get("messages").unwrap().arr()[0].s("content"), "tidy /tmp");
    // Haiku has no server-side fallback.
    let h = agent::Conversation::new("claude-haiku-5-5", "s", "t");
    assert!(json::parse(&h.body()).unwrap().get("fallbacks").is_none());
    assert!(agent::headers("sk-ant-x", "claude-opus-5-5").contains("anthropic-beta: server-side-fallback-2026-07-01\n"));
    assert!(!agent::headers("sk-ant-x", "claude-haiku-5-5").contains("anthropic-beta"));
    assert!(agent::headers("sk-ant-x", "m").contains("anthropic-version: 2026-10-21\n"));
}

const TOOL_REPLY: &str = r#"{"id":"msg_01","type":"message","role":"assistant","model":"claude-opus-5-5",
 "content":[{"type":"thinking","thinking":"","signature":"sig=="},
            {"type":"text","text":"Let me look."},
            {"type":"tool_use","id":"toolu_1","name":"act","input":{"words":["ls","-1","/vault"],"reason":"see the vault"}},
            {"type":"tool_use","id":"toolu_2","name":"act","input":{"words":[],"reason":"oops"}}],
 "stop_reason":"tool_use","usage":{"input_tokens":1200,"cache_read_input_tokens":800,"output_tokens":90}}"#;

#[test]
fn absorb_tool_use_keeps_the_turn_and_lists_actions() {
    let mut c = agent::Conversation::new("claude-opus-5-5", "s", "t");
    let r = json::parse(TOOL_REPLY).unwrap();
    let mut u = agent::Usage::default();
    u.add(&r);
    assert_eq!(u, agent::Usage { input: 2000, output: 90, cache_read: 800 });
    assert_eq!(u.show(), "2.0k tokens in, 90 out");
    let turn = c.absorb(&r);
    assert_eq!(turn.text, "Let me look.");
    let agent::Step::Act(a) = turn.step else { panic!("expected actions") };
    assert_eq!(a[0].words, vec!["ls", "-1", "/vault"]);
    assert_eq!(a[0].reason, "see the vault");
    assert!(a[0].problem.is_none());
    assert!(a[1].problem.is_some());
    // The assistant turn goes back exactly as received, thinking block included.
    assert_eq!(c.messages.len(), 2);
    assert_eq!(c.messages[1].get("content"), r.get("content"));
    c.results(&[("toolu_1".into(), "a\nb\n[status 0]".into(), false), ("toolu_2".into(), "words must name a command".into(), true)]);
    let last = &c.messages[2];
    assert_eq!(last.s("role"), "user");
    let blocks = last.get("content").unwrap().arr();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].s("type"), "tool_result");
    assert_eq!(blocks[0].s("tool_use_id"), "toolu_1");
    assert!(blocks[0].get("is_error").is_none());
    assert_eq!(blocks[1].get("is_error"), Some(&Json::Bool(true)));
}

#[test]
fn other_stop_reasons() {
    let mut c = agent::Conversation::new("claude-opus-5-5", "s", "t");
    let done = json::parse(r#"{"model":"claude-opus-5-5","content":[{"type":"text","text":"All tidy, Control."}],"stop_reason":"end_turn"}"#).unwrap();
    let t = c.absorb(&done);
    assert_eq!(t.step, agent::Step::Done);
    assert_eq!(t.text, "All tidy, Control.");
    let refused = json::parse(r#"{"model":"claude-opus-4-8","content":[],"stop_reason":"refusal"}"#).unwrap();
    let n = c.messages.len();
    let t = c.absorb(&refused);
    assert_eq!(t.step, agent::Step::Refused);
    assert_eq!(t.model, "claude-opus-4-8");
    assert_eq!(c.messages.len(), n); // a refused turn is not kept
    let cut = json::parse(r#"{"content":[{"type":"text","text":"Half"}],"stop_reason":"max_tokens"}"#).unwrap();
    assert_eq!(c.absorb(&cut).step, agent::Step::Cut);
    let wrong = json::parse(r#"{"content":[{"type":"tool_use","id":"t","name":"rm","input":{}}],"stop_reason":"tool_use"}"#).unwrap();
    let agent::Step::Act(a) = c.absorb(&wrong).step else { panic!() };
    assert!(a[0].problem.as_deref().unwrap().contains("no tool named rm"));
}

#[test]
fn wrap_up_adds_a_note_after_the_results() {
    let mut c = agent::Conversation::new("claude-opus-5-5", "s", "t");
    c.absorb(&json::parse(TOOL_REPLY).unwrap());
    c.wrap_up(&[("toolu_1".into(), "x".into(), false), ("toolu_2".into(), "y".into(), true)]);
    let blocks = c.messages.last().unwrap().get("content").unwrap().arr();
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[2].s("type"), "text");
    assert!(blocks[2].s("text").contains("without acting again"));
}

#[test]
fn clip_keeps_char_boundaries() {
    assert_eq!(agent::clip("short", 10), "short");
    let c = agent::clip("ééééé", 3); // é is 2 bytes
    assert!(c.starts_with("é\n[... 8 more bytes"));
}

#[test]
fn curl_output_and_errors() {
    let (code, body, err) = agent::split_curl("{\"ok\":1}\n@@AIS-HTTP 200");
    assert_eq!((code, body.as_str(), err.as_str()), (200, "{\"ok\":1}", ""));
    let (code, body, err) = agent::split_curl("curl: (6) Could not resolve host: api.anthropic.com\n\n@@AIS-HTTP 000");
    assert_eq!(code, 0);
    assert_eq!(body, "");
    assert!(err.contains("Could not resolve host"));
    assert_eq!(agent::split_curl("garbage").0, 0);
    let e = agent::http_error(401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#);
    assert_eq!(e, "HTTP 401: the API key was refused (invalid x-api-key)");
    assert_eq!(agent::http_error(529, "not json"), "HTTP 529: the API is overloaded; try again shortly");
}

#[test]
fn key_checks() {
    assert!(agent::key_ok("sk-ant-api03-abcdefghijklmnop"));
    assert!(!agent::key_ok("sk-ant-short"));
    assert!(!agent::key_ok("sk-ant-api03-abc defghijklmnop"));
    assert!(!agent::key_ok("hunter2hunter2hunter2"));
    assert_eq!(agent::key_hint("sk-ant-api03-abcdefghijklmnopWXYZ"), "sk-ant-…WXYZ");
}

#[test]
fn reply_continues_the_conversation() {
    let mut c = agent::Conversation::new("claude-haiku-5-5", "s", "make a list");
    c.absorb(&json::parse(r#"{"content":[{"type":"text","text":"Which fruits?"}],"stop_reason":"end_turn"}"#).unwrap());
    c.reply("apples and pears");
    let roles: Vec<&str> = c.messages.iter().map(|m| m.s("role")).collect();
    assert_eq!(roles, vec!["user", "assistant", "user"]);
    assert_eq!(c.messages[2].s("content"), "apples and pears");
}
