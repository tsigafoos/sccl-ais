#[path = "../src/conf.rt"]
mod conf;
#[path = "../src/inspect.rt"]
mod inspect;
#[path = "../src/transform.rt"]
mod transform;
use transform::*;

const SUPPLIER: &str = "sku;price;pack;valid_from;supplier_notes\n000731;12,50 EUR;10 pcs/box;04/05/26;call Anna first\n000732;8,00 EUR;6 pcs/box;2026-05-01;\n000733;3,10 EUR;12 pcs/box;13/05/26;\n";

fn run(text: &str, r: &Recipe) -> Outcome { transform(text.as_bytes(), r).unwrap() }
fn col(o: &Outcome, name: &str) -> usize { o.header.iter().position(|h| h == name).unwrap() }

#[test]
fn supplier_table_becomes_typed_values() {
    let o = run(SUPPLIER, &Recipe::default());
    assert_eq!(o.header, ["sku", "price", "price_currency", "pack_qty", "pack_unit", "valid_from", "supplier_notes"]);
    let r = &o.rows[0].1;
    assert_eq!(r[col(&o, "sku")], "000731");
    assert_eq!((r[1].as_str(), r[2].as_str()), ("12.50", "EUR"));
    assert_eq!((r[3].as_str(), r[4].as_str()), ("10", "pcs/box"));
    assert_eq!(r[col(&o, "valid_from")], "2026-05-04"); // 13/05/26 settles the column as DMY
    assert_eq!(o.rows[1].1[col(&o, "valid_from")], "2026-05-01");
    assert_eq!(o.restricted, ["supplier_notes"]);
    assert_eq!((o.input, o.ready()), (3, 3));
}

#[test]
fn ambiguous_dates_stay_held_until_the_recipe_decides() {
    let csv = "id;when\n1;03/04/2026\n2;05/06/2026\n";
    let o = run(csv, &Recipe::default());
    assert_eq!((o.rows.len(), o.held.len()), (0, 2));
    let o = run(csv, &Recipe::parse("dates=dmy").unwrap());
    assert_eq!(o.rows[0].1[1], "2026-04-03");
    let o = run(csv, &Recipe::parse("dates=mdy").unwrap());
    assert_eq!(o.rows[0].1[1], "2026-03-04");
}

#[test]
fn ambiguous_decimal_blocks_the_plan() {
    let csv = "x,y\n\"1,250\",a\n\"2,500\",b\n";
    let o = run(csv, &Recipe::default());
    assert_eq!(o.ready(), 0);
    assert!(o.blockers[0].contains("locale="));
    let o = run(csv, &Recipe::parse("locale=comma").unwrap());
    assert_eq!((o.ready(), o.rows[0].1[0].as_str()), (2, "1.250"));
}

#[test]
fn drop_rename_and_na() {
    let csv = "sku,qty,notes,ok\n001,5,x,yes\n002,NA,,n\n";
    let r = Recipe::parse("drop=notes\nrename=qty:quantity").unwrap();
    let o = run(csv, &r);
    assert_eq!(o.header, ["sku", "quantity", "ok"]);
    assert_eq!(o.rows[1].1, ["002", "", "false"]);
    let o = run(csv, &Recipe::parse("na=keep").unwrap());
    assert_eq!(o.rows[1].1[1], "NA");
}

#[test]
fn recipe_errors_are_loud() {
    assert!(Recipe::parse("dates=ymd").is_err());
    assert!(Recipe::parse("colour=blue").is_err());
    assert!(Recipe::parse("rename=a").is_err());
    assert!(transform(b"a,b\n1,2\n", &Recipe::parse("drop=c").unwrap()).is_err());
}

#[test]
fn invalid_calendar_date_is_held_not_guessed() {
    assert_eq!(iso_date("31/02/2026", "dmy"), None);
    assert_eq!(iso_date("29/02/2024", "dmy").as_deref(), Some("2024-02-29"));
    assert_eq!(iso_date("01/02/99", "dmy").as_deref(), Some("1999-02-01"));
}

#[test]
fn preview_withholds_restricted_values() {
    let o = run(SUPPLIER, &Recipe::default());
    let text = render(&o, "s.csv", 5);
    assert!(!text.contains("call Anna"));
    assert!(text.contains("WRITTEN 0"));
    let json = render_json(&o, "s.csv", 5);
    assert!(!json.contains("call Anna"));
    assert!(json.contains("\"ready\":3"));
}
