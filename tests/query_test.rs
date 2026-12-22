#[path = "../src/conf.rt"]
mod conf;
#[path = "../src/inspect.rt"]
mod inspect;
#[path = "../src/transform.rt"]
mod transform;
#[path = "../src/decimal.rt"]
mod decimal;
#[path = "../src/format.rt"]
mod format;
#[path = "../src/json.rt"]
mod json;
#[path = "../src/query.rt"]
mod query;
#[path = "../src/query_out.rt"]
mod query_out;
use query::*;
use query_out::*;

/// Typed rows as `transform` gives them. 000731 and 731 are different identifiers.
fn table(extra: &[[&str; 6]]) -> (Vec<String>, Vec<&'static str>, Vec<Vec<String>>) {
    let header = ["sku", "price", "price_currency", "qty", "valid_from", "name"];
    let types = vec!["string", "decimal", "string", "integer", "date", "string"];
    let mut rows = vec![
        ["000731", "1.25", "EUR", "10", "2026-05-04", "bolt"],
        ["000732", "1.00", "EUR", "6", "2026-05-01", "nut"],
        ["000733", "0.26", "EUR", "", "2026-05-13", "washer"],
        ["731", "12.5", "EUR", "3", "2026-04-30", "big bolt"],
    ];
    rows.extend_from_slice(extra);
    let rows = rows.iter().map(|r| r.iter().map(|v| v.to_string()).collect()).collect();
    (header.iter().map(|h| h.to_string()).collect(), types, rows)
}
const USD: [&str; 6] = ["000900", "3.00", "USD", "1", "2026-05-02", "pin"];

fn try_q(extra: &[[&str; 6]], private: &[&str], args: &[&str]) -> Result<Answer, String> {
    let (h, t, r) = table(extra);
    let private: Vec<String> = private.iter().map(|p| p.to_string()).collect();
    run(&h, &t, &r, &private, &Query::from_args(args)?)
}
fn q(args: &[&str]) -> Answer { try_q(&[], &[], args).unwrap() }
fn err(args: &[&str]) -> String { try_q(&[], &[], args).unwrap_err() }
fn col(a: &Answer, name: &str) -> Vec<String> {
    let i = a.header.iter().position(|h| h == name).unwrap();
    a.rows.iter().map(|r| r[i].clone()).collect()
}

#[test]
fn decimals_compare_by_value() {
    assert_eq!(col(&q(&["--where", "price", ">", "1.0"]), "sku"), ["000731", "731"]);
    assert_eq!(col(&q(&["--where", "price>=1"]), "sku"), ["000731", "000732", "731"]);
}

#[test]
fn identifiers_stay_text() {
    assert_eq!(col(&q(&["--where", "sku", "=", "731"]), "sku"), ["731"]);
}

#[test]
fn dates_compare_in_iso_order() {
    let a = q(&["--where", "valid_from", ">=", "2026-05-01", "and", "valid_from", "<", "2026-05-10"]);
    assert_eq!(col(&a, "sku"), ["000731", "000732"]);
    assert!(err(&["--where", "valid_from", ">", "05/01/26"]).contains("YYYY-MM-DD"));
}

#[test]
fn empty_cells_match_only_is_empty() {
    let a = q(&["--where", "qty", "<", "100"]);
    assert_eq!(a.matched, 3);
    assert_eq!(a.notes, ["--where qty < 100: 1 row with an empty cell left out"]);
    assert!(q(&["--where", "qty", "is", "empty"]).notes.is_empty());
    let (h, t, mut r) = table(&[]);
    r[0][3].clear();
    let a = run(&h, &t, &r, &[], &Query::from_args(&["--where", "qty", ">", "0"]).unwrap()).unwrap();
    assert_eq!(a.notes, ["--where qty > 0: 2 rows with an empty cell left out"]);
    assert_eq!(col(&q(&["--where", "qty", "is", "empty"]), "sku"), ["000733"]);
    assert_eq!(q(&["--where", "qty", "is", "not", "empty"]).matched, 3);
}

#[test]
fn not_or_parentheses_text_and_quotes() {
    assert_eq!(q(&["--where", "name", "contains", "bolt"]).matched, 2);
    let a = q(&["--where", "not", "(", "name", "starts-with", "big", ")", "and", "name", "contains", "bolt"]);
    assert_eq!(col(&a, "sku"), ["000731"]);
    assert_eq!(col(&q(&["--where", "name", "=", "'big", "bolt'"]), "sku"), ["731"]);
    assert_eq!(q(&["--where", "sku", "=", "731", "or", "sku", "=", "000732"]).matched, 2);
}

