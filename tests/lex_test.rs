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
