//! The stub has to start from the Windows folder of a clean machine.
#![cfg(all(windows, target_env = "msvc"))]

use std::path::{Path, PathBuf};

fn read_u16(image: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes(image[at..at + 2].try_into().unwrap()))
}

fn read_u32(image: &[u8], at: usize) -> usize {
    u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) as usize
}

/// The DLLs named by the import table and the delay-load table of a 64-bit image.
fn imported_libraries(image: &[u8]) -> Vec<String> {
    let pe = read_u32(image, 0x3C);
    assert_eq!(&image[pe..pe + 4], b"PE\0\0");
    let sections = read_u16(image, pe + 6);
    let optional_size = read_u16(image, pe + 20);
    let optional = pe + 24;
    assert_eq!(read_u16(image, optional), 0x20B, "a PE32+ image");
    let section_table = optional + optional_size;
    let rva_to_offset = |rva: usize| {
        (0..sections)
            .map(|index| section_table + index * 40)
            .find_map(|section| {
                let virtual_size = read_u32(image, section + 8).max(read_u32(image, section + 16));
                let start = read_u32(image, section + 12);
                (rva >= start && rva < start + virtual_size)
                    .then(|| rva - start + read_u32(image, section + 20))
            })
            .expect("an address inside a section")
    };
    let text = |rva: usize| {
        let at = rva_to_offset(rva);
        let end = image[at..].iter().position(|&b| b == 0).unwrap();
        String::from_utf8_lossy(&image[at..at + end]).to_ascii_lowercase()
    };
    let directories = optional + 112;
    let mut names = Vec::new();
    // (directory index, descriptor size, offset of the name inside a descriptor)
    for (index, size, name_at) in [(1, 20, 12), (13, 32, 4)] {
        let table = read_u32(image, directories + index * 8);
        if table == 0 {
            continue;
        }
        let mut descriptor = rva_to_offset(table);
        loop {
            let name = read_u32(image, descriptor + name_at);
            if name == 0 {
                break;
            }
            names.push(text(name));
            descriptor += size;
        }
    }
    names
}

fn system_directory() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32")
}

#[test]
// PARITY: SCR2-09 (imports), SCR2-06 (an unknown argument does nothing).
fn needs_no_redistributable_and_ignores_unknown_arguments() {
    let path = env!("CARGO_BIN_EXE_lively-screensaver");
    let image = std::fs::read(path).unwrap();
    let libraries = imported_libraries(&image);
    assert!(
        libraries.iter().any(|name| name == "kernel32.dll"),
        "the import table was not read: {libraries:?}"
    );
    for name in &libraries {
        for forbidden in ["vcruntime", "msvcp", "msvcr", "concrt", "vcomp"] {
            assert!(!name.starts_with(forbidden), "imports {name}");
        }
        // Only what Windows itself ships: api sets resolve in the loader, the
        // rest has to be a file of the system folder.
        assert!(
            name.starts_with("api-ms-win-") || system_directory().join(name).is_file(),
            "{name} is not part of Windows"
        );
    }
    let status = std::process::Command::new(path).arg("/x").status().unwrap();
    assert!(status.success());
}

/// The file alone, in an empty folder, with nothing but the system folder on
/// the search path, as when it is copied to the Windows folder. A missing
/// library would end the process with a loader error instead of exit code 0.
#[test]
// PARITY: SCR2-09 (the file runs alone).
fn runs_alone_with_only_the_system_folder_on_the_path() {
    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let folder = Folder(std::env::temp_dir().join(format!(
        "lively-scr-alone-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )));
    std::fs::create_dir(&folder.0).unwrap();
    let copy = folder.0.join("Lively.scr");
    std::fs::copy(env!("CARGO_BIN_EXE_lively-screensaver"), &copy).unwrap();
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1);
    let status = std::process::Command::new(Path::new(&copy))
        .arg("/x")
        .env_clear()
        .env("SystemRoot", std::env::var_os("SystemRoot").unwrap())
        .env("PATH", system_directory())
        .current_dir(&folder.0)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0), "{status:?}");
}
