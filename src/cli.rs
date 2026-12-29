use crate::out::{all_cols, preset_cols, COLS};

#[derive(Default, Clone)]
pub struct Opts {
    pub all: bool, pub bytes: bool, pub nodeps: bool, pub inverse: bool,
    pub ascii: bool, pub list: bool, pub raw: bool, pub pairs: bool, pub json: bool,
    pub nohead: bool, pub paths: bool, pub scsi: bool, pub nvme: bool, pub shellvar: bool,
    pub cols: Vec<String>, pub sort: Option<String>,
    pub exclude: Vec<u32>, pub include: Vec<u32>, pub dedup: Option<String>,
    pub width: Option<usize>, pub devices: Vec<String>,
    pub no_probe: bool, pub probe_floppy: bool, pub spinup: bool,
    pub timeout_ms: i32, pub debug: bool,
    pub help: bool, pub version: bool, pub list_columns: bool,
}

const LONGS: &[(&str, u8)] = &[
    ("all", 0), ("bytes", 0), ("nodeps", 0), ("discard", 0), ("dedup", 1),
    ("exclude", 1), ("fs", 0), ("help", 0), ("ascii", 0), ("include", 1),
    ("json", 0), ("list", 0), ("merge", 0), ("perms", 0), ("noheadings", 0),
    ("output", 1), ("output-all", 0), ("pairs", 0), ("paths", 0), ("raw", 0),
    ("scsi", 0), ("inverse", 0), ("topology", 0), ("tree", 2), ("version", 0),
    ("sort", 1), ("shellvar", 0), ("zoned", 0), ("nvme", 0), ("width", 1),
    ("list-columns", 0),
    ("no-probe", 0), ("probe-floppy", 0), ("probe-timeout", 1), ("spinup", 2), ("debug", 0),
];

fn short(c: char) -> Option<&'static str> {
    Some(match c {
        'a' => "all", 'b' => "bytes", 'd' => "nodeps", 'D' => "discard",
        'E' => "dedup", 'e' => "exclude", 'f' => "fs", 'h' => "help",
        'i' => "ascii", 'I' => "include", 'J' => "json", 'l' => "list",
        'M' => "merge", 'm' => "perms", 'n' => "noheadings", 'o' => "output",
        'O' => "output-all", 'P' => "pairs", 'p' => "paths", 'r' => "raw",
        'S' => "scsi", 's' => "inverse", 't' => "topology", 'T' => "tree",
        'V' => "version", 'x' => "sort", 'y' => "shellvar", 'z' => "zoned",
        'N' => "nvme", 'w' => "width", 'u' => "spinup",
        _ => return None,
    })
}
fn arity(name: &str) -> u8 { LONGS.iter().find(|(n, _)| *n == name).map(|(_, a)| *a).unwrap_or(0) }
fn resolve_long(n: &str) -> Result<&'static str, String> {
    if let Some((name, _)) = LONGS.iter().find(|(name, _)| *name == n) { return Ok(name); }
    let hits: Vec<&str> = LONGS.iter().filter(|(name, _)| name.starts_with(n)).map(|(n, _)| *n).collect();
    match hits.len() {
        1 => Ok(hits[0]),
        0 => Err(format!("unknown option --{n}")),
        _ => Err(format!("ambiguous option --{n}: {}", hits.join(", "))),
    }
}
fn nums(s: &str) -> Result<Vec<u32>, String> {
    s.split(',').filter(|x| !x.is_empty())
        .map(|x| x.trim().parse::<u32>().map_err(|_| format!("bad number: {x}"))).collect()
}
fn cols_of(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for c in s.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()) {
        let up = c.to_uppercase();
        match COLS.iter().find(|d| d.name == up) {
            Some(d) => out.push(d.name.to_string()),
            None => return Err(format!("unknown column: {c} (see --list-columns)")),
        }
    }
    if out.is_empty() { return Err("empty column list".into()); }
    Ok(out)
}

