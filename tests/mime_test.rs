#[path = "../src/mime.rt"]
mod mime;
#[path = "../src/join.rt"]
mod join;
use mime::*;

fn crlf(s: &str) -> Vec<u8> {
    s.replace('\n', "\r\n").into_bytes()
}

const MIXED: &str = "Return-Path: <a@example.com>
From: =?UTF-8?B?SsO8cmdlbg==?= <j@example.de>
To: tim@2gooddogs.com
Subject: =?utf-8?Q?Caf=C3=A9_menu?= for
 =?iso-8859-1?q?d=E9cembre?=
Date: Tue, 22 Dec 2026 10:00:00 +0000
MIME-Version: 1.0
Content-Type: multipart/mixed;
\tboundary=\"outer\"

This is a multi-part message in MIME format.
--outer
Content-Type: multipart/alternative; boundary=inner

--inner
Content-Type: text/plain; charset=utf-8
Content-Transfer-Encoding: quoted-printable

Hello caf=C3=A9, this line is long and so it is wr=
apped.
Bye.
--inner
Content-Type: text/html; charset=utf-8

<p>Hello <b>HTML</b></p>
--inner--

--outer
Content-Type: application/pdf; name=\"menu.pdf\"
Content-Disposition: attachment; filename=\"menu.pdf\"
Content-Transfer-Encoding: base64

JVBERi0x
LjQK
--outer--
";

fn find<'a>(hs: &'a [Header], name: &str) -> &'a str {
    &hs.iter().find(|h| h.name.eq_ignore_ascii_case(name)).unwrap().value
}

#[test]
fn headers_unfold_and_find_the_body() {
    let raw = crlf(MIXED);
    let (hs, body) = headers(&raw);
    assert_eq!(hs.len(), 7);
    assert_eq!(hs[0].name, "Return-Path");
    assert_eq!(find(&hs, "to"), "tim@2gooddogs.com");
    assert!(find(&hs, "content-type").contains("boundary=\"outer\""));
    assert!(raw[body..].starts_with(b"This is a multi-part"));
    assert_eq!(header(&hs, "SUBJECT"), Some("=?utf-8?Q?Caf=C3=A9_menu?= for =?iso-8859-1?q?d=E9cembre?="));
    assert_eq!(header(&hs, "x-none"), None);
}

#[test]
fn headers_without_body_or_with_junk() {
    let (hs, body) = headers(b"Subject: cut sho");
    assert_eq!(hs.len(), 1);
    assert_eq!(body, 16);
    let (hs, _) = headers(b"From me Tue Dec 22\nnot a header\nX: 1\n\nbody");
    assert_eq!(hs.len(), 1);
    let (hs, body) = headers(b"");
    assert!(hs.is_empty());
    assert_eq!(body, 0);
}

#[test]
fn headers_are_capped() {
    let mut raw = Vec::new();
    for i in 0..1500 {
        raw.extend_from_slice(format!("X-{i}: v\r\n").as_bytes());
    }
    raw.extend_from_slice(b"\r\nbody");
    let (hs, body) = headers(&raw);
    assert_eq!(hs.len(), 1000);
    assert_eq!(&raw[body..], b"body");
}

#[test]
fn encoded_words() {
    assert_eq!(decode_words("=?UTF-8?B?SsO8cmdlbg==?= <j@example.de>"), "Jürgen <j@example.de>");
    assert_eq!(decode_words("=?utf-8?Q?Caf=C3=A9_menu?= for =?iso-8859-1?q?d=E9cembre?="), "Café menu for décembre");
    // Whitespace between two encoded words goes.
    assert_eq!(decode_words("=?us-ascii?Q?a?= =?us-ascii?Q?b?="), "ab");
    assert_eq!(decode_words("=?utf-8*en?Q?x?="), "x");
    // Unknown charset, broken or plain: raw.
    assert_eq!(decode_words("=?koi8-r?B?wcI=?="), "=?koi8-r?B?wcI=?=");
    assert_eq!(decode_words("=?utf-8?X?abc?="), "=?utf-8?X?abc?=");
    assert_eq!(decode_words("=?utf-8?Q?no end"), "=?utf-8?Q?no end");
    assert_eq!(decode_words("plain  text é"), "plain  text é");
    assert_eq!(decode_words(""), "");
}

#[test]
fn quoted_printable() {
    assert_eq!(qp(b"caf=C3=A9 =3D=\r\nnext=\nline"), "café =nextline".as_bytes());
    assert_eq!(qp(b"a=zz=4"), b"a=zz=4");
    assert_eq!(qp(b"soft=  \r\nbreak"), b"softbreak");
    assert_eq!(qp(b"="), b"=");
}

#[test]
fn base64() {
    assert_eq!(b64(b"SGVs\r\nbG8=\r\n"), b"Hello");
    assert_eq!(b64(b"SGVsbG8gd29ybGQ"), b"Hello world");
    assert_eq!(b64(b"SGVs*bG8="), b"Hel");
    assert_eq!(b64(b""), b"");
}

