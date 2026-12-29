use crate::cli::Opts;
use crate::dev::Dev;

pub struct ColDef { pub name: &'static str, pub right: bool, pub desc: &'static str }
macro_rules! c { ($n:expr, $r:expr, $d:expr) => { ColDef { name: $n, right: $r, desc: $d } }; }

pub const COLS: &[ColDef] = &[
    c!("NAME", false, "device name"),
    c!("KNAME", false, "kernel device name"),
    c!("PATH", false, "path to device node"),
    c!("PKNAME", false, "parent kernel device name"),
    c!("MAJ:MIN", true, "major:minor number"),
    c!("SIZE", true, "device size"),
    c!("SECTORS", true, "number of sectors"),
    c!("START", true, "start offset (sectors)"),
    c!("RM", true, "removable"),
    c!("RO", true, "read-only"),
    c!("HOTPLUG", true, "hotplug"),
    c!("ROTA", true, "rotational"),
    c!("TYPE", false, "device type"),
    c!("TRAN", false, "transport"),
    c!("FSTYPE", false, "filesystem type"),
    c!("LABEL", false, "disklabel pack name"),
    c!("UUID", false, "filesystem UUID (n/a)"),
    c!("PARTLABEL", false, "wedge name"),
    c!("PARTTYPE", false, "wedge partition type"),
    c!("PARTUUID", false, "GPT entry UUID (n/a)"),
    c!("PARTN", true, "partition number"),
    c!("MOUNTPOINT", false, "first mountpoint"),
    c!("MOUNTPOINTS", false, "all mountpoints"),
    c!("FSAVAIL", true, "available space"),
    c!("FSSIZE", true, "filesystem size"),
    c!("FSUSE%", true, "filesystem use %"),
    c!("FSVER", false, "filesystem version (n/a)"),
    c!("OWNER", false, "node owner"),
    c!("GROUP", false, "node group"),
    c!("MODE", false, "node permissions"),
    c!("MODEL", false, "device model"),
    c!("SERIAL", false, "serial number"),
    c!("VENDOR", false, "vendor"),
    c!("REV", false, "revision"),
    c!("STATE", false, "probe state"),
    c!("LOG-SEC", true, "logical sector size"),
    c!("PHY-SEC", true, "physical sector size"),
    c!("ALIGNMENT", true, "alignment offset"),
    c!("MIN-IO", true, "minimum I/O size"),
    c!("OPT-IO", true, "optimal I/O size"),
    c!("RPM", true, "rotation rate"),
    c!("GEOM", false, "disklabel geometry C/H/S"),
    c!("HCTL", false, "SCSI H:C:T:L (n/a)"),
    c!("DISC-ALN", true, "discard alignment (n/a)"),
    c!("DISC-GRAN", true, "discard granularity (n/a)"),
    c!("DISC-MAX", true, "discard max bytes (n/a)"),
    c!("DISC-ZERO", true, "discard zeroes data (n/a)"),
    c!("WSAME", true, "write_same max bytes (n/a)"),
    c!("SCHED", false, "I/O scheduler (n/a)"),
    c!("RQ-SIZE", true, "request queue size (n/a)"),
    c!("RA", true, "read-ahead (n/a)"),
    c!("ZONED", false, "zoned model (n/a)"),
    c!("DAX", true, "dax capable (n/a)"),
];

pub fn all_cols() -> Vec<String> { COLS.iter().map(|c| c.name.to_string()).collect() }
pub fn preset_cols(p: &str) -> Vec<String> {
    let s: &[&str] = match p {
        "fs" => &["NAME", "FSTYPE", "FSVER", "LABEL", "UUID", "FSAVAIL", "FSUSE%", "MOUNTPOINTS"],
        "topology" => &["NAME", "ALIGNMENT", "MIN-IO", "OPT-IO", "PHY-SEC", "LOG-SEC", "ROTA", "SCHED", "RQ-SIZE", "RA", "WSAME"],
        "discard" => &["NAME", "DISC-ALN", "DISC-GRAN", "DISC-MAX", "DISC-ZERO"],
        "perms" => &["NAME", "SIZE", "OWNER", "GROUP", "MODE"],
        "scsi" => &["NAME", "HCTL", "TYPE", "VENDOR", "MODEL", "REV", "TRAN"],
        "zoned" => &["NAME", "ZONED", "TYPE"],
        _ => &["NAME", "MAJ:MIN", "RM", "SIZE", "RO", "TYPE", "MOUNTPOINTS"],
    };
    s.iter().map(|x| x.to_string()).collect()
}
pub fn list_columns() { for c in COLS { println!("{:<12} {}", c.name, c.desc); } }

pub fn human(bytes: u64) -> String {
    const U: [&str; 7] = ["B", "K", "M", "G", "T", "P", "E"];
    if bytes < 1024 { return format!("{bytes}B"); }
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < 6 { v /= 1024.0; i += 1; }
    let mut d = (v * 10.0).round() / 10.0;
    if d >= 1024.0 && i < 6 { d /= 1024.0; i += 1; }
    let s = format!("{d:.1}");
    format!("{}{}", s.trim_end_matches(".0"), U[i])
}

