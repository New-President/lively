/// The icon and the details that Explorer and Task Manager show, as in upstream's
/// `ApplicationIcon`.
fn main() {
    let icon = "../lively-shell/assets/appicon.ico";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Only loaded once something needs them: counters for wallpapers, dialogs and updates.
        println!("cargo:rustc-link-arg-bin=Lively=delayimp.lib");
        for dll in [
            "comdlg32", "crypt32", "iphlpapi", "pdh", "propsys", "secur32", "setupapi",
        ] {
            println!("cargo:rustc-link-arg-bin=Lively=/DELAYLOAD:{dll}.dll");
        }
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "Lively Wallpaper")
            .set("FileDescription", "Lively Wallpaper")
            .compile()
            .expect("compile the icon and version resource");
    }
}
