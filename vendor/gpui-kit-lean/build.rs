use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-changed=assets/icons");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let icons_dir = manifest_dir.join("assets").join("icons");

    let mut entries: Vec<(String, String)> = Vec::new();
    for entry in fs::read_dir(&icons_dir).expect("read assets/icons directory") {
        let entry = entry.expect("read icon dir entry");
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("svg") {
            continue;
        }
        let file_name = entry
            .file_name()
            .into_string()
            .expect("icon filename must be valid UTF-8");
        let logical = format!("icons/{file_name}");
        let abs = path.to_string_lossy().replace('\\', "/");
        entries.push((logical, abs));
    }

    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut out = String::with_capacity(entries.len() * 128 + 256);
    out.push_str("pub(crate) const ICONS: &[(&str, &[u8])] = &[\n");
    for (logical, abs) in &entries {
        let _ = writeln!(out, "    ({logical:?}, include_bytes!({abs:?})),");
    }
    out.push_str("];\n\n");

    out.push_str("pub(crate) const ICON_PATHS: &[&str] = &[\n");
    for (logical, _) in &entries {
        let _ = writeln!(out, "    {logical:?},");
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("icons.rs"), out).expect("write generated icons.rs");
}
