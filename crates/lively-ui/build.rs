fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            // Fold duplicated code reached through the generated Slint bindings.
            println!("cargo:rustc-link-arg-bin=lively-ui=/OPT:ICF=8");
        }
        // Only loaded once something needs them: video thumbnails, file dialogs, screen readers
        // and downloads. Windows N has no Media Foundation, and the window opens there too.
        println!("cargo:rustc-link-arg-bin=lively-ui=delayimp.lib");
        for dll in [
            "comdlg32",
            "crypt32",
            "d3d11",
            "mfplat",
            "mfreadwrite",
            "propsys",
            "secur32",
            "uiautomationcore",
        ] {
            println!("cargo:rustc-link-arg-bin=lively-ui=/DELAYLOAD:{dll}.dll");
        }
    }
    let icon = "../lively-shell/assets/appicon.ico";
    println!("cargo:rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "Lively Wallpaper")
            .set("FileDescription", "Lively Wallpaper")
            .compile()
            .expect("compile the icon and version resource");
    }
    slint_build::compile_with_config(
        "ui/main.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .expect("compile Fluent UI");
}
