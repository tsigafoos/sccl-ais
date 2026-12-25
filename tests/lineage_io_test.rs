// `ais trace` against a scratch vault: record at delivery, find a value, source checks, caps.
mod sys {
    pub fn rename_new(_: &str, _: &str) -> i32 { -38 }
    pub fn mount(_: &str, _: &str, _: &str) -> i32 { -1 }
    pub fn umount(_: &str) -> i32 { -1 }
    pub fn reread_partitions(_: &str) -> i32 { -1 }
    pub fn run(_: &[u8], _: &[u8], _: &[u8], _: bool) -> i32 { -1 }
    pub fn run_quiet(_: &[u8]) -> i32 { -1 }
}
#[path = "../src/files.rt"] mod files;
#[path = "../src/conf.rt"] mod conf;
#[path = "../src/vault.rt"] mod vault;
#[path = "../src/json.rt"] mod json;
#[path = "../src/undo.rt"] mod undo;
#[path = "../src/sha2.rt"] mod sha2;
#[path = "../src/seal.rt"] mod seal;
#[path = "../src/inspect.rt"] mod inspect;
#[path = "../src/records.rt"] mod records;
#[path = "../src/join.rt"] mod join;
#[path = "../src/transform.rt"] mod transform;
#[path = "../src/format.rt"] mod format;
#[path = "../src/sources.rt"] mod sources;
#[path = "../src/sources_io.rt"] mod sources_io;
#[path = "../src/lineage.rt"] mod lineage;
#[path = "../src/lineage_io.rt"] mod lineage_io;

use std::fs;
use transform::Recipe;
use undo::Journal;

const T: &str = "2026-12-23T10:05Z";
const SRC: &str = "date,sku,email\n03/04/2026,A1,a@x.org\n04/05/2026,B2,b@x.org\n";

