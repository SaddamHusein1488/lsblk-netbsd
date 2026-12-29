use std::{env, fs, path::{Path, PathBuf}, process::Command};

const PROBE_C: &str = r#"
#include <stdio.h>
#include <stddef.h>
#include <sys/param.h>
#include <sys/types.h>
#include <sys/ioccom.h>
#include <sys/ioctl.h>
#include <sys/sysctl.h>
#include <sys/disk.h>
#include <sys/disklabel.h>
#include <machine/disklabel.h>
#include <sys/mount.h>
#include <sys/swap.h>
#include <sys/statvfs.h>
#ifdef NB_PLIST_PROP
#include <prop/proplib.h>
#endif
#ifdef NB_DRVCTL
#include <sys/drvctlio.h>
#endif
#if defined(NB_PLIST_PROP) || defined(NB_DRVCTL)
#define NB_PLIST 1
#endif
#define P(n, v) printf("%s %lu\n", n, (unsigned long)(v))
int main(void) {
    P("SIZEOF_DISKLABEL", sizeof(struct disklabel));
    P("MAXPARTITIONS", MAXPARTITIONS);
    P("RAW_PART", RAW_PART);
#ifdef DIOCGDINFO
    P("DIOCGDINFO", DIOCGDINFO);
#endif
#ifdef DIOCGDEFLABEL
    P("DIOCGDEFLABEL", DIOCGDEFLABEL);
#endif
#ifdef DIOCGWEDGEINFO
    P("SIZEOF_DKWEDGE", sizeof(struct dkwedge_info));
    P("DIOCGWEDGEINFO", DIOCGWEDGEINFO);
#endif
#ifdef NB_PLIST
    P("SIZEOF_PLISTREF", sizeof(struct plistref));
#ifdef DIOCGDISKINFO
    P("DIOCGDISKINFO", DIOCGDISKINFO);
#endif
#endif
#ifdef NB_DRVCTL
#ifdef DRVCTLCOMMAND
    P("DRVCTLCOMMAND", DRVCTLCOMMAND);
#endif
#ifdef DRVLISTDEV
    P("DRVLISTDEV", DRVLISTDEV);
    P("SIZEOF_DEVLISTARGS", sizeof(struct devlistargs));
#endif
#endif
    return 0;
}
"#;

fn bindgen_types(out: &Path) -> String {
    let b = bindgen::Builder::default()
        .header("src/wrapper.h")
        .allowlist_type("disklabel|partition|dkwedge_info|statvfs|swapent")
        .allowlist_var("RAW_PART|MAXPARTITIONS|DEV_BSIZE|SWAP_.*|MNT_.*|CTL_HW|HW_DISKNAMES|HW_DISKCOUNT|MAXPATHLEN")
        .derive_default(true)
        .derive_copy(true)
        .layout_tests(false)
        .generate()
        .expect("bindgen failed: pkgin install clang; set -x LIBCLANG_PATH /usr/pkg/lib");
    b.write_to_file(out.join("bindings.rs")).unwrap();
    fs::read_to_string(out.join("bindings.rs")).unwrap()
}

fn probe(out: &Path) -> Option<Vec<(String, u64)>> {
    let src = out.join("probe.c");
    fs::write(&src, PROBE_C).ok()?;
    let bin = out.join("probe");
    let variants: [&[&str]; 3] = [
        &["-DNB_PLIST_PROP", "-DNB_DRVCTL"],
        &["-DNB_PLIST_PROP"],
        &[],
    ];
    let mut best: Option<Vec<(String, u64)>> = None;
    for defs in variants {
        let ok = Command::new("cc").arg("-O0").arg("-o").arg(&bin).arg(&src)
            .args(defs).status().map(|s| s.success()).unwrap_or(false);
        if !ok { continue; }
        let o = match Command::new(&bin).output() { Ok(o) if o.status.success() => o, _ => continue };
        let mut kv = Vec::new();
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            let mut it = line.split_whitespace();
            if let (Some(k), Some(v)) = (it.next(), it.next()) {
                if let Ok(n) = v.parse::<u64>() { kv.push((k.to_string(), n)); }
            }
        }
        if kv.is_empty() { continue; }
        let complete = kv.iter().any(|(k, _)| k == "DRVLISTDEV")
            && kv.iter().any(|(k, _)| k == "DIOCGDISKINFO");
        if best.as_ref().map(|b| kv.len() > b.len()).unwrap_or(true) { best = Some(kv); }
        if complete { break; }
    }
    best
}