fn ne(s: &str) -> Option<String> { if s.is_empty() { None } else { Some(s.to_string()) } }
fn b(v: bool) -> String { if v { "1".into() } else { "0".into() } }
fn sz(v: Option<u64>, o: &Opts) -> Option<String> {
    v.map(|x| if o.bytes { x.to_string() } else { human(x) })
}

pub fn cell(d: &Dev, col: &str, o: &Opts) -> Option<String> {
    Some(match col {
        "NAME" => if o.paths && !d.path.is_empty() { d.path.clone() } else { d.kname.clone() },
        "KNAME" => d.kname.clone(),
        "PATH" => d.path.clone(),
        "PKNAME" => return ne(&d.pkname),
        "MAJ:MIN" => format!("{}:{}", d.maj, d.min),
        "SIZE" => return sz(d.size, o),
        "SECTORS" => return d.sectors.map(|x| x.to_string()),
        "START" => return d.start.map(|x| x.to_string()),
        "RM" => b(d.rm), "RO" => b(d.ro), "HOTPLUG" => b(d.hotplug),
        "ROTA" => return d.rota.map(b),
        "TYPE" => d.typ.clone(),
        "TRAN" => return ne(&d.tran),
        "FSTYPE" => return ne(&d.fstype),
        "UUID" => return ne(&d.uuid), "FSVER" => return ne(&d.fsver), "LABEL" => return ne(&d.label),
        "PARTLABEL" => return ne(&d.partlabel),
        "PARTTYPE" => return ne(&d.parttype),
        "PARTN" => return d.partn.map(|x| x.to_string()),
        "MOUNTPOINT" => return d.mounts.first().cloned(),
        "MOUNTPOINTS" => if d.mounts.is_empty() { return None } else { d.mounts.join("\n") },
        "FSAVAIL" => return sz(d.fsavail, o),
        "FSSIZE" => return sz(d.fssize, o),
        "FSUSE%" => {
            let (t, a) = (d.fssize?, d.fsavail?);
            if t == 0 { return None; }
            format!("{:.0}%", 100.0 * (t - a) as f64 / t as f64)
        }
        "OWNER" => d.owner.clone(), "GROUP" => d.group.clone(), "MODE" => d.mode.clone(),
        "MODEL" => return ne(&d.model), "SERIAL" => return ne(&d.serial),
        "VENDOR" => return ne(&d.vendor), "REV" => return ne(&d.rev),
        "STATE" => return ne(&d.state),
        "LOG-SEC" => return d.log_sec.map(|x| x.to_string()),
        "PHY-SEC" => return d.phy_sec.map(|x| x.to_string()),
        "ALIGNMENT" => return d.align.map(|x| x.to_string()),
        "MIN-IO" => return d.min_io.map(|x| x.to_string()),
        "OPT-IO" => return d.opt_io.map(|x| x.to_string()),
        "RPM" => return d.rpm.map(|x| x.to_string()),
        "GEOM" => return ne(&d.geom),
        _ => return None,
    })
}

/// Плоский вывод: -l / -r / -P / -J — никаких веток дерева.
fn flat(o: &Opts) -> bool { o.list || o.raw || o.pairs || o.json }

fn glyphs(o: &Opts) -> (&'static str, &'static str, &'static str) {
    if o.ascii { ("|-", "`-", "| ") } else { ("├─", "└─", "│ ") }
}

fn walk<'a>(d: &'a Dev, prefix: &str, conn: &str, o: &Opts, rows: &mut Vec<(String, &'a Dev)>) {
    rows.push((format!("{prefix}{conn}"), d));
    let (mid, last, vert) = if flat(o) { ("", "", "") } else { glyphs(o) };
    let base = if conn.is_empty() { prefix.to_string() }
        else { format!("{prefix}{}", if conn == last { "  " } else { vert }) };
    let n = d.children.len();
    for (i, c) in d.children.iter().enumerate() {
        walk(c, &base, if i + 1 == n { last } else { mid }, o, rows);
    }
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\x0a"),
            '\t' => o.push_str("\\x09"),
            ' ' => o.push_str("\\x20"),
            c if (c as u32) < 32 => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}
fn jesc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn shell_key(name: &str) -> String { name.replace([':', '-', '%', '.'], "_") }
/// Заголовки таблицы, -r и -P: канонический верхний регистр, как в lsblk.
fn hdr(name: &str, o: &Opts) -> String {
    if o.shellvar { shell_key(name) } else { name.to_string() }
}
/// JSON: нижний регистр (как в lsblk), либо shellvar при -y.
fn jkey(name: &str, o: &Opts) -> String {
    if o.shellvar { shell_key(name) } else { name.to_lowercase() }
}

