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
fn duplicate_rows_capped_at_20_in_total() {
    let rows: Vec<Vec<String>> = (0..30).map(|_| s(&["d"])).collect();
    let e = join(&s(&["k"]), &rows, &s(&["k"]), &[], "k", false).unwrap_err();
    assert!(e.starts_with("DUPLICATE_KEY in A: key d at rows 1, 2, "));
    assert!(e.ends_with(", 20 \u{2026} and 10 more"));
    // Many groups: 15 pairs = 30 rows; the 11th group starts past 20 and gets no empty "at rows".
    let rows: Vec<Vec<String>> = (0..30).map(|i| s(&[&format!("k{:02}", i / 2)])).collect();
    let e = join(&s(&["k"]), &rows, &s(&["k"]), &[], "k", false).unwrap_err();
    assert!(e.ends_with("\u{2026} and 10 more"));
    assert!(!e.contains("at rows ;") && !e.contains("at rows \u{2026}") && !e.contains("k10"));
}

#[test]
fn control_characters_in_a_key_are_masked() {
    let e = join(&s(&["k"]), &t(&[&["a\x1b[2Jb"], &["a\x1b[2Jb"]]), &s(&["k"]), &[], "k", false).unwrap_err();
    assert_eq!(e, "DUPLICATE_KEY in A: key a?[2Jb at rows 1, 2");
}

#[test]
fn prefixed_name_collision_is_refused() {
    // A has n and a.n; B has n: A's n would become a.n again.
    let e = join(&s(&["k", "n", "a.n"]), &[], &s(&["k", "n"]), &[], "k", false).unwrap_err();
    assert_eq!(e, "column a.n already exists");
}

#[test]
fn held_rows_block_a_join() {
    assert_eq!(held_check("A", 2).unwrap_err(), "A has 2 held row(s); settle them with ais transform first");
    assert!(held_check("B", 0).is_ok());
}

#[test]
fn output_is_capped_at_a_million_cells() {
    // 1M A rows (key only) x B with 2 extra columns = 3 cells per row with --left: refused before building.
    let ar: Vec<Vec<String>> = (0..400_000).map(|i| vec![i.to_string()]).collect();
    let br = t(&[&["x", "1", "2"]]);
    let e = join(&s(&["k"]), &ar, &s(&["k", "p", "q"]), &br, "k", true).unwrap_err();
    assert_eq!(e, "join result would be more than 1000000 cells; at most 1000000");
    // Without --left nothing matches, so it is fine.
    assert!(join(&s(&["k"]), &ar, &s(&["k", "p", "q"]), &br, "k", false).unwrap().rows.is_empty());
    // Exactly at the cap is allowed: 333_333 rows x 3 = 999_999.
    assert!(join(&s(&["k"]), &ar[..333_333], &s(&["k", "p", "q"]), &br, "k", true).is_ok());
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

#[test]
fn inputs_share_one_budget() {
    let mib = 1024 * 1024;
    assert!(bytes_ok(0, 64 * mib).is_ok());
    assert!(bytes_ok(40 * mib, 24 * mib).is_ok());
    assert_eq!(bytes_ok(40 * mib, 24 * mib + 1).unwrap_err(), "join inputs total more than 64 MiB; at most 64 MiB");
    assert_eq!(bytes_ok(u64::MAX, u64::MAX).unwrap_err(), "join inputs total more than 64 MiB; at most 64 MiB");
    assert!(cells_ok(600_000, 400_000).is_ok());
    assert_eq!(cells_ok(600_000, 400_001).unwrap_err(), "join inputs total more than 1000000 cells; at most 1000000");
    assert!(cells_ok(usize::MAX, usize::MAX).is_err());
}
