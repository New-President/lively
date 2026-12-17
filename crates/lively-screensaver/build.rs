//! The stub is copied alone into the Windows folder, so it must not need the
//! Visual C++ redistributable: link its runtime statically and keep only the
//! universal C runtime, which Windows ships.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for argument in [
            "/NODEFAULTLIB:msvcrt.lib",
            "/DEFAULTLIB:libcmt.lib",
            "/NODEFAULTLIB:libucrt.lib",
            "/DEFAULTLIB:ucrt.lib",
        ] {
            println!("cargo:rustc-link-arg-bins={argument}");
        }
    }
}