fn scratch(name: &str) -> (String, Journal) {
    let dir = std::env::temp_dir().join(format!("lineage_io_test_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("vault")).unwrap();
    fs::write(dir.join("vault/ais.conf"), "seal=x\n").unwrap();
    let d = dir.display().to_string();
    let j = Journal::open(&format!("{d}/undo"));
    (d, j)
}

fn sha(b: &[u8]) -> String { seal::hex(&seal::sha256(b)) }

fn recipe() -> Recipe {
    let mut r = Recipe::default();
    r.set("dates", "dmy").unwrap();
    r.set("rename", "date:when").unwrap();
    r.set("private", "email").unwrap();
    r
}

/// What `deliver` does: write OUT, the record and a receipt. Gives OUT's path.
fn deliver(d: &str, file: &str, from: &str, bytes: &[u8], r: &Recipe, recipe: (&str, &str), out: &str, fmt: &str) -> String {
    let o = transform::transform(bytes, r).unwrap();
    let text = format::render(&o, fmt);
    let out = format!("{d}/{out}");
    fs::write(&out, &text).unwrap();
    let _ = file;
    let sum = sha(text.as_bytes());
    let head = lineage::Head { out: out.clone(), out_sha256: sum.clone(), from: from.to_string(), src_sha256: sha(bytes),
        recipe: recipe.0.to_string(), recipe_sha256: recipe.1.to_string(), time: T.to_string(), private: r.private.clone() };
    let l = lineage_io::record(&o, r, head);
    let field = match lineage_io::write(&format!("{d}/vault"), &l).unwrap() { true => format!(" lineage={sum}"), false => " lineage=-".to_string() };
    let line = format!("{T} {out} {fmt} rows={} held=0 sha256={sum} from={from} sha256={}{field}\n", o.rows.len(), sha(bytes));
    let log = format!("{d}/vault/receipts.log");
    let mut all = fs::read_to_string(&log).unwrap_or_default();
    all.push_str(&line);
    fs::write(&log, all).unwrap();
    out
}

#[test]
fn record_and_write() {
    let (d, _) = scratch("record");
    let o = transform::transform(SRC.as_bytes(), &recipe()).unwrap();
    let head = lineage::Head { out: "o.csv".into(), out_sha256: "ab".repeat(32), from: "a.csv".into(), src_sha256: "cd".repeat(32),
        recipe: String::new(), recipe_sha256: String::new(), time: T.into(), private: vec!["email".into()] };
    let l = lineage_io::record(&o, &recipe(), head);
    assert_eq!(l.rows, vec![1, 2]);
    let names: Vec<(&str, &str)> = l.cols.iter().map(|c| (c.out.as_str(), c.src.as_str())).collect();
    assert_eq!(names, vec![("when", "date"), ("sku", "sku"), ("email", "email")]);
    assert_eq!(l.cols[0].steps, vec!["rename date->when", "dates dmy->ISO", "na blank", "type date"]);
    assert!(l.cols[1].steps.is_empty());
    // The first changed cell of a column is its exception; a private column's values stay out.
    assert_eq!(l.cells.len(), 1);
    assert_eq!((l.cells[0].row, l.cells[0].col.as_str(), l.cells[0].before.as_str(), l.cells[0].after.as_str()), (1, "when", "03/04/2026", "2026-04-03"));
    assert!(lineage_io::write(&format!("{d}/vault"), &l).unwrap());
    let text = fs::read_to_string(format!("{d}/vault/lineage/{}.jsonl", "ab".repeat(32))).unwrap();
    assert!(!text.contains("a@x.org"));
    assert_eq!(lineage::parse(&text), Some(l));
}

#[test]
fn find_a_value() {
    let (d, _) = scratch("find");
    let a = format!("{d}/a.csv");
    fs::write(&a, SRC).unwrap();
    fs::write(format!("{d}/r.recipe"), "dates=dmy\n").unwrap();
    let rs = sha(b"dates=dmy\n");
    let out = deliver(&d, &a, &a, SRC.as_bytes(), &recipe(), (&format!("{d}/r.recipe"), &rs), "o.csv", "csv");
    let t = lineage_io::trace(&format!("{d}/vault"), "2026-04-03").unwrap();
    let sum = sha(&fs::read(&out).unwrap());
    let want = format!(
        "2026-04-03 in {out}  row 1  column when   (delivered {T}, sha256 {})\n  source  {a}  row 1   sha256 ok\n  cells   date=03/04/2026  sku=A1  email=(withheld)\n  recipe  {d}/r.recipe  sha256 {}\n  steps   when <- date: rename date->when; dates dmy->ISO; na blank; type date\n  change  date dmy -> ISO; renamed when: 03/04/2026 -> 2026-04-03\n",
        &sum[..12], &rs[..12]);
    assert_eq!(t, want);
    // An unchanged column; a value in no output; JSON output too.
    let t = lineage_io::trace(&format!("{d}/vault"), "B2").unwrap();
    assert!(t.contains("row 2  column sku"), "{t}");
    assert!(t.contains("  steps   sku <- sku: (copied unchanged)\n"), "{t}");
    assert!(!t.contains("  change  "), "{t}");
    assert_eq!(lineage_io::trace(&format!("{d}/vault"), "nope").unwrap(), "nope: not found in delivered outputs (newest 200 receipts)\n");
    deliver(&d, &a, &a, SRC.as_bytes(), &recipe(), ("", ""), "o.json", "json");
    let t = lineage_io::trace(&format!("{d}/vault"), "B2").unwrap();
    assert!(t.starts_with(&format!("B2 in {d}/o.json  row 2  column sku")), "{t}");
    assert!(t.contains("  recipe  (default recipe)\n"), "{t}");
    assert_eq!(t.matches(" in ").count(), 2, "{t}");
}

#[test]
fn source_changed_and_output_changed() {
    let (d, _) = scratch("changed");
    let a = format!("{d}/a.csv");
    fs::write(&a, SRC).unwrap();
    let out = deliver(&d, &a, &a, SRC.as_bytes(), &recipe(), ("", ""), "o.csv", "csv");
    fs::write(&a, "date,sku\n").unwrap();
    let t = lineage_io::trace(&format!("{d}/vault"), "A1").unwrap();
    assert!(t.contains(&format!("  source  {a}  row 1   changed since delivery\n")), "{t}");
    assert!(!t.contains("cells"), "{t}");
    fs::write(&out, "sku\nA1\n").unwrap();
    let t = lineage_io::trace(&format!("{d}/vault"), "A1").unwrap();
    assert_eq!(t, format!("A1: not found in delivered outputs (newest 200 receipts)\n{out} changed since delivery; skipped\n"));
}

#[test]
fn named_source() {
    let (d, mut j) = scratch("named");
    let a = format!("{d}/a.csv");
    fs::write(&a, SRC).unwrap();
    sources_io::add(&format!("{d}/vault"), "s", &a, T, &mut j).unwrap();
    let (label, bytes) = sources_io::read_ref(&format!("{d}/vault"), "s@latest").unwrap().unwrap();
    assert_eq!(label, "s@1");
    deliver(&d, "s@latest", &label, &bytes, &recipe(), ("", ""), "o.csv", "csv");
    fs::remove_file(&a).unwrap();
    let t = lineage_io::trace(&format!("{d}/vault"), "A1").unwrap();
    assert!(t.contains("  source  s@1  row 1   sha256 ok\n  cells   date=03/04/2026  sku=A1  email=(withheld)\n"), "{t}");
}

#[test]
fn too_big() {
    let (d, _) = scratch("big");
    let a = format!("{d}/a.csv");
    // 700,000 row numbers pass 4 MiB of record; one column stays under inspect's 1,000,000 cells.
    let mut big = String::from("n\n");
    for i in 0..700_000 { big.push_str(&format!("{}\n", 1_000_000 + i)); }
    fs::write(&a, &big).unwrap();
    let out = deliver(&d, &a, &a, big.as_bytes(), &Recipe::default(), ("", ""), "big.csv", "csv");
    // Only the head is kept, so trace still knows the private columns.
    let sum = sha(&fs::read(&out).unwrap());
    let rec = fs::read_to_string(format!("{d}/vault/lineage/{sum}.jsonl")).unwrap();
    assert_eq!(rec.lines().count(), 1);
    assert!(rec.starts_with("{\"kind\":\"head\""));
    let t = lineage_io::trace(&format!("{d}/vault"), "1000000").unwrap();
    assert_eq!(t, format!("1000000 in {out}  row 1  column n   (delivered {T}, sha256 {})\n  no lineage recorded (too big)\n", &sha(&fs::read(&out).unwrap())[..12]));
}

#[test]
fn hit_cap() {
    let (d, _) = scratch("cap");
    let a = format!("{d}/a.csv");
    let mut src = String::from("n,k\n");
    for i in 0..25 { src.push_str(&format!("{i},x\n")); }
    fs::write(&a, &src).unwrap();
    deliver(&d, &a, &a, src.as_bytes(), &Recipe::default(), ("", ""), "o.csv", "csv");
    let t = lineage_io::trace(&format!("{d}/vault"), "x").unwrap();
    assert_eq!(t.matches(" in ").count(), 20, "{t}");
    assert!(t.ends_with("\u{2026} and 5 more\n"), "{t}");
}

#[test]
fn no_vault_and_secrets() {
    let (d, _) = scratch("novault");
    assert_eq!(lineage_io::trace(&format!("{d}/missing"), "x"), Err("trace needs the vault".to_string()));
    // A receipt naming a secret output is never read.
    fs::write(format!("{d}/vault/receipts.log"), format!("{T} /vault/seal.key csv rows=1 held=0 sha256={} from=a.csv sha256={}\n", "ab".repeat(32), "cd".repeat(32))).unwrap();
    assert_eq!(lineage_io::trace(&format!("{d}/vault"), "x").unwrap(), "x: not found in delivered outputs (newest 200 receipts)\n");
}

#[test]
fn record_replaced() {
    let (d, _) = scratch("replaced");
    let a = format!("{d}/a.csv");
    let b = format!("{d}/b.csv");
    fs::write(&a, SRC).unwrap();
    fs::write(&b, SRC).unwrap();
    // The same output bytes from another source: one record name, kept by the newer delivery.
    let o1 = deliver(&d, &a, &a, SRC.as_bytes(), &recipe(), ("", ""), "o1.csv", "csv");
    deliver(&d, &b, &b, SRC.as_bytes(), &recipe(), ("", ""), "o2.csv", "csv");
    let t = lineage_io::trace(&format!("{d}/vault"), "A1").unwrap();
    assert!(t.contains(&format!("  source  {b}  row 1   sha256 ok\n")), "{t}");
    assert!(!t.contains(&format!("A1 in {o1}")), "{t}");
    assert!(t.ends_with(&format!("{o1}: lineage record replaced by a later delivery; not searched\n")), "{t}");
}

#[test]
fn private_column_not_confirmed() {
    let (d, _) = scratch("private");
    let a = format!("{d}/a.csv");
    // `email` is private by name; `who` only by the recipe, renamed to `buyer` on the way out.
    let src = "sku,email,who\nA1,a@x.org,ann\nB2,b@x.org,A1\n";
    fs::write(&a, src).unwrap();
    let mut r = Recipe::default();
    r.set("private", "who").unwrap();
    r.set("rename", "who:buyer").unwrap();
    deliver(&d, &a, &a, src.as_bytes(), &r, ("", ""), "o.csv", "csv");
    let v = format!("{d}/vault");
    assert_eq!(lineage_io::trace(&v, "a@x.org").unwrap(), "a@x.org: not found in delivered outputs (newest 200 receipts)\n");
    assert_eq!(lineage_io::trace(&v, "ann").unwrap(), "ann: not found in delivered outputs (newest 200 receipts)\n");
    // A1 is in sku (traced) and in the private buyer column (not counted, never named).
    let t = lineage_io::trace(&v, "A1").unwrap();
    assert_eq!(t.matches(" in ").count(), 1, "{t}");
    assert!(t.contains("column sku"), "{t}");
    assert!(!t.contains("buyer"), "{t}");
    assert!(t.contains("  cells   sku=A1  email=(withheld)  who=(withheld)\n"), "{t}");
}

#[test]
fn paths_missing_and_too_big() {
    let (d, _) = scratch("paths");
    let a = format!("{d}/a.csv");
    fs::write(&a, SRC).unwrap();
    let out = deliver(&d, &a, &a, SRC.as_bytes(), &recipe(), ("", ""), "o.csv", "csv");
    fs::remove_file(&a).unwrap();
    let v = format!("{d}/vault");
    let t = lineage_io::trace(&v, "A1").unwrap();
    assert!(t.contains(&format!("  source  {a}  row 1   missing\n")), "{t}");
    fs::remove_file(&out).unwrap();
    assert_eq!(lineage_io::trace(&v, "A1").unwrap(), format!("A1: not found in delivered outputs (newest 200 receipts)\n{out} missing; skipped\n"));
    // An older receipt with a relative path.
    let log = format!("{v}/receipts.log");
    let mut all = fs::read_to_string(&log).unwrap();
    all.push_str(&format!("{T} o.csv csv rows=1 held=0 sha256={} from=a.csv sha256={}\n", "ab".repeat(32), "cd".repeat(32)));
    fs::write(&log, all).unwrap();
    assert!(lineage_io::trace(&v, "A1").unwrap().contains("o.csv: relative path from an older receipt; not checked\n"));
    // A JSON array output past the JSON reader's 2 MiB.
    let mut big = String::from("n,k\n");
    for i in 0..100_000 { big.push_str(&format!("{},abcdefghij\n", 1_000_000 + i)); }
    fs::write(&a, &big).unwrap();
    let j = deliver(&d, &a, &a, big.as_bytes(), &Recipe::default(), ("", ""), "big.json", "json");
    assert!(lineage_io::trace(&v, "abcdefghij").unwrap().contains(&format!("{j} not searched (too big for trace)\n")));
}

#[test]
fn private_quantity_columns() {
    let (d, _) = scratch("qty");
    let a = format!("{d}/a.csv");
    let src = "sku,pack\nA1,12/case\nB2,6/box\n";
    fs::write(&a, src).unwrap();
    let mut r = Recipe::default();
    r.set("private", "pack").unwrap();
    let o = transform::transform(src.as_bytes(), &r).unwrap();
    assert_eq!(o.header, vec!["sku", "pack_qty", "pack_unit"]);
    deliver(&d, &a, &a, src.as_bytes(), &r, ("", ""), "o.csv", "csv");
    let v = format!("{d}/vault");
    let nf = |x: &str| format!("{x}: not found in delivered outputs (newest 200 receipts)\n");
    assert_eq!(lineage_io::trace(&v, "12").unwrap(), nf("12"));
    assert_eq!(lineage_io::trace(&v, "each/case").unwrap(), nf("each/case"));
    assert!(lineage_io::trace(&v, "A1").unwrap().contains("column sku"));
}

#[test]
fn unrecorded_receipts_counted() {
    let (d, _) = scratch("unrecorded");
    let a = format!("{d}/a.csv");
    fs::write(&a, SRC).unwrap();
    let v = format!("{d}/vault");
    deliver(&d, &a, &a, SRC.as_bytes(), &recipe(), ("", ""), "o.csv", "csv");
    assert!(!lineage_io::trace(&v, "A1").unwrap().contains("older outputs"));
    // Two receipts from before trace: no lineage field.
    let log = format!("{v}/receipts.log");
    let mut all = fs::read_to_string(&log).unwrap();
    for n in ["x.csv", "y.csv"] {
        all.push_str(&format!("{T} {d}/{n} csv rows=1 held=0 sha256={} from={a} sha256={}\n", "ab".repeat(32), "cd".repeat(32)));
    }
    fs::write(&log, all).unwrap();
    let t = lineage_io::trace(&v, "nope").unwrap();
    assert_eq!(t, "nope: not found in delivered outputs (newest 200 receipts)\n2 older outputs not searched (no lineage record)\n");
}
