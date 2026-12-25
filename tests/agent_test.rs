#[path = "../src/json.rt"] mod json;
#[path = "../src/agent.rt"] mod agent;
#[path = "../src/provider.rt"] mod provider;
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
    // What only Control can run is named, so the Agent never says it doesn't exist.
    for cmd in ["ais link model|pair|setup|verify", "ais orders edit", "ais role use NAME", "ais theme NAME", "ais net join", "ais net tailscale up", "ais mail setup", "ui off"] {
        assert!(sys.contains(cmd), "{cmd}");
    }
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
    let a = provider::get("anthropic").unwrap();
    assert!(provider::headers(a, Some("sk-ant-x"), Some(agent::FALLBACK_BETA)).contains("anthropic-beta: server-side-fallback-2026-07-01\n"));
    assert!(!provider::headers(a, Some("sk-ant-x"), None).contains("anthropic-beta"));
    assert!(provider::headers(a, Some("sk-ant-x"), None).contains("anthropic-version: 2026-10-21\n"));
    assert!(provider::headers(a, Some("sk-ant-x"), None).contains("x-api-key: sk-ant-x\n"));
    let o = provider::get("openai").unwrap();
    assert!(provider::headers(o, Some("sk-x"), None).contains("authorization: Bearer sk-x\n"));
    assert!(!provider::headers(provider::get("ollama").unwrap(), None, None).contains("authorization"));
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
fn http_errors() {
    let e = agent::http_error(401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#);
    assert_eq!(e, "HTTP 401: the API key was refused (invalid x-api-key)");
    assert_eq!(agent::http_error(529, "not json"), "HTTP 529: the API is overloaded; try again shortly");
}

#[test]
fn key_checks() {
    let a = provider::get("anthropic").unwrap();
    assert!(provider::key_ok(a, "sk-ant-api03-abcdefghijklmnop"));
    assert!(!provider::key_ok(a, "sk-ant-short"));
    assert!(!provider::key_ok(a, "sk-ant-api03-abc defghijklmnop"));
    assert!(!provider::key_ok(a, "hunter2hunter2hunter2"));
    let o = provider::get("openai").unwrap();
    assert!(provider::key_ok(o, "sk-proj-abcdefghijklmnop"));
    assert!(!provider::key_ok(o, "sk-ant-api03-abcdefghijklmnop"), "an Anthropic key is not OpenAI's");
    assert!(provider::key_ok(provider::get("xai").unwrap(), "xai-abcdefghijklmnop"));
    assert!(provider::key_ok(provider::get("ollama-cloud").unwrap(), "0123456789abcdef.abcdef"));
    assert_eq!(provider::key_hint("sk-ant-api03-abcdefghijklmnopWXYZ"), "sk-ant-…WXYZ");
}

#[test]
fn keys_from_files() {
    let k = provider::keys_in("# mine\nANTHROPIC_API_KEY=\"sk-ant-api03-abcdefghijklmnop\"\nexport XAI_API_KEY=xai-abcdefghijklmnop\nOPENAI_API_KEY=\n");
    assert_eq!(k, vec![("anthropic", "sk-ant-api03-abcdefghijklmnop".to_string()), ("xai", "xai-abcdefghijklmnop".to_string())]);
    assert!(provider::keys_in(provider::KEY_TEMPLATE).is_empty(), "the blank template holds no key");
    assert_eq!(provider::keys_in("my key:  sk-proj-abcdefghijklmnop  ")[0].0, "openai");
    assert_eq!(provider::keys_in("OLLAMA_API_KEY=0123456789abcdef.abc")[0].0, "ollama-cloud");
}

#[test]
fn endpoints() {
    assert_eq!(provider::ollama_endpoint("100.1.2.3"), "http://100.1.2.3:11434/v1");
    assert_eq!(provider::ollama_endpoint("omen:8080"), "http://omen:8080/v1");
    assert_eq!(provider::ollama_endpoint("http://h:11434/"), "http://h:11434/v1");
    assert!(provider::endpoint_ok("http://192.168.1.20:1234/v1"));
    assert!(!provider::endpoint_ok("ftp://x"));
    assert!(!provider::endpoint_ok("http:// x"));
    assert!(!provider::endpoint_ok("https://"));
}

const OPENAI_TOOL_REPLY: &str = r#"{"id":"chatcmpl-1","model":"grok-x","choices":[{"index":0,"finish_reason":"tool_calls",
 "message":{"role":"assistant","content":null,"tool_calls":[
   {"id":"call_1","type":"function","function":{"name":"act","arguments":"{\"words\":[\"ls\",\"/tmp\"],\"reason\":\"look\"}"}},
   {"id":"call_2","type":"function","function":{"name":"act","arguments":"not json"}}]}}],
 "usage":{"prompt_tokens":100,"completion_tokens":7}}"#;

