fn main() {
    println!("cargo:rerun-if-changed=src/gpu_probe.c");
    cc::Build::new()
        .file("src/gpu_probe.c")
        .compile("gpu_probe");
    println!("cargo:rustc-link-lib=gdi32");
    println!("cargo:rustc-link-lib=iphlpapi");
}
