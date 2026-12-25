// `ais sources` against a scratch vault: add, unchanged, list, show, NAME@rev and undo.
mod sys {
    unsafe extern "C" { fn renameat2(a: i32, from: *const i8, b: i32, to: *const i8, flags: u32) -> i32; }
    /// As c/rsh_sys.c does it: RENAME_NOREPLACE.
    pub fn rename_new(from: &str, to: &str) -> i32 {
        let c = |s: &str| std::ffi::CString::new(s).unwrap();
        let (f, t) = (c(from), c(to));
        if unsafe { renameat2(-100, f.as_ptr(), -100, t.as_ptr(), 1) } == 0 { 0 } else { -std::io::Error::last_os_error().raw_os_error().unwrap() }
    }
}
#[path = "../src/json.rt"] mod json;
#[path = "../src/undo.rt"] mod undo;
#[path = "../src/files.rt"] mod files;
#[path = "../src/conf.rt"] mod conf;
#[path = "../src/sha2.rt"] mod sha2;
#[path = "../src/seal.rt"] mod seal;
#[path = "../src/inspect.rt"] mod inspect;
#[path = "../src/records.rt"] mod records;
#[path = "../src/join.rt"] mod join;
#[path = "../src/sources.rt"] mod sources;
#[path = "../src/sources_io.rt"] mod sources_io;

use sources::Rev;
use sources_io::*;
use std::fs;
use undo::Journal;

const T: &str = "2026-12-23T10:05Z";
const A: &str = "sku,qty\n1,5\n2,6\n";
const B: &str = "sku,qty,price\n1,5,2.00\n2,6,3.00\n3,7,4.00\n";

