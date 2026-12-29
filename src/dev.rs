use crate::cli::Opts;
use crate::ffi;
use crate::plist::P;
use crate::probe;
use std::collections::{HashMap, HashSet};

#[cfg(have_rawpart)]
const RAW_PART_IDX: usize = ffi::raw::RAW_PART as usize;
#[cfg(not(have_rawpart))]
const RAW_PART_IDX: usize = 2;

/// Драйверы sd/cd отдают это вместо размера, когда READ CAPACITY не удался.
const SIZE_UNKNOWN: [u64; 2] = [0x1fff_ffff, 0xffff_ffff];

#[derive(Default, Clone)]
pub struct Dev {
    pub kname: String, pub path: String, pub maj: u32, pub min: u32,
    pub size: Option<u64>, pub sectors: Option<u64>, pub start: Option<u64>,
    pub rm: bool, pub ro: bool, pub hotplug: bool, pub rota: Option<bool>,
    pub typ: String, pub tran: String, pub pkname: String,
    pub fstype: String, pub label: String, pub uuid: String, pub fsver: String, pub partlabel: String, pub parttype: String,
    pub partn: Option<u32>, pub log_sec: Option<u32>, pub phy_sec: Option<u32>,
    pub min_io: Option<u32>, pub opt_io: Option<u32>, pub align: Option<u64>,
    pub rpm: Option<u32>, pub geom: String,
    pub model: String, pub serial: String, pub vendor: String, pub rev: String,
    pub owner: String, pub group: String, pub mode: String, pub state: String,
    pub mounts: Vec<String>, pub fsavail: Option<u64>, pub fssize: Option<u64>,
    pub children: Vec<Dev>,
}

fn prefix(k: &str) -> &str {
    let e = k.find(|c: char| c.is_ascii_digit()).unwrap_or(k.len());
    &k[..e]
}
fn type_of(k: &str) -> &'static str {
    match prefix(k) {
        "fd" | "wd" | "sd" | "ld" | "md" => "disk",
        "cd" => "rom",
        "dk" => "part",
        "vnd" => "loop",
        "cgd" => "crypt",
        "raid" => "raid",
        "dm" => "lvm",
        _ => "disk",
    }
}
fn fstype_name(t: u8) -> Option<&'static str> {
    Some(match t {
        0 => return None, 1 => "swap", 2 => "v6", 3 => "v7", 4 => "sysv", 7 => "ffs",
        8 => "msdos", 9 => "lfs", 10 => "other", 11 => "hpfs", 12 => "iso9660", 13 => "boot",
        14 => "ados", 15 => "hfs", 16 => "filecore", 17 => "ext2fs", 18 => "ntfs", 19 => "raid",
        20 => "ccd", 21 => "jfs2", 22 => "appleufs", 23 => "vinum", 24 => "udf", 25 => "sysvbfs",
        26 => "efs", 27 => "nilfs", 28 => "cgd", 29 => "minix", 30 => "zfs", _ => "unknown",
    })
}
pub fn mode_string(mode: u32) -> String {
    let t = match mode & 0o170000 {
        0o060000 => 'b', 0o020000 => 'c', 0o040000 => 'd', 0o120000 => 'l', _ => '-',
    };
    let mut s = String::new();
    s.push(t);
    for i in (0..9).rev() {
        let c = match i % 3 { 2 => 'r', 1 => 'w', _ => 'x' };
        s.push(if mode & (1 << i) != 0 { c } else { '-' });
    }
    s
}

