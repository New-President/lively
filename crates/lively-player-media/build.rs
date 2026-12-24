/// The newer heap gives memory back that is no longer used.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#;

/// Not every file needs these, so they are loaded when they are used.
const LATER: [&str; 7] = [
    "d3d11",
    "dcomp",
    "dxgi",
    "mfplat",
    "mfplay",
    "mfreadwrite",
    "mmdevapi",
];

/// The icon and the details that Explorer and Task Manager show, as in upstream's
/// `ApplicationIcon`.
fn main() {
    let icon = "../lively-shell/assets/appicon.ico";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "Lively Wallpaper")
            .set("FileDescription", "Lively Wallpaper Media Player")
            .set_manifest(MANIFEST)
            .compile()
            .expect("compile the icon and version resource");
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=delayimp.lib");
            for library in LATER {
                println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}.dll");
            }
        }
    }
}
