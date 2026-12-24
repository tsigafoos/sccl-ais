#[path = "../src/imap.rt"]
mod imap;
use imap::*;

/// The command as one byte string (LITERAL+ servers get it in one piece).
fn one(tag: &str, verb: &str, args: &[&str]) -> Option<Vec<u8>> {
    cmd(tag, verb, args, true).map(|p| { assert_eq!(p.len(), 1); p.concat() })
}

#[test]
fn commands_quote_and_refuse() {
    assert_eq!(one("a1", "LOGIN", &["tim@x.com", "p\"a\\ss"]).unwrap(), b"a1 LOGIN \"tim@x.com\" \"p\\\"a\\\\ss\"\r\n");
    assert_eq!(one("a2", "EXAMINE", &["INBOX"]).unwrap(), b"a2 EXAMINE \"INBOX\"\r\n");
    assert_eq!(one("a3", "FETCH 1:20 (RFC822.SIZE)", &[]).unwrap(), b"a3 FETCH 1:20 (RFC822.SIZE)\r\n");
    assert_eq!(one("a4", "LOGIN", &["u", "pa\rss"]), None);
    assert_eq!(one("a4", "LOGIN", &["u\n", "x"]), None);
    assert_eq!(one("a4", "LOGIN", &["u", "x\0"]), None);
    // 8-bit or control bytes: a LITERAL+ literal, byte for byte.
    assert_eq!(one("a4", "LOGIN", &["u", "pässword"]).unwrap(), "a4 LOGIN \"u\" {9+}\r\npässword\r\n".as_bytes());
    assert_eq!(one("a4", "LOGIN", &["u", "a\x07b"]).unwrap(), b"a4 LOGIN \"u\" {3+}\r\na\x07b\r\n");
    assert_eq!(one("a4", "NOOP\r\nX", &[]), None);
    assert_eq!(one("a 4", "NOOP", &[]), None);
    assert_eq!(one("", "NOOP", &[]), None);
}

#[test]
fn synchronizing_literals_without_literal_plus() {
    // Without LITERAL+: `{n}`, then the rest only after the server's `+`.
    let p = cmd("a4", "LOGIN", &["ü", "pässword"], false).unwrap();
    assert_eq!(p, vec![b"a4 LOGIN {2}\r\n".to_vec(), "ü {9}\r\n".as_bytes().to_vec(), "pässword\r\n".as_bytes().to_vec()]);
    assert_eq!(cmd("a5", "LOGIN", &["u", "p"], false).unwrap(), vec![b"a5 LOGIN \"u\" \"p\"\r\n".to_vec()]);
}

#[test]
fn capabilities() {
    assert!(has_capability("OK [CAPABILITY IMAP4rev1 SASL-IR LITERAL+ AUTH=PLAIN] Dovecot ready.", "LITERAL+"));
    assert!(has_capability("CAPABILITY IMAP4rev1 literal+", "LITERAL+"));
    assert!(!has_capability("OK [CAPABILITY IMAP4rev1 LITERAL-] ready", "LITERAL+"));
    assert!(!has_capability("OK ready LITERAL+ICE", "LITERAL+"));
}

fn done(b: &[u8]) -> (Response, usize) {
    match parse(b) {
        Parse::Done(r, n) => (r, n),
        other => panic!("{other:?}"),
    }
}

#[test]
fn tagged_and_untagged_lines() {
    let b = b"* OK [CAPABILITY IMAP4rev1] Dovecot ready.\r\na1 NO [AUTHENTICATIONFAILED] Authentication failed.\r\n";
    let (r, n) = done(b);
    assert_eq!(r.tag, "*");
    assert_eq!(r.status(), "OK");
    assert!(r.literals.is_empty());
    let (r2, m) = done(&b[n..]);
    assert_eq!(r2.tag, "a1");
    assert_eq!(r2.status(), "NO");
    assert_eq!(r2.text, "NO [AUTHENTICATIONFAILED] Authentication failed.");
    assert_eq!(n + m, b.len());
    assert_eq!(done(b"* BYE shutting down\r\n").0.status(), "BYE");
    assert_eq!(done(b"a9 BAD Error in IMAP command\n").0.status(), "BAD");
    assert_eq!(done(b"* 17 EXISTS\r\n").0.exists(), Some(17));
    assert_eq!(done(b"* 3 RECENT\r\n").0.exists(), None);
    assert_eq!(done(b"+ go ahead\r\n").0.tag, "+");
}

