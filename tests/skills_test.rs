#[path = "../src/skills.rt"] mod skills;

#[test]
fn standard_issue_is_well_formed() {
    assert_eq!(skills::STANDARD.len(), 28);
    let mut names: Vec<&str> = skills::STANDARD.iter().map(|s| s.0).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 28);
    for (n, d, b) in skills::STANDARD {
        let text = skills::skill_md(n, d, b);
        assert_eq!(skills::check(&text, n).unwrap(), (n.to_string(), d.to_string()));
        assert!(b.contains("Report:"), "{n} has no Report line");
    }
}

#[test]
fn front_matter_and_fallbacks() {
    assert_eq!(skills::front_matter("---\nname: \"x-y\"\ndescription: Does X.\n---\nbody"), (Some("x-y".into()), "Does X.".into()));
    assert_eq!(skills::front_matter("\n# Old style skill\nmore"), (None, "Old style skill".into()));
    assert_eq!(skills::check("# Fetch weather\n", "Weather Tool").unwrap().0, "weather-tool");
    assert!(skills::check("---\nname: Bad Name\ndescription: d\n---\n", "x").is_err());
    assert!(skills::check("---\nname: ok\n---\n", "x").is_err());
}

#[test]
fn install_file_rules() {
    let ok = vec![("SKILL.md".to_string(), 100), ("examples/a.txt".to_string(), 10)];
    assert!(skills::check_files(&ok).is_ok());
    assert!(skills::check_files(&[("notes.md".to_string(), 1)]).is_err());
    assert!(skills::check_files(&[("SKILL.md".to_string(), 1), ("../x".to_string(), 1)]).is_err());
    assert!(skills::check_files(&[("SKILL.md".to_string(), 2 * 1024 * 1024)]).is_err());
    assert!(skills::check_files(&[("SKILL.md".to_string(), 1), ("a/b/c".to_string(), 1)]).is_err());
}

#[test]
fn briefing_lines() {
    assert_eq!(skills::briefing(&[("a".into(), "Does A.".into())]), "- a: Does A.\n");
    assert_eq!(skills::briefing(&[]), "(none yet)\n");
}
