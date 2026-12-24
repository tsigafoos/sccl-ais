#[path = "../src/smtp.rt"]
mod smtp;
#[path = "../src/mime.rt"]
mod mime;
#[path = "../src/join.rt"]
mod join;
use smtp::*;

#[test]
fn replies_one_line_at_a_time() {
    let b = b"250-mail.example.com\r\n250-STARTTLS\r\n250 AUTH PLAIN LOGIN\r\n";
    assert_eq!(reply(b), Some((250, false, 22)));
    assert_eq!(reply(&b[22..]), Some((250, false, 14)));
    assert_eq!(reply(&b[36..]), Some((250, true, 22)));
    assert_eq!(reply(b"220 ready\n"), Some((220, true, 10)));
    assert_eq!(reply(b"220\r\n"), Some((220, true, 5)));
    assert_eq!(reply(b"220 rea"), None);
    assert_eq!(reply(b""), None);
    // A complete line that is not a reply: code 0.
    assert_eq!(reply(b"hello\r\n"), Some((0, true, 7)));
    assert_eq!(reply(b"2x0 no\r\n"), Some((0, true, 8)));
}

#[test]
fn dot_stuffing() {
    assert_eq!(stuff(b".\r\nok\r\n..x\r\n.end"), b"..\r\nok\r\n...x\r\n..end\r\n");
    assert_eq!(stuff(b"a\nb\n"), b"a\r\nb\r\n");
    assert_eq!(stuff(b"a\r\n.\r\n"), b"a\r\n..\r\n");
    assert_eq!(stuff(b""), b"");
}

#[test]
fn auth_plain_is_base64_of_nul_user_nul_pass() {
    assert_eq!(auth_plain("tim", "fake-pw"), "AHRpbQBmYWtlLXB3");
    assert_eq!(b64_encode(b"ab"), "YWI=");
    assert_eq!(b64_encode(b"a"), "YQ==");
    assert_eq!(b64_encode(b""), "");
}

#[test]
fn addresses() {
    assert!(address_ok("test@2gooddogs.com"));
    assert!(!address_ok("a b@c.d"));
    assert!(!address_ok("a@b\r\nRCPT TO:<x@y>"));
    assert!(!address_ok("<a@b.c>"));
    assert!(!address_ok("noat"));
    assert!(!address_ok("@b.c"));
    assert!(!address_ok("a@"));
    assert!(!address_ok("é@b.c"));
}

#[test]
fn message_is_plain_utf8_quoted_printable() {
    let m = message("test@2gooddogs.com", "tim@example.com", "Hello", "Café\n.\nline 2", "Thu, 24 Dec 2026 10:00:00 +0000", "<1.2@2gooddogs.com>");
    let s = String::from_utf8(m.clone()).unwrap();
    assert!(s.starts_with("From: test@2gooddogs.com\r\nTo: tim@example.com\r\nSubject: Hello\r\nDate: Thu, 24 Dec 2026 10:00:00 +0000\r\nMessage-ID: <1.2@2gooddogs.com>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n"), "{s}");
    assert!(s.ends_with("\r\n\r\nCaf=C3=A9\r\n.\r\nline 2\r\n"), "{s}");
    // The receiving side gets the same text back.
    assert_eq!(mime::text(&m), "Café\r\n.\r\nline 2\r\n");
}

#[test]
fn message_encodes_subjects_and_refuses_injection() {
    let m = message("a@b.c", "d@e.f", "Grüße aus Köln und noch ein sehr langer Betreff, der umgebrochen wird", "x", "D", "<i@b.c>");
    let s = String::from_utf8(m.clone()).unwrap();
    let subj = s.lines().skip_while(|l| !l.starts_with("Subject:")).take_while(|l| !l.starts_with("Date:")).collect::<Vec<_>>();
    assert!(subj.len() >= 2, "{subj:?}");
    assert!(subj.iter().all(|l| l.len() <= 78), "{subj:?}");
    let (hs, _) = mime::headers(&m);
    assert_eq!(mime::decode_words(mime::header(&hs, "subject").unwrap()), "Grüße aus Köln und noch ein sehr langer Betreff, der umgebrochen wird");
    assert!(message("a@b.c", "d@e.f\r\nBcc: x@y.z", "s", "x", "D", "<i@b.c>").is_empty());
    assert!(message("a@b.c", "d@e.f", "s\r\nBcc: x@y.z", "x", "D", "<i@b.c>").is_empty());
    assert!(message("a@b.c", "d@e.f", "s\nBcc: x@y.z", "x", "D", "<i@b.c>").is_empty());
    assert!(message("bad", "d@e.f", "s", "x", "D", "<i@b.c>").is_empty());
}

