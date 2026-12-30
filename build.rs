// The translations of `locales/`, packed; and on Windows the program's icon in the .exe (the one
// the file manager and the taskbar show)
#[path = "src/po.rs"]
#[allow(dead_code)]
mod po;

/// `locales.rs` in the build's folder: every language's name and its texts, deflated.
fn pack_translations() {
    use std::io::Write;
    println!("cargo:rerun-if-changed=locales");
    println!("cargo:rerun-if-changed=src/po.rs");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo gives OUT_DIR"));
    let mut files: Vec<_> = std::fs::read_dir("locales").expect("locales/ is there").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "po")).collect();
    files.sort();
    let mut list = String::from("static PACKED: &[(&str, &[u8])] = &[\n");
    for f in &files {
        let name = f.file_stem().and_then(|s| s.to_str()).expect("a language's name").to_string();
        let text = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let entries = po::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        for e in entries.iter().filter(|e| e.usable()) {
            z.write_all(format!("{}\0{}\0{}\0", e.context, e.english, e.text).as_bytes()).expect("in memory");
        }
        std::fs::write(out.join(format!("{name}.z")), z.finish().expect("in memory")).expect("the build's folder can be written");
        list += &format!("    ({name:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.z\"))),\n");
    }
    std::fs::write(out.join("locales.rs"), list + "];\n").expect("the build's folder can be written");
}

fn main() {
    pack_translations();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // The GUI event loop runs on the main thread. Give its startup and
        // rendering calls the same stack headroom as on desktop Unix.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bin=tramo=/STACK:8388608");
        }
        let _ = embed_resource::compile("assets/windows/tramo.rc", embed_resource::NONE);
    }
    println!("cargo:rerun-if-changed=assets/windows/tramo.rc");
    println!("cargo:rerun-if-changed=assets/windows/tramo.manifest");
    println!("cargo:rerun-if-changed=assets/icons/app/tramo.ico");
}