#[test]
fn parts_of_nested_multipart() {
    let raw = crlf(MIXED);
    let ps = parts(&raw);
    assert_eq!(ps.len(), 3);
    assert_eq!(ps[0].ctype, "text/plain");
    assert_eq!(ps[0].encoding, "quoted-printable");
    assert!(raw[ps[0].start..ps[0].end].starts_with(b"Hello caf=C3"));
    assert!(raw[ps[0].start..ps[0].end].ends_with(b"Bye."));
    assert_eq!(ps[1].ctype, "text/html");
    assert_eq!(ps[2].ctype, "application/pdf");
    assert_eq!(ps[2].name, "menu.pdf");
    assert_eq!(ps[2].encoding, "base64");
    assert_eq!(b64(&raw[ps[2].start..ps[2].end]), b"%PDF-1.4\n");
}

#[test]
fn text_prefers_plain_and_decodes() {
    let raw = crlf(MIXED);
    assert_eq!(text(&raw), "Hello café, this line is long and so it is wrapped.\r\nBye.");
    let a = attachments(&raw);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].name, "menu.pdf");
}

#[test]
fn text_falls_back_to_html() {
    let raw = b"Content-Type: text/html\r\n\r\n<html><head><style>p {color: red}</style></head><body><p>Fish &amp; chips &lt;3&gt; &quot;ok&quot; &#233;&#x41;&nbsp;x</p><br>line 2</body></html>";
    assert_eq!(text(raw), "Fish & chips <3> \"ok\" éA x\n\nline 2");
    assert!(attachments(raw).is_empty());
}

#[test]
fn plain_single_part_and_base64_body() {
    assert_eq!(text(b"Subject: hi\n\nJust text.\n"), "Just text.\n");
    let raw = b"Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: BASE64\n\nSMOpbGxv\n";
    assert_eq!(text(raw), "Héllo");
}

#[test]
fn missing_boundary_is_one_part() {
    let raw = b"Content-Type: multipart/mixed\r\n\r\n--x\r\nContent-Type: text/plain\r\n\r\nhi\r\n--x--\r\n";
    let ps = parts(raw);
    assert_eq!(ps.len(), 1);
    assert_eq!(ps[0].ctype, "multipart/mixed");
    assert!(attachments(raw).len() <= 1);
}

#[test]
fn truncated_message_keeps_what_arrived() {
    let full = crlf(MIXED);
    let cut = &full[..full.len() - 40];
    let ps = parts(cut);
    assert_eq!(ps.len(), 3);
    assert!(ps[2].end <= cut.len());
    assert!(text(cut).starts_with("Hello café"));
    // Every prefix parses without panicking.
    for n in 0..full.len() {
        let p = &full[..n];
        for x in parts(p) {
            assert!(x.start <= x.end && x.end <= n);
        }
        let _ = text(p);
        let _ = attachments(p);
    }
}

fn nested(depth: usize) -> Vec<u8> {
    let mut head = String::new();
    let mut tail = String::new();
    for d in 0..depth {
        head.push_str(&format!("Content-Type: multipart/mixed; boundary=b{d}\r\n\r\n--b{d}\r\n"));
        tail = format!("\r\n--b{d}--\r\n{tail}");
    }
    format!("{head}Content-Type: text/plain\r\n\r\ndeep{tail}").into_bytes()
}

#[test]
fn nesting_is_limited() {
    assert_eq!(text(&nested(8)), "deep");
    let ps = parts(&nested(9));
    assert!(ps.is_empty());
    assert_eq!(text(&nested(9)), "");
    assert!(parts(&nested(40)).is_empty());
}

#[test]
fn parts_are_capped() {
    let mut s = String::from("Content-Type: multipart/mixed; boundary=z\r\n\r\n");
    for _ in 0..300 {
        s.push_str("--z\r\nContent-Type: image/png; name=a.png\r\n\r\nx\r\n");
    }
    s.push_str("--z--\r\n");
    assert_eq!(parts(s.as_bytes()).len(), 200);
}

#[test]
fn rfc2231_and_encoded_file_names() {
    let raw = b"Content-Type: multipart/mixed; boundary=\"q\"\n\n--q\nContent-Type: text/plain\n\nbody\n--q\nContent-Type: application/octet-stream\nContent-Disposition: attachment; filename*=utf-8''r%C3%A9sum%C3%A9.txt\n\nx\n--q\nContent-Type: image/jpeg; name=\"=?utf-8?B?w6kuanBn?=\"\n\ny\n--q--\n";
    let a = attachments(raw);
    assert_eq!(a.len(), 2);
    assert_eq!(a[0].name, "résumé.txt");
    assert_eq!(a[1].name, "é.jpg");
    assert_eq!(text(raw), "body");
}

