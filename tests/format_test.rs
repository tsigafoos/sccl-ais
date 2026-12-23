#[path = "../src/conf.rt"]
mod conf;
#[path = "../src/inspect.rt"]
mod inspect;
#[path = "../src/transform.rt"]
mod transform;
#[path = "../src/format.rt"]
mod format;
#[path = "../src/json.rt"]
mod json;
#[path = "../src/records.rt"]
mod records;
use transform::{transform, Recipe};

const CSV: &str = "sku;price;pack;when;ok;note\n000731;12,50 EUR;10 pcs/box;13/05/26;yes;\"a, \"\"b\"\"\"\n000732;8,00 EUR;6 pcs/box;2026-05-01;n;x|y\n";

fn out() -> transform::Outcome { transform(CSV.as_bytes(), &Recipe::default()).unwrap() }

#[test]
fn csv_round_trips_through_inspect() {
    let text = format::csv(&out());
    assert!(text.starts_with("sku,price,price_currency,pack_qty,pack_unit,when,ok,note\n000731,12.50,EUR,10,pcs/box,2026-05-13,true,\"a, \"\"b\"\"\"\n"));
    let again = inspect::inspect(text.as_bytes(), &inspect::Options::default()).unwrap();
    assert_eq!(again.rows, 2);
    assert_eq!(again.columns[0].kind, inspect::Kind::Identifier);
}

#[test]
fn json_keeps_types_and_zeros() {
    let j = format::json(&out());
    assert!(j.contains("\"sku\":\"000731\""));
    assert!(j.contains("\"price\":12.50"));
    assert!(j.contains("\"pack_qty\":10"));
    assert!(j.contains("\"ok\":true"));
    assert!(j.contains("\"when\":\"2026-05-13\""));
}

#[test]
fn markdown_escapes_pipes() {
    let m = format::markdown(&out());
    assert!(m.contains("x\\|y"));
    assert!(m.lines().nth(1).unwrap().contains("---:"));
}

#[test]
fn format_from_extension() {
    assert_eq!(format::from_path("out/a.JSON"), Some("json"));
    assert_eq!(format::from_path("a.md"), Some("md"));
    assert_eq!(format::from_path("a.txt"), None);
}

#[test]
fn jsonl_one_string_object_per_line() {
    let l = format::jsonl(&out());
    assert_eq!(l.lines().count(), 2);
    assert!(l.starts_with("{\"sku\":\"000731\",\"price\":\"12.50\",\"price_currency\":\"EUR\","));
    assert!(l.contains("\"note\":\"a, \\\"b\\\"\"}\n"));
    assert_eq!(format::by_name("ndjson"), Some("jsonl"));
    assert_eq!(format::from_path("x.jsonl"), Some("jsonl"));
    assert_eq!(format::render(&out(), "jsonl"), l);
}

#[test]
fn jsonl_in_types_like_csv_and_round_trips() {
    let src = "{\"sku\":\"000731\",\"price\":{\"amount\":12.5,\"cur\":\"EUR\"},\"qty\":3}\n{\"sku\":\"000732\",\"price\":{\"amount\":8,\"cur\":\"EUR\"},\"qty\":null}\n";
    let t = records::read(src.as_bytes(), records::detect(src.as_bytes())).unwrap();
    let o = transform(records::to_csv(&t).as_bytes(), &Recipe::default()).unwrap();
    assert_eq!(o.header, ["sku", "price.amount", "price.cur", "qty"]);
    assert_eq!(o.types, ["string", "decimal", "string", "integer"]);
    let l = format::jsonl(&o);
    assert!(l.starts_with("{\"sku\":\"000731\""), "{l}");
    let back = records::read(l.as_bytes(), records::Kind::Jsonl).unwrap();
    assert_eq!(back.header, o.header);
    assert_eq!(back.rows.len(), 2);
}
