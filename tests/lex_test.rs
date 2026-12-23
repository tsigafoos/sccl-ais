#[path = "../src/lex.rt"]
mod lex;
use lex::*;

// Words as strings, a pipe as "|".
fn l(s: &str) -> Vec<String> {
    lex(s).unwrap().into_iter().map(|t| match t { Tok::Word(w) => w, Tok::Pipe => "|".into() }).collect()
}
fn v(a: &[&str]) -> Vec<String> { a.iter().map(|s| s.to_string()).collect() }

#[test]
fn plain_words() {
    assert_eq!(l("ls -l  /tmp"), v(&["ls", "-l", "/tmp"]));
    assert!(l("").is_empty());
    assert!(l("   ").is_empty());
}

#[test]
fn quotes_group() {
    assert_eq!(l("echo 'a b' \"c d\""), v(&["echo", "a b", "c d"]));
    assert_eq!(l("a\"b c\"d"), v(&["ab cd"]));
    assert_eq!(l("\"it's\" '\"x\"'"), v(&["it's", "\"x\""]));
}

#[test]
fn empty_quotes_make_an_empty_word() {
    assert_eq!(l("a '' b"), v(&["a", "", "b"]));
    assert_eq!(l("\"\""), v(&[""]));
}

#[test]
fn unclosed_quote_errors() {
    assert_eq!(lex("echo 'a").err().unwrap(), "missing closing '");
    assert_eq!(lex("echo \"a 'b'").err().unwrap(), "missing closing \"");
}

#[test]
fn comments() {
    assert_eq!(l("ls # not this"), v(&["ls"]));
    assert_eq!(l("# all"), Vec::<String>::new());
    assert_eq!(l("a#b"), v(&["a#b"]));
    assert_eq!(l("'x'#y"), v(&["x#y"]));
    assert_eq!(l("echo '# x'"), v(&["echo", "# x"]));
}

#[test]
fn pipes() {
    assert_eq!(l("a | b"), v(&["a", "|", "b"]));
    assert_eq!(l("a|b"), v(&["a", "|", "b"]));
    assert_eq!(l("a||b"), v(&["a", "|", "|", "b"]));
    assert_eq!(l("|"), v(&["|"]));
}

#[test]
fn quoted_pipe_is_literal() {
    assert_eq!(l("echo 'a|b' \"|\""), v(&["echo", "a|b", "|"]));
}

#[test]
fn tabs_and_redirects_are_plain() {
    assert_eq!(l("a\tb\n"), v(&["a", "b"]));
    assert_eq!(l("a>b <c"), v(&["a>b", "<c"]));
}

#[test]
fn unicode() {
    assert_eq!(l("é '漢 字'|ü"), v(&["é", "漢 字", "|", "ü"]));
}

#[test]
fn raw_prompt_detects_ais_ask_act() {
    assert!(raw_prompt("ais ask don't do that"));
    assert!(raw_prompt("  ais\tact #12 a | b"));
    assert!(raw_prompt("ais ask"));
    assert!(!raw_prompt("ais"));
    assert!(!raw_prompt("ais query x | y"));
    assert!(!raw_prompt("echo ais ask"));
    assert!(!raw_prompt(""));
}

fn st(s: &str) -> Result<Vec<Vec<String>>, String> { stages(&lex(s).unwrap()) }
const ONLY: &str = "pipes join ais data commands only";

#[test]
fn stages_three_with_stdin_put_in() {
    let s = st("ais query a.csv --format csv | ais query --where 'x > 1' --format csv | ais inspect --stdin --json").unwrap();
    assert_eq!(s, vec![
        v(&["ais", "query", "a.csv", "--format", "csv"]),
        v(&["ais", "query", "--stdin", "--where", "x > 1", "--format", "csv"]),
        v(&["ais", "inspect", "--stdin", "--json"]),
    ]);
    assert_eq!(st("ais query a.csv | ais transform").unwrap()[1], v(&["ais", "transform", "--stdin"]));
    assert_eq!(st("ais inspect a.csv").unwrap(), vec![v(&["ais", "inspect", "a.csv"])]);
}

#[test]
fn stages_refuse_empty_and_trailing() {
    assert_eq!(st("ais query a | | ais query").unwrap_err(), "a pipe needs a command on each side");
    assert_eq!(st("ais query a |").unwrap_err(), "a pipe needs a command on each side");
    assert_eq!(st("| ais query").unwrap_err(), "a pipe needs a command on each side");
}

