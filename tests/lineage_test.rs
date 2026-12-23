#[path = "../src/lineage.rt"]
mod lineage;
use lineage::*;

fn s(x: &str) -> String { x.to_string() }

fn sample() -> Lineage {
    Lineage {
        head: Head {
            out: s("out/clean.csv"),
            out_sha256: "ab".repeat(32),
            from: s("sales@2"),
            src_sha256: "cd".repeat(32),
            recipe: s("r.recipe"),
            recipe_sha256: "ef".repeat(32),
            time: s("2026-12-23T10:05Z"),
            private: vec![s("email")],
        },
        cols: vec![
            Col { out: s("when"), src: s("date"), steps: vec![s("rename date->when"), s("dates dmy->ISO")] },
            Col { out: s("sku"), src: s("sku"), steps: vec![] },
        ],
        cells: vec![Cell { row: 1, col: s("when"), rule: s("date dmy -> ISO"), before: s("03/04/2026"), after: s("2026-04-03") }],
        rows: vec![1, 2, 4],
    }
}

#[test]
fn text_exact() {
    let t = to_text(&sample());
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0], format!("{{\"kind\":\"head\",\"out\":\"out/clean.csv\",\"out_sha256\":\"{}\",\"from\":\"sales@2\",\"src_sha256\":\"{}\",\"recipe\":\"r.recipe\",\"recipe_sha256\":\"{}\",\"time\":\"2026-12-23T10:05Z\",\"private\":[\"email\"]}}", "ab".repeat(32), "cd".repeat(32), "ef".repeat(32)));
    assert_eq!(lines[1], "{\"kind\":\"col\",\"out\":\"when\",\"src\":\"date\",\"steps\":[\"rename date->when\",\"dates dmy->ISO\"]}");
    assert_eq!(lines[2], "{\"kind\":\"col\",\"out\":\"sku\",\"src\":\"sku\",\"steps\":[]}");
    assert_eq!(lines[3], "{\"kind\":\"cell\",\"row\":1,\"col\":\"when\",\"rule\":\"date dmy -> ISO\",\"before\":\"03/04/2026\",\"after\":\"2026-04-03\"}");
    assert_eq!(lines[4], "{\"kind\":\"rows\",\"start\":1,\"src\":[1,2,4]}");
    assert!(t.ends_with('\n'));
}

#[test]
fn round_trip_with_escapes() {
    let mut l = sample();
    l.head.out = s("we\"ird\\path\tx\u{1}y é.csv");
    l.cells[0].before = s("a \"quoted\"\nline\\two");
    l.cols[1].src = s("s\r\nk");
    assert_eq!(parse(&to_text(&l)), Some(l));
    // No cols, cells or rows: just the head.
    let mut e = sample();
    e.cols.clear();
    e.cells.clear();
    e.rows.clear();
    e.head.recipe.clear();
    e.head.recipe_sha256.clear();
    e.head.private.clear();
    assert_eq!(to_text(&e).lines().count(), 1);
    assert_eq!(parse(&to_text(&e)), Some(e));
}

#[test]
fn rows_chunk_by_10000() {
    let mut l = sample();
    l.rows = (1..=25_000).collect();
    let t = to_text(&l);
    let rows: Vec<&str> = t.lines().filter(|x| x.starts_with("{\"kind\":\"rows\"")).collect();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].starts_with("{\"kind\":\"rows\",\"start\":1,\"src\":[1,2,"));
    assert!(rows[1].starts_with("{\"kind\":\"rows\",\"start\":10001,\"src\":[10001,"));
    assert!(rows[2].starts_with("{\"kind\":\"rows\",\"start\":20001,\"src\":[20001,"));
    assert!(rows[2].ends_with(",25000]}"));
    assert_eq!(parse(&t), Some(l));
}

#[test]
fn malformed() {
    let good = to_text(&sample());
    assert!(parse(&good).is_some());
    let head = good.lines().next().unwrap().to_string();
    let bad = [
        String::new(),
        // No head first.
        good.lines().skip(1).collect::<Vec<_>>().join("\n"),
        // Junk line, blank line, trailing junk, unknown key, duplicate key, wrong kind.
        format!("{good}junk\n"),
        format!("{head}\n\n"),
        format!("{head}x\n"),
        format!("{head}\n{{\"kind\":\"col\",\"out\":\"a\",\"src\":\"a\",\"steps\":[],\"x\":1}}\n"),
        format!("{head}\n{{\"kind\":\"col\",\"out\":\"a\",\"out\":\"a\",\"src\":\"a\",\"steps\":[]}}\n"),
        format!("{head}\n{{\"kind\":\"what\"}}\n"),
        // Missing key; a second head.
        format!("{head}\n{{\"kind\":\"col\",\"out\":\"a\",\"steps\":[]}}\n"),
        format!("{head}\n{head}\n"),
        // Rows out of order or with a gap; a zero row; a leading zero; a cell row 0.
        format!("{head}\n{{\"kind\":\"rows\",\"start\":2,\"src\":[1]}}\n"),
        format!("{head}\n{{\"kind\":\"rows\",\"start\":1,\"src\":[1]}}\n{{\"kind\":\"rows\",\"start\":3,\"src\":[2]}}\n"),
        format!("{head}\n{{\"kind\":\"rows\",\"start\":1,\"src\":[0]}}\n"),
        format!("{head}\n{{\"kind\":\"rows\",\"start\":1,\"src\":[01]}}\n"),
        format!("{head}\n{{\"kind\":\"cell\",\"row\":0,\"col\":\"a\",\"rule\":\"r\",\"before\":\"\",\"after\":\"\"}}\n"),
        // A string where a number goes; a raw control character; a bad escape.
        format!("{head}\n{{\"kind\":\"rows\",\"start\":\"1\",\"src\":[1]}}\n"),
        format!("{head}\n{{\"kind\":\"col\",\"out\":\"a\u{1}\",\"src\":\"a\",\"steps\":[]}}\n"),
        format!("{head}\n{{\"kind\":\"col\",\"out\":\"a\\q\",\"src\":\"a\",\"steps\":[]}}\n"),
        // Unterminated.
        format!("{head}\n{{\"kind\":\"col\",\"out\":\"a\",\"src\":\"a\",\"steps\":[\n"),
    ];
    for b in bad.iter() {
        assert_eq!(parse(b), None, "{b:?}");
    }
}

