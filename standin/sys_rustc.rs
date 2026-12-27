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
    fn rsh_if_info(n: *const u8, nl: usize, o: *mut u8, ol: usize) -> i32;
    fn rsh_if_up(n: *const u8, nl: usize, up: u32) -> i32;
    fn rsh_if_addr(n: *const u8, nl: usize, i: *const u8, il: usize, m: *const u8, ml: usize) -> i32;
    fn rsh_route_default(n: *const u8, nl: usize, g: *const u8, gl: usize) -> i32;
    fn rsh_udp_open(n: *const u8, nl: usize, port: u32) -> i32;
    fn rsh_udp_send(fd: i32, i: *const u8, il: usize, port: u32, d: *const u8, dl: usize) -> i32;
    fn rsh_udp_recv(fd: i32, b: *mut u8, bl: usize, f: *mut u8, fl: usize, ms: u32) -> i32;
    fn rsh_close(fd: i32);
    fn rsh_spawn(w: *const u8, wl: usize, l: *const u8, ll: usize) -> i32;
    fn rsh_capture(p: *const u8, pl: usize) -> i32;
    fn rsh_uncapture();
    fn rsh_stdin_null(on: u32) -> i32;
    fn rsh_child_fsize(bytes: u64);
    fn rsh_set_clock(t: *const u64, tl: usize) -> i32;
    fn rsh_tcp_listen(port: u32) -> i32;
    fn rsh_tcp_accept(fd: i32, f: *mut u8, fl: usize, ms: u32) -> i32;
    fn rsh_tcp_read(fd: i32, b: *mut u8, bl: usize, ms: u32) -> i32;
    fn rsh_tcp_write(fd: i32, d: *const u8, dl: usize) -> i32;
    fn rsh_tcp_connect(ip: *const u8, il: usize, port: u32, ms: u32) -> i32;
    fn rsh_getrandom(b: *mut u8, bl: usize) -> i32;
    fn rsh_rows() -> i32;
    fn rsh_mouse_read(fd: i32, b: *mut u8, bl: usize) -> i32;
    fn rsh_unix_listen(p: *const u8, pl: usize, mode: u32) -> i32;
    fn rsh_unix_accept(fd: i32, ms: u32, c: *mut u32, cl: usize) -> i32;
    fn rsh_unix_connect(p: *const u8, pl: usize) -> i32;
    fn rsh_msg_send(fd: i32, m: *const u8, ml: usize) -> i32;
    fn rsh_msg_recv(fd: i32, b: *mut u8, bl: usize, ms: u32) -> i32;
    fn rsh_wait_any(f: *const i32, n: usize, ms: u32) -> i32;
    fn rsh_peer_cred(fd: i32, c: *mut u32, cl: usize) -> i32;
    fn rsh_spawn_fd(w: *const u8, wl: usize, l: *const u8, ll: usize, fd: i32) -> i32;
    fn rsh_cloexec(fd: i32) -> i32;
}
pub fn run(w: &[u8], i: &[u8], o: &[u8], a: bool) -> i32 { unsafe { rsh_run(w.as_ptr(), w.len(), i.as_ptr(), i.len(), o.as_ptr(), o.len(), a as u32) } }
pub fn run_quiet(w: &[u8]) -> i32 { let o = b"/dev/null"; unsafe { rsh_run(w.as_ptr(), w.len(), b"".as_ptr(), 0, o.as_ptr(), o.len(), 2) } }
pub fn run_to(w: &[u8], o: &str) -> i32 { unsafe { rsh_run(w.as_ptr(), w.len(), b"".as_ptr(), 0, o.as_ptr(), o.len(), 2) } }
pub fn capture(p: &str) -> i32 { unsafe { rsh_capture(p.as_ptr(), p.len()) } }
pub fn uncapture() { unsafe { rsh_uncapture() } }
pub fn stdin_null(on: bool) -> i32 { unsafe { rsh_stdin_null(on as u32) } }
pub fn child_fsize(bytes: u64) { unsafe { rsh_child_fsize(bytes) } }
pub fn init() -> bool { unsafe { rsh_init() == 1 } }
pub fn reap() { unsafe { rsh_reap() } }
pub fn power_off(r: bool) -> ! { unsafe { rsh_poweroff(r as u32) } }
pub fn columns() -> usize { let n = unsafe { rsh_columns() }; if n > 0 { n as usize } else { 80 } }
pub fn disk(path: &str) -> Option<(u64, u64)> { let mut o = [0u64; 2]; if unsafe { rsh_disk(path.as_ptr(), path.len(), o.as_mut_ptr(), 2) } == 0 { Some((o[0], o[1])) } else { None } }
pub fn mount(s: &str, t: &str, f: &str) -> i32 { unsafe { rsh_mount(s.as_ptr(), s.len(), t.as_ptr(), t.len(), f.as_ptr(), f.len()) } }
pub fn echo(on: bool) { let _ = unsafe { rsh_echo(on as u32) }; }
pub fn raw(on: bool) -> bool { unsafe { rsh_raw(on as u32) == 0 } }
pub fn raw_flushed() -> bool { unsafe { rsh_raw(2) == 0 } }
pub fn umount(t: &str) -> i32 { unsafe { rsh_umount(t.as_ptr(), t.len()) } }
pub fn reread_partitions(d: &str) -> i32 { unsafe { rsh_rereadpt(d.as_ptr(), d.len()) } }
pub fn set_hostname(n: &str) -> i32 { unsafe { rsh_sethostname(n.as_ptr(), n.len()) } }
pub struct IfInfo { pub up: bool, pub mac: [u8; 6], pub ip: [u8; 4], pub mask: [u8; 4] }
pub fn if_info(name: &str) -> Option<IfInfo> {
    let mut o = [0u8; 18];
    if unsafe { rsh_if_info(name.as_ptr(), name.len(), o.as_mut_ptr(), o.len()) } != 0 { return None; }
    let flags = o[0] as u16 | (o[1] as u16) << 8;
    Some(IfInfo { up: flags & 1 != 0, mac: [o[2], o[3], o[4], o[5], o[6], o[7]], ip: [o[8], o[9], o[10], o[11]], mask: [o[12], o[13], o[14], o[15]] })
}
pub fn if_up(name: &str, up: bool) -> i32 { unsafe { rsh_if_up(name.as_ptr(), name.len(), up as u32) } }
pub fn if_addr(name: &str, ip: [u8; 4], mask: [u8; 4]) -> i32 { unsafe { rsh_if_addr(name.as_ptr(), name.len(), ip.as_ptr(), 4, mask.as_ptr(), 4) } }
pub fn route_default(name: &str, gw: [u8; 4]) -> i32 { unsafe { rsh_route_default(name.as_ptr(), name.len(), gw.as_ptr(), 4) } }
pub fn udp_open(name: &str, port: u16) -> i32 { unsafe { rsh_udp_open(name.as_ptr(), name.len(), port as u32) } }
pub fn udp_send(fd: i32, ip: [u8; 4], port: u16, data: &[u8]) -> i32 { unsafe { rsh_udp_send(fd, ip.as_ptr(), 4, port as u32, data.as_ptr(), data.len()) } }
pub fn udp_recv(fd: i32, ms: u32) -> Option<(Vec<u8>, [u8; 4])> {
    let mut buf = vec![0u8; 1500]; let mut from = [0u8; 4];
    let n = unsafe { rsh_udp_recv(fd, buf.as_mut_ptr(), buf.len(), from.as_mut_ptr(), 4, ms) };
    if n <= 0 { return None; } buf.truncate(n as usize); Some((buf, from))
}
pub fn close(fd: i32) { unsafe { rsh_close(fd) } }
pub fn spawn(w: &[u8], log: &str) -> i32 { unsafe { rsh_spawn(w.as_ptr(), w.len(), log.as_ptr(), log.len()) } }
pub fn set_clock(secs: u64, nanos: u32) -> i32 { let t = [secs, nanos as u64]; unsafe { rsh_set_clock(t.as_ptr(), 2) } }
pub fn tcp_listen(port: u16) -> i32 { unsafe { rsh_tcp_listen(port as u32) } }
pub fn tcp_accept(fd: i32, ms: u32) -> Option<(i32, [u8; 4])> { let mut f = [0u8; 4]; let c = unsafe { rsh_tcp_accept(fd, f.as_mut_ptr(), 4, ms) }; if c > 0 { Some((c, f)) } else { None } }
pub fn tcp_read(fd: i32, ms: u32) -> Vec<u8> { let mut b = vec![0u8; 4096]; let n = unsafe { rsh_tcp_read(fd, b.as_mut_ptr(), b.len(), ms) }; b.truncate(if n > 0 { n as usize } else { 0 }); b }
pub fn tcp_write(fd: i32, d: &[u8]) -> i32 { unsafe { rsh_tcp_write(fd, d.as_ptr(), d.len()) } }
pub fn random(n: usize) -> Option<Vec<u8>> { let mut b = vec![0u8; n]; if unsafe { rsh_getrandom(b.as_mut_ptr(), b.len()) } == 0 { Some(b) } else { None } }
pub fn tcp_connect(ip: [u8; 4], port: u16, ms: u32) -> i32 { unsafe { rsh_tcp_connect(ip.as_ptr(), 4, port as u32, ms) } }
pub fn tcp_recv(fd: i32, ms: u32) -> Result<Vec<u8>, i32> { let mut b = vec![0u8; 16384]; let n = unsafe { rsh_tcp_read(fd, b.as_mut_ptr(), b.len(), ms) }; if n < 0 { return Err(n); } b.truncate(n as usize); Ok(b) }
pub fn rows() -> usize { let n = unsafe { rsh_rows() }; if n > 0 { n as usize } else { 25 } }
// The stand-in has no mouse (no TIOCLINUX under X) and leaves the console keymap alone: these are no-ops.
pub const SEL_CHAR: u32 = 0;
pub const SEL_POINTER: u32 = 3;
pub fn mouse_open(_skip: u32, _room: usize) -> Vec<(i32, u32)> { Vec::new() }
pub fn mouse_absrange(_fd: i32, _axis: u16) -> Option<(i32, i32)> { None }
pub fn wait2(_fd: i32, _mice: &[i32], _ms: u32) -> i32 { 1 } // stdin is always the one to read
pub fn read_fd(fd: i32, max: usize) -> Result<Vec<u8>, i32> { let mut b = vec![0u8; max]; let n = unsafe { rsh_mouse_read(fd, b.as_mut_ptr(), b.len()) }; if n < 0 { return Err(n); } b.truncate(n as usize); Ok(b) }
pub fn console_sel(_xs: u16, _ys: u16, _xe: u16, _ye: u16, _mode: u32) -> i32 { -1 }
pub fn console_paste() -> i32 { -1 }
pub fn console_keys() -> bool { false }

