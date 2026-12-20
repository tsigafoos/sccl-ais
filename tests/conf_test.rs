#[path = "../src/conf.rt"]
mod conf;
use std::collections::BTreeMap;

#[test]
fn round_trip() {
    let mut m = BTreeMap::new();
    m.insert("controller".to_string(), "Mr. Smith".to_string());
    m.insert("seal".to_string(), "sha256i$10$ab$cd".to_string());
    m.insert("endpoint".to_string(), "http://10.0.2.2:11434/?a=b".to_string());
    assert_eq!(conf::parse(&conf::render(&m)), m);
}
#[test]
fn skips_comments_and_junk() {
    let m = conf::parse("# hi\n\njunk line\n a = b c \n=novalue\n");
    assert_eq!(m.len(), 1);
    assert_eq!(m["a"], "b c");
}
#[test]
fn newline_in_value_is_flattened() {
    let mut m = BTreeMap::new();
    m.insert("agent".to_string(), "Nine\nLives".to_string());
    assert_eq!(conf::parse(&conf::render(&m))["agent"], "Nine Lives");
}