fn tran_chain(name: &str, tree: &HashMap<String, (String, String)>) -> String {
    let mut cur = name.to_string();
    let mut seen = HashSet::new();
    let mut chain = vec![name.to_string()];
    while let Some((p, _)) = tree.get(&cur) {
        if p.is_empty() || !seen.insert(p.clone()) { break; }
        chain.push(p.clone());
        cur = p.clone();
    }
    let has = |p: &str| chain.iter().any(|c| prefix(c) == p);
    let t: &str = if has("umass") || has("uhub") || has("usb") { "usb" }
        else if has("nvme") { "nvme" }
        else if has("ahcisata") || has("sata") { "sata" }
        else if has("atabus") || has("pciide") || has("wdc") { "ata" }
        else if has("scsibus") { "scsi" }
        else if has("virtio") || has("vioblk") { "virtio" }
        else if has("cac") || has("amr") || has("mfi") || has("icp") { "raid" }
        else {
            match prefix(name) {
                "fd" => "floppy",
                "vnd" | "md" | "cgd" | "dk" | "raid" | "dm" => "virtual",
                "cd" => "atapi", "sd" => "scsi", "wd" => "ata", _ => "",
            }
        };
    t.to_string()
}

pub fn collect(o: &Opts) -> Vec<Dev> {
    if o.debug { ffi::debug_abi(); }
    let names = ffi::disknames();
    let tree = ffi::devtree();
    let mounts = ffi::mounts();
    if o.debug {
        eprintln!("debug: hw.disknames = {:?}", names);
        eprintln!("debug: drvctl devices = {}", tree.len());
        eprintln!("debug: mounts = {}", mounts.len());
        for m in &mounts { eprintln!("  {} -> {} ({})", m.from, m.on, m.fstype); }
    }
    let swaps = ffi::swap_paths();

    let mut pool: Vec<Dev> = Vec::new();
    for name in &names {
        let mut d = Dev {
            kname: name.clone(),
            typ: type_of(name).into(),
            rm: matches!(prefix(name), "fd" | "cd"),
            hotplug: matches!(prefix(name), "fd" | "cd" | "sd"),
            ..Default::default()
        };
        d.ro = d.typ == "rom";
        if let Some(n) = ffi::resolve_node(name) {
            d.path = n.path;
            d.maj = ffi::major(n.rdev);
            d.min = ffi::minor(n.rdev);
            d.mode = mode_string(n.mode);
            d.owner = ffi::user_name(n.uid);
            d.group = ffi::group_name(n.gid);
        } else {
            d.state = "no-node".into();
        }
        if let Some((p, _)) = tree.get(name) {
            if !p.is_empty() { d.pkname = p.clone(); }
        }
        d.tran = tran_chain(name, &tree);

        let is_fd = prefix(name) == "fd";
        let may_probe = !o.no_probe && !d.path.is_empty() && (!is_fd || o.probe_floppy);
        if !may_probe {
            if d.state.is_empty() {
                d.state = if is_fd { "not-probed(floppy)".into() } else { "not-probed".into() };
            }
            if o.debug && is_fd { eprintln!("debug: {name}: open() пропущен (floppy)"); }
        } else {
            let t0 = std::time::Instant::now();
            let oc = probe::probe(name, true, o.timeout_ms, o.spinup);
            if o.debug {
                eprintln!("debug: {name}: probe {:?} timeout={} {}", t0.elapsed(), oc.timeout, oc.note);
            }
            if oc.timeout { d.state = "probe-timeout".into(); }
            else if !oc.note.is_empty() { d.state = oc.note.clone(); }
            pool.extend(apply_rec(&mut d, &oc));
            if d.tran == "virtual" && !d.pkname.is_empty() { d.tran = tran_chain(&d.pkname, &tree); }
        }
        // узла в /dev нет, но путь для -p/PATH показываем канонический
        if d.path.is_empty() { d.path = format!("/dev/{name}"); }
        pool.push(d);
    }
    attach_mounts(&mut pool, &mounts, &swaps);
    build_tree(pool, o)
}