#[test]
fn long_lines_get_soft_breaks() {
    let body = "x".repeat(200) + " \nend";
    let m = message("a@b.c", "d@e.f", "s", &body, "D", "<i@b.c>");
    let s = String::from_utf8(m.clone()).unwrap();
    assert!(s.lines().all(|l| l.len() <= 76), "{s}");
    assert_eq!(mime::text(&m), "x".repeat(200) + " \r\nend\r\n");
}

#[test]
fn dates_are_rfc5322_utc() {
    assert_eq!(date(0), "Thu, 1 Jan 1970 00:00:00 +0000");
    assert_eq!(date(1_797_897_600), "Tue, 22 Dec 2026 00:00:00 +0000");
    assert_eq!(date(951_782_400), "Tue, 29 Feb 2000 00:00:00 +0000");
    assert_eq!(date(4_102_444_799), "Thu, 31 Dec 2099 23:59:59 +0000");
}

#[test]
fn long_ascii_subjects_are_folded() {
    let subject = "word ".repeat(60).trim_end().to_string();
    let m = message("a@b.c", "d@e.f", &subject, "x", "D", "<i@b.c>");
    let s = String::from_utf8(m.clone()).unwrap();
    let lines: Vec<&str> = s.lines().skip_while(|l| !l.starts_with("Subject:")).take_while(|l| !l.starts_with("Date:")).collect();
    assert!(lines.len() >= 4, "{lines:?}");
    assert!(lines.iter().all(|l| l.len() <= 78), "{lines:?}");
    let (hs, _) = mime::headers(&m);
    assert_eq!(mime::header(&hs, "subject").unwrap(), subject);
    // One word too long for a line of 998: sent as encoded words, still decodes to the same.
    let word = "x".repeat(1200);
    let m = message("a@b.c", "d@e.f", &word, "x", "D", "<i@b.c>");
    let s = String::from_utf8(m.clone()).unwrap();
    assert!(s.lines().all(|l| l.len() <= 78));
    let (hs, _) = mime::headers(&m);
    assert_eq!(mime::decode_words(mime::header(&hs, "subject").unwrap()), word);
}

#[test]
fn send_arguments() {
    let a = |s: &str| -> Vec<String> { s.split(' ').map(|w| w.to_string()).collect() };
    let run = |s: &str| { let w = a(s); let r: Vec<&str> = w.iter().map(|x| x.as_str()).collect(); send_args(&r) };
    assert_eq!(run("mail send x@y.z"), Ok(None));
    assert_eq!(run("mail send x@y.z --subject Hi there --body line one -- --not-a-flag --subject x"),
        Ok(Some(("Hi there".to_string(), "line one -- --not-a-flag --subject x".to_string()))));
    assert_eq!(run("mail send x@y.z --body only"), Ok(Some((String::new(), "only".to_string()))));
    assert!(run("mail send x@y.z --subject a --subject b --body c").is_err());
    assert!(run("mail send x@y.z --subject a --body c --body d").is_err());
    assert!(run("mail send x@y.z --subject a").is_err());
    assert!(run("mail send x@y.z --cc q --body c").is_err());
}

#[test]
fn folding_never_leaves_a_blank_continuation() {
    for subject in ["a".repeat(68) + "          b", "word ".repeat(40), "x".repeat(70) + "      ", "a  ".repeat(50)] {
        let m = message("a@b.c", "d@e.f", &subject, "x", "D", "<i@b.c>");
        let s = String::from_utf8(m.clone()).unwrap();
        let lines: Vec<&str> = s.lines().skip_while(|l| !l.starts_with("Subject:")).take_while(|l| !l.starts_with("Date:")).collect();
        assert!(lines.iter().skip(1).all(|l| !l.trim().is_empty()), "{subject:?}: {lines:?}");
        assert!(lines.iter().all(|l| l.len() <= 998));
        let (hs, _) = mime::headers(&m);
        assert_eq!(mime::header(&hs, "subject").unwrap(), subject.trim_end(), "{subject:?}");
    }
}
