#[path = "../src/provider.rt"] mod provider;
#[path = "../src/pair.rt"] mod pair;
#[path = "../src/qr.rt"] mod qr;

const TOKEN: &str = "0123456789abcdef01234567";

fn req(method: &str, path: &str, body: &str) -> pair::Request {
    pair::Request { method: method.into(), path: path.into(), body: body.into() }
}

#[test]
fn parses_requests_in_pieces() {
    let raw = b"POST /pair/x HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\nab";
    assert!(pair::parse(raw).is_none(), "body not all here yet");
    let full = b"POST /pair/x HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\nabcde";
    let r = pair::parse(full).unwrap().unwrap();
    assert_eq!((r.method.as_str(), r.path.as_str(), r.body.as_str()), ("POST", "/pair/x", "abcde"));
    assert!(pair::parse(b"GET /").is_none());
    assert!(pair::parse(b"nonsense\r\n\r\n").unwrap().is_err());
    assert!(pair::parse(b"POST / HTTP/1.1\r\nContent-Length: 99999\r\n\r\n").unwrap().is_err());
}

#[test]
fn decodes_forms() {
    let f = pair::form("provider=xai&key=xai-abc%2B%2Fdef+g&endpoint=&x");
    assert_eq!(f["provider"], "xai");
    assert_eq!(f["key"], "xai-abc+/def g");
    assert_eq!(f["endpoint"], "");
    assert_eq!(f["x"], "");
    assert_eq!(pair::form("k=%zz%4")["k"], "%zz%4");
}

#[test]
fn only_the_token_path_is_served() {
    assert!(matches!(pair::handle(&req("GET", "/", ""), TOKEN, "Quill"), pair::Outcome::Stranger(_)));
    assert!(matches!(pair::handle(&req("GET", "/pair/wrong", ""), TOKEN, "Quill"), pair::Outcome::Stranger(_)));
    let pair::Outcome::Reply(page) = pair::handle(&req("GET", &format!("/pair/{TOKEN}"), ""), TOKEN, "Quill<x>") else { panic!() };
    let page = String::from_utf8(page).unwrap();
    assert!(page.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(page.contains("Cache-Control: no-store"));
    assert!(page.contains("Quill&lt;x&gt;"), "names are escaped");
    for p in provider::ALL { assert!(page.contains(&format!("value=\"{}\"", p.id))); }
}

#[test]
fn a_good_post_pairs_and_a_bad_one_shows_the_form_again() {
    let path = format!("/pair/{TOKEN}");
    let good = "provider=anthropic&key=sk-ant-api03-abcdefghijklmnop&endpoint=&model=";
    let pair::Outcome::Paired(page, p) = pair::handle(&req("POST", &path, good), TOKEN, "Quill") else { panic!() };
    assert!(String::from_utf8(page).unwrap().contains("Received"));
    assert_eq!(p, pair::Pairing { provider: "anthropic", endpoint: "https://api.anthropic.com".into(),
                                   key: Some("sk-ant-api03-abcdefghijklmnop".into()), model: String::new() });
    let pair::Outcome::Reply(page) = pair::handle(&req("POST", &path, "provider=openai&key=nope"), TOKEN, "Q") else { panic!() };
    let page = String::from_utf8(page).unwrap();
    assert!(page.contains("class=err") && page.contains("OpenAI"));
    assert!(!page.contains("nope"), "the bad key is not echoed back");
}

#[test]
fn validates_each_provider() {
    let v = |b: &str| pair::validate(&pair::form(b));
    let o = v("provider=ollama&endpoint=100.1.2.3&model=llama3.2:3b").unwrap();
    assert_eq!((o.endpoint.as_str(), o.key.is_none(), o.model.as_str()), ("http://100.1.2.3:11434/v1", true, "llama3.2:3b"));
    assert!(v("provider=ollama").is_err(), "Ollama needs an address");
    let c = v("provider=custom&endpoint=http://192.168.1.20:1234/v1/").unwrap();
    assert_eq!(c.endpoint, "http://192.168.1.20:1234/v1");
    assert!(v("provider=custom&endpoint=192.168.1.20").is_err());
    assert!(v("provider=ollama-cloud").is_err(), "cloud needs a key");
    assert_eq!(v("provider=ollama-cloud&key=0123456789abcdef.abc").unwrap().endpoint, "https://ollama.com/v1");
    assert_eq!(v("provider=xai&key=xai-abcdefghijklmnop").unwrap().endpoint, "https://api.x.ai/v1");
    assert!(v("provider=xai&key=xai-abcdefghijklmnop&endpoint=http://api.x.ai/v1").unwrap_err().contains("https://"));
    assert!(v("provider=nobody&key=x").is_err());
    assert!(v("provider=xai&key=xai-abcdefghijklmnop&model=two words").is_err());
}

#[test]
fn qr_sizes_and_reed_solomon() {
    // The standard's worked example (HELLO WORLD, 1-M).
    let d = [32u8, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
    assert_eq!(qr::rs_remainder(&d, 10), vec![196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
    assert_eq!(qr::version_for(14), Some(1));
    assert_eq!(qr::version_for(15), Some(2));
    assert_eq!(qr::version_for(213), Some(10));
    assert_eq!(qr::version_for(214), None);
    let q = qr::encode(b"http://192.168.60.116:8411/pair/0123456789abcdef01234567").unwrap();
    assert_eq!(q.size, 33); // version 4
    // Finder corners dark, separators light.
    assert!(q.get(0, 0) && q.get(32, 0) && q.get(0, 32));
    assert!(!q.get(7, 0) && !q.get(25, 0));
    assert_eq!(qr::format_bits(0), 0b101010000010010);
    let r = qr::render(&q);
    assert_eq!(r.lines().count(), 37);
    assert!(r.lines().all(|l| l.len() == 74));
}

#[test]
fn secret_names_and_values() {
    for n in ["wifi-home", "GITHUB_TOKEN", "a.b", "x"] { assert!(pair::name_ok(n), "{n}"); }
    for n in ["", ".hidden", "../etc", "a/b", "sp ace", &"n".repeat(65)] { assert!(!pair::name_ok(n), "{n}"); }
    assert!(pair::value_ok("correct horse battery").is_ok(), "spaces are fine");
    assert!(pair::value_ok("").is_err());
    assert!(pair::value_ok("two\nlines").is_err());
    assert!(pair::value_ok("nul\0").is_err());
    assert!(pair::value_ok(&"v".repeat(4097)).is_err());
}

#[test]
fn a_secret_page_takes_one_value() {
    let path = format!("/pair/{TOKEN}");
    let h = |m: &str, p: &str, b: &str| pair::handle_secret(&req(m, p, b), TOKEN, "Quill", "Wi-Fi password for <Home>");
    assert!(matches!(h("GET", "/pair/nope", ""), pair::Outcome::Stranger(_)));
    let pair::Outcome::Reply(page) = h("GET", &path, "") else { panic!() };
    let page = String::from_utf8(page).unwrap();
    assert!(page.contains("type=password") && page.contains("&lt;Home&gt;"));
    let pair::Outcome::Reply(page) = h("POST", &path, "value=") else { panic!() };
    assert!(String::from_utf8(page).unwrap().contains("class=err"));
    let pair::Outcome::Value(page, v) = h("POST", &path, "value=hunter2+with+spaces%21") else { panic!() };
    assert_eq!(v, "hunter2 with spaces!");
    let page = String::from_utf8(page).unwrap();
    assert!(page.contains("Received") && !page.contains("hunter2"), "the value is never echoed");
    assert!(matches!(h("PUT", &path, ""), pair::Outcome::Reply(_)));
}