fn apply_rec(d: &mut Dev, oc: &probe::Outcome) -> Vec<Dev> {
    let mut parts = Vec::new();
    let Some(r) = oc.rec else { return parts };
    if r.open_errno != 0 {
        d.state = format!("open:{}", errno_name(r.open_errno));
        return parts;
    }
    copy_fs(d, &r.fs_type, &r.fs_uuid, &r.fs_label, &r.fs_ver); let ss = if r.secsize > 0 { r.secsize } else { 512 };
    d.log_sec = Some(ss);
    d.phy_sec = Some(ss);
    d.min_io = Some(ss);
    if r.have_label != 0 {
        if r.ncyl + r.ntracks + r.nsectors > 0 {
            d.geom = format!("{}/{}/{}", r.ncyl, r.ntracks, r.nsectors);
        }
        let pn = ffi::buf_str(&r.packname);
        // ядро пишет и "fictitious", и "fictious" — служебная метка, не LABEL
        if r.rpm > 0 && !pn.starts_with("ficti") {
            d.rpm = Some(r.rpm);
            d.rota = Some(r.rpm > 1);
        }
        d.label = if pn.starts_with("ficti") || pn == "default label" { String::new() } else { pn };
    } else if d.state.is_empty() && r.is_wedge == 0 {
        d.state = format!("label:{}", errno_name(r.label_errno));
    }

    if r.is_wedge != 0 {
        d.typ = "part".into();
        let par = ffi::buf_str(&r.parent);
        if !par.is_empty() { d.pkname = par; }
        d.partlabel = ffi::buf_str(&r.wname);
        d.parttype = ffi::buf_str(&r.ptype);
        if matches!(d.parttype.as_str(),
            "swap" | "ffs" | "msdos" | "ext2fs" | "ntfs" | "iso9660" | "udf" | "hfs" | "zfs" | "lfs" | "ados" | "ccd" | "raid" | "cgd")
        { if d.fstype.is_empty() { d.fstype = d.parttype.clone(); } }
        d.start = Some(r.wedge_off);
        d.sectors = Some(r.wedge_size);
        d.size = Some(r.wedge_size * 512);
    }

    if let Some(xml) = &oc.xml {
        if let Some(p) = P::parse(xml) {
            let f = p.flatten();
            if let (Some(sec), Some(sz)) = (p.num_at(&f, "sectors-per-unit"), p.num_at(&f, "sector-size")) {
                if sec > 0 && sz > 0 && !SIZE_UNKNOWN.contains(&sec) {
                    d.size = Some(sec * sz);
                    d.sectors = Some(sec);
                    d.log_sec = Some(sz as u32);
                }
            }
            for (k, want) in [("model", "model"), ("serial", "serial"), ("serial-number", "serial"),
                              ("vendor", "vendor"), ("product", "model"), ("revision", "rev")] {
                if let Some(v) = p.str_at(&f, k) {
                    match want {
                        "model" if d.model.is_empty() => d.model = v,
                        "serial" if d.serial.is_empty() => d.serial = v,
                        "vendor" if d.vendor.is_empty() => d.vendor = v,
                        "rev" if d.rev.is_empty() => d.rev = v,
                        _ => {}
                    }
                }
            }
            if let Some(v) = p.num_at(&f, "rotation-rate") { d.rota = Some(v > 1); d.rpm = Some(v as u32); }
        }
    }
    if d.size.is_none() && r.have_label != 0 && r.sectors > 0 {
        if SIZE_UNKNOWN.contains(&r.sectors) {
            // привод пуст / READ CAPACITY не удался — размера нет, это не 256G
            if d.state.is_empty() { d.state = "no-media".into(); }
        } else {
            d.size = Some(r.sectors * ss as u64);
            d.sectors = Some(r.sectors);
        }
    }

    if r.is_wedge == 0 && r.have_label != 0 && d.state != "no-media" {
        let whole = d.sectors.unwrap_or(0);
        let base = d.min & !0xf;
        for p in r.parts[..(r.nparts as usize).min(r.parts.len())].iter() {
            if p.size == 0 || p.fstype == 0 || p.idx as usize == RAW_PART_IDX { continue; }
            if p.offset == 0 && whole > 0 && p.size as u64 >= whole { continue; }
            let letter = (b'a' + p.idx) as char;
            let kn = format!("{}{}", d.kname, letter);
            let mut c = Dev {
                kname: kn.clone(), typ: "part".into(), pkname: d.kname.clone(),
                size: Some(p.size as u64 * ss as u64), sectors: Some(p.size as u64),
                start: Some(p.offset), partn: Some(p.idx as u32 + 1),
                fstype: fstype_name(p.fstype).unwrap_or("").into(),
                rm: d.rm, ro: d.ro, log_sec: Some(ss), phy_sec: Some(ss), tran: d.tran.clone(),
                ..Default::default()
            };
            if let Some(n) = ffi::resolve_node(&kn) {
                c.path = n.path;
                c.maj = ffi::major(n.rdev);
                c.min = ffi::minor(n.rdev);
                c.mode = mode_string(n.mode);
                c.owner = ffi::user_name(n.uid);
                c.group = ffi::group_name(n.gid);
            } else {
                // узла нет (MAKEDEV не создал): путь и号码 синтезируем, честно помечаем
                c.path = format!("/dev/{kn}");
                c.maj = d.maj;
                c.min = base + p.idx as u32;
                c.state = "no-node".into();
            }
            copy_fs(&mut c, &p.fs_type, &p.fs_uuid, &p.fs_label, &p.fs_ver); parts.push(c);
        }
    }
    parts
}

