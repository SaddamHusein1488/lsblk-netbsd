//! Мини-blkid: суперблоки читаем pread'ом внутри песочницы.
use libc::{c_int, c_void};

#[derive(Default, Clone)]
pub struct Fs { pub typ: String, pub uuid: String, pub label: String, pub ver: String }

unsafe fn rd(fd: c_int, off: u64, buf: &mut [u8]) -> bool {
    libc::pread(fd, buf.as_mut_ptr() as *mut c_void, buf.len(), off as libc::off_t) as usize == buf.len()
}
fn trim(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).trim().to_string()
}
fn le16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn le32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
fn uuid_str(b: &[u8]) -> String {
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    if h.len() != 32 || h.chars().all(|c| c == '0') { return String::new(); }
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

pub fn detect(fd: c_int, base: u64) -> Fs {
    let mut f = Fs::default();
    let mut sb = [0u8; 2048];
    unsafe {
        // ext2/3/4: magic EF53 по смещению 1024+56
        if rd(fd, base + 1024, &mut sb[..1024]) && le16(&sb, 56) == 0xef53 {
            let compat = le32(&sb, 0x5c);
            let incompat = le32(&sb, 0x60);
            let ro = le32(&sb, 0x64);
            f.typ = if incompat & 0x0240 != 0 || ro & 0xf8 != 0 { "ext4" }
                    else if compat & 0x4 != 0 { "ext3" } else { "ext2" }.into();
            f.uuid = uuid_str(&sb[0x68..0x78]);
            f.label = trim(&sb[0x78..0x88]);
            return f;
        }
        // FAT: BPB
        let mut bs = [0u8; 512];
        if rd(fd, base, &mut bs) && bs[510] == 0x55 && bs[511] == 0xaa {
            let bps = le16(&bs, 11);
            let spc = bs[13];
            if matches!(bps, 512 | 1024 | 2048 | 4096) && spc > 0 && spc.is_power_of_two() {
                let f32 = &bs[82..90] == b"FAT32   ";
                let f16 = &bs[54..62] == b"FAT16   ";
                let f12 = &bs[54..62] == b"FAT12   ";
                if f32 || f16 || f12 {
                    let (ido, labo, ver) = if f32 { (0x43usize, 0x47usize, "FAT32") }
                        else if f12 { (0x27, 0x2b, "FAT12") } else { (0x27, 0x2b, "FAT16") };
                    let id = le32(&bs, ido);
                    f.typ = "vfat".into();
                    f.ver = ver.into();
                    if id != 0 { f.uuid = format!("{:04X}-{:04X}", id >> 16, id & 0xffff); }
                    let l = trim(&bs[labo..labo + 11]);
                    if l != "NO NAME" { f.label = l; }
                    return f;
                }
            }
        }
        // ISO9660: PVD
        let mut pvd = [0u8; 2048];
        if rd(fd, base + 32768, &mut pvd) && pvd[0] == 1 && &pvd[1..6] == b"CD001" {
            f.typ = "iso9660".into();
            f.label = trim(&pvd[40..72]);
            let d = &pvd[813..829];
            if d.iter().all(|c| c.is_ascii_digit()) {
                let s = String::from_utf8_lossy(d);
                f.uuid = format!("{}-{}-{}-{}-{}-{}-{}",
                    &s[0..4], &s[4..6], &s[6..8], &s[8..10], &s[10..12], &s[12..14], &s[14..16]);
            }
            return f;
        }
        // NetBSD FFS: magic по смещению 1372 от суперблока (8192 = v1, 65536 = v2)
        for off in [8192u64, 65536u64] {
            if rd(fd, base + off, &mut sb) {
                let m = le32(&sb, 1372);
                if m == 0x0001_1954 || m == 0x1954_0119 || m == 0x1901_2038 {
                    f.typ = "ffs".into();
                    f.ver = if m == 0x1901_2038 { "2ea" } else if m == 0x1954_0119 { "2" } else { "1" }.into();
                    return f;
                }
            }
        }
    }
    f
}