#[test]
fn incomplete_and_oversized() {
    assert_eq!(parse(b""), Parse::More);
    assert_eq!(parse(b"* OK partial"), Parse::More);
    assert_eq!(parse(b"* 1 FETCH (BODY[] {10}\r\n12345"), Parse::More);
    let long = vec![b'x'; MAX_LINE + 1];
    assert!(matches!(parse(&long), Parse::Bad(_)));
    let huge = format!("* 1 FETCH (BODY[] {{{}}}\r\n", MAX_LITERAL + 1);
    assert_eq!(parse(huge.as_bytes()), Parse::Bad(TOO_MUCH.to_string()));
    assert_eq!(parse(&long), Parse::Bad(TOO_MUCH.to_string()));
    // Too many literals in one response.
    let many = "* 1 FETCH (X {1}\r\na".to_string() + &" Y {1}\r\nb".repeat(MAX_LITERALS) + ")\r\n";
    assert_eq!(parse(many.as_bytes()), Parse::Bad(TOO_MUCH.to_string()));
    let fine = "* 1 FETCH (X {1}\r\na".to_string() + &" Y {1}\r\nb".repeat(MAX_LITERALS - 1) + ")\r\n";
    assert!(matches!(parse(fine.as_bytes()), Parse::Done(..)));
    // Literals that add up past 17 MiB, each under the literal limit.
    let big = format!("* 1 FETCH (A {{{}}}\r\n", MAX_LITERAL);
    let mut b = big.into_bytes();
    b.extend(std::iter::repeat(b'x').take(MAX_LITERAL));
    b.extend_from_slice(format!(" B {{{}}}\r\n", 2 * 1024 * 1024).as_bytes());
    assert_eq!(parse(&b), Parse::Bad(TOO_MUCH.to_string()));
}

const FETCH: &[u8] = b"* 12 FETCH (UID 345 RFC822.SIZE 2048 BODY[HEADER.FIELDS (DATE FROM SUBJECT)] {37}\r\nFrom: a@b.c\r\nSubject: Hi\r\nDate: x\r\n\r\n FLAGS (\\Seen))\r\na3 OK Fetch completed.\r\n";

#[test]
fn literals_split_across_feeds() {
    for cut in 0..FETCH.len() {
        let mut buf = FETCH[..cut].to_vec();
        if let Parse::Done(_, n) = parse(&buf) {
            assert!(n <= cut);
            continue;
        }
        buf.extend_from_slice(&FETCH[cut..]);
        let (r, _) = done(&buf);
        assert_eq!(r.literals.len(), 1);
    }
    let (r, n) = done(FETCH);
    assert_eq!(r.tag, "*");
    assert_eq!(r.literals[0], b"From: a@b.c\r\nSubject: Hi\r\nDate: x\r\n\r\n");
    let f = fetch_item(r.clone()).unwrap();
    assert_eq!(f.seq, 12);
    assert_eq!(f.uid, Some(345));
    assert_eq!(f.size, Some(2048));
    assert_eq!(f.data, r.literals[0]);
    let (t, _) = done(&FETCH[n..]);
    assert_eq!(t.tag, "a3");
    assert_eq!(fetch_item(t.clone()), None);
}

#[test]
fn fetch_items_without_literal_or_with_nil() {
    let (r, _) = done(b"* 5 FETCH (RFC822.SIZE 99 UID 7)\r\n");
    let f = fetch_item(r.clone()).unwrap();
    assert_eq!((f.seq, f.uid, f.size), (5, Some(7), Some(99)));
    assert!(f.data.is_empty());
    let (r, _) = done(b"* 5 FETCH (BODY[] NIL)\r\n");
    assert_eq!(fetch_item(r.clone()).unwrap().size, None);
    let (r, _) = done(b"* 5 EXPUNGE\r\n");
    assert_eq!(fetch_item(r.clone()), None);
    let (r, _) = done(b"* x FETCH (UID 1)\r\n");
    assert_eq!(fetch_item(r.clone()), None);
}

#[test]
fn ranges() {
    assert_eq!(newest(0, 20), None);
    assert_eq!(newest(5, 20), Some((1, 5)));
    assert_eq!(newest(100, 20), Some((81, 100)));
}
