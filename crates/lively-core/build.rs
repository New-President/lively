use std::io::Write as _;

/// Compresses the texts of all languages together: 66 KB of files are 20 KB in the program.
fn pack_languages() {
    println!("cargo:rerun-if-changed=resources");
    let mut files: Vec<_> = std::fs::read_dir("resources")
        .expect("list the languages")
        .map(|file| file.expect("list the languages").path())
        .filter(|file| {
            file.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    let mut packed = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    for file in files {
        let culture = file.file_stem().expect("name").to_str().expect("name");
        let texts = std::fs::read_to_string(&file).expect("read a language");
        assert!(!texts.contains('\0'), "{culture}");
        write!(packed, "{culture}\0{texts}\0").expect("compress");
    }
    let output = std::env::var("OUT_DIR").expect("OUT_DIR");
    std::fs::write(
        std::path::Path::new(&output).join("languages"),
        packed.finish().expect("compress"),
    )
    .expect("write");
}

/// The newer heap gives memory back that is no longer used, such as the megabytes that the counters
/// of a web wallpaper need.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#;

/// The icon and the details that Explorer and Task Manager show, as in upstream's
/// `ApplicationIcon`.
fn main() {
    pack_languages();
    let icon = "../lively-shell/assets/appicon.ico";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Only loaded once something needs them: counters for wallpapers, dialogs and updates.
        // `ws2_32` cannot be one of them. The standard library and other crates name it in two ways,
        // the linker describes only one half to the loader, and the first connection crashes.
        println!("cargo:rustc-link-arg-bin=Lively=delayimp.lib");
        for dll in [
            "bcrypt", "cfgmgr32", "comdlg32", "crypt32", "iphlpapi", "pdh", "propsys", "secur32",
        ] {
            println!("cargo:rustc-link-arg-bin=Lively=/DELAYLOAD:{dll}.dll");
        }
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "Lively Wallpaper")
            .set("FileDescription", "Lively Wallpaper")
            .set_manifest(MANIFEST)
            .compile()
            .expect("compile the icon and version resource");
    }
}
