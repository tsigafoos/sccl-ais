#[path = "../src/decimal.rt"]
mod decimal;
#[path = "../src/join.rt"]
mod join;
#[path = "../src/diff.rt"]
mod diff;
use diff::*;

fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }
fn t(v: &[&[&str]]) -> Vec<Vec<String>> { v.iter().map(|r| s(r)).collect() }
fn f(c: &str, o: &str, n: &str, d: &str, p: &str) -> (String, String, String, String, String) {
    (c.into(), o.into(), n.into(), d.into(), p.into())
}
const TY: &[&str] = &["string", "string", "decimal"];

fn old() -> (Vec<String>, Vec<Vec<String>>) {
    (s(&["sku", "name", "price"]), t(&[&["000731", "bolt", "10.10"], &["000732", "nut", "1.00"], &["000733", "washer", "0.10"]]))
}

#[test]
fn add_remove_and_change() {
    let (oh, or) = old();
    let nr = t(&[&["000731", "bolt", "10.15"], &["000733", "washer", "0.10"], &["731", "big bolt", "3.00"]]);
    let d = diff(&oh, &or, &oh, &nr, TY, TY, "sku", &[]).unwrap();
    assert_eq!(d.same, 1);
    assert_eq!(d.changes.len(), 3);
    match &d.changes[0] {
        Change::Changed { row, fields, review } => {
            assert_eq!(*row, 0);
            assert_eq!(fields, &vec![f("price", "10.10", "10.15", "0.05", "0.50")]); // exact: 0.05 / 10.10 = 0.495..%
            assert!(!review);
        }
        c => panic!("{c:?}"),
    }
    assert!(matches!(d.changes[1], Change::Removed(1)));
    assert!(matches!(d.changes[2], Change::Added(2))); // 731 is not 000731
    assert!(d.notes.is_empty());
}

#[test]
fn threshold_marks_for_review_and_never_rejects() {
    let (oh, or) = old();
    let nr = t(&[&["000731", "bolt", "10.15"], &["000732", "nut", "1.10"], &["000733", "washer", "0.10"]]);
    let th = vec![("price".to_string(), "5".to_string())];
    let d = diff(&oh, &or, &oh, &nr, TY, TY, "sku", &th).unwrap();
    let reviews: Vec<bool> = d.changes.iter().map(|c| match c { Change::Changed { review, .. } => *review, _ => false }).collect();
    assert_eq!(reviews, vec![false, true]); // 0.50% under 5%; 10.00% over
    // exactly at the threshold counts
    let d = diff(&oh, &or, &oh, &nr, TY, TY, "sku", &[("price".to_string(), "10".to_string())]).unwrap();
    assert!(matches!(&d.changes[1], Change::Changed { review: true, .. }));
    assert_eq!(diff(&oh, &or, &oh, &nr, TY, TY, "sku", &[("name".to_string(), "5".to_string())]).unwrap_err(), "--threshold name: not a number column in both OLD and NEW");
    assert_eq!(diff(&oh, &or, &oh, &nr, TY, TY, "sku", &[("nope".to_string(), "5".to_string())]).unwrap_err(), "--threshold nope: not a column of both OLD and NEW");
    assert_eq!(diff(&oh, &or, &oh, &nr, TY, TY, "sku", &[("price".to_string(), "x".to_string())]).unwrap_err(), "--threshold price:x: say a percentage like 5%");
}

#[test]
fn duplicate_key_on_either_side() {
    let (oh, or) = old();
    let dup = t(&[&["000731", "a", "1"], &["000731", "b", "2"]]);
    assert_eq!(diff(&oh, &dup, &oh, &or, TY, TY, "sku", &[]).unwrap_err(), "DUPLICATE_KEY in OLD: key 000731 at rows 1, 2");
    assert_eq!(diff(&oh, &or, &oh, &dup, TY, TY, "sku", &[]).unwrap_err(), "DUPLICATE_KEY in NEW: key 000731 at rows 1, 2");
    assert_eq!(diff(&oh, &or, &s(&["id"]), &dup, TY, TY, "sku", &[]).unwrap_err(), "NEW has no column sku");
}

