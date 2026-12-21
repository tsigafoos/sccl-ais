// rustc stand-in for sys.rt: same C, slices passed as (ptr, len) by hand.
unsafe extern "C" {
    fn rsh_run(w: *const u8, wl: usize, i: *const u8, il: usize, o: *const u8, ol: usize, a: u32) -> i32;
    fn rsh_init() -> i32;
    fn rsh_reap();
    fn rsh_columns() -> i32;
    fn rsh_disk(p: *const u8, pl: usize, o: *mut u64, ol: usize) -> i32;
    fn rsh_poweroff(r: u32) -> !;
    fn rsh_mount(s: *const u8, sl: usize, t: *const u8, tl: usize, f: *const u8, fl: usize) -> i32;
    fn rsh_echo(on: u32) -> i32;
    fn rsh_raw(on: u32) -> i32;
    fn rsh_umount(t: *const u8, tl: usize) -> i32;
    fn rsh_rereadpt(d: *const u8, dl: usize) -> i32;
    fn rsh_sethostname(n: *const u8, nl: usize) -> i32;
}
pub fn run(w: &[u8], i: &[u8], o: &[u8], a: bool) -> i32 { unsafe { rsh_run(w.as_ptr(), w.len(), i.as_ptr(), i.len(), o.as_ptr(), o.len(), a as u32) } }
pub fn run_quiet(w: &[u8]) -> i32 { let o = b"/dev/null"; unsafe { rsh_run(w.as_ptr(), w.len(), b"".as_ptr(), 0, o.as_ptr(), o.len(), 2) } }
pub fn init() -> bool { unsafe { rsh_init() == 1 } }
pub fn reap() { unsafe { rsh_reap() } }
pub fn power_off(r: bool) -> ! { unsafe { rsh_poweroff(r as u32) } }
pub fn columns() -> usize { let n = unsafe { rsh_columns() }; if n > 0 { n as usize } else { 80 } }
pub fn disk(path: &str) -> Option<(u64, u64)> { let mut o = [0u64; 2]; if unsafe { rsh_disk(path.as_ptr(), path.len(), o.as_mut_ptr(), 2) } == 0 { Some((o[0], o[1])) } else { None } }
pub fn mount(s: &str, t: &str, f: &str) -> i32 { unsafe { rsh_mount(s.as_ptr(), s.len(), t.as_ptr(), t.len(), f.as_ptr(), f.len()) } }
pub fn echo(on: bool) { let _ = unsafe { rsh_echo(on as u32) }; }
pub fn raw(on: bool) -> bool { unsafe { rsh_raw(on as u32) == 0 } }
pub fn umount(t: &str) -> i32 { unsafe { rsh_umount(t.as_ptr(), t.len()) } }
pub fn reread_partitions(d: &str) -> i32 { unsafe { rsh_rereadpt(d.as_ptr(), d.len()) } }
pub fn set_hostname(n: &str) -> i32 { unsafe { rsh_sethostname(n.as_ptr(), n.len()) } }