#[test]
fn lookups() {
    let l = sample();
    assert_eq!(src_row(&l, 1), Some(1));
    assert_eq!(src_row(&l, 3), Some(4));
    assert_eq!(src_row(&l, 0), None);
    assert_eq!(src_row(&l, 4), None);
    assert_eq!(src_row(&l, usize::MAX), None);
    assert_eq!(cell_change(&l, 1, "when").map(|c| c.after.as_str()), Some("2026-04-03"));
    assert_eq!(cell_change(&l, 2, "when"), None);
    assert_eq!(cell_change(&l, 1, "sku"), None);
    assert_eq!(col(&l, "sku").map(|c| c.src.as_str()), Some("sku"));
    assert_eq!(col(&l, "nope"), None);
}

#[test]
fn receipts() {
    let sha = "ab".repeat(32);
    let src = "cd".repeat(32);
    let old = format!("2026-12-23T10:05Z out/a b.csv csv rows=3 held=0 sha256={sha} from=pipe:in put.csv sha256={src}");
    let r = receipt_fields(&old).unwrap();
    assert_eq!(r, Receipt { time: s("2026-12-23T10:05Z"), out: s("out/a b.csv"), format: s("csv"), out_sha256: sha.clone(), from: s("pipe:in put.csv"), src_sha256: src.clone(), lineage: String::new() });
    let new = format!("2026-12-23T10:05Z o.json json rows=3 held=1 sha256={sha} from=sales@2 sha256={src} lineage={sha}");
    let r = receipt_fields(&new).unwrap();
    assert_eq!((r.out.as_str(), r.format.as_str(), r.from.as_str(), r.lineage.as_str()), ("o.json", "json", "sales@2", sha.as_str()));
    assert_eq!(r.src_sha256, src);
    let big = format!("2026-12-23T10:05Z o.csv csv rows=3 held=0 sha256={sha} from=a.csv sha256={src} lineage=-");
    assert_eq!(receipt_fields(&big).unwrap().lineage, "-");
    let up = sha.to_uppercase();
    for bad in ["", "junk", "2026 o.csv csv rows=3", &format!("t o csv rows=1 held=0 sha256={sha} from=a.csv"), &format!("t o csv held=0 sha256={sha} from=a sha256={src}"),
        &format!("t o csv rows=1 held=0 sha256={up} from=a sha256={src}"), &format!("t o csv rows=1 held=0 sha256=abc from=a sha256={src}"),
        &format!("t o csv rows=1 held=0 sha256={sha} from=a sha256={src} lineage=../../x")] {
        assert_eq!(receipt_fields(bad), None, "{bad}");
    }
}

#[test]
fn steps() {
    let ren = vec![(s("date"), s("when"))];
    assert_eq!(steps_for(&ren, "dmy", "auto", "blank", "date", "date", true), vec![s("rename date->when"), s("dates dmy->ISO"), s("na blank"), s("type date")]);
    assert_eq!(steps_for(&ren, "dmy", "auto", "blank", "date", "date", false), Vec::<String>::new());
    assert_eq!(steps_for(&[], "auto", "comma", "keep", "price", "decimal", true), vec![s("locale comma"), s("na keep"), s("type decimal")]);
    assert_eq!(steps_for(&[], "auto", "auto", "blank", "ok", "boolean", true), vec![s("na blank"), s("type boolean")]);
}

#[test]
fn shas_checked() {
    assert!(sha_ok(&"0a".repeat(32), false));
    assert!(sha_ok("", true));
    for bad in ["", "ab", &"AB".repeat(32), &"g0".repeat(32), &"a".repeat(65)] {
        assert!(!sha_ok(bad, false), "{bad}");
    }
    let good = sample();
    for f in [|h: &mut Head| h.out_sha256 = "x".into(), |h: &mut Head| h.src_sha256 = "AB".repeat(32), |h: &mut Head| h.src_sha256.clear(),
        |h: &mut Head| h.recipe_sha256.clear(), |h: &mut Head| h.recipe_sha256 = "../x".into()] {
        let mut l = good.clone();
        f(&mut l.head);
        assert_eq!(parse(&to_text(&l)), None);
        assert_eq!(parse_head(to_text(&l).lines().next().unwrap()), None);
    }
    assert_eq!(parse_head(to_text(&good).lines().next().unwrap()), Some(good.head.clone()));
}