#[test]
fn openai_wire_round_trip() {
    let mut c = agent::Conversation::on(provider::Wire::OpenAi, "xai", "grok-x", "SYS", "tidy /tmp");
    let b = json::parse(&c.body()).unwrap();
    assert_eq!(b.get("messages").unwrap().arr()[0].s("role"), "system");
    assert_eq!(b.get("messages").unwrap().arr()[0].s("content"), "SYS");
    assert_eq!(b.n("max_tokens"), 16000);
    let f = &b.get("tools").unwrap().arr()[0];
    assert_eq!(f.s("type"), "function");
    assert_eq!(f.get("function").unwrap().s("name"), "act");
    assert!(f.get("function").unwrap().get("strict").is_none(), "strict only for OpenAI itself");
    assert!(f.get("function").unwrap().get("parameters").unwrap().get("properties").is_some());
    let r = json::parse(OPENAI_TOOL_REPLY).unwrap();
    let mut u = agent::Usage::default();
    u.add(&r);
    assert_eq!((u.input, u.output), (100, 7));
    let t = c.absorb(&r);
    let agent::Step::Act(acts) = t.step else { panic!("expected actions") };
    assert_eq!(acts[0].words, vec!["ls", "/tmp"]);
    assert_eq!(acts[0].reason, "look");
    assert!(acts[0].problem.is_none());
    assert!(acts[1].problem.is_some());
    c.results(&[("call_1".into(), "a\nb".into(), false), ("call_2".into(), "bad".into(), true)]);
    let roles: Vec<&str> = c.messages.iter().map(|m| m.s("role")).collect();
    assert_eq!(roles, vec!["system", "user", "assistant", "tool", "tool"]);
    assert_eq!(c.messages[3].s("tool_call_id"), "call_1");
    assert!(c.messages[4].s("content").starts_with("ERROR: "));
    assert_eq!(c.messages[2].get("tool_calls").unwrap().arr().len(), 2);
    // OpenAI itself: max_completion_tokens and a strict tool.
    let o = agent::Conversation::on(provider::Wire::OpenAi, "openai", "m", "s", "t");
    let ob = json::parse(&o.body()).unwrap();
    assert_eq!(ob.n("max_completion_tokens"), 16000);
    assert_eq!(ob.get("tools").unwrap().arr()[0].get("function").unwrap().get("strict"), Some(&Json::Bool(true)));
    // Done, cut, filtered.
    let mut d = agent::Conversation::on(provider::Wire::OpenAi, "ollama", "m", "s", "t");
    let t = d.absorb(&json::parse(r#"{"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Done."}}]}"#).unwrap());
    assert_eq!((t.step, t.text.as_str()), (agent::Step::Done, "Done."));
    let t = d.absorb(&json::parse(r#"{"choices":[{"finish_reason":"length","message":{"content":"x"}}]}"#).unwrap());
    assert_eq!(t.step, agent::Step::Cut);
    let t = d.absorb(&json::parse(r#"{"choices":[{"finish_reason":"content_filter","message":{"content":""}}]}"#).unwrap());
    assert_eq!(t.step, agent::Step::Refused);
    assert_eq!(agent::http_error(404, r#"{"error":"model \"x\" not found"}"#), "HTTP 404: not found (check the model name) (model \"x\" not found)");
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

/// The whole command in one item (some models do that) is told how to send it, not run as a program's name.
#[test]
fn a_command_in_one_word_is_explained() {
    let mut c = agent::Conversation::new("claude-opus-5-5", "", "x");
    let r = json::parse(r#"{"stop_reason":"tool_use","content":[{"type":"tool_use","id":"t","name":"act","input":{"words":["cat /tmp/a.txt"],"reason":"r"}},
        {"type":"tool_use","id":"u","name":"act","input":{"words":["pwd"],"reason":"r"}}]}"#).unwrap();
    let agent::Step::Act(a) = c.absorb(&r).step else { panic!() };
    assert!(a[0].problem.as_deref().unwrap().contains("[\"cat\",\"/tmp/a.txt\"]"), "{:?}", a[0].problem);
    assert!(a[1].problem.is_none());
}