#[test]
fn repeated_where_narrows_in_order() {
    let a = q(&["--where", "price", ">", "1", "--where", "qty", ">", "5"]);
    assert_eq!((a.read, a.matched), (4, 1));
    assert_eq!(col(&a, "sku"), ["000731"]);
}

#[test]
fn mistakes_get_clear_errors() {
    assert!(err(&["--where", "prce", ">", "1"]).contains("columns:"));
    assert!(err(&["--where", "name", "=", "'bolt"]).contains("unclosed quote"));
    assert!(err(&["--where", "price", "1"]).contains("operator"));
    assert!(err(&["--where", "price", ">", "abc"]).contains("not a number"));
    assert!(err(&["--where", "name", ">", "price"]).contains("cannot compare"));
    assert!(err(&["--frobnicate"]).contains("unknown option"));
    assert!(err(&["--where"]).contains("needs a value"));
    assert!(err(&["--limit", "x"]).contains("--limit takes a number"));
}

#[test]
fn money_in_two_currencies_never_compares() {
    let e = try_q(&[USD], &[], &["--where", "price", ">", "1"]).unwrap_err();
    assert!(e.starts_with("CURRENCY_MIX"), "{e}");
    let a = try_q(&[USD], &[], &["--where", "price_currency", "=", "EUR", "--where", "price", ">", "1"]).unwrap();
    assert_eq!(col(&a, "sku"), ["000731", "731"]);
}

#[test]
fn private_columns_cannot_be_queried_and_print_withheld() {
    let e = try_q(&[], &["name"], &["--where", "name", "contains", "bolt"]).unwrap_err();
    assert!(e.starts_with("RESTRICTED"), "{e}");
    let a = try_q(&[], &["name"], &["--where", "sku", "=", "731"]).unwrap();
    assert_eq!(col(&a, "name"), ["(withheld)"]);
}

#[test]
fn through_transform() {
    let csv = "sku;price;pack\n000731;12,50 EUR;10 pcs/box\n000732;8,00 EUR;6 pcs/box\n";
    let o = transform::transform(csv.as_bytes(), &transform::Recipe::default()).unwrap();
    let rows: Vec<Vec<String>> = o.rows.iter().map(|(_, c)| c.clone()).collect();
    let a = run(&o.header, &o.types, &rows, &o.restricted, &Query::from_args(&["--where", "price", ">", "10"]).unwrap()).unwrap();
    assert_eq!(col(&a, "sku"), ["000731"]);
    assert_eq!(col(&a, "price_currency"), ["EUR"]);
}

/// The words rsh gives `ais query`: it splits on spaces and keeps quote characters.
#[test]
fn shell_words_as_rsh_passes_them() {
    assert_eq!(col(&q(&["--where", "price", ">", "10"]), "sku"), ["731"]);
    let e = err(&["--where", "'price", ">", "10'"]);
    assert!(e.contains("expected an operator"), "{e}");
}

/// A table with a second money column, `cost` in `cost_currency`.
fn costs(cost_currency: &str) -> (Vec<String>, Vec<&'static str>, Vec<Vec<String>>) {
    let h = ["sku", "price", "price_currency", "cost", "cost_currency"].map(String::from).to_vec();
    let t = vec!["string", "decimal", "string", "decimal", "string"];
    let r = vec![
        ["1", "5.00", "EUR", "3.00", cost_currency].map(String::from).to_vec(),
        ["2", "2.00", "EUR", "4.00", cost_currency].map(String::from).to_vec(),
    ];
    (h, t, r)
}

#[test]
fn comparing_two_money_columns_needs_one_currency() {
    let args = Query::from_args(&["--where", "price", ">", "cost"]).unwrap();
    let (h, t, r) = costs("USD");
    let e = run(&h, &t, &r, &[], &args).unwrap_err();
    assert!(e.starts_with("CURRENCY_MIX: price and cost have EUR, USD"), "{e}");
    let (h, t, r) = costs("EUR");
    let a = run(&h, &t, &r, &[], &args).unwrap();
    assert_eq!(col(&a, "sku"), ["1"]);
    let not = Query::from_args(&["--where", "not", "(", "price", "<", "cost", ")"]).unwrap();
    let (h, t, r) = costs("USD");
    assert!(run(&h, &t, &r, &[], &not).unwrap_err().starts_with("CURRENCY_MIX"));
}

