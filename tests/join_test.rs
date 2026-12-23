#[path = "../src/join.rt"]
mod join;
use join::*;

fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }
fn t(v: &[&[&str]]) -> Vec<Vec<String>> { v.iter().map(|r| s(r)).collect() }

fn a() -> (Vec<String>, Vec<Vec<String>>) {
    (s(&["sku", "name", "qty"]), t(&[&["000731", "bolt", "10"], &["000732", "nut", "6"], &["731", "big bolt", "3"]]))
}
fn b() -> (Vec<String>, Vec<Vec<String>>) {
    (s(&["sku", "price"]), t(&[&["000732", "1.00"], &["000731", "1.25"], &["000999", "9.00"]]))
}

#[test]
fn inner_join_keeps_a_order() {
    let (ah, ar) = a();
    let (bh, br) = b();
    let j = join(&ah, &ar, &bh, &br, "sku", false).unwrap();
    assert_eq!(j.header, s(&["sku", "name", "qty", "price"]));
    assert_eq!(j.rows, t(&[&["000731", "bolt", "10", "1.25"], &["000732", "nut", "6", "1.00"]]));
    assert_eq!((j.matched, j.left_only, j.right_only), (2, 1, 1));
}

#[test]
fn left_keeps_unmatched_a_with_empty_b() {
    let (ah, ar) = a();
    let (bh, br) = b();
    let j = join(&ah, &ar, &bh, &br, "sku", true).unwrap();
    assert_eq!(j.rows.len(), 3);
    assert_eq!(j.rows[2], s(&["731", "big bolt", "3", ""]));
    assert_eq!((j.matched, j.left_only, j.right_only), (2, 1, 1));
}

#[test]
fn leading_zeros_never_match() {
    let j = join(&s(&["k"]), &t(&[&["000731"]]), &s(&["k", "v"]), &t(&[&["731", "x"]]), "k", false).unwrap();
    assert!(j.rows.is_empty());
    assert_eq!((j.matched, j.left_only, j.right_only), (0, 1, 1));
}

#[test]
fn duplicate_on_a_and_on_b() {
    let e = join(&s(&["k", "x"]), &t(&[&["1", "a"], &["2", "b"], &["1", "c"]]), &s(&["k"]), &t(&[&["1"]]), "k", false).unwrap_err();
    assert_eq!(e, "DUPLICATE_KEY in A: key 1 at rows 1, 3");
    let e = join(&s(&["k"]), &t(&[&["1"]]), &s(&["k"]), &t(&[&["7"], &["7"]]), "k", false).unwrap_err();
    assert_eq!(e, "DUPLICATE_KEY in B: key 7 at rows 1, 2");
}

#[test]
fn duplicate_rows_capped_at_20() {
    let rows: Vec<Vec<String>> = (0..30).map(|_| s(&["d"])).collect();
    let e = join(&s(&["k"]), &rows, &s(&["k"]), &[], "k", false).unwrap_err();
    assert!(e.starts_with("DUPLICATE_KEY in A: key d at rows 1, 2, "));
    assert!(e.contains(", 20 (and 10 more rows)"));
}

#[test]
fn clashing_names_get_prefixes_and_key_once() {
    let j = join(&s(&["k", "n", "a"]), &t(&[&["1", "x", "p"]]), &s(&["n", "k", "z"]), &t(&[&["y", "1", "q"]]), "k", false).unwrap();
    assert_eq!(j.header, s(&["k", "a.n", "a", "b.n", "z"]));
    assert_eq!(j.rows, t(&[&["1", "x", "p", "y", "q"]]));
}

#[test]
fn empty_key_never_matches_and_is_counted() {
    let ar = t(&[&["", "a"], &["1", "b"]]);
    let br = t(&[&["", "x"], &["1", "y"]]);
    let j = join(&s(&["k", "u"]), &ar, &s(&["k", "v"]), &br, "k", true).unwrap();
    assert_eq!(j.rows, t(&[&["", "a", ""], &["1", "b", "y"]]));
    assert_eq!((j.matched, j.left_only, j.right_only), (1, 1, 1));
    // two empty keys are not duplicates
    assert!(join(&s(&["k"]), &t(&[&[""], &[""]]), &s(&["k"]), &[], "k", false).is_ok());
}

#[test]
fn missing_key_column() {
    assert_eq!(join(&s(&["a"]), &[], &s(&["k"]), &[], "k", false).unwrap_err(), "A has no column k");
    assert_eq!(join(&s(&["k"]), &[], &s(&["a"]), &[], "k", false).unwrap_err(), "B has no column k");
}

#[test]
fn private_column_stays_withheld() {
    let h = s(&["k", "iban"]);
    let mut r = t(&[&["1", "DE89"], &["2", ""]]);
    withhold(&h, &mut r, &s(&["iban"]), "k").unwrap();
    let j = join(&h, &r, &s(&["k", "v"]), &t(&[&["1", "x"]]), "k", true).unwrap();
    assert_eq!(j.rows, t(&[&["1", "(withheld)", "x"], &["2", "", ""]]));
    let mut r2 = t(&[&["1", "DE89"]]);
    assert!(withhold(&h, &mut r2, &s(&["k"]), "k").unwrap_err().starts_with("RESTRICTED"));
}

#[test]
fn ragged_rows_do_not_panic() {
    let j = join(&s(&["k", "x"]), &t(&[&["1"]]), &s(&["k", "y"]), &t(&[&["1"]]), "k", false).unwrap();
    assert_eq!(j.rows, t(&[&["1", "", ""]]));
}