fn errno_name(e: i32) -> String {
    match e {
        0 => "ok".into(),
        libc::ENXIO => "ENXIO(no-media)".into(),
        libc::ENODEV => "ENODEV".into(),
        libc::EBUSY => "EBUSY".into(),
        libc::EACCES => "EACCES".into(),
        libc::EPERM => "EPERM".into(),
        libc::EIO => "EIO".into(),
        libc::ENOTTY => "ENOTTY".into(),
        _ => format!("errno{e}"),
    }
}

fn same_dev(from: &str, d: &Dev) -> bool {
    let base = from.rsplit('/').next().unwrap_or(from);
    if base == d.kname { return true; }
    if let Ok(md) = std::fs::metadata(from) {
        use std::os::unix::fs::MetadataExt;
        let r = md.rdev();
        return ffi::major(r) == d.maj && ffi::minor(r) == d.min && d.maj != 0;
    }
    false
}

fn attach_mounts(pool: &mut [Dev], mounts: &[ffi::Mnt], swaps: &[String]) {
    for d in pool.iter_mut() {
        for m in mounts {
            if same_dev(&m.from, d) || m.fstype.ends_with(&format!("|/dev/{}", d.kname)) {
                d.mounts.push(m.on.clone());
                if d.fstype.is_empty() {
                    d.fstype = m.fstype.split('|').next().unwrap_or("").to_string();
                }
                d.fssize = m.total;
                d.fsavail = m.avail;
                if m.ro { d.ro = true; }
            }
        }
        if swaps.iter().any(|s| same_dev(s, d)) {
            if d.fstype.is_empty() { d.fstype = "swap".into(); }
            d.mounts.push("[SWAP]".into());
        }
    }
}

fn depth(k: &str, map: &HashMap<String, Dev>) -> usize {
    let mut n = 0;
    let mut cur = k.to_string();
    while n < 32 {
        match map.get(&cur) {
            Some(d) if !d.pkname.is_empty() && d.pkname != d.kname => { cur = d.pkname.clone(); n += 1; }
            _ => break,
        }
    }
    n
}

pub fn sort_rec(v: &mut [Dev], o: &Opts) {
    let key = o.sort.as_deref();
    v.sort_by(|a, b| {
        if let Some(c) = key {
            let x = crate::out::cell(a, c, o).unwrap_or_default();
            let y = crate::out::cell(b, c, o).unwrap_or_default();
            let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                (Ok(p), Ok(q)) => p.cmp(&q),
                _ => x.cmp(&y),
            };
            if ord != std::cmp::Ordering::Equal { return ord; }
        }
        (a.maj == 0, a.maj, a.min, a.start.unwrap_or(0))
            .cmp(&(b.maj == 0, b.maj, b.min, b.start.unwrap_or(0)))
    });
    for d in v.iter_mut() { sort_rec(&mut d.children, o); }
}

