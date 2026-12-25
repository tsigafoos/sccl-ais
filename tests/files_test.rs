#[path = "../src/files.rt"] mod files;

use std::ffi::CString;
use std::os::raw::{c_char, c_int};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn mkfifo(path: *const c_char, mode: u32) -> c_int;
    fn posix_openpt(flags: c_int) -> c_int;
    fn grantpt(fd: c_int) -> c_int;
    fn unlockpt(fd: c_int) -> c_int;
    fn ptsname(fd: c_int) -> *const c_char;
}

fn scratch(name: &str) -> String {
    let d = format!("{}/files-{}-{name}", std::env::temp_dir().display(), std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_lock_waits_then_gives_up_and_ends_with_its_holder() {
    let p = format!("{}/x", scratch("lock"));
    let held = files::lock(&p).unwrap();
    let t = Instant::now();
    assert!(files::lock_for(&p, 100).err().unwrap().contains("another shell is using it"));
    assert!(t.elapsed() >= Duration::from_millis(100) && t.elapsed() < Duration::from_secs(2));
    drop(held);
    assert!(files::lock_for(&p, 0).is_ok());
}

/// A FIFO or a terminal nobody writes to would hang a plain open or read.
#[test]
fn only_regular_files_are_read() {
    let d = scratch("regular");
    let fifo = format!("{d}/fifo");
    let c = CString::new(fifo.as_str()).unwrap();
    assert_eq!(unsafe { mkfifo(c.as_ptr(), 0o600) }, 0);
    let (pty, _master) = unsafe {
        let m = posix_openpt(0o2 | 0o400);
        assert!(m >= 0 && grantpt(m) == 0 && unlockpt(m) == 0);
        (std::ffi::CStr::from_ptr(ptsname(m)).to_str().unwrap().to_string(), m)
    };
    assert!(pty.starts_with("/dev/pts/"));
    let link = format!("{d}/link");
    std::os::unix::fs::symlink(&pty, &link).unwrap();
    let mut odd = vec![fifo.as_str(), pty.as_str(), link.as_str(), "/dev/tty", "/dev/zero", d.as_str()];
    if std::path::Path::new("/dev/tty2").exists() { odd.push("/dev/tty2"); }
    for p in odd {
        assert!(files::open_regular(p, "it").err().unwrap() == "it: not a regular file", "{p}");
        assert!(files::copy(p, &format!("{d}/out")).is_err(), "{p}");
    }
    assert!(!std::path::Path::new(&format!("{d}/out")).exists());

    for p in ["/proc/uptime", "/sys/kernel/mm/transparent_hugepage/enabled"] {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut files::open_regular(p, p).unwrap(), &mut s).unwrap();
        assert!(!s.is_empty(), "{p}");
    }
    std::fs::write(format!("{d}/a"), "text").unwrap();
    std::os::unix::fs::symlink(format!("{d}/a"), format!("{d}/b")).unwrap();
    files::copy(&format!("{d}/b"), &format!("{d}/c")).unwrap();
    assert_eq!(std::fs::read_to_string(format!("{d}/c")).unwrap(), "text");
}