/// Ends a console paste (none in the stand-in).
pub fn paste_end() {}
pub fn listen_fd() -> Option<i32> {
    let pid = std::env::var("LISTEN_PID").ok()?.parse::<u32>().ok()?;
    let n = std::env::var("LISTEN_FDS").ok()?.parse::<u32>().ok()?;
    if pid != std::process::id() || n < 1 || unsafe { rsh_cloexec(3) } < 0 { return None; }
    Some(3)
}
pub fn unix_listen(p: &str, mode: u32) -> i32 { unsafe { rsh_unix_listen(p.as_ptr(), p.len(), mode) } }
pub fn unix_accept(fd: i32, ms: u32) -> Option<(i32, u32, i32)> { let mut c = [0u32; 2]; let a = unsafe { rsh_unix_accept(fd, ms, c.as_mut_ptr(), 2) }; if a < 0 { None } else { Some((a, c[0], c[1] as i32)) } }
pub fn unix_connect(p: &str) -> i32 { unsafe { rsh_unix_connect(p.as_ptr(), p.len()) } }
pub fn msg_send(fd: i32, m: &[u8]) -> i32 { unsafe { rsh_msg_send(fd, m.as_ptr(), m.len()) } }
pub fn msg_recv(fd: i32, max: usize, ms: u32) -> Result<Vec<u8>, i32> { let mut b = vec![0u8; max]; let n = unsafe { rsh_msg_recv(fd, b.as_mut_ptr(), b.len(), ms) }; if n < 0 { return Err(n); } b.truncate(n as usize); Ok(b) }
pub fn wait_any(f: &[i32], ms: u32) -> i32 { unsafe { rsh_wait_any(f.as_ptr(), f.len(), ms) } }
pub fn peer_cred(fd: i32) -> Option<(u32, i32)> { let mut c = [0u32; 2]; if unsafe { rsh_peer_cred(fd, c.as_mut_ptr(), 2) } < 0 { None } else { Some((c[0], c[1] as i32)) } }
pub fn spawn_fd(w: &[u8], log: &str, fd: i32) -> i32 { unsafe { rsh_spawn_fd(w.as_ptr(), w.len(), log.as_ptr(), log.len(), fd) } }
