use std::{collections::BTreeMap, fmt::Write as _, fs, io::Write as _, path::Path};

/// Compresses the texts of every language into the program: 1.2 MB of files are 0.3 MB there.
/// Every language has the texts in the order of the English keys, so the keys are there once.
fn pack_languages() {
    println!("cargo:rerun-if-changed=resources");
    let output = std::env::var("OUT_DIR").expect("OUT_DIR");
    let output = Path::new(&output);
    let read = |path: &Path| -> BTreeMap<String, String> {
        serde_json::from_slice(&fs::read(path).expect("read a language")).expect("parse a language")
    };
    let pack = |name: &str, texts: &[&str]| {
        assert!(texts.iter().all(|text| !text.contains('\0')), "{name}");
        let mut packed =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        packed
            .write_all(texts.join("\0").as_bytes())
            .expect("compress");
        fs::write(output.join(name), packed.finish().expect("compress")).expect("write");
    };
    let folder = Path::new("resources");
    let english = read(&folder.join("en-US.json"));
    let keys: Vec<&str> = english.keys().map(String::as_str).collect();
    pack("keys", &keys);
    let mut list = String::new();
    let mut files: Vec<_> = fs::read_dir(folder)
        .expect("list the languages")
        .map(|file| file.expect("list the languages").path())
        .collect();
    files.sort();
    for file in files {
        let culture = file.file_stem().expect("name").to_str().expect("name");
        let mut texts = read(&file);
        // An empty text is shown in English.
        let ordered: Vec<_> = keys
            .iter()
            .map(|key| texts.remove(*key).unwrap_or_default())
            .collect();
        assert!(
            texts.is_empty(),
            "not in en-US.json, but in {culture}: {texts:?}"
        );
        let ordered: Vec<&str> = ordered.iter().map(String::as_str).collect();
        pack(culture, &ordered);
        let _ = writeln!(
            list,
            "({culture:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{culture}\"))),"
        );
    }
    fs::write(output.join("languages.rs"), format!("&[{list}]")).expect("write");
}

fn main() {
    pack_languages();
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
            .set("ProductName", "Rustly Wallpaper")
            .set("FileDescription", "Rustly Wallpaper")
            .compile()
            .expect("compile the icon and version resource");
    }
    slint_build::compile_with_config(
        "ui/main.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .expect("compile Fluent UI");
}