fn build_tree(pool: Vec<Dev>, o: &Opts) -> Vec<Dev> {
    if o.inverse {
        let flat: HashMap<String, Dev> = pool.iter().map(|d| {
            let mut c = d.clone(); c.children.clear(); (c.kname.clone(), c)
        }).collect();
        let is_parent: HashSet<String> = pool.iter().map(|d| d.pkname.clone()).collect();
        fn chain(d: &Dev, flat: &HashMap<String, Dev>, lvl: usize) -> Dev {
            let mut c = d.clone(); c.children.clear();
            if lvl < 32 {
                if let Some(p) = flat.get(&d.pkname) {
                    if p.kname != d.kname { c.children.push(chain(p, flat, lvl + 1)); }
                }
            }
            c
        }
        let mut roots: Vec<Dev> = pool.iter()
            .filter(|d| !is_parent.contains(&d.kname))
            .map(|d| chain(d, &flat, 0)).collect();
        sort_rec(&mut roots, o);
        return roots;
    }
    let mut map: HashMap<String, Dev> = pool.into_iter().map(|d| (d.kname.clone(), d)).collect();
    let mut edges: Vec<(String, String)> = map.values()
        .filter(|d| !d.pkname.is_empty() && d.pkname != d.kname && map.contains_key(&d.pkname))
        .map(|d| (d.kname.clone(), d.pkname.clone())).collect();
    edges.sort_by_key(|(c, _)| std::cmp::Reverse(depth(c, &map)));
    for (c, p) in edges {
        if let Some(child) = map.remove(&c) {
            if let Some(par) = map.get_mut(&p) { par.children.push(child); }
        }
    }
    let mut roots: Vec<Dev> = map.into_values().collect();
    sort_rec(&mut roots, o);
    roots
}

/// Без -a прячем только заведомо пустые/недоступные устройства.
/// Если размер неизвестен из-за таймаута/EBUSY — устройство остаётся видно,
/// иначе строки мигают от прогона к прогону (раскрутка шпинделя).
fn hidden(d: &Dev, o: &Opts) -> bool {
    if o.all || !d.children.is_empty() { return false; }
    if d.size == Some(0) { return true; }
    if d.state == "no-media" || d.state == "no-node" { return true; }
    if d.state.starts_with("open:ENODEV") || d.state.starts_with("open:ENXIO") { return true; }
    if d.state.starts_with("not-probed") && !o.no_probe { return true; }
    false
}

pub fn filter(roots: &mut Vec<Dev>, o: &Opts) {
    fn rec(v: &mut Vec<Dev>, o: &Opts) {
        for d in v.iter_mut() {
            rec(&mut d.children, o);
            if o.nodeps { d.children.clear(); }
        }
        v.retain(|d| {
            if !o.exclude.is_empty() && o.exclude.contains(&d.maj) { return false; }
            if !o.include.is_empty() && !o.include.contains(&d.maj) && d.children.is_empty() { return false; }
            if o.scsi && !(d.typ == "rom" || matches!(d.tran.as_str(), "scsi" | "usb" | "sata" | "ata")) { return false; }
            if o.nvme && d.tran != "nvme" { return false; }
            if hidden(d, o) { return false; }
            if !o.devices.is_empty() {
                let want = o.devices.iter().any(|a| {
                    let b = a.rsplit('/').next().unwrap_or(a);
                    b == d.kname || *a == d.path
                });
                if !want && d.children.is_empty() { return false; }
            }
            true
        });
    }
    rec(roots, o);
    if let Some(col) = &o.dedup {
        let mut seen = HashSet::new();
        roots.retain(|d| {
            let k = crate::out::cell(d, col, o).unwrap_or_default();
            k.is_empty() || seen.insert(k)
        });
    }
}
fn copy_fs(d: &mut Dev, t: &[u8], u: &[u8], l: &[u8], v: &[u8]) { let (t, u, l, v) = (ffi::buf_str(t), ffi::buf_str(u), ffi::buf_str(l), ffi::buf_str(v)); if !t.is_empty() { d.fstype = t; } if !u.is_empty() { d.uuid = u; } if !l.is_empty() && d.label.is_empty() { d.label = l; } if !v.is_empty() { d.fsver = v; } }
