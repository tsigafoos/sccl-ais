#[path = "../src/conf.rt"]
mod conf;
#[path = "../src/inspect.rt"]
mod inspect;
#[path = "../src/transform.rt"]
mod transform;
#[path = "../src/format.rt"]
mod format;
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