#[test]
fn na_to_a_value_is_a_change_without_arithmetic() {
    let (oh, or) = old();
    // transform turns NA into an empty cell
    let o2 = t(&[&["000731", "bolt", ""]]);
    let n2 = t(&[&["000731", "bolt", "10.15"]]);
    let d = diff(&oh, &o2, &oh, &n2, TY, TY, "sku", &[("price".to_string(), "5".to_string())]).unwrap();
    assert!(matches!(&d.changes[0], Change::Changed { fields, review: true, .. } if fields == &vec![f("price", "", "10.15", "", "")]));
    assert_eq!(d.blank, 1);
    let _ = or;
}

#[test]
fn a_column_added_on_new_is_a_note() {
    let (oh, or) = old();
    let nh = s(&["sku", "name", "price", "colour"]);
    let nr = t(&[&["000731", "bolt", "10.10", "red"], &["000732", "nut", "1.00", "blue"], &["000733", "washer", "0.10", ""]]);
    let d = diff(&oh, &or, &nh, &nr, TY, TY, "sku", &[]).unwrap();
    assert!(d.changes.is_empty());
    assert_eq!(d.same, 3);
    assert_eq!(d.notes, s(&["column colour is only in NEW; not compared"]));
}

#[test]
fn big_numbers_stay_exact() {
    let h = s(&["k", "v"]);
    let ty = &["string", "integer"];
    let o = t(&[&["a", "123456789012345678901234567890"], &["b", "0"], &["c", "-200"]]);
    let n = t(&[&["a", "123456789012345678901234567891"], &["b", "5"], &["c", "-190"]]);
    let d = diff(&h, &o, &h, &n, ty, ty, "k", &[]).unwrap();
    let fs: Vec<_> = d.changes.iter().map(|c| match c { Change::Changed { fields, .. } => fields[0].clone(), c => panic!("{c:?}") }).collect();
    assert_eq!(fs, vec![
        f("v", "123456789012345678901234567890", "123456789012345678901234567891", "1", "0.00"),
        f("v", "0", "5", "5", ""), // no percentage of 0
        f("v", "-200", "-190", "10", "5.00"), // of |OLD|
    ]);
}

#[test]
fn money_in_another_currency_gets_no_arithmetic() {
    let h = s(&["k", "price", "price_currency"]);
    let ty = &["string", "decimal", "string"];
    let d = diff(&h, &t(&[&["a", "10.00", "USD"]]), &h, &t(&[&["a", "9.00", "EUR"]]), ty, ty, "k", &[]).unwrap();
    assert!(matches!(&d.changes[0], Change::Changed { fields, .. } if fields == &vec![f("price", "10.00", "9.00", "", ""), f("price_currency", "USD", "EUR", "", "")]));
}

#[test]
fn empty_keys_never_match_and_the_result_is_capped() {
    let h = s(&["k", "v"]);
    let d = diff(&h, &t(&[&["", "1"]]), &h, &t(&[&["", "1"]]), &["string", "string"], &["string", "string"], "k", &[]).unwrap();
    assert!(matches!(d.changes[..], [Change::Removed(0), Change::Added(0)]));
    assert_eq!(d.notes, s(&["1 OLD and 1 NEW row(s) have an empty key; they never match"]));
    let big: Vec<Vec<String>> = (0..125_001).map(|i| vec![i.to_string(), "x".into()]).collect();
    assert_eq!(diff(&h, &big, &h, &[], &["string", "string"], &["string", "string"], "k", &[]).unwrap_err(), "diff result would be more than 1000000 cells; at most 1000000");
    let ok: Vec<Vec<String>> = (0..125_000).map(|i| vec![i.to_string(), "x".into()]).collect();
    assert_eq!(diff(&h, &ok, &h, &[], &["string", "string"], &["string", "string"], "k", &[]).unwrap().changes.len(), 125_000);
}

