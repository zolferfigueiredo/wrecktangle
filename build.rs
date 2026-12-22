use std::path::Path;

/// Puts release-notes/*.json in one file for the app to show after an
/// update, in the shape of the Release workflow's latest.json.
fn gather_release_notes() {
    println!("cargo:rerun-if-changed=release-notes");
    let mut files: Vec<_> = std::fs::read_dir("release-notes")
        .expect("release-notes is in the source")
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    let notes: Vec<String> = files
        .iter()
        .map(|path| std::fs::read_to_string(path).expect("release notes are UTF-8"))
        .collect();
    let folder = std::env::var("OUT_DIR").expect("Cargo sets OUT_DIR");
    let json = format!("{{\"notes\":[{}]}}", notes.join(","));
    std::fs::write(Path::new(&folder).join("release-notes.json"), json)
        .expect("OUT_DIR is writable");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets");
    gather_release_notes();
    // Explicit include dir so GNU windres (used when cross-compiling from
    // Linux) finds the icon and manifest the same way rc.exe does on MSVC.
    embed_resource::compile(
        "assets/wrecktangle.rc",
        embed_resource::ParamsIncludeDirs(["assets"]),
    )
    .manifest_required()
    .unwrap();
}