#[test]
fn stages_refuse_other_commands() {
    assert_eq!(st("ais query a | grep x").unwrap_err(), ONLY);
    assert_eq!(st("cat a | ais query").unwrap_err(), ONLY);
    assert_eq!(st("ais query a | ais").unwrap_err(), ONLY);
    assert_eq!(st("ais query a | ais net get x").unwrap_err(), ONLY);
    assert_eq!(st("ais query a | ais 'query x'").unwrap_err(), ONLY);
}

#[test]
fn later_stage_reads_stdin_not_a_file() {
    assert_eq!(st("ais query a | ais query b").unwrap_err(), "a later stage reads --stdin, not a FILE");
}

#[test]
fn only_query_feeds_and_it_sends_csv() {
    const FEEDS: &str = "only ais query feeds a pipe";
    const CSV: &str = "a query that feeds a pipe sends CSV; drop --format";
    assert_eq!(st("ais inspect a | ais query").unwrap_err(), FEEDS);
    assert_eq!(st("ais transform a | ais query").unwrap_err(), FEEDS);
    assert_eq!(st("ais query a | ais inspect | ais query").unwrap_err(), FEEDS);
    // --format csv is put in; csv may be said; any other format is refused.
    assert_eq!(st("ais query a --limit 2 | ais inspect").unwrap()[0], v(&["ais", "query", "a", "--limit", "2", "--format", "csv"]));
    assert_eq!(st("ais query a | ais query --where 'x > 1' | ais query").unwrap()[1],
        v(&["ais", "query", "--stdin", "--where", "x > 1", "--format", "csv"]));
    assert_eq!(st("ais query a --format csv | ais inspect").unwrap()[0], v(&["ais", "query", "a", "--format", "csv"]));
    assert_eq!(st("ais query a --format json | ais inspect").unwrap_err(), CSV);
    assert_eq!(st("ais query a --json | ais inspect").unwrap_err(), CSV);
    assert_eq!(st("ais query a --format | ais inspect").unwrap_err(), CSV);
    assert_eq!(st("ais query --json | ais inspect").unwrap_err(), CSV);
    // The last stage keeps its own format and may write.
    assert_eq!(st("ais query a | ais query --format json").unwrap()[1], v(&["ais", "query", "--stdin", "--format", "json"]));
    assert_eq!(st("ais query a | ais transform --out b.csv").unwrap()[1], v(&["ais", "transform", "--stdin", "--out", "b.csv"]));
    assert_eq!(st("ais query a --out b.csv | ais inspect").unwrap_err(), "--out goes on the last stage only");
    // join may end a pipe (A is --stdin) but never feeds one.
    assert_eq!(st("ais query a --where x | ais join --stdin b --on k").unwrap()[1], v(&["ais", "join", "--stdin", "b", "--on", "k"]));
    assert_eq!(st("ais query a | ais join b --on k").unwrap_err(), "a later stage reads --stdin, not a FILE");
    assert_eq!(st("ais join a b --on k | ais inspect").unwrap_err(), FEEDS);
    // diff may end a pipe too: NEW is --stdin, in the slot after OLD.
    assert_eq!(st("ais query n --where x | ais diff o --key k").unwrap()[1], v(&["ais", "diff", "o", "--stdin", "--key", "k"]));
    assert_eq!(st("ais query n | ais diff o --stdin --key k").unwrap()[1], v(&["ais", "diff", "o", "--stdin", "--key", "k"]));
    assert_eq!(st("ais query n | ais diff o").unwrap()[1], v(&["ais", "diff", "o", "--stdin"]));
    assert_eq!(st("ais query n | ais diff o n2 --key k").unwrap_err(), "a later stage reads --stdin, not a FILE");
    assert_eq!(st("ais query n | ais diff --stdin o --key k").unwrap_err(), "in a pipe, ais diff reads OLD from a FILE and NEW from --stdin");
    assert_eq!(st("ais query n | ais diff").unwrap_err(), "in a pipe, ais diff reads OLD from a FILE and NEW from --stdin");
    assert_eq!(st("ais diff o n --key k | ais inspect").unwrap_err(), FEEDS);
}