#[test]
fn equal_numbers_are_no_change_and_thresholds_are_exact() {
    let h = s(&["k", "v"]);
    let ty = &["string", "decimal"];
    let d = diff(&h, &t(&[&["a", "10.1"]]), &h, &t(&[&["a", "10.10"]]), ty, ty, "k", &[]).unwrap();
    assert!(d.changes.is_empty());
    assert_eq!(d.same, 1);
    // 1 -> 1.04995 is 4.995%: rounds to 5.00 but is under 5%, so no review; 1.05 is exactly 5%.
    let th = vec![("v".to_string(), "5".to_string())];
    let d = diff(&h, &t(&[&["a", "1"], &["b", "1"]]), &h, &t(&[&["a", "1.04995"], &["b", "1.05"]]), ty, ty, "k", &th).unwrap();
    let r: Vec<(String, bool)> = d.changes.iter().map(|c| match c { Change::Changed { fields, review, .. } => (fields[0].4.clone(), *review), c => panic!("{c:?}") }).collect();
    assert_eq!(r, vec![("5.00".to_string(), false), ("5.00".to_string(), true)]);
    // numeric in OLD only: no arithmetic, and no threshold
    let st = &["string", "string"];
    let d = diff(&h, &t(&[&["a", "1"]]), &h, &t(&[&["a", "2"]]), ty, st, "k", &[]).unwrap();
    assert!(matches!(&d.changes[0], Change::Changed { fields, .. } if fields[0].3.is_empty()));
    assert_eq!(diff(&h, &t(&[&["a", "1"]]), &h, &t(&[&["a", "2"]]), ty, st, "k", &th).unwrap_err(), "--threshold v: not a number column in both OLD and NEW");
}

#[test]
fn money_to_na_is_one_blank_and_a_unit_change_stops_arithmetic() {
    let h = s(&["k", "price", "price_currency"]);
    let ty = &["string", "decimal", "string"];
    let d = diff(&h, &t(&[&["a", "10.00", "USD"]]), &h, &t(&[&["a", "", ""]]), ty, ty, "k", &[]).unwrap();
    assert_eq!(d.blank, 1);
    let h = s(&["k", "pack_qty", "pack_unit"]);
    let ty = &["string", "integer", "string"];
    let d = diff(&h, &t(&[&["a", "12", "case"]]), &h, &t(&[&["a", "6", "box"]]), ty, ty, "k", &[]).unwrap();
    assert!(matches!(&d.changes[0], Change::Changed { fields, .. } if fields[0] == f("pack_qty", "12", "6", "", "")));
}

#[test]
fn wide_numbers_are_text_and_output_bytes_are_capped() {
    let h = s(&["k", "v"]);
    let ty = &["string", "integer"];
    let w1 = "1".repeat(1001);
    let w2 = "2".repeat(1001);
    let d = diff(&h, &t(&[&["a", &w1]]), &h, &t(&[&["a", &w2]]), ty, ty, "k", &[]).unwrap();
    assert!(matches!(&d.changes[0], Change::Changed { fields, .. } if fields[0].3.is_empty()));
    assert_eq!(d.notes, s(&["1 number cell change(s) wider than 1000 characters compared as text, without arithmetic"]));
    // A huge key with many changed fields: the key counts once per row, the cells count, 64 MiB at most.
    let n = 300;
    let mut hh = vec!["k".to_string()];
    for c in 0..n { hh.push(format!("c{c}")); }
    let key = "k".repeat(250_000);
    let cellv = "x".repeat(120_000);
    let cellw = "y".repeat(120_000);
    let mut o = vec![key.clone()];
    let mut nw = vec![key.clone()];
    for _ in 0..n { o.push(cellv.clone()); nw.push(cellw.clone()); }
    let sty: Vec<&str> = vec!["string"; n + 1];
    assert_eq!(diff(&hh, &[o.clone()], &hh, &[nw.clone()], &sty, &sty, "k", &[]).unwrap_err(), "diff result would be more than 64 MiB; at most 64 MiB");
    o.truncate(200);
    nw.truncate(200);
    let h2: Vec<String> = hh[..200].to_vec();
    assert_eq!(diff(&h2, &[o], &h2, &[nw], &sty, &sty, "k", &[]).unwrap().changes.len(), 1);
}
