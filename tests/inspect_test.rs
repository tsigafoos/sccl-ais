#[path = "../src/inspect.rt"]
mod inspect;
use inspect::*;

fn run(text: &str) -> Report { inspect(text.as_bytes(), &Options::default()).unwrap() }
fn col<'a>(r: &'a Report, n: &str) -> &'a Column { r.columns.iter().find(|c| c.name == n).unwrap() }

const SUPPLIER: &str = "sku;price;pack;valid_from;supplier_notes\n000731;12,50 EUR;10 pcs/box;04/05/26;call Anna first\n000732;8,00 EUR;6 pcs/box;2026-05-01;\n";

#[test]
fn supplier_table_from_the_vision_doc() {
    let r = run(SUPPLIER);
    assert_eq!(r.delimiter, ';');
    assert_eq!(col(&r, "sku").kind, Kind::Identifier);
    assert_eq!(col(&r, "sku").samples[0], "000731"); // leading zeros kept
    let p = col(&r, "price");
    assert_eq!((p.kind.clone(), p.detail.as_str(), p.separator.as_str()), (Kind::Money, "EUR", ","));
    let k = col(&r, "pack");
    assert_eq!((k.kind.clone(), k.detail.as_str()), (Kind::QuantityPerUnit, "pcs/box"));
    assert!(col(&r, "supplier_notes").restricted);
    // valid_from mixes ISO and a/b/c forms: not all ISO, so it's text-or-date? It must not be silently a date.
    let v = col(&r, "valid_from");
    assert!(v.kind == Kind::Date && v.detail == "unknown");
    assert!(r.held.iter().any(|h| h.code == "DATE_ORDER_UNKNOWN" && h.row == 1 && h.choices == vec!["DMY", "MDY", "hold"]));
    assert_eq!((r.rows, r.ready), (2, 1));
}

#[test]
fn day_over_12_resolves_the_column() {
    let r = run("d\n04/05/26\n13/05/26\n");
    assert_eq!(col(&r, "d").detail, "dmy");
    assert!(r.held.is_empty());
    let r = run("d\n04/05/26\n05/13/26\n");
    assert_eq!(col(&r, "d").detail, "mdy");
    let o = Options { dates: "dmy".to_string(), ..Options::default() };
    assert!(inspect(b"d\n04/05/26\n", &o).unwrap().held.is_empty());
}

#[test]
fn quotes_and_escapes() {
    assert_eq!(split("a,\"b,c\",\"say \"\"hi\"\"\",", ','), vec!["a", "b,c", "say \"hi\"", ""]);
    let r = run("name,note\n\"Smith, J\",\"x\"\n");
    assert_eq!(r.columns.len(), 2);
    assert_eq!(col(&r, "name").samples[0], "Smith, J");
}

#[test]
fn missing_kinds_are_distinct() {
    let r = run("q,r\n0,a\n,b\nNA,c\n5,d\n");
    let q = col(&r, "q");
    assert_eq!((q.empty, q.na), (1, 1));
    assert_eq!(q.kind, Kind::Integer);
}

#[test]
fn decimals_exact_and_ambiguous() {
    assert_eq!(col(&run("x\n1.5\n2.25\n"), "x").kind, Kind::Decimal);
    let a = run("x\n\"1,250\"\n\"2,500\"\n");
    assert!(col(&a, "x").issues.contains(&"AMBIGUOUS_DECIMAL".to_string()));
    let o = Options { locale: "dot".to_string(), ..Options::default() };
    assert_eq!(inspect(b"x\n\"1,250\"\n", &o).unwrap().columns[0].kind, Kind::Text);
    assert_eq!(col(&run("p\n$3.50\n$4\n"), "p").detail, "USD");
}

#[test]
fn ragged_rows_and_bom() {
    let r = run("\u{feff}a,b\n1,2\n3\n");
    assert_eq!(r.columns[0].name, "a");
    assert!(r.held.iter().any(|h| h.code == "FIELD_COUNT" && h.row == 2));
    assert!(!r.notes.is_empty());
    assert!(inspect(&[0xff, 0xfe, 0x00], &Options::default()).is_err());
}

#[test]
fn hundred_rows_95_ready_5_held() {
    let mut t = String::from("sku;price;pack;valid_from;supplier_notes\n");
    for i in 0..100 {
        let date = if i == 10 || i == 40 || i == 70 { "04/05/26".to_string() } else { format!("2026-05-{:02}", i % 28 + 1) };
        let pack = if i == 20 || i == 60 { String::new() } else { "10 pcs/box".to_string() };
        t += &format!("{:06};{},50 EUR;{pack};{date};\n", 700 + i, 10 + i % 5);
    }
    let r = run(&t);
    assert_eq!((r.rows, r.ready, r.rows - r.ready), (100, 95, 5));
    assert_eq!(r.held.iter().filter(|h| h.code == "DATE_ORDER_UNKNOWN").count(), 3);
    assert_eq!(r.held.iter().filter(|h| h.code == "MISSING_VALUE").count(), 2);
    let text = render(&r, "supplier.csv");
    assert!(text.ends_with("ROWS 100 · READY 95 · HELD 5 · WRITTEN 0\n"));
    assert!(text.contains("(withheld)"));
    let j = render_json(&r, "supplier.csv");
    assert!(j.contains("\"rows\":{\"input\":100,\"ready\":95,\"held\":5,\"written\":0}"));
    assert!(j.contains("\"classification\":\"restricted\""));
    assert!(!j.contains("call Anna"));
}

#[test]
fn count_per_unit() {
    assert_eq!(per_unit("12/case"), Some(("12".to_string(), "each/case".to_string())));
    assert_eq!(col(&run("pack\n12/case\n6/case\n"), "pack").kind, Kind::QuantityPerUnit);
    assert_eq!(per_unit("12/04"), None);
}

#[test]
fn csv_cell_cap() {
    let refused = "more than 1000000 cells (rows × columns); at most 1000000";
    let header: String = (0..1000).map(|i| format!("c{i}")).collect::<Vec<_>>().join(",") + "\n";
    let row = "1,".repeat(999) + "1\n";
    let ok = header.clone() + &row.repeat(1000); // 1000 rows × 1000 columns = 1,000,000 cells
    assert_eq!(read_table(ok.as_bytes(), None).unwrap().rows.len(), 1000);
    let over = header.clone() + &row.repeat(1001);
    assert_eq!(read_table(over.as_bytes(), None).err().unwrap(), refused);
    // A short row counts as the header's width.
    let short = header + &"1\n".repeat(1001);
    assert_eq!(read_table(short.as_bytes(), None).err().unwrap(), refused);
    // One line of commas stops at the cap instead of building millions of cells.
    let commas = ",".repeat(3 * MAX_CELLS);
    assert_eq!(read_table(commas.as_bytes(), None).err().unwrap(), refused);
    assert_eq!(inspect(over_cap().as_bytes(), &Options::default()).err().unwrap(), refused);
}

fn over_cap() -> String { "a\n".to_string() + &"1\n".repeat(MAX_CELLS + 1) }

#[test]
fn given_delimiter_skips_detection() {
    assert_eq!(read_table(b"a;b\n1;2\n", None).unwrap().header, vec!["a", "b"]);
    assert_eq!(read_table(b"a;b\n1;2\n", Some(',')).unwrap().header, vec!["a;b"]);
}