pub fn render(roots: &[Dev], o: &Opts) {
    if o.json {
        let mut s = String::from("{\n   \"blockdevices\": [");
        for (i, d) in roots.iter().enumerate() {
            if i > 0 { s.push(','); }
            s.push('\n');
            jdev(d, o, &mut s, 6);
        }
        if !roots.is_empty() { s.push('\n'); s.push_str("   "); }
        s.push_str("]\n}");
        println!("{s}");
        return;
    }

    let mut rows: Vec<(String, &Dev)> = Vec::new();
    for d in roots { walk(d, "", "", o, &mut rows); }

    if o.pairs {
        for (_, d) in &rows {
            let line: Vec<String> = o.cols.iter()
                .map(|c| format!("{}=\"{}\"", hdr(c, o), esc(&cell(d, c, o).unwrap_or_default())))
                .collect();
            println!("{}", line.join(" "));
        }
        return;
    }
    if o.raw {
        if !o.nohead {
            println!("{}", o.cols.iter().map(|c| hdr(c, o)).collect::<Vec<_>>().join(" "));
        }
        for (_, d) in &rows {
            let line: Vec<String> = o.cols.iter().map(|c| esc(&cell(d, c, o).unwrap_or_default())).collect();
            println!("{}", line.join(" "));
        }
        return;
    }

    let mut cells: Vec<Vec<String>> = Vec::new();
    for (pfx, d) in &rows {
        cells.push(o.cols.iter().map(|c| {
            let v = cell(d, c, o).unwrap_or_default();
            if c == "NAME" { format!("{pfx}{v}") } else { v }
        }).collect());
    }
    let mut w: Vec<usize> = o.cols.iter().map(|c| c.chars().count()).collect();
    for row in &cells {
        for (i, v) in row.iter().enumerate() {
            for line in v.split('\n') { w[i] = w[i].max(line.chars().count()); }
        }
    }
    let pad = |s: &str, i: usize, right: bool| -> String {
        let fill = " ".repeat(w[i].saturating_sub(s.chars().count()));
        if right { format!("{fill}{s}") } else { format!("{s}{fill}") }
    };
    let cut = |s: String| -> String { match o.width { Some(n) => s.chars().take(n).collect(), None => s } };
    if !o.nohead {
        let h: Vec<String> = o.cols.iter().enumerate()
            .map(|(i, c)| pad(&hdr(c, o), i, COLS.iter().find(|d| d.name == *c).unwrap().right))
            .collect();
        println!("{}", cut(h.join(" ").trim_end().to_string()));
    }
    for row in &cells {
        let split: Vec<Vec<&str>> = row.iter().map(|v| v.split('\n').collect()).collect();
        let lines = split.iter().map(|v| v.len()).max().unwrap_or(1);
        for l in 0..lines {
            let out: Vec<String> = (0..o.cols.len()).map(|i| {
                let s = split[i].get(l).copied().unwrap_or("");
                let right = COLS.iter().find(|d| d.name == o.cols[i]).unwrap().right;
                pad(s, i, right)
            }).collect();
            println!("{}", cut(out.join(" ").trim_end().to_string()));
        }
    }
}

fn jdev(d: &Dev, o: &Opts, s: &mut String, indent: usize) {
    let pad = " ".repeat(indent);
    let pad2 = " ".repeat(indent + 3);
    s.push_str(&pad);
    s.push_str("{\n");
    let mut first = true;
    for c in &o.cols {
        if !first { s.push_str(",\n"); }
        first = false;
        s.push_str(&pad2);
        s.push_str(&format!("\"{}\": ", jesc(&jkey(c, o))));
        let v = cell(d, c, o);
        match (c.as_str(), v) {
            ("MOUNTPOINTS", _) => {
                if d.mounts.is_empty() { s.push_str("[null]"); }
                else {
                    s.push('[');
                    for (i, m) in d.mounts.iter().enumerate() {
                        if i > 0 { s.push_str(", "); }
                        s.push_str(&format!("\"{}\"", jesc(m)));
                    }
                    s.push(']');
                }
            }
            ("RM" | "RO" | "HOTPLUG" | "ROTA" | "DAX", Some(v)) => {
                s.push_str(if v == "1" { "true" } else { "false" });
            }
            ("SIZE" | "SECTORS" | "START" | "FSAVAIL" | "FSSIZE", Some(v)) if o.bytes => s.push_str(&v),
            (_, Some(v)) => s.push_str(&format!("\"{}\"", jesc(&v))),
            (_, None) => s.push_str("null"),
        }
    }
    if !d.children.is_empty() {
        if !first { s.push_str(",\n"); }
        s.push_str(&pad2);
        s.push_str("\"children\": [\n");
        for (i, c) in d.children.iter().enumerate() {
            if i > 0 { s.push_str(",\n"); }
            jdev(c, o, s, indent + 6);
        }
        s.push('\n');
        s.push_str(&pad2);
        s.push(']');
    }
    s.push('\n');
    s.push_str(&pad);
    s.push('}');
}