#[test]
fn held_rows_stay_out_of_the_answer() {
    let csv = "sku;price;when\n000731;12,50 EUR;2026-05-04\n000732;8,00 EUR;03/04/2026\n000733;3,10 EUR;2026-05-13\n";
    let o = transform::transform(csv.as_bytes(), &transform::Recipe::default()).unwrap();
    assert!(o.blockers.is_empty(), "{:?}", o.blockers);
    let held = o.input - o.rows.len();
    assert_eq!(held, 1);
    let rows: Vec<Vec<String>> = o.rows.iter().map(|(_, c)| c.clone()).collect();
    let a = run(&o.header, &o.types, &rows, &o.restricted, &Query::from_args(&["--where", "price", ">", "0"]).unwrap()).unwrap();
    assert_eq!((a.read, a.matched), (2, 2));
    assert_eq!(col(&a, "sku"), ["000731", "000733"]);
}

#[test]
fn query_json_has_its_keys_in_order() {
    let args = ["ais", "query", "f.csv", "--where", "qty", "<", "100", "--select", "sku,qty", "--limit", "1"];
    let a = q(&args[3..]);
    let text = query_json(&a, &args, 2);
    let j = json::parse(&text).unwrap();
    let json::Json::Obj(top) = &j else { panic!("{text}") };
    let keys: Vec<&str> = top.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["query", "rows", "columns", "results", "notes"]);
    assert_eq!(j.s("query"), "ais query f.csv --where qty < 100 --select sku,qty --limit 1");
    let rows = j.get("rows").unwrap();
    let json::Json::Obj(rk) = rows else { panic!("{text}") };
    assert_eq!(rk.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["read", "matched", "held"]);
    assert_eq!((rows.n("read"), rows.n("matched"), rows.n("held")), (4, 3, 2));
    assert_eq!(j.get("columns").unwrap().arr()[1].s("type"), "integer");
    let res = j.get("results").unwrap().arr();
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].s("sku"), "000731");
    assert_eq!(res[0].get("qty"), Some(&json::Json::Num("10".to_string())));
    assert_eq!(j.get("notes").unwrap().arr()[0].str(), Some("--where qty < 100: 1 row with an empty cell left out"));
}

#[test]
fn answer_outcome_writes_csv_as_format_does() {
    let a = q(&["--where", "price", ">", "1", "--select", "sku,name"]);
    assert_eq!(format::render(&answer_outcome(&a), "csv"), "sku,name\n000731,bolt\n731,big bolt\n");
}

#[test]
fn where_nesting_is_capped() {
    let deep = |n: usize| { let mut w = vec!["--where"]; w.extend(std::iter::repeat("not").take(n)); w.extend(["qty", ">", "5"]); w };
    assert_eq!(err(&deep(65)), "--where nests too deeply (more than 64 levels)");
    assert_eq!(col(&q(&deep(10)), "sku"), ["000731", "000732"]);
    assert_eq!(q(&deep(64)).matched, 2);
    let mut w = vec!["--where"];
    w.extend(std::iter::repeat("(").take(65));
    w.extend(["qty", ">", "5"]);
    w.extend(std::iter::repeat(")").take(65));
    assert_eq!(err(&w), "--where nests too deeply (more than 64 levels)");
}

#[test]
fn not_never_matches_empty_cells() {
    assert_eq!(q(&["--where", "not qty < 100"]).matched, 0);
    assert_eq!(col(&q(&["--where", "not qty > 5"]), "sku"), ["731"]);
}

#[test]
fn literal_before_is_empty_is_rejected() {
    assert!(err(&["--where", "prce is empty"]).contains("columns:"));
}

#[test]
fn bad_literals_fail_before_any_row_is_read() {
    assert!(err(&["--where", "sku = nope", "--where", "qty > abc"]).contains("not a number"));
    assert!(err(&["--where", "sku = nope", "--where", "valid_from > x"]).contains("YYYY-MM-DD"));
}

#[test]
fn select_restricted_and_withheld() {
    // with no --select the private column prints (withheld); naming it is RESTRICTED
    let a = try_q(&[], &["name"], &["--where", "sku = 731"]).unwrap();
    assert_eq!(col(&a, "name"), ["(withheld)"]);
    assert!(try_q(&[], &["name"], &["--select", "sku,name"]).unwrap_err().starts_with("RESTRICTED"));
    assert!(try_q(&[], &["name"], &["--select", "name", "--sort", "name"]).unwrap_err().starts_with("RESTRICTED"));
    assert!(try_q(&[], &["name"], &["--select", "sku", "--sort", "name"]).unwrap_err().starts_with("RESTRICTED"));
}

#[test]
fn precedence_and_syntax_errors() {
    // a or b and c == a or (b and c): 000731 matches the first, 000732 only the and-group
    let a = q(&["--where", "sku = 000731 or sku = 000732 and qty > 100"]);
    assert_eq!(col(&a, "sku"), ["000731"]);
    // not binds tighter than and: (not sku = 731) and name contains bolt
    assert_eq!(col(&q(&["--where", "not sku = 731 and name contains bolt"]), "sku"), ["000731"]);
    assert!(!err(&["--where", "( )"]).is_empty());
    assert!(err(&["--where", "price >"]).contains("expected a value"));
}

