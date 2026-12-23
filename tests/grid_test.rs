#[path = "../src/conf.rt"]
mod conf;
#[path = "../src/inspect.rt"]
mod inspect;
#[path = "../src/transform.rt"]
mod transform;
#[path = "../src/format.rt"]
mod format;
#[path = "../src/editor.rt"]
mod editor;
#[path = "../src/grid.rt"]
mod grid;
use editor::{Effect, Key};
use grid::Grid;

fn t(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect()
}
fn g(rows: &[&[&str]]) -> Grid { Grid::new(t(rows), 80, 10) }
fn abc() -> Grid { g(&[&["a", "b", "c"], &["1", "2", "3"], &["4", "5", "6"]]) }
fn typ(x: &mut Grid, s: &str) { for c in s.chars() { x.key(Key::Char(c)); } }
fn at(x: &Grid) -> String {
    let s = x.status();
    s.split("  ").take(2).collect::<Vec<_>>().join(" ")
}

/// The frame's screen lines, escape sequences dropped (each cursor move starts a line).
fn screen(f: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut it = f.chars();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            let mut last = c;
            for d in it.by_ref() { last = d; if d.is_ascii_alphabetic() { break; } }
            if last == 'H' { out.push(String::new()); }
        } else if let Some(l) = out.last_mut() {
            l.push(c);
        }
    }
    out
}

#[test]
fn moves_clamp_at_edges() {
    let mut x = abc();
    assert_eq!(at(&x), "ROW 1/2 COL 1/3");
    x.key(Key::Left);
    x.key(Key::Up); // the header row is not a data row: stays on row 1
    assert_eq!(at(&x), "ROW 1/2 COL 1/3");
    for _ in 0..5 { x.key(Key::Right); x.key(Key::Down); }
    assert_eq!(at(&x), "ROW 2/2 COL 3/3");
    x.key(Key::Home);
    assert_eq!(at(&x), "ROW 2/2 COL 1/3");
    x.key(Key::End);
    assert_eq!(at(&x), "ROW 2/2 COL 3/3");
    x.key(Key::PgUp);
    assert_eq!(at(&x), "ROW 1/2 COL 3/3");
    x.key(Key::PgDn);
    assert_eq!(at(&x), "ROW 2/2 COL 3/3");
}

#[test]
fn tab_wraps_to_next_row() {
    let mut x = abc();
    x.key(Key::End);
    x.key(Key::Tab);
    assert_eq!(at(&x), "ROW 2/2 COL 1/3");
    x.key(Key::BackTab);
    assert_eq!(at(&x), "ROW 1/2 COL 3/3");
    x.key(Key::BackTab);
    assert_eq!(at(&x), "ROW 1/2 COL 2/3");
    // last cell: Tab stays
    x.key(Key::Down); x.key(Key::End); x.key(Key::Tab);
    assert_eq!(at(&x), "ROW 2/2 COL 3/3");
    // first cell: BackTab stays
    x.key(Key::Up); x.key(Key::Home); x.key(Key::BackTab);
    assert_eq!(at(&x), "ROW 1/2 COL 1/3");
}

#[test]
fn edit_commit_sets_modified() {
    let mut x = abc();
    assert!(!x.modified());
    x.key(Key::Right);
    x.key(Key::Enter);
    x.key(Key::Backspace);
    typ(&mut x, "xé");
    assert!(x.status().contains("xé"), "{}", x.status());
    assert_eq!(x.rows()[1][1], "2"); // not yet committed
    x.key(Key::Enter);
    assert_eq!(x.rows()[1][1], "xé");
    assert!(x.modified());
    assert!(x.status().contains("[modified]"));
    x.mark_saved();
    assert!(!x.modified());
}

#[test]
fn esc_restores() {
    let mut x = abc();
    x.key(Key::Enter);
    typ(&mut x, "zzz");
    x.key(Key::Esc);
    assert_eq!(x.rows()[1][0], "1");
    assert!(!x.modified());
    // keys other than text, Backspace, Enter and Esc do nothing mid-edit
    x.key(Key::Enter);
    x.key(Key::Down);
    assert!(matches!(x.key(Key::Quit), Effect::None));
    x.key(Key::Esc);
    assert_eq!(at(&x), "ROW 1/2 COL 1/3");
}