#[test]
fn list_rows() {
    let head = b"Date: Tue, 22 Dec 2026 10:00:00 +0000\r\nFrom: =?UTF-8?B?SsO8cmdlbg==?= <j@example.de>\r\nSubject: Hi \x1b[31mthere\r\n\r\n";
    assert_eq!(row(12, head, 80), "  12  22 Dec 2026 10:00  Jürgen                    Hi ?[31mthere");
    assert_eq!(row(3, b"From: \"Bob B\" <b@x.y>\r\nDate: 1 Jan 2027 08:05:09 -0500\r\n\r\n", 80), "   3  1 Jan 2027 08:05   Bob B");
    assert_eq!(row(4, b"From: <only@x.y>\r\n\r\n", 80), "   4                     only@x.y");
    assert_eq!(row(5, b"From: bare@x.y\r\nSubject: long subject here\r\n\r\n", 54).chars().count(), 54);
    assert_eq!(row(1, b"", 80), "   1  (unreadable)");
    assert!(row(2, "Subject: a\u{202E}b\u{200B}c\r\n\r\n".as_bytes(), 80).ends_with("  a?b?c"));
}

#[test]
fn wrapping_masks_and_breaks() {
    assert_eq!(wrap("one two three four", 9), "one two\nthree\nfour");
    assert_eq!(wrap("abcdefghijkl", 5), "abcde\nfghij\nkl");
    assert_eq!(wrap("a\r\n\x1b[2Jb\tc\n\nd", 20), "a\n?[2Jb c\n\nd");
    assert_eq!(wrap("", 20), "");
}

#[test]
fn sizes() {
    assert_eq!(size_text(9), "9 B");
    assert_eq!(size_text(2048), "2 KB");
    assert_eq!(size_text(2049), "3 KB");
    assert_eq!(size_text(17_301_504), "16.5 MB");
}

#[test]
fn rendered_message() {
    let raw = crlf(MIXED);
    let r = render(&raw, 40);
    assert!(r.starts_with("From: Jürgen <j@example.de>\nTo: tim@2gooddogs.com\nDate: Tue, 22 Dec 2026 10:00:00 +0000\nSubject: Café menu for décembre\n\nHello café, this line is long and so it\nis wrapped.\nBye.\n"), "{r}");
    assert!(r.ends_with("\nattachments:\n  1  menu.pdf  9 B  application/pdf\n"), "{r}");
    let plain = render(b"Subject: x\n\nhi\n", 80);
    assert_eq!(plain, "From: \nTo: \nDate: \nSubject: x\n\nhi\n");
}

#[test]
fn encoded_word_search_is_bounded() {
    // 1 MB of `=?` openers with no end: each search stops after 75 bytes, so this is linear.
    // (Unbounded, it is about 10^11 byte steps and never finishes in a test run.)
    let s = "=?utf-8?q?x".repeat(100_000);
    assert_eq!(decode_words(&s), s);
    let s = "=?".repeat(500_000);
    assert_eq!(decode_words(&s).len(), s.len());
    // An encoded word longer than 75 bytes is left as it is.
    let long = format!("=?utf-8?q?{}?=", "a".repeat(80));
    assert_eq!(decode_words(&long), long);
}

#[test]
fn read_shows_at_most_256_kib_of_text() {
    let mut raw = b"Subject: x\r\nContent-Type: text/html\r\n\r\n".to_vec();
    raw.extend(std::iter::repeat(0xFFu8).take(1_000_000));
    let (t, more) = text_cut(&raw, MAX_TEXT);
    assert_eq!(more, 1_000_000 - MAX_TEXT);
    assert_eq!(t.chars().count(), MAX_TEXT);
    let r = render(&raw, 80);
    assert!(r.len() < 3 * MAX_TEXT + 10_000, "{}", r.len());
    assert!(r.ends_with("[721 KB more of the text not shown; only the first 256 KiB is]\n"), "{}", &r[r.len() - 100..]);
    assert_eq!(text_cut(b"\nshort", MAX_TEXT), ("short".to_string(), 0));
}

#[test]
fn hidden_characters_are_masked() {
    assert_eq!(shown("a\u{202E}b\u{2066}c\u{FEFF}d\u{200D}e\x07f"), "a?b?c?d?e?f");
    assert_eq!(wrap("x\u{202E}y", 80), "x?y");
    assert_eq!(shown("café — ok"), "café — ok");
}

#[test]
fn file_name_is_safe() {
    assert_eq!(file_name("AIS_TUI.pdf", 1), "AIS_TUI.pdf");
    assert_eq!(file_name("../../vault/ais.conf", 2), "ais.conf");
    assert_eq!(file_name("C:\\x\\evil.exe", 1), "evil.exe");
    assert_eq!(file_name("a\u{1b}[2Jb\u{202E}.txt", 1), "a[2Jb.txt");
    assert_eq!(file_name("", 3), "attachment-3");
    assert_eq!(file_name("..", 1), "attachment-1");
    assert_eq!(file_name(".bashrc", 1), "attachment-1");
    assert_eq!(file_name("dir/", 4), "attachment-4");
    assert_eq!(file_name(&"x".repeat(300), 1).len(), 200);
}
