#[path = "../src/sources.rt"]
mod sources;
use sources::*;

fn e(rev: u32, file: &str) -> Entry {
    Entry {
        rev,
        sha256: "ab".repeat(32),
        time: "2026-12-23T10:05Z".to_string(),
        file: file.to_string(),
        ext: "csv".to_string(),
        rows: 3,
        columns: vec!["a".to_string(), "b \"q\"".to_string()],
    }
}

#[test]
fn names() {
    assert!(valid_name("ok"));
    assert!(valid_name("a-b_1"));
    assert!(valid_name("9z"));
    assert!(valid_name(&"a".repeat(64)));
    assert!(!valid_name(""));
    assert!(!valid_name(&"a".repeat(65)));
    assert!(!valid_name("A"));
    assert!(!valid_name("../x"));
    assert!(!valid_name("-x"));
    assert!(!valid_name("_x"));
}

#[test]
fn refs() {
    assert_eq!(parse_ref("x@1"), Some(("x".to_string(), Rev::Num(1))));
    assert_eq!(parse_ref("x@latest"), Some(("x".to_string(), Rev::Latest)));
    assert_eq!(parse_ref("x@4294967295"), Some(("x".to_string(), Rev::Num(u32::MAX))));
    for bad in ["x@0", "x@01", "x@", "@1", "x@1@2", "x@99999999999", "x", "X@1", "x@-1", "x@Latest", "x@1a"] {
        assert_eq!(parse_ref(bad), None, "{bad}");
    }
}

#[test]
fn entry_line_exact() {
    let mut x = e(2, "data/a.csv");
    x.columns = vec!["a".to_string(), "b".to_string()];
    assert_eq!(
        entry_line(&x),
        format!("{{\"rev\":2,\"sha256\":\"{}\",\"time\":\"2026-12-23T10:05Z\",\"file\":\"data/a.csv\",\"ext\":\"csv\",\"rows\":3,\"columns\":[\"a\",\"b\"]}}", "ab".repeat(32))
    );
    x.columns.clear();
    assert!(entry_line(&x).ends_with("\"columns\":[]}"));
}

#[test]
fn round_trip_with_escapes() {
    let a = e(1, "we\"ird\\path\tx\u{1}y é.csv");
    let mut b = e(2, "b.csv");
    b.columns.clear();
    let text = format!("{}\n{}\n", entry_line(&a), entry_line(&b));
    assert_eq!(parse_index(&text), vec![a, b]);
}

#[test]
fn malformed_lines_skipped() {
    let good = entry_line(&e(3, "g.csv"));
    let text = format!(
        "not json\n{{\"rev\":1\n\n{good}\n{{\"rev\":0,\"sha256\":\"x\"}}\n{{\"rev\":\"1\"}}\n{good} trailing\n{{\"rev\":99999999999}}\n{{\"rev\":4,\"bogus\":1}}\n{{\"rev\":5,\"file\":\"bad\\q\"}}\n"
    );
    assert_eq!(parse_index(&text), vec![e(3, "g.csv")]);
    assert_eq!(parse_index(""), vec![]);
}

#[test]
fn json_whitespace_accepted() {
    let text = "{ \"rev\" : 7 , \"columns\" : [ \"a\" , \"b\" ] }\r\n";
    let got = parse_index(text);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].rev, 7);
    assert_eq!(got[0].columns, vec!["a".to_string(), "b".to_string()]);
    assert_eq!(got[0].file, "");
}

#[test]
fn next_rev_and_pick() {
    assert_eq!(next_rev(&[]), 1);
    let v = vec![e(1, "a"), e(3, "c"), e(2, "b")];
    assert_eq!(next_rev(&v), 4);
    assert_eq!(next_rev(&[e(u32::MAX, "m")]), u32::MAX);
    assert_eq!(pick(&v, &Rev::Num(2)).map(|x| x.file.as_str()), Some("b"));
    assert_eq!(pick(&v, &Rev::Latest).map(|x| x.file.as_str()), Some("c"));
    assert!(pick(&v, &Rev::Num(9)).is_none());
    assert!(pick(&[], &Rev::Latest).is_none());
}

#[test]
fn ext() {
    assert_eq!(ext_of("a.CSV"), "csv");
    assert_eq!(ext_of("noext"), "dat");
    assert_eq!(ext_of("dir.v/f"), "dat");
    assert_eq!(ext_of("/x/y/t.tar.gz"), "gz");
    assert_eq!(ext_of(".hidden"), "dat");
    assert_eq!(ext_of("a."), "dat");
    assert_eq!(ext_of("a.c$v"), "dat");
}
