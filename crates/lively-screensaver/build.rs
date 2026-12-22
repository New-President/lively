//! A debug build links the standard library, which needs the static C runtime. With its own entry
//! point nothing else asks the linker for it. A release build takes nothing from these.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for library in ["libvcruntime", "libucrt"] {
            println!("cargo:rustc-link-arg-bins=/DEFAULTLIB:{library}");
        }
    }
}
