mod cli;
mod dev;
mod fs;
mod ffi;
mod out;
mod plist;
mod probe;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let o = match cli::parse(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("nlsblk: {e}\nTry 'nlsblk --help'.");
            std::process::exit(1);
        }
    };
    if o.help { cli::help(); return; }
    if o.version { println!("nlsblk 1.0.0 (NetBSD lsblk clone)"); return; }
    if o.list_columns { out::list_columns(); return; }
    let mut roots = dev::collect(&o);
    dev::filter(&mut roots, &o);
    out::render(&roots, &o);
}
