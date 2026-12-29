use crate::ffi;
use crate::fs;
use libc::{c_int, c_void};
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Part {
    pub size: u32, pub fstype: u8, pub idx: u8, pub pad: [u8; 2], pub offset: u64,
    pub fs_type: [u8; 16], pub fs_uuid: [u8; 40], pub fs_label: [u8; 64], pub fs_ver: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rec {
    pub have_label: u32, pub open_errno: i32, pub label_errno: i32,
    pub secsize: u32, pub sectors: u64, pub rpm: u32, pub nparts: u32,
    pub nsectors: u32, pub ntracks: u32, pub ncyl: u32,
    pub is_wedge: u32, pub wedge_off: u64, pub wedge_size: u64,
    pub parent: [u8; 16], pub wname: [u8; 128], pub ptype: [u8; 32],
    pub packname: [u8; 16], pub node: [u8; 128],
    pub fs_type: [u8; 16], pub fs_uuid: [u8; 40], pub fs_label: [u8; 64], pub fs_ver: [u8; 8],
    pub parts: [Part; 16],
}
impl Default for Rec { fn default() -> Self { unsafe { std::mem::zeroed() } } }
impl Default for Part { fn default() -> Self { unsafe { std::mem::zeroed() } } }

pub struct Outcome { pub rec: Option<Rec>, pub xml: Option<Vec<u8>>, pub timeout: bool, pub note: String }

fn copy_bytes<T>(dst: &mut [u8], src: &[T]) {
    let n = std::mem::size_of_val(src).min(dst.len() - 1);
    unsafe { std::ptr::copy_nonoverlapping(src.as_ptr() as *const u8, dst.as_mut_ptr(), n) };
}
fn put(dst: &mut [u8], s: &str) { copy_bytes(dst, s.as_bytes()); }

fn do_probe(kname: &str, want_xml: bool, spinup: bool) -> (Rec, Option<Vec<u8>>) {
    let mut r = Rec::default();
    let fd = match ffi::open_raw(kname) {
        Ok((fd, node)) => { copy_bytes(&mut r.node, node.as_bytes()); fd }
        Err(e) => { r.open_errno = e; return (r, None); }
    };
    #[cfg(have_wedgeinfo)]
    if let Some(w) = ffi::wedge(fd) {
        r.is_wedge = 1;
        r.wedge_off = w.dkw_offset as u64;
        r.wedge_size = w.dkw_size as u64;
        copy_bytes(&mut r.parent, ffi::raw_str(&w.dkw_parent).as_bytes());
        copy_bytes(&mut r.wname, &w.dkw_wname);
        copy_bytes(&mut r.ptype, &w.dkw_ptype);
    }
    if spinup { let mut b = [0u8; 512]; unsafe { libc::pread(fd, b.as_mut_ptr() as *mut c_void, 512, 0); } }
    let dl = match ffi::disklabel(fd) {
        Some(dl) => Some(dl),
        None => { r.label_errno = ffi::errno(); ffi::deflabel(fd) }
    };
    if let Some(dl) = dl {
        r.have_label = 1;
        r.secsize = if dl.d_secsize > 0 { dl.d_secsize } else { 512 };
        r.sectors = dl.d_secperunit as u64;
        r.rpm = dl.d_rpm as u32;
        r.nsectors = dl.d_nsectors;
        r.ntracks = dl.d_ntracks;
        r.ncyl = dl.d_ncylinders;
        copy_bytes(&mut r.packname, ffi::packname(&dl).as_bytes());
        let np = (dl.d_npartitions as usize).min(r.parts.len());
        r.nparts = np as u32;
        for i in 0..np {
            let p = &dl.d_partitions[i];
            let mut pr = Part {
                size: p.p_size, fstype: p.p_fstype, idx: i as u8, pad: [0; 2],
                offset: p.p_offset as u64, ..Default::default()
            };
            if p.p_size > 0 && p.p_fstype != 0 {
                let pf = fs::detect(fd, pr.offset * r.secsize as u64);
                put(&mut pr.fs_type, &pf.typ);
                put(&mut pr.fs_uuid, &pf.uuid);
                put(&mut pr.fs_label, &pf.label);
                put(&mut pr.fs_ver, &pf.ver);
            }
            r.parts[i] = pr;
        }
    }
    let f = fs::detect(fd, 0);
    put(&mut r.fs_type, &f.typ);
    put(&mut r.fs_uuid, &f.uuid);
    put(&mut r.fs_label, &f.label);
    put(&mut r.fs_ver, &f.ver);

    let xml = if want_xml { ffi::diskinfo_xml(fd) } else { None };
    unsafe { libc::close(fd) };
    (r, xml)
}

unsafe fn send(fd: c_int, mut b: &[u8]) {
    while !b.is_empty() {
        let n = libc::write(fd, b.as_ptr() as *const c_void, b.len());
        if n <= 0 { break; }
        b = &b[n as usize..];
    }
}

fn wait_read_or_timeout(fd: c_int, ms: i32) -> bool {
    unsafe {
        let kq = libc::kqueue();
        if kq < 0 { return false; }
        let mut evs: [libc::kevent; 2] = std::mem::zeroed();
        evs[0].ident = fd as _;
        evs[0].filter = libc::EVFILT_READ as _;
        evs[0].flags = libc::EV_ADD as _;
        evs[1].ident = 1;
        evs[1].filter = libc::EVFILT_TIMER as _;
        evs[1].flags = (libc::EV_ADD | libc::EV_ONESHOT) as _;
        evs[1].data = ms as _;
        let mut out: [libc::kevent; 2] = std::mem::zeroed();
        let n = libc::kevent(kq, evs.as_ptr(), 2, out.as_mut_ptr(), 2, std::ptr::null());
        libc::close(kq);
        let mut ready = false;
        for i in 0..n.max(0) as usize {
            if out[i].filter == libc::EVFILT_READ as _ { ready = true; }
        }
        ready
    }
}

pub fn probe(kname: &str, want_xml: bool, timeout_ms: i32, spinup: bool) -> Outcome {
    let dbg = ffi::dbg_on();
    let fail = |note: &str| Outcome { rec: None, xml: None, timeout: false, note: note.into() };
    let mut fds = [0 as c_int; 2];
    let mut pfd = [0 as c_int; 2];
    unsafe {
        if libc::pipe(fds.as_mut_ptr()) != 0 { return fail("pipe failed"); }
        if libc::pipe(pfd.as_mut_ptr()) != 0 {
            libc::close(fds[0]); libc::close(fds[1]);
            return fail("pipe failed");
        }
    }
    let (rd_fd, wr_fd) = (fds[0], fds[1]);
    let (pr_fd, pw_fd) = (pfd[0], pfd[1]);
    let pt0 = Instant::now();

    let mid = unsafe { libc::fork() };
    if mid < 0 {
        unsafe { libc::close(rd_fd); libc::close(wr_fd); libc::close(pr_fd); libc::close(pw_fd); }
        return fail("fork failed");
    }
    if mid == 0 {
        unsafe {
            libc::close(rd_fd);
            libc::close(pr_fd);
            libc::setsid();
            let g = libc::fork();
            let gb = g.to_ne_bytes();
            libc::write(pw_fd, gb.as_ptr() as *const c_void, 4);
            libc::close(pw_fd);
            if g != 0 { libc::close(wr_fd); libc::_exit(0); }
            let nul = std::ffi::CString::new("/dev/null").unwrap();
            let nfd = libc::open(nul.as_ptr(), libc::O_RDWR);
            if nfd >= 0 {
                libc::dup2(nfd, 0); libc::dup2(nfd, 1); libc::dup2(nfd, 2);
                if nfd > 2 { libc::close(nfd); }
            }
            libc::signal(libc::SIGALRM, libc::SIG_DFL);
            libc::alarm(30);
            let (rec, xml) = do_probe(kname, want_xml, spinup);
            let bytes = std::slice::from_raw_parts(&rec as *const Rec as *const u8, std::mem::size_of::<Rec>());
            send(wr_fd, bytes);
            let capped: Vec<u8> = xml.unwrap_or_default().into_iter().take(64 * 1024).collect();
            send(wr_fd, &(capped.len() as u32).to_ne_bytes());
            send(wr_fd, &capped);
            libc::close(wr_fd);
            libc::_exit(0);
        }
    }

    let worker: i32 = unsafe {
        libc::close(wr_fd);
        libc::close(pw_fd);
        let mut pf = libc::pollfd { fd: pr_fd, events: libc::POLLIN, revents: 0 };
        let mut gb = [0u8; 4];
        let mut w = -1i32;
        if libc::poll(&mut pf, 1, 2000) > 0
            && libc::read(pr_fd, gb.as_mut_ptr() as *mut c_void, 4) == 4
        { w = i32::from_ne_bytes(gb); }
        libc::close(pr_fd);
        libc::waitpid(mid, std::ptr::null_mut(), libc::WNOHANG);
        w
    };
    if dbg { eprintln!("  {kname}: phase fork+pid {:?}", pt0.elapsed()); }

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1) as u64);
    let mut buf: Vec<u8> = Vec::new();
    let mut timeout = false;
    let rsz = std::mem::size_of::<Rec>();
    loop {
        let left = deadline.saturating_duration_since(Instant::now()).as_millis() as i32;
        if left <= 0 { timeout = true; break; }
        if !wait_read_or_timeout(rd_fd, left) { timeout = true; break; }
        let mut tmp = [0u8; 8192];
        let n = unsafe { libc::read(rd_fd, tmp.as_mut_ptr() as *mut c_void, tmp.len()) };
        if n <= 0 { break; }
        buf.extend_from_slice(&tmp[..n as usize]);
        if buf.len() >= rsz + 4 {
            let xl = u32::from_ne_bytes(buf[rsz..rsz + 4].try_into().unwrap()) as usize;
            if buf.len() >= rsz + 4 + xl { break; }
        }
        if buf.len() > 512 * 1024 { break; }
    }
    if dbg { eprintln!("  {kname}: phase loop {:?}", pt0.elapsed()); }
    unsafe {
        libc::close(rd_fd);
        if timeout && worker > 0 { libc::kill(worker, libc::SIGKILL); }
    }
    if timeout {
        return Outcome { rec: None, xml: None, timeout: true, note: format!("probe timeout {}ms", timeout_ms) };
    }
    if buf.len() < rsz + 4 { return fail("short probe reply"); }
    let rec: Rec = unsafe { std::ptr::read_unaligned(buf.as_ptr() as *const Rec) };
    let xl = u32::from_ne_bytes(buf[rsz..rsz + 4].try_into().unwrap()) as usize;
    let xml = if xl > 0 && buf.len() >= rsz + 4 + xl { Some(buf[rsz + 4..rsz + 4 + xl].to_vec()) } else { None };
    Outcome { rec: Some(rec), xml, timeout: false, note: String::new() }
}