#[test]
fn insert_and_delete_rows() {
    let mut x = abc();
    x.key(Key::Ctrl('n'));
    assert_eq!(x.rows().len(), 4);
    assert_eq!(x.rows()[2], vec!["", "", ""]);
    assert_eq!(at(&x), "ROW 2/3 COL 1/3");
    assert!(x.modified());
    x.key(Key::Ctrl('d'));
    assert_eq!(x.rows(), &t(&[&["a", "b", "c"], &["1", "2", "3"], &["4", "5", "6"]]));
    assert_eq!(at(&x), "ROW 2/2 COL 1/3"); // clamped to the new last row
    x.key(Key::Ctrl('d'));
    x.key(Key::Ctrl('d')); // the only data row: left as an empty row, header kept
    assert_eq!(x.rows(), &t(&[&["a", "b", "c"], &["", "", ""]]));
    x.key(Key::Ctrl('d'));
    assert_eq!(x.rows(), &t(&[&["a", "b", "c"], &["", "", ""]]));
}

#[test]
fn insert_and_delete_columns() {
    let mut x = abc();
    x.key(Key::Ctrl('r'));
    assert_eq!(x.rows(), &t(&[&["a", "", "b", "c"], &["1", "", "2", "3"], &["4", "", "5", "6"]]));
    assert_eq!(at(&x), "ROW 1/2 COL 2/4");
    x.key(Key::End);
    x.key(Key::Ctrl('k'));
    assert_eq!(x.rows(), &t(&[&["a", "", "b"], &["1", "", "2"], &["4", "", "5"]]));
    assert_eq!(at(&x), "ROW 1/2 COL 3/3");
    x.key(Key::Ctrl('k'));
    x.key(Key::Ctrl('k'));
    x.key(Key::Ctrl('k')); // the last column stays
    assert_eq!(x.rows(), &t(&[&["a"], &["1"], &["4"]]));
}

#[test]
fn rename_header() {
    let mut x = abc();
    x.key(Key::Right);
    x.key(Key::Ctrl('e'));
    x.key(Key::Backspace);
    typ(&mut x, "price");
    x.key(Key::Enter);
    assert_eq!(x.rows()[0], vec!["a", "price", "c"]);
    assert_eq!(x.rows()[1], vec!["1", "2", "3"]);
    assert!(x.status().contains("price"));
    assert!(x.modified());
}

#[test]
fn save_and_quit_effects() {
    let mut x = abc();
    assert!(matches!(x.key(Key::Save), Effect::Save));
    assert!(matches!(x.key(Key::Quit), Effect::Quit));
    x.key(Key::Ctrl('n'));
    assert!(matches!(x.key(Key::Quit), Effect::AskSave));
    assert!(matches!(x.key(Key::Find), Effect::None));
}

#[test]
fn horizontal_scroll_keeps_cursor_visible() {
    let wide: Vec<String> = (0..20).map(|i| format!("col{i:02}")).collect();
    let mut x = Grid::new(vec![wide.clone(), wide], 30, 10);
    let f = x.render();
    assert!(f.contains("col00"));
    assert!(!f.contains("col19"));
    x.key(Key::End);
    let f = x.render();
    assert!(f.contains("col19"), "{f}");
    assert!(!f.contains("col00"));
    x.key(Key::Home);
    assert!(x.render().contains("col00"));
    // the frame never draws past the width
    x.resize(12, 10);
    x.key(Key::End);
    let s = screen(&x.render());
    assert_eq!(s.len(), 10);
    for l in &s {
        assert!(l.chars().count() <= 12, "{l:?}");
    }
    assert!(x.render().contains("col19"));
}

#[test]
fn vertical_scroll_keeps_cursor_visible() {
    let mut rows = vec![vec!["h".to_string()]];
    for i in 0..30 { rows.push(vec![format!("r{i}")]); }
    let mut x = Grid::new(rows, 20, 8); // 5 data rows show
    assert!(x.render().contains("r4") && !x.render().contains("r5"));
    for _ in 0..10 { x.key(Key::Down); }
    let f = x.render();
    assert!(f.contains("r10") && f.contains("r6") && !f.contains("r5") && !f.contains("r11"), "{f}");
    assert!(f.contains("h")); // the header stays at the top
}

