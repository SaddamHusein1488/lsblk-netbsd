//! Тонкие обёртки над NetBSD API. Всё, что трогает медиа, зовётся только из probe.rs.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code)]

pub mod raw {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}
pub mod k {
    include!(concat!(env!("OUT_DIR"), "/consts.rs"));
}
include!(concat!(env!("OUT_DIR"), "/checks.rs"));

use libc::{c_char, c_int, c_uint, c_ulong, c_void, size_t};
use std::collections::HashMap;
use std::ffi::CString;
use std::os::unix::fs::{FileTypeExt, MetadataExt};

extern "C" {
    fn sysctl(name: *const c_int, namelen: c_uint, oldp: *mut c_void,
              oldlenp: *mut size_t, newp: *const c_void, newlen: size_t) -> c_int;
    fn ioctl(fd: c_int, req: c_ulong, ...) -> c_int;
    // NetBSD >= 10: swapctl(int cmd, void *arg, int count), объявлен в <unistd.h>.
    fn swapctl(cmd: c_int, arg: *mut c_void, count: c_int) -> c_int;
}

// ---- номера ioctl: истина из C-заголовков, формула _IOC только fallback ----
const IOC_OUT: u64 = 0x4000_0000;
const IOCPARM_MASK: u64 = 0x1fff;
const fn ioc(dir: u64, g: u8, n: u8, len: usize) -> u64 {
    dir | (((len as u64) & IOCPARM_MASK) << 16) | ((g as u64) << 8) | (n as u64)
}
pub const fn iocparm_len(cmd: u64) -> usize { ((cmd >> 16) & IOCPARM_MASK) as usize }

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlistRef { pub pref_plist: *mut c_void, pub pref_len: usize }

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DevListArgs {
    pub l_devname: [c_char; 16],
    pub l_childname: *mut [c_char; 16],
    pub l_children: usize,
}

macro_rules! def_ioctl {
    ($name:ident, $cflag:ident, $num:expr, $len:expr) => {
        #[cfg($cflag)]
        pub const $name: u64 = k::$name;
        #[cfg(not($cflag))]
        pub const $name: u64 = ioc(IOC_OUT, b'd', $num, $len);
    };
}
def_ioctl!(DIOCGDINFO,     c_diocgdinfo, 101, core::mem::size_of::<raw::disklabel>());
def_ioctl!(DIOCGDEFLABEL,  c_deflabel,   114, core::mem::size_of::<raw::disklabel>());
def_ioctl!(DIOCGDISKINFO,  c_diskinfo,   127, core::mem::size_of::<PlistRef>());
#[cfg(have_wedgeinfo)]
def_ioctl!(DIOCGWEDGEINFO, c_wedgeinfo,  122, core::mem::size_of::<raw::dkwedge_info>());

#[repr(C, align(8))]
struct OutBuf<T: Copy> { val: T, pad: [u8; 512] }
impl<T: Copy> OutBuf<T> {
    fn new() -> Self { OutBuf { val: unsafe { std::mem::zeroed() }, pad: [0; 512] } }
}

pub fn dbg_on() -> bool { std::env::var_os("NLSBLK_DEBUG").is_some() }
pub fn errno() -> i32 { std::io::Error::last_os_error().raw_os_error().unwrap_or(0) }

pub fn buf_str(a: &[u8]) -> String {
    let end = a.iter().position(|&c| c == 0).unwrap_or(a.len());
    String::from_utf8_lossy(&a[..end]).trim().to_string()
}
pub fn raw_str<T>(a: &[T]) -> String {
    unsafe { buf_str(std::slice::from_raw_parts(a.as_ptr() as *const u8, std::mem::size_of_val(a))) }
}
/// d_packname — макрос поверх union d_un; читаем первые 16 байт union.
pub fn packname(dl: &raw::disklabel) -> String {
    unsafe {
        let p = &dl.d_un as *const _ as *const u8;
        let n = std::mem::size_of_val(&dl.d_un).min(16);
        buf_str(std::slice::from_raw_parts(p, n))
    }
}

pub fn debug_abi() {
    eprintln!("debug: disklabel sizeof={} iocparm={} DIOCGDINFO={:#x} DIOCGDEFLABEL={:#x}",
        core::mem::size_of::<raw::disklabel>(), iocparm_len(DIOCGDINFO), DIOCGDINFO, DIOCGDEFLABEL);
    eprintln!("debug: plistref sizeof={} DIOCGDISKINFO={:#x}",
        core::mem::size_of::<PlistRef>(), DIOCGDISKINFO);
    #[cfg(have_wedgeinfo)]
    eprintln!("debug: dkwedge_info sizeof={} iocparm={} DIOCGWEDGEINFO={:#x}",
        core::mem::size_of::<raw::dkwedge_info>(), iocparm_len(DIOCGWEDGEINFO), DIOCGWEDGEINFO);
    #[cfg(have_drvctl)]
    eprintln!("debug: DRVLISTDEV={:#x} devlistargs sizeof={}", k::DRVLISTDEV,
        core::mem::size_of::<DevListArgs>());
}