/// A scratch dir holding `vault/` and the undo store.
fn scratch(name: &str) -> (String, Journal) {
    let dir = std::env::temp_dir().join(format!("sources_io_test_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("vault")).unwrap();
    fs::write(dir.join("vault/ais.conf"), "seal=x\n").unwrap();
    let d = dir.display().to_string();
    let j = Journal::open(&format!("{d}/undo"));
    (d, j)
}

fn sha(s: &str) -> String { seal::hex(&seal::sha256(s.as_bytes())) }

#[test]
fn no_vault() {
    let (d, mut j) = scratch("novault");
    fs::write(format!("{d}/a.csv"), A).unwrap();
    let need = Err("sources need the vault".to_string());
    assert_eq!(list(&format!("{d}/missing")), need);
    // An unmounted /vault is an empty folder: no ais.conf, no vault.
    let v = format!("{d}/empty");
    fs::create_dir(&v).unwrap();
    assert_eq!(list(&v), need);
    assert_eq!(show(&v, "x"), need);
    assert_eq!(add(&v, "x", &format!("{d}/a.csv"), T, &mut j), need);
    assert_eq!(resolve(&v, "x", &Rev::Latest).map(|_| ()), Err("sources need the vault".to_string()));
}

#[test]
fn add_list_show_resolve_undo() {
    let (d, mut j) = scratch("flow");
    let v = format!("{d}/vault");
    let (a, b) = (format!("{d}/a.CSV"), format!("{d}/b.csv"));
    fs::write(&a, A).unwrap();
    fs::write(&b, B).unwrap();
    assert_eq!(list(&v).unwrap(), "no sources yet; add one with: ais sources add NAME FILE\n");

    assert_eq!(add(&v, "prices", &a, T, &mut j).unwrap(), format!("added prices@1  sha256 {}  2 rows, 2 columns\n", sha(A)));
    assert_eq!(fs::read_to_string(format!("{v}/sources/prices/1.csv")).unwrap(), A);
    assert_eq!(add(&v, "prices", &a, T, &mut j).unwrap(), "unchanged: prices@1\n");
    assert_eq!(add(&v, "prices", &b, "2026-12-24T09:00Z", &mut j).unwrap(), format!("added prices@2  sha256 {}  3 rows, 3 columns\n", sha(B)));
    assert_eq!(add(&v, "other", &b, T, &mut j).unwrap().lines().next().unwrap().split("  ").next().unwrap(), "added other@1");

    assert_eq!(list(&v).unwrap(), format!("other  @1  {T}  {}\nprices  @2  2026-12-24T09:00Z  {}\n", &sha(B)[..12], &sha(B)[..12]));
    assert_eq!(
        show(&v, "prices").unwrap(),
        format!("@2  2026-12-24T09:00Z  {}  3 rows  {b}\n@1  {T}  {}  2 rows  {a}\ncolumns: sku, qty, price\n", &sha(B)[..12], &sha(A)[..12])
    );
    assert_eq!(show(&v, "nope"), Err("nope: no such source".to_string()));
    assert_eq!(show(&v, "../x"), Err("../x: no such source".to_string()));

    assert_eq!(resolve(&v, "prices", &Rev::Latest).unwrap(), ("prices@2".to_string(), B.as_bytes().to_vec()));
    assert_eq!(resolve(&v, "prices", &Rev::Num(1)).unwrap(), ("prices@1".to_string(), A.as_bytes().to_vec()));
    assert_eq!(resolve(&v, "prices", &Rev::Num(3)), Err("prices@3: no such revision".to_string()));
    assert_eq!(resolve(&v, "nope", &Rev::Latest), Err("nope: no such source".to_string()));

    // A changed revision file is refused.
    fs::write(format!("{v}/sources/prices/1.csv"), "sku,qty\n1,500\n").unwrap();
    assert_eq!(resolve(&v, "prices", &Rev::Num(1)), Err("prices@1: file does not match its recorded sha256".to_string()));

    // undo reverts the last add (other), then prices@2.
    j.undo().unwrap();
    assert!(!std::path::Path::new(&format!("{v}/sources/other")).exists());
    j.undo().unwrap();
    assert!(!std::path::Path::new(&format!("{v}/sources/prices/2.csv")).exists());
    assert_eq!(list(&v).unwrap(), format!("prices  @1  {T}  {}\n", &sha(A)[..12]));
}

#[test]
fn add_refusals_and_non_tables() {
    let (d, mut j) = scratch("refuse");
    let v = format!("{d}/vault");
    assert_eq!(add(&v, "x", &d, T, &mut j), Err(format!("{d}: not a regular file")));
    assert!(add(&v, "x", &format!("{d}/none"), T, &mut j).unwrap_err().starts_with(&format!("{d}/none: ")));
    assert!(add(&v, "Bad", &d, T, &mut j).unwrap_err().starts_with("Bad: a source name is"));
    assert!(!std::path::Path::new(&format!("{v}/sources")).exists(), "a refused add writes nothing");

    let bin = format!("{d}/blob");
    fs::write(&bin, [0u8, 159, 146, 150, 255]).unwrap();
    assert!(add(&v, "blob", &bin, T, &mut j).unwrap().ends_with("  0 rows, 0 columns\n"));
    assert_eq!(resolve(&v, "blob", &Rev::Latest).unwrap().1, vec![0u8, 159, 146, 150, 255]);
    assert!(fs::metadata(format!("{v}/sources/blob/1.dat")).is_ok());

    let js = format!("{d}/r.jsonl");
    fs::write(&js, "{\"a\":1,\"b\":2}\n{\"a\":3,\"b\":4}\n").unwrap();
    assert!(add(&v, "recs", &js, T, &mut j).unwrap().ends_with("  2 rows, 2 columns\n"));
    assert!(show(&v, "recs").unwrap().ends_with("columns: a, b\n"));
}

/// Plants NAME's index.jsonl (and revision files) by hand, as an outside tool could.
fn plant(v: &str, name: &str, index: &str, files: &[(&str, &[u8])]) {
    let dir = format!("{v}/sources/{name}");
    fs::create_dir_all(&dir).unwrap();
    fs::write(format!("{dir}/index.jsonl"), index).unwrap();
    for (f, b) in files { fs::write(format!("{dir}/{f}"), b).unwrap(); }
}

fn line(rev: &str, ext: &str, file: &str, data: &[u8]) -> String {
    format!("{{\"rev\":{rev},\"sha256\":\"{}\",\"time\":\"{T}\",\"file\":\"{file}\",\"ext\":\"{ext}\",\"rows\":1,\"columns\":[\"a\"]}}\n", seal::hex(&seal::sha256(data)))
}

#[test]
fn planted_indexes() {
    let (d, mut j) = scratch("planted");
    let v = format!("{d}/vault");
    // Bad ext: refused before any path is built from it.
    plant(&v, "esc", &line("1", "../../x", "f", b"x"), &[]);
    assert_eq!(resolve(&v, "esc", &Rev::Num(1)), Err("esc@1: bad ext in the index".to_string()));
    // A `.key` revision is a secret: never read out.
    plant(&v, "k", &line("1", "key", "f", b"s"), &[("1.key", b"s")]);
    assert_eq!(resolve(&v, "k", &Rev::Latest), Err("k@1: a secret; it can't be read as a source".to_string()));
    // Bad revs are skipped; control characters are masked in show and list.
    let ctl = line("2", "csv", "\\u001b]0;x\\u0007name", b"a\n1\n");
    plant(&v, "ctl", &format!("{}{}{ctl}", line("0", "csv", "z", b""), line("01", "csv", "z", b"")), &[("2.csv", b"a\n1\n")]);
    let s = show(&v, "ctl").unwrap();
    assert!(s.starts_with("@2  ") && s.contains("  ?]0;x?name\n") && !s.contains('\u{1b}'), "{s:?}");
    assert_eq!(s.lines().count(), 2);
    // The revision limit: a planted u32::MAX refuses the next add.
    plant(&v, "full", &line("4294967295", "csv", "f", b"q"), &[]);
    let f = format!("{d}/n.csv");
    fs::write(&f, A).unwrap();
    assert_eq!(add(&v, "full", &f, T, &mut j), Err("full: revision limit reached".to_string()));
    // A non-UTF-8 index costs only its own line in the list.
    plant(&v, "bin", "\u{0}", &[]);
    fs::write(format!("{v}/sources/bin/index.jsonl"), [0xffu8, 0xfe]).unwrap();
    let l = list(&v).unwrap();
    assert!(l.contains("bin  error: ") && l.contains("not UTF-8") && l.contains("ctl  @2  "), "{l}");
    assert!(show(&v, "bin").unwrap_err().ends_with("not UTF-8"));
}

#[test]
fn oversized_and_odd_files() {
    let (d, mut j) = scratch("odd");
    let v = format!("{d}/vault");
    // An index past 4 MiB is refused, not read whole.
    plant(&v, "big", &"x".repeat(4 * 1024 * 1024 + 1), &[]);
    assert!(show(&v, "big").unwrap_err().contains("at most 4 MiB"));
    // A revision that is a symlink to a device is refused on the open handle.
    plant(&v, "dev", &line("1", "csv", "f", b""), &[]);
    std::os::unix::fs::symlink("/dev/zero", format!("{v}/sources/dev/1.csv")).unwrap();
    assert_eq!(resolve(&v, "dev", &Rev::Num(1)), Err("dev@1: not a regular file".to_string()));
    let link = format!("{d}/zero.csv");
    std::os::unix::fs::symlink("/dev/zero", &link).unwrap();
    assert_eq!(add(&v, "z", &link, T, &mut j), Err(format!("{link}: not a regular file")));
}

#[test]
fn secret_files_are_not_added() {
    let (d, mut j) = scratch("secret");
    let v = format!("{d}/vault");
    let k = format!("{d}/id.key");
    fs::write(&k, "secret").unwrap();
    assert_eq!(add(&v, "k", &k, T, &mut j), Err(format!("{k}: a secret; it can't be a source")));
    assert!(!std::path::Path::new(&format!("{v}/sources")).exists());
}

#[test]
fn routing_label_and_budget() {
    let (d, mut j) = scratch("route");
    let v = format!("{d}/vault");
    let a = format!("{d}/a.csv");
    fs::write(&a, A).unwrap();
    add(&v, "p", &a, T, &mut j).unwrap();
    // read_data's route: only NAME@N / NAME@latest is a source; a path is a path.
    assert_eq!(read_ref(&v, "p@latest"), Some(Ok(("p@1".to_string(), A.as_bytes().to_vec()))));
    assert!(read_ref(&v, "p@2").unwrap().is_err());
    for plain in ["p", "./p@1", "data/p@1", "P@1", "p@01", a.as_str()] { assert!(read_ref(&v, plain).is_none(), "{plain}"); }
    // A pipe's source label shows the number.
    assert_eq!(label(&v, "p@latest"), "p@1");
    assert_eq!(label(&v, "q@latest"), "q@latest");
    assert_eq!(label(&v, "a.csv"), "a.csv");
    // The join/diff budget sizes a ref from its revision file before reading it.
    assert_eq!(ref_size(&v, "p@latest"), Some(A.len() as u64));
    assert_eq!(ref_size(&v, "a.csv"), None);
    let used = 64 * 1024 * 1024 - 2;
    assert!(join::bytes_ok(used, ref_size(&v, "p@1").unwrap()).is_err());
}

#[test]
fn index_growth_and_fifo() {
    let (d, mut j) = scratch("grow");
    let v = format!("{d}/vault");
    // An index one line short of 4 MiB: the next add would pass the cap, so nothing is written.
    let one = line("1", "csv", "f", b"q");
    let pad = format!("{}\n", " ".repeat(4 * 1024 * 1024 - one.len() - 10));
    plant(&v, "fat", &format!("{one}{pad}"), &[]);
    let f = format!("{d}/n.csv");
    fs::write(&f, A).unwrap();
    assert_eq!(add(&v, "fat", &f, T, &mut j), Err("fat: index would pass 4 MiB; start a new source name".to_string()));
    assert!(!std::path::Path::new(&format!("{v}/sources/fat/2.csv")).exists());
    // A FIFO is refused before it is opened (an open would block this test forever).
    let fifo = format!("{d}/pipe.csv");
    let ok = std::process::Command::new("mkfifo").arg(&fifo).status().map(|s| s.success()).unwrap_or(false);
    if ok {
        assert_eq!(add(&v, "p", &fifo, T, &mut j), Err(format!("{fifo}: not a regular file")));
        plant(&v, "q", &line("1", "csv", "f", b""), &[]);
        assert!(std::process::Command::new("mkfifo").arg(format!("{v}/sources/q/1.csv")).status().unwrap().success());
        assert_eq!(resolve(&v, "q", &Rev::Num(1)), Err("q@1: not a regular file".to_string()));
    }
}
