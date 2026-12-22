fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var("PROFILE").as_deref() == Ok("release")
    {
        // Fold duplicated code reached through the generated Slint bindings.
        println!("cargo:rustc-link-arg-bin=lively-ui=/OPT:ICF=8");
    }
    slint_build::compile_with_config(
        "ui/main.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .expect("compile Fluent UI");
}