// ---------- перечисление: без open() ----------

pub fn disknames() -> Vec<String> {
    let mib = [raw::CTL_HW as c_int, raw::HW_DISKNAMES as c_int];
    unsafe {
        let mut len: size_t = 0;
        if sysctl(mib.as_ptr(), 2, std::ptr::null_mut(), &mut len, std::ptr::null(), 0) != 0 || len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; len + 1];
        if sysctl(mib.as_ptr(), 2, buf.as_mut_ptr() as *mut c_void, &mut len, std::ptr::null(), 0) != 0 {
            return Vec::new();
        }
        buf.truncate(len);
        String::from_utf8_lossy(&buf)
            .split(|c: char| c.is_whitespace() || c == char::from(0))
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect()
    }
}

pub fn major(dev: u64) -> u32 { ((dev as u32) >> 8) & 0xfff }
pub fn minor(dev: u64) -> u32 { ((dev as u32) & 0xff) | (((dev as u32) >> 12) & 0xfff00) }

pub struct NodeInfo { pub path: String, pub rdev: u64, pub mode: u32, pub uid: u32, pub gid: u32 }

/// Ищем узел только через stat() — драйвер не трогается (важно для fd0).
pub fn resolve_node(kname: &str) -> Option<NodeInfo> {
    let mut cands = vec![format!("/dev/{kname}")];
    for l in ['c', 'd', 'a'] { cands.push(format!("/dev/{kname}{l}")); }
    for l in ['c', 'd', 'a'] { cands.push(format!("/dev/r{kname}{l}")); }
    cands.push(format!("/dev/r{kname}"));
    for p in cands {
        if let Ok(md) = std::fs::metadata(&p) {
            let ft = md.file_type();
            if ft.is_block_device() || ft.is_char_device() {
                return Some(NodeInfo { path: p, rdev: md.rdev(), mode: md.mode(), uid: md.uid(), gid: md.gid() });
            }
        }
    }
    None
}

pub fn user_name(uid: u32) -> String {
    unsafe {
        let p = libc::getpwuid(uid);
        if p.is_null() { uid.to_string() } else { std::ffi::CStr::from_ptr((*p).pw_name).to_string_lossy().into_owned() }
    }
}
pub fn group_name(gid: u32) -> String {
    unsafe {
        let g = libc::getgrgid(gid);
        if g.is_null() { gid.to_string() } else { std::ffi::CStr::from_ptr((*g).gr_name).to_string_lossy().into_owned() }
    }
}

// ---------- монтирования / swap ----------

pub struct Mnt { pub from: String, pub on: String, pub fstype: String, pub ro: bool,
                pub total: Option<u64>, pub avail: Option<u64> }

pub fn mounts() -> Vec<Mnt> {
    let mut p: *mut raw::statvfs = std::ptr::null_mut();
    let n = unsafe { k::nb_getmntinfo(&mut p, raw::MNT_NOWAIT as c_int) };
    if n <= 0 || p.is_null() { return Vec::new(); }
    unsafe {
        std::slice::from_raw_parts(p, n as usize).iter().map(|v| {
            let fr = if v.f_frsize > 0 { v.f_frsize as u64 } else { v.f_bsize as u64 };
            Mnt {
                from: raw_str(&v.f_mntfromname),
                on: raw_str(&v.f_mntonname),
                fstype: raw_str(&v.f_fstypename),
                ro: (v.f_flag & (raw::MNT_RDONLY as u64)) != 0,
                total: if v.f_blocks > 0 { Some(v.f_blocks as u64 * fr) } else { None },
                avail: Some(v.f_bavail as u64 * fr),
            }
        }).collect()
    }
}

pub fn swap_paths() -> Vec<String> {
    unsafe {
        let n = swapctl(raw::SWAP_NSWAP as c_int, std::ptr::null_mut(), 0);
        if dbg_on() { eprintln!("debug: SWAP_NSWAP={n}"); }
        if n <= 0 || n > 4096 { return Vec::new(); }
        let mut v: Vec<raw::swapent> = vec![std::mem::zeroed(); n as usize];
        let rc = swapctl(raw::SWAP_STATS as c_int, v.as_mut_ptr() as *mut c_void, n);
        if rc < 0 {
            if dbg_on() { eprintln!("debug: SWAP_STATS errno {}", errno()); }
            return Vec::new();
        }
        v.iter().map(|e| raw_str(&e.se_path)).filter(|s| !s.is_empty()).collect()
    }
}

// ---------- ниже: только из песочницы ----------