#[test]
fn group_by_with_select_is_rejected() {
    assert!(Query::from_args(&["--group-by", "sku", "--select", "name"]).unwrap_err().contains("--select works without --agg"));
}

#[test]
fn select_sort_and_limit() {
    let a = q(&["--select", "sku,qty", "--sort", "qty"]);
    assert_eq!(a.header, ["sku", "qty"]);
    assert_eq!(col(&a, "qty"), ["3", "6", "10", ""]); // by value, empty last
    let a = q(&["--select", "sku,price", "--sort", "price:desc", "--limit", "2"]);
    assert_eq!(col(&a, "price"), ["12.5", "1.25"]);
    assert!(err(&["--sort", "qty:up"]).contains("COL:desc"));
}

#[test]
fn aggregates_are_exact() {
    let a = q(&["--agg", "count,sum:price,avg:price,min:valid_from,max:qty,avg:qty"]);
    assert_eq!(a.header, ["count", "sum_price", "avg_price", "min_valid_from", "max_qty", "avg_qty"]);
    assert_eq!(a.rows, [["4", "15.01", "3.7525", "2026-04-30", "10", "6.33"]]);
    assert!(a.notes.contains(&"avg_price rounded half-even to 4 decimal places".to_string()), "{:?}", a.notes);
    assert!(a.notes.contains(&"max:qty skipped 1 empty cell".to_string()), "{:?}", a.notes);
    assert_eq!(a.types, ["integer", "decimal", "decimal", "date", "integer", "decimal"]);
}

#[test]
fn nothing_matched_still_answers() {
    let a = q(&["--where", "price", ">", "100", "--agg", "count,sum:price"]);
    assert_eq!(a.rows, [["0", ""]]);
    let a = q(&["--where", "price", ">", "100", "--group-by", "name"]);
    assert!(a.rows.is_empty());
}

#[test]
fn group_by_keeps_currencies_apart() {
    let e = try_q(&[USD], &[], &["--agg", "sum:price"]).unwrap_err();
    assert!(e.starts_with("CURRENCY_MIX"), "{e}");
    let a = try_q(&[USD], &[], &["--group-by", "price_currency", "--agg", "sum:price,count"]).unwrap();
    assert_eq!(a.header, ["price_currency", "sum_price", "count"]);
    assert_eq!(a.rows, [["EUR", "15.01", "4"], ["USD", "3.00", "1"]]);
    let a = try_q(&[USD], &[], &["--group-by", "price_currency", "--sort", "count:desc"]).unwrap();
    assert_eq!(col(&a, "price_currency"), ["EUR", "USD"]);
    let a = try_q(&[USD], &[], &["--group-by", "price_currency", "--agg", "sum:price,count", "--sort", "count", "--limit", "1"]).unwrap();
    assert_eq!(a.rows, [["USD", "3.00", "1"]]);
    let e = try_q(&[USD], &[], &["--group-by", "price_currency", "--agg", "sum:price", "--sort", "sum_price:desc", "--limit", "1"]).unwrap_err();
    assert!(e.starts_with("CURRENCY_MIX"), "{e}");
    let e = try_q(&[USD], &[], &["--group-by", "name", "--agg", "max:price", "--sort", "max_price"]).unwrap_err();
    assert!(e.starts_with("CURRENCY_MIX"), "{e}");
    let a = try_q(&[USD], &[], &["--where", "price_currency", "=", "EUR", "--group-by", "price_currency", "--agg", "sum:price", "--sort", "sum_price:desc"]).unwrap();
    assert_eq!(a.rows, [["EUR", "15.01"]]);
}

#[test]
fn aggregate_mistakes() {
    assert!(err(&["--agg", "sum:name"]).contains("sum needs a number column"));
    assert!(err(&["--agg", "median:price"]).contains("unknown function"));
    assert!(err(&["--agg", "sum"]).contains("needs a column"));
    assert!(err(&["--select", "sku", "--agg", "count"]).contains("--select works without --agg"));
    let e = try_q(&[], &["name"], &["--group-by", "name"]).unwrap_err();
    assert!(e.starts_with("RESTRICTED"), "{e}");
}

#[test]
fn renders_an_aligned_table() {
    let a = q(&["--select", "sku,qty", "--sort", "qty"]);
    assert_eq!(render(&a), "sku     qty\n731       3\n000732    6\n000731   10\n000733\n");
    assert_eq!(render(&q(&["--where", "sku", "=", "nope"])).lines().last(), Some("(no rows)"));
}
