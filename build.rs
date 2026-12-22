use std::path::Path;

/// Puts release-notes/*.json in one file for the app to show after an
/// update, in the shape of the Release workflow's latest.json.
fn gather_release_notes(folder: &str) {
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
    let json = format!("{{\"notes\":[{}]}}", notes.join(","));
    std::fs::write(Path::new(folder).join("release-notes.json"), json)
        .expect("OUT_DIR is writable");
}

/// Writes the resource with the name, publisher and version that Windows
/// shows for the exe, as in the list of startup apps. The numbers leave out a
/// beta's suffix, as only digits fit there. The same texts as WeeJ's.
fn write_version_resource(folder: &str) {
    let var = |name: &str| std::env::var(name).expect("Cargo sets the package's version");
    let version = var("CARGO_PKG_VERSION");
    let numbers = ["MAJOR", "MINOR", "PATCH"].map(|part| var(&format!("CARGO_PKG_VERSION_{part}")));
    let numbers = format!("{},0", numbers.join(","));
    let resource = format!(
        r#"1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "zolfer.com"
            VALUE "FileDescription", "Wrecktangle"
            VALUE "FileVersion", "{version}"
            VALUE "LegalCopyright", "Copyright (c) 2026 Zolfer Figueiredo"
            VALUE "OriginalFilename", "wrecktangle.exe"
            VALUE "ProductName", "Wrecktangle"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 0x4b0
    END
END
"#
    );
    std::fs::write(Path::new(folder).join("version.rc"), resource).expect("OUT_DIR is writable");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets");
    let folder = std::env::var("OUT_DIR").expect("Cargo sets OUT_DIR");
    gather_release_notes(&folder);
    write_version_resource(&folder);
    // Explicit include dirs so GNU windres (used when cross-compiling from
    // Linux) finds the icon, the manifest and version.rc the same way rc.exe
    // does on MSVC.
    embed_resource::compile(
        "assets/wrecktangle.rc",
        embed_resource::ParamsIncludeDirs(["assets", folder.as_str()]),
    )
    .manifest_required()
    .unwrap();
}