/// Перебор ВСЕХ узлов: raw (bare, d, c, a, b, e..p), затем блочные.
/// DIOCGDINFO с любого раздела даёт метку всего диска; занятый whole-disk узел не мешает.
pub fn open_raw(kname: &str) -> Result<(c_int, String), i32> {
    let letters = ["", "d", "c", "a", "b", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p"];
    let mut cands: Vec<String> = Vec::new();
    for l in letters { cands.push(format!("/dev/r{kname}{l}")); }
    for l in letters { cands.push(format!("/dev/{kname}{l}")); }
    let exist: Vec<String> = cands.into_iter().filter(|p| std::fs::metadata(p).is_ok()).collect();
    // флоппи: максимум одна попытка открытия — каждая может крутить мотор
    let tries: Vec<String> = if kname.starts_with("fd") { exist.into_iter().take(1).collect() } else { exist };
    let mut best = libc::ENOENT;
    for p in tries {
        let c = match CString::new(p.as_str()) { Ok(c) => c, Err(_) => continue };
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK) };
        if fd >= 0 {
            if dbg_on() { eprintln!("  {kname}: открыт {p}"); }
            return Ok((fd, p));
        }
        let e = errno();
        if dbg_on() { eprintln!("  {kname}: {p} -> errno {e}"); }
        if best == libc::ENOENT || e == libc::EBUSY || e == libc::ENODEV || e == libc::ENXIO { best = e; }
        if e == libc::ENODEV || e == libc::ENXIO { break; }
    }
    Err(best)
}

pub fn disklabel(fd: c_int) -> Option<raw::disklabel> {
    unsafe {
        let mut b = OutBuf::<raw::disklabel>::new();
        if ioctl(fd, DIOCGDINFO as c_ulong, &mut b as *mut _) == 0 { Some(b.val) } else { None }
    }
}
pub fn deflabel(fd: c_int) -> Option<raw::disklabel> {
    unsafe {
        let mut b = OutBuf::<raw::disklabel>::new();
        if ioctl(fd, DIOCGDEFLABEL as c_ulong, &mut b as *mut _) == 0 { Some(b.val) } else { None }
    }
}
#[cfg(have_wedgeinfo)]
pub fn wedge(fd: c_int) -> Option<raw::dkwedge_info> {
    unsafe {
        let mut b = OutBuf::<raw::dkwedge_info>::new();
        if ioctl(fd, DIOCGWEDGEINFO as c_ulong, &mut b as *mut _) == 0 { Some(b.val) } else { None }
    }
}
pub fn diskinfo_xml(fd: c_int) -> Option<Vec<u8>> {
    unsafe {
        let mut pr = PlistRef { pref_plist: std::ptr::null_mut(), pref_len: 0 };
        if ioctl(fd, DIOCGDISKINFO as c_ulong, &mut pr as *mut _) != 0 { return None; }
        if pr.pref_plist.is_null() || pr.pref_len == 0 || pr.pref_len > 1 << 20 { return None; }
        Some(std::slice::from_raw_parts(pr.pref_plist as *const u8, pr.pref_len).to_vec())
    }
}

// ---------- дерево устройств через DRVLISTDEV ----------

#[cfg(have_drvctl)]
fn drv_children(fd: c_int, parent: &str) -> Option<Vec<String>> {
    unsafe {
        let mut a = DevListArgs { l_devname: [0; 16], l_childname: std::ptr::null_mut(), l_children: 0 };
        let b = parent.as_bytes();
        for i in 0..b.len().min(15) { a.l_devname[i] = b[i] as c_char; }
        if ioctl(fd, k::DRVLISTDEV as c_ulong, &mut a as *mut _) != 0 {
            if dbg_on() { eprintln!("  DRVLISTDEV({parent}) count: errno {}", errno()); }
            return None;
        }
        let cnt = a.l_children;
        if cnt == 0 { return Some(Vec::new()); }
        if cnt > 4096 { return None; }
        let mut buf: Vec<[c_char; 16]> = vec![[0; 16]; cnt];
        a.l_childname = buf.as_mut_ptr();
        if ioctl(fd, k::DRVLISTDEV as c_ulong, &mut a as *mut _) != 0 {
            if dbg_on() { eprintln!("  DRVLISTDEV({parent}) fill: errno {}", errno()); }
            return None;
        }
        let got = a.l_children.min(cnt);
        Some(buf[..got].iter().map(|s| raw_str(s)).filter(|s| !s.is_empty()).collect())
    }
}

pub fn devtree() -> HashMap<String, (String, String)> {
    #[allow(unused_mut)]
    let mut out = HashMap::new();
    #[cfg(have_drvctl)]
    {
        let path = CString::new("/dev/drvctl").unwrap();
        let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDONLY) };
        if fd < 0 {
            if dbg_on() { eprintln!("debug: open /dev/drvctl: errno {}", errno()); }
            return out;
        }
        let mut stack: Vec<(String, usize)> = vec![(String::new(), 0)];
        let mut budget = 8192usize;
        while let Some((parent, depth)) = stack.pop() {
            if depth > 24 || budget == 0 { continue; }
            let kids = match drv_children(fd, &parent) { Some(k) => k, None => continue };
            for c in kids {
                if c == parent || out.contains_key(&c) { continue; }
                budget -= 1;
                out.insert(c.clone(), (parent.clone(), String::new()));
                stack.push((c, depth + 1));
                if budget == 0 { break; }
            }
        }
        unsafe { libc::close(fd) };
        if dbg_on() { eprintln!("debug: drvctl tree = {} devices", out.len()); }
    }
    out
}
