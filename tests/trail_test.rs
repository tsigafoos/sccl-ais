#[path = "../src/trail.rt"]
mod trail;

fn entry() -> trail::Entry {
    trail::Entry { time: 60, actor: "agent".into(), mission: "m".into(), disposition: "allow".into(),
        status: "0".into(), command: "ls".into() }
}

#[test]
fn append_refuses_a_symlink_in_place_of_the_trail() {
    let d = std::env::temp_dir().join(format!("ais-trail-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let target = d.join("target");
    std::fs::write(&target, "keep\n").unwrap();
    let link = d.join("papertrail.log");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(trail::append(link.to_str().unwrap(), &entry()).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep\n");
    // a plain file still takes the line
    let plain = d.join("plain.log");
    trail::append(plain.to_str().unwrap(), &entry()).unwrap();
    assert_eq!(trail::read(plain.to_str().unwrap()).len(), 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn append_refuses_a_fifo_without_blocking() {
    let d = std::env::temp_dir().join(format!("ais-trail-fifo-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let fifo = d.join("papertrail.log");
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    assert!(trail::append(fifo.to_str().unwrap(), &entry()).is_err()); // returns, does not hang
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_installed_trail_path() {
    assert_eq!(trail::PATH, "/vault/trail/papertrail.log");
}
