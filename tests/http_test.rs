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

fn done(b: &[u8], eof: bool) -> (u16, String) {
    match parse_response(b, eof) {
        Parse::Done(c, body) => (c, String::from_utf8(body).unwrap()),
        other => panic!("{other:?}"),
    }
}
fn bad(b: &[u8], eof: bool) -> String {
    match parse_response(b, eof) { Parse::Bad(e) => e, other => panic!("{other:?}") }
}

#[test]
fn content_length_body() {
    let r = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 7\r\n\r\n{\"a\":1}";
    assert_eq!(done(r, false), (200, "{\"a\":1}".into()));
}

#[test]
fn every_split_point_waits_then_completes() {
    let r = b"HTTP/1.1 201 Created\r\nContent-Length: 5\r\n\r\nhello";
    for cut in 0..r.len() {
        assert_eq!(parse_response(&r[..cut], false), Parse::More, "cut {cut}");
    }
    assert_eq!(done(r, false), (201, "hello".into()));
}

#[test]
fn chunked_body_with_extensions_and_trailers() {
    let r = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4;x=y\r\nWiki\r\n5\r\npedia\r\nE\r\n in\r\n\r\nchunks.\r\n0\r\nX-T: 1\r\n\r\n";
    assert_eq!(done(r, false), (200, "Wikipedia in\r\n\r\nchunks.".into()));
    for cut in 0..r.len() - 2 {
        assert_eq!(parse_response(&r[..cut], false), Parse::More, "cut {cut}");
    }
}

#[test]
fn no_length_reads_to_close() {
    let r = b"HTTP/1.0 200 OK\r\n\r\nall of it";
    assert_eq!(parse_response(r, false), Parse::More);
    assert_eq!(done(r, true), (200, "all of it".into()));
}

#[test]
fn error_status_still_gives_body() {
    let r = b"HTTP/1.1 404 Not Found\r\ncontent-length: 9\r\n\r\nnot found";
    assert_eq!(done(r, false), (404, "not found".into()));
}

#[test]
fn informational_100_is_skipped() {
    let r = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
    assert_eq!(done(r, false), (200, "ok".into()));
}

#[test]
fn early_close_and_malformed_are_errors() {
    assert!(bad(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort", true).contains("5 of 10"));
    assert!(bad(b"HTTP/1.1 200 OK\r\nContent-Le", true).contains("before the headers ended"));
    assert!(bad(b"SMTP ready\r\n\r\n", false).contains("not an HTTP response"));
    assert!(bad(b"HTTP/1.1 2x0 OK\r\n\r\n", false).contains("status"));
    assert!(bad(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab", false).contains("content-length"));
    assert!(bad(b"HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n", false).contains("content-length"));
    assert!(bad(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n", false).contains("chunk"));
    assert!(bad(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nabX\r\n", false).contains("chunk"));
    assert!(bad(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nab", true).contains("closed"));
}

#[test]
fn oversized_headers_are_refused() {
    let mut r = b"HTTP/1.1 200 OK\r\n".to_vec();
    r.extend(std::iter::repeat(b'a').take(70_000));
    assert!(bad(&r, false).contains("headers"));
}

#[test]
fn hostile_sizes_and_codes() {
    let mut r = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
    r.extend(std::iter::repeat(b'a').take(8 * 1024 * 1024 + 1));
    assert!(bad(&r, true).contains("8 MiB"));
    assert!(bad(b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n", false).contains("8 MiB"));
    let conts = b"HTTP/1.1 100 Continue\r\n\r\n".repeat(20000);
    assert!(bad(&conts, false).contains("headers"));
    assert!(bad(b"HTTP/1.1 000 X\r\n\r\n", false).contains("status"));
    assert!(bad(b"HTTP/1.1 099 X\r\n\r\n", false).contains("status"));
    assert!(bad(b"HTTP/1.1 20 OK\r\n\r\n", false).contains("status"));
    assert!(bad(b"SMTP", false).contains("not an HTTP response"));
}

#[test]
fn transfer_encoding_rules() {
    let r = b"HTTP/1.1 404 NF\r\nTransfer-Encoding: Chunked\r\nContent-Length: 99\r\n\r\n2\r\nhi\r\n0\r\n\r\n";
    assert_eq!(done(r, false), (404, "hi".into()));
    assert!(bad(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n0\r\n\r\n", false).contains("unsupported transfer-encoding"));
    assert!(bad(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\n", false).contains("unsupported transfer-encoding"));
}

#[test]
fn server_text_in_errors_is_masked_and_capped() {
    let e = bad(b"HTTP/1.1 2x0 \x1b[31mOK\x7f\r\n\r\n", false);
    assert!(e.starts_with("bad status line: "), "{e}");
    assert!(!e.contains('\x1b') && !e.contains('\x7f'), "{e:?}");
    assert!(e.contains("?[31mOK?"), "{e}");
    let mut long = b"HTTP/1.1 999999 ".to_vec();
    long.extend(std::iter::repeat(b'z').take(500));
    long.extend_from_slice(b"\r\n\r\n");
    assert_eq!(bad(&long, false).len(), "bad status line: ".len() + 80);
    let e = bad(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: x\x1by\r\n\r\n", false);
    assert!(e.ends_with("x?y"), "{e:?}");
    let e = bad(b"HTTP/1.1 200 OK\r\nContent-Length: 1\x1b\r\n\r\n", false);
    assert!(e.ends_with("1?"), "{e:?}");
}
