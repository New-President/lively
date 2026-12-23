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
            .compile()
            .expect("compile the icon and version resource");
    }
}
