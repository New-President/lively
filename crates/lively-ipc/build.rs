fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Upstream files include a UTF-8 BOM. Keep those copies byte-identical and
    // strip only the encoding marker in build-directory inputs for protox.
    let directory = std::path::PathBuf::from(std::env::var_os("OUT_DIR").ok_or("OUT_DIR missing")?)
        .join("proto");
    std::fs::create_dir_all(&directory)?;
    let names = [
        "commands.proto",
        "display.proto",
        "settings.proto",
        "update.proto",
        "wallpaper.proto",
    ];
    let mut files = Vec::new();
    for name in names {
        let source = format!("proto/{name}");
        println!("cargo:rerun-if-changed={source}");
        let bytes = std::fs::read(source)?;
        let target = directory.join(name);
        std::fs::write(
            &target,
            bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes),
        )?;
        files.push(target);
    }
    let descriptors = protox::compile(files, [&directory])?;
    tonic_prost_build::configure().compile_fds(descriptors)?;
    Ok(())
}
