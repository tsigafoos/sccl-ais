#[path = "../src/json.rt"]
mod json;
#[path = "../src/records.rt"]
mod records;
use records::*;

fn v(a: &[&str]) -> Vec<String> { a.iter().map(|s| s.to_string()).collect() }
fn jsonl(s: &str) -> Table { read(s.as_bytes(), Kind::Jsonl).unwrap() }

#[test]
fn missing_key_vs_null() {
    let t = jsonl("{\"id\":1,\"name\":\"a\"}\n{\"id\":2,\"name\":null}\n{\"id\":3}\n");
    assert_eq!(t.header, v(&["id", "name"]));
    assert_eq!(t.rows, vec![v(&["1", "a"]), v(&["2", "NA"]), v(&["3", ""])]);
    assert_eq!((t.missing, t.nulls), (1, 1));
}

#[test]
fn nested_objects_flatten() {
    let t = jsonl("{\"sku\":\"x\",\"price\":{\"amount\":\"9.50\",\"cur\":{\"code\":\"EUR\"}}}\n");
    assert_eq!(t.header, v(&["sku", "price.amount", "price.cur.code"]));
    assert_eq!(t.rows, vec![v(&["x", "9.50", "EUR"])]);
}

#[test]
fn arrays_kept_as_json_text_with_a_note() {
    let t = jsonl("{\"id\":1,\"tags\":[\"a\",2]}\n{\"id\":2,\"tags\":[]}\n");
    assert_eq!(t.rows, vec![v(&["1", "[\"a\",2]"]), v(&["2", "[]"])]);
    assert_eq!(t.notes, v(&["tags: arrays kept as JSON text"]));
    assert_eq!(to_csv(&t), "id,tags\n1,\"[\"\"a\"\",2]\"\n2,[]\n");
}

#[test]
fn big_numbers_and_leading_zeros_stay_exact() {
    let t = jsonl("{\"n\":123456789012345678901234567890,\"z\":\"000731\",\"d\":0.10000000000000000001,\"e\":1e3}\n");
    assert_eq!(t.rows, vec![v(&["123456789012345678901234567890", "000731", "0.10000000000000000001", "1e3"])]);
}

#[test]
fn json_array_of_objects() {
    let t = read(b"[\n {\"a\":1},\n {\"a\":2,\"b\":true}\n]\n", Kind::Json).unwrap();
    assert_eq!(t.header, v(&["a", "b"]));
    assert_eq!(t.rows, vec![v(&["1", ""]), v(&["2", "true"])]);
    assert_eq!(t.missing, 1);
    assert_eq!(read(b"[1]", Kind::Json).err().unwrap(), "item 1: not a JSON object");
}

#[test]
fn single_object() {
    let t = read(b"{\n  \"a\": \"x\",\n  \"b\": false\n}\n", Kind::Json).unwrap();
    assert_eq!(t.header, v(&["a", "b"]));
    assert_eq!(t.rows, vec![v(&["x", "false"])]);
}

#[test]
fn blank_lines_skipped() {
    let t = jsonl("\n{\"a\":1}\n\n   \n{\"a\":2}\n\n");
    assert_eq!(t.rows, vec![v(&["1"]), v(&["2"])]);
}

#[test]
fn bad_json_names_its_line() {
    let e = read(b"{\"a\":1}\n\n{\"a\":}\n", Kind::Jsonl).err().unwrap();
    assert!(e.starts_with("line 3: "), "{e}");
    assert_eq!(read(b"{\"a\":1}\n[2]\n", Kind::Jsonl).err().unwrap(), "line 2: not a JSON object");
    assert_eq!(read(b"\n\n", Kind::Jsonl).err().unwrap(), "no JSON records");
    assert_eq!(read(b"\xff", Kind::Jsonl).err().unwrap(), "not UTF-8; convert the file first");
}

#[test]
fn mixed_key_order_is_the_union_in_first_seen_order() {
    let t = jsonl("{\"b\":1,\"a\":2}\n{\"c\":3,\"a\":4}\n");
    assert_eq!(t.header, v(&["b", "a", "c"]));
    assert_eq!(t.rows, vec![v(&["1", "2", ""]), v(&["", "4", "3"])]);
    assert_eq!(t.missing, 2);
}

#[test]
fn detect_kinds_and_csv_passthrough() {
    assert!(matches!(detect(b"id,name\n1,a\n"), Kind::Csv));
    assert!(matches!(detect(b"\xff\xfe"), Kind::Csv));
    assert!(matches!(detect(b""), Kind::Csv));
    assert!(matches!(detect(b"  [ {\"a\":1} ]"), Kind::Json));
    assert!(matches!(detect(b"{\"a\":1}\n{\"a\":2}\n"), Kind::Jsonl));
    assert!(matches!(detect(b"{\"a\":1}"), Kind::Jsonl));
    assert!(matches!(detect(b"\xef\xbb\xbf{\"a\":1}\r\n"), Kind::Jsonl));
    assert!(matches!(detect(b"{\n  \"a\": 1\n}\n"), Kind::Json));
    assert!(read(b"id\n1\n", Kind::Csv).is_err());
}

#[test]
fn csv_quotes_delimiters_and_line_breaks() {
    let t = jsonl("{\"a\":\"x,y\",\"b\":\"say \\\"hi\\\"\",\"c\":\"p;q|r\\ts\",\"d\":\"two\\nlines\"}\n");
    assert_eq!(to_csv(&t), "a,b,c,d\n\"x,y\",\"say \"\"hi\"\"\",\"p;q|r\ts\",two lines\n");
    assert_eq!(t.notes, v(&["d: line breaks in values became spaces"]));
}