pub fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts { timeout_ms: 1000, ..Default::default() };
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut i = 0;
    let mut positional_only = false;
    while i < args.len() {
        let a = args[i].clone();
        i += 1;
        if positional_only { o.devices.push(a); continue; }
        if a == "--" { positional_only = true; }
        else if let Some(body) = a.strip_prefix("--") {
            let (n, v) = match body.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (body, None),
            };
            let name = resolve_long(n)?;
            let val = match (arity(name), v) {
                (1, None) => {
                    if i >= args.len() { return Err(format!("option --{name} requires an argument")); }
                    let v = args[i].clone(); i += 1; Some(v)
                }
                (_, v) => v,
            };
            items.push((name.into(), val));
        } else if a.starts_with('-') && a.len() > 1 {
            let ch: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < ch.len() {
                let c = ch[j]; j += 1;
                let name = short(c).ok_or_else(|| format!("unknown option -{c}"))?;
                let a = arity(name);
                let val = if a == 0 { None } else {
                    let rest: String = ch[j..].iter().collect();
                    if rest.len() > 0 && (a == 1 || rest.starts_with(char::from(61)) || rest.starts_with(|c: char| c.is_ascii_digit())) { j = ch.len(); Some(rest.trim_start_matches('=').to_string()) }
                    else if a == 1 {
                        if i >= args.len() { return Err(format!("option -{c} requires an argument")); }
                        let v = args[i].clone(); i += 1; Some(v)
                    } else { None }
                };
                items.push((name.into(), val));
            }
        } else { o.devices.push(a); }
    }

    let mut preset = "default";
    let mut explicit = false;
    for (name, val) in items {
        let need = || val.clone().unwrap_or_default();
        match name.as_str() {
            "all" => o.all = true,
            "bytes" => o.bytes = true,
            "nodeps" => o.nodeps = true,
            "discard" => preset = "discard",
            "dedup" => o.dedup = Some(need()),
            "exclude" => o.exclude = nums(&need())?,
            "fs" => preset = "fs",
            "help" => o.help = true,
            "ascii" => o.ascii = true,
            "include" => o.include = nums(&need())?,
            "json" => o.json = true,
            "list" => o.list = true,
            "merge" => o.dedup = Some("MOUNTPOINTS".into()),
            "perms" => preset = "perms",
            "noheadings" => o.nohead = true,
            "output" => {
                let v = need();
                if v == "help" { o.list_columns = true; }
                else { o.cols = cols_of(&v)?; explicit = true; }
            }
            "output-all" => { o.cols = all_cols(); explicit = true; }
            "pairs" => o.pairs = true,
            "paths" => o.paths = true,
            "raw" => o.raw = true,
            "scsi" => o.scsi = true,
            "inverse" => o.inverse = true,
            "topology" => preset = "topology",
            "tree" => {
                o.list = false;
                if let Some(v) = val { o.cols = cols_of(&v)?; explicit = true; o.sort = Some(o.cols[0].clone()); }
            }
            "version" => o.version = true,
            "sort" => o.sort = Some(need().to_uppercase()),
            "shellvar" => o.shellvar = true,
            "zoned" => preset = "zoned",
            "nvme" => o.nvme = true,
            "width" => o.width = Some(need().parse().map_err(|_| "bad --width")?),
            "list-columns" => o.list_columns = true,
            "no-probe" => o.no_probe = true,
            "probe-floppy" => o.probe_floppy = true,
            "probe-timeout" => o.timeout_ms = need().parse().map_err(|_| "bad --probe-timeout")?,
            "spinup" => {
                o.spinup = true;
                o.all = true;
                let secs: f64 = val.as_deref().unwrap_or("5").parse()
                    .map_err(|_| "bad --spinup value (seconds)")?;
                o.timeout_ms = (secs * 1000.0).round().max(1.0) as i32;
            }
            "debug" => o.debug = true,
            _ => {}
        }
    }
    if let Some(s) = &o.sort {
        if !COLS.iter().any(|d| d.name == *s) { return Err(format!("unknown sort column: {s}")); }
    }
    if !explicit { o.cols = preset_cols(preset); }
    Ok(o)
}

pub fn help() {
    print!(
        "\
Usage: nlsblk [options] [device ...]

List information about block devices (NetBSD native: hw.disknames + disklabel
+ wedges + drvctl, no sysfs/udev).

Options:
 -a, --all            do not skip empty devices
 -b, --bytes          print SIZE in bytes
 -d, --nodeps         do not print partitions/wedges
 -D, --discard        discard columns
 -E, --dedup <col>    de-duplicate output by column
 -e, --exclude <list> exclude devices by major number
 -f, --fs             filesystem columns
 -i, --ascii          ASCII tree characters
 -I, --include <list> show only devices with these major numbers
 -J, --json           JSON output
 -l, --list           list format instead of tree
 -M, --merge          alias for --dedup MOUNTPOINTS
 -m, --perms          OWNER, GROUP, MODE
 -n, --noheadings     no header line
 -o, --output <list>  columns ('-o help' lists them)
 -O, --output-all     all columns
 -P, --pairs          key=\"value\" pairs
 -p, --paths          full device paths in NAME
 -r, --raw            raw output (escaped)
 -S, --scsi           SCSI-ish devices only
 -s, --inverse        inverse tree (partition -> parent)
 -t, --topology       topology columns
 -T, --tree[=<col>]   tree, optionally ordered by column
 -x, --sort <col>     sort by column
 -y, --shellvar       shell-friendly keys in pairs/raw
 -z, --zoned          zoned columns (n/a on NetBSD)
 -N, --nvme           NVMe devices only
 -w, --width <n>      truncate output to n columns
 -V, --version
 -h, --help
     --list-columns

NetBSD-specific:
 -u, --spinup[=<sec>] wake up and probe ALL disks (implies -a), reads LBA0 to
                      spin the spindle; own timeout, default 5 seconds.
                      Floppy is still skipped unless --probe-floppy is given.
     --no-probe           never open any device
     --probe-floppy       allow opening fd* (default: NEVER touch the floppy)
     --probe-timeout <ms> per-device probe deadline, default 1000
     --debug              diagnostics to stderr (also env NLSBLK_DEBUG=1)
"
    );
}