#[test]
fn render_cuts_and_masks() {
    let long = "abcdefghijklmnopqrstuvwxyz0123";
    let x = g(&[&["name", "x"], &[long, "a\x1bb\tc"]]);
    let f = x.render();
    assert!(f.contains("abcdefghijklmnopqrstuvw…"), "{f}");
    assert!(!f.contains("abcdefghijklmnopqrstuvwx"));
    assert!(f.contains("a?b?c"));
    assert_eq!(x.rows()[1][1], "a\x1bb\tc"); // stored unchanged
    assert!(f.contains("ROW 1/1  COL 1/2  name"));
    assert!(f.contains("^N row"));
}

#[test]
fn ragged_input_padded() {
    let x = g(&[&["a"], &["1", "2", "3"], &[]]);
    assert_eq!(x.rows(), &t(&[&["a", "", ""], &["1", "2", "3"], &["", "", ""]]));
    // nothing at all: one column, one empty data row
    let e = Grid::new(Vec::new(), 80, 10);
    assert_eq!(e.rows(), &t(&[&[""], &[""]]));
    let h = g(&[&["a", "b"]]);
    assert_eq!(h.rows(), &t(&[&["a", "b"], &["", ""]]));
}

#[test]
fn tiny_screen_does_not_panic() {
    let mut x = Grid::new(t(&[&["a", "b"], &["1", "2"]]), 0, 0);
    x.key(Key::Right);
    x.key(Key::Down);
    let _ = x.render();
    x.resize(1, 1);
    let _ = x.render();
}

/// `edit FILE.csv`'s path: read the cells, edit nothing, write them back.
fn round_trip(src: &str) -> (char, String) {
    let (d, rows) = inspect::read_cells(src).unwrap();
    let x = Grid::new(rows, 80, 10);
    (d, x.rows().iter().map(|r| format::csv_line(r, d)).collect())
}

#[test]
fn csv_round_trips_through_the_grid() {
    let src = "name,note,qty\n\"Smith, J\",\"said \"\"hi\"\"\nthen left\",3\nplain,,4\n";
    let (d, rows) = inspect::read_cells(src).unwrap();
    assert_eq!(d, ',');
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1], vec!["Smith, J", "said \"hi\"\nthen left", "3"]);
    assert_eq!(round_trip(src), (',', src.to_string()));
    // the delimiter is kept, and a comma needs no quotes under it
    let semi = "a;b;c\n\"x;y\";1,5;\n;;\n";
    assert_eq!(round_trip(semi), (';', semi.to_string()));
    // one column: an empty cell is a blank line, and stays a row
    let one = "h\n1\n\n3\n";
    assert_eq!(round_trip(one), (',', one.to_string()));
    // an edit writes the new cell quoted only as needed
    let (d, rows) = inspect::read_cells("a,b\n1,2\n").unwrap();
    let mut x = Grid::new(rows, 80, 10);
    x.key(Key::Enter);
    x.key(Key::Backspace);
    typ(&mut x, "x,y");
    x.key(Key::Enter);
    let out: String = x.rows().iter().map(|r| format::csv_line(r, d)).collect();
    assert_eq!(out, "a,b\n\"x,y\",2\n");
}

#[test]
fn read_cells_limits() {
    assert_eq!(inspect::read_cells("").unwrap().1.len(), 0);
    assert_eq!(inspect::read_cells("\u{feff}a,b\r\n1,2\r\n").unwrap().1, t(&[&["a", "b"], &["1", "2"]]));
    // 1,000 rows of 1,000 cells, plus the header row: one row too many
    let line = vec!["x"; 1000].join(",") + "\n";
    assert!(inspect::read_cells(&line.repeat(1000)).is_ok());
    let e = inspect::read_cells(&line.repeat(1001)).err().unwrap();
    assert!(e.contains("1000000 cells"), "{e}");
    // ragged rows count at the widest row
    let mut ragged = vec!["x"; 2000].join(",") + "\n";
    ragged.push_str(&"y\n".repeat(500));
    assert!(inspect::read_cells(&ragged).is_err());
}