/// Реальное имя символа getmntinfo (__RENAME версии) узнаём через cc + nm.
fn resolve_getmntinfo(out: &Path) -> String {
    let code = "#include <sys/statvfs.h>\nint nb_probe(void){struct statvfs *m; return getmntinfo(&m, 2);}\n";
    let c = out.join("gm.c");
    let o = out.join("gm.o");
    if fs::write(&c, code).is_ok() {
        let ok = Command::new("cc").arg("-c").arg("-o").arg(&o).arg(&c)
            .status().map(|s| s.success()).unwrap_or(false);
        if ok {
            if let Ok(nm) = Command::new("nm").arg(&o).output() {
                let s = String::from_utf8_lossy(&nm.stdout).into_owned();
                if let Some(w) = s.split_whitespace().find(|w| w.contains("getmntinfo")) {
                    return w.to_string();
                }
            }
        }
    }
    "getmntinfo".to_string()
}

fn main() {
    println!("cargo:rerun-if-changed=src/wrapper.h");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(have_drvctl,have_rawpart,have_wedgeinfo,c_diocgdinfo,c_deflabel,c_wedgeinfo,c_diskinfo)");

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let text = bindgen_types(&out);
    if text.contains("RAW_PART") { println!("cargo:rustc-cfg=have_rawpart"); }
    if text.contains("dkwedge_info") { println!("cargo:rustc-cfg=have_wedgeinfo"); }

    let mut consts = String::new();
    let mut checks = String::new();
    match probe(&out) {
        Some(kv) => {
            let get = |k: &str| kv.iter().find(|(n, _)| n == k).map(|(_, v)| *v);
            for (n, cfg) in [
                ("DIOCGDINFO", "c_diocgdinfo"),
                ("DIOCGDEFLABEL", "c_deflabel"),
                ("DIOCGWEDGEINFO", "c_wedgeinfo"),
                ("DIOCGDISKINFO", "c_diskinfo"),
                ("DRVLISTDEV", "have_drvctl"),
            ] {
                if let Some(v) = get(n) {
                    consts.push_str(&format!("pub const {n}: u64 = {v};\n"));
                    println!("cargo:rustc-cfg={cfg}");
                }
            }
            if let Some(v) = get("DRVCTLCOMMAND") {
                consts.push_str(&format!("pub const DRVCTLCOMMAND: u64 = {v};\n"));
            }
            for (n, ty) in [
                ("SIZEOF_DISKLABEL", "crate::ffi::raw::disklabel"),
                ("SIZEOF_DKWEDGE", "crate::ffi::raw::dkwedge_info"),
                ("SIZEOF_PLISTREF", "crate::ffi::PlistRef"),
                ("SIZEOF_DEVLISTARGS", "crate::ffi::DevListArgs"),
            ] {
                if let Some(v) = get(n) {
                    checks.push_str(&format!("const _: () = assert!(core::mem::size_of::<{ty}>() == {v}usize, \"{n} mismatch\");\n"));
                }
            }
            if let Some(v) = get("MAXPARTITIONS") {
                checks.push_str(&format!("const _: () = assert!({v}usize <= 16, \"MAXPARTITIONS > 16: enlarge probe::Rec.parts\");\n"));
            }
            if get("DRVLISTDEV").is_none() {
                println!("cargo:warning=drvctl недоступен: PKNAME/TRAN могут быть пустыми");
            }
            eprintln!("nlsblk build: C probe OK, {} constants from headers", kv.len());
        }
        None => println!("cargo:warning=C probe не запустился: ioctl из _IOC fallback, drvctl отключён"),
    }

    let sym = resolve_getmntinfo(&out);
    eprintln!("nlsblk build: getmntinfo -> {sym}");
    consts.push_str(&format!(
        "extern \"C\" {{ #[link_name = \"{sym}\"] pub fn nb_getmntinfo(p: *mut *mut crate::ffi::raw::statvfs, flags: libc::c_int) -> libc::c_int; }}\n"));

    fs::write(out.join("consts.rs"), consts).unwrap();
    fs::write(out.join("checks.rs"), checks).unwrap();
}
