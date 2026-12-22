#[path = "../src/http.rt"]
mod http;

use http::*;

#[test]
fn parse_url_splits_scheme_host_port_path() {
    let u = parse_url("http://100.125.182.76:11434/v1/chat/completions").unwrap();
    assert_eq!(u, Url { https: false, host: "100.125.182.76".into(), port: 11434, path: "/v1/chat/completions".into() });
    let u = parse_url("https://api.anthropic.com").unwrap();
    assert_eq!((u.https, u.host.as_str(), u.port, u.path.as_str()), (true, "api.anthropic.com", 443, "/"));
    let u = parse_url("http://box/x?y=1").unwrap();
    assert_eq!((u.port, u.path.as_str()), (80, "/x?y=1"));
}

#[test]
fn parse_url_rejects_bad_urls() {
    for bad in ["", "ftp://x/", "http://", "http://:80/", "http://h:0/", "http://h:99999/", "http://h:x/", "http://u@h/", "http://h h/"] {
        assert_eq!(parse_url(bad), None, "{bad}");
    }
}

#[test]
fn request_bytes_are_exact() {
    let u = parse_url("http://10.0.0.5:11434/v1/chat/completions").unwrap();
    let r = request("POST", &u, "content-type: application/json\nauthorization: Bearer k\n", Some(b"{}"));
    assert_eq!(String::from_utf8(r).unwrap(),
        "POST /v1/chat/completions HTTP/1.1\r\nhost: 10.0.0.5:11434\r\nconnection: close\r\naccept-encoding: identity\r\n\
         content-type: application/json\r\nauthorization: Bearer k\r\ncontent-length: 2\r\n\r\n{}");
}

#[test]
fn request_get_default_port_no_body() {
    let u = parse_url("http://box/models").unwrap();
    let r = String::from_utf8(request("GET", &u, "", None)).unwrap();
    assert_eq!(r, "GET /models HTTP/1.1\r\nhost: box\r\nconnection: close\r\naccept-encoding: identity\r\n\r\n");
}

#[test]
fn request_drops_header_lines_with_cr_or_blank() {
    let u = parse_url("http://box/").unwrap();
    let r = String::from_utf8(request("GET", &u, "a: 1\n\nb: 2\r\nevil\rx: y\n", None)).unwrap();
    assert!(r.contains("a: 1\r\nb: 2\r\n\r\n"), "{r}");
    assert!(!r.contains("evil"));
}

#[test]
fn parse_url_rejects_injection_in_path_and_host() {
    for bad in ["http://box/x HTTP/1.1\r\nX-Evil: 1\r\n\r\nGET /admin", "http://box/a b", "http://box/a\r\nb", "http://box/a\x7f", "http://h\x01/"] {
        assert_eq!(parse_url(bad), None, "{bad:?}");
    }
}

#[test]
fn request_rejects_bad_method() {
    let u = parse_url("http://box/").unwrap();
    for m in ["GET\r\nX: y", "", "get", "ABCDEFGHIJK"] {
        assert!(request(m, &u, "", None).is_empty(), "{m:?}");
    }
    assert!(!request("ABCDEFGHIJ", &u, "", None).is_empty());
}
