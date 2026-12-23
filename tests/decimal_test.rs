#[path = "../src/decimal.rt"]
mod decimal;
use decimal::*;
use std::cmp::Ordering::*;

fn d(s: &str) -> Dec { parse(s).unwrap_or_else(|| panic!("parse {s}")) }
fn s(x: &Dec) -> String { to_string(x) }

#[test]
fn parse_and_print_keep_the_digits() {
    assert_eq!(s(&d("12.50")), "12.50");
    assert_eq!(s(&d("0.05")), "0.05");
    assert_eq!(s(&d("000731")), "731");
    assert_eq!(s(&d("-0.00")), "0.00");
    assert_eq!(s(&d("-3.10")), "-3.10");
    assert_eq!(s(&zero()), "0");
}

#[test]
fn parse_rejects_anything_but_plain_decimals() {
    for bad in ["", "-", ".5", "5.", "1e5", "+1", "1,5", "1.2.3", " 1", "--1", "0x1"] {
        assert!(parse(bad).is_none(), "{bad:?} should not parse");
    }
}

#[test]
fn compares_by_value_not_by_text() {
    assert_eq!(cmp(&d("9.5"), &d("10")), Less);
    assert_eq!(cmp(&d("1.50"), &d("1.5")), Equal);
    assert_eq!(cmp(&d("-2"), &d("-1")), Less);
    assert_eq!(cmp(&d("-0.01"), &d("0")), Less);
    assert_eq!(cmp(&d("0.00"), &d("-0")), Equal);
    assert_eq!(cmp(&d("100"), &d("99.999")), Greater);
}

#[test]
fn adds_and_subtracts_exactly() {
    assert_eq!(s(&add(&d("0.1"), &d("0.2"))), "0.3");
    assert_eq!(s(&add(&d("12.50"), &d("-12.5"))), "0.00");
    assert_eq!(s(&sub(&d("1"), &d("1.01"))), "-0.01");
    assert_eq!(s(&sub(&d("-1.5"), &d("-1.5"))), "0.0");
    assert_eq!(s(&add(&d("99999999999999999999.99"), &d("0.01"))), "100000000000000000000.00");
    assert_eq!(s(&add(&d("1.25"), &d("12.5"))), "13.75");
}

#[test]
fn divides_by_a_count_rounding_half_even() {
    let q = |a: &str, n: usize, sc: usize| div_count(&d(a), n, sc).map(|x| s(&x));
    assert_eq!(q("1", 3, 2).as_deref(), Some("0.33"));
    assert_eq!(q("2", 3, 2).as_deref(), Some("0.67"));
    assert_eq!(q("0.5", 2, 1).as_deref(), Some("0.2")); // 0.25: tie, 2 is even
    assert_eq!(q("1.5", 2, 1).as_deref(), Some("0.8")); // 0.75: tie, 7 is odd
    assert_eq!(q("-1.5", 2, 1).as_deref(), Some("-0.8"));
    assert_eq!(q("15.01", 4, 4).as_deref(), Some("3.7525"));
    assert_eq!(q("1", 0, 2), None);
    assert_eq!(q("1.234", 2, 2), None); // scale below the input's
}

#[test]
fn divides_by_a_decimal_rounding_half_even() {
    let q = |a: &str, b: &str, sc: usize| div(&d(a), &d(b), sc).map(|x| s(&x));
    assert_eq!(q("1", "3", 2).as_deref(), Some("0.33"));
    assert_eq!(q("0.05", "10.10", 4).as_deref(), Some("0.0050"));
    assert_eq!(q("1", "8", 2).as_deref(), Some("0.12")); // 0.125: tie, 2 is even
    assert_eq!(q("3", "8", 2).as_deref(), Some("0.38")); // 0.375: tie, 7 is odd
    assert_eq!(q("-1", "-4", 1).as_deref(), Some("0.2"));
    assert_eq!(q("-1", "4", 1).as_deref(), Some("-0.2"));
    assert_eq!(q("0", "7", 2).as_deref(), Some("0.00"));
    assert_eq!(q("123456789012345678901234567890", "0.001", 0).as_deref(), Some("123456789012345678901234567890000"));
    assert_eq!(q("1", "0.00", 2), None);
    let p = |a: &str, b: &str| percent(&d(a), &d(b)).map(|x| s(&x));
    assert_eq!(p("0.05", "10.10").as_deref(), Some("0.50"));
    assert_eq!(p("-5", "200").as_deref(), Some("-2.50"));
    assert_eq!(p("1", "0"), None);
}

#[test]
fn multiplies_exactly() {
    let m = |a: &str, b: &str| s(&mul(&d(a), &d(b)));
    assert_eq!(m("0.05", "100"), "5.00");
    assert_eq!(m("-1.5", "2.25"), "-3.375");
    assert_eq!(m("0", "-3.1"), "0.0");
    assert_eq!(m("99999999999999999999", "99999999999999999999"), "9999999999999999999800000000000000000001");
}
