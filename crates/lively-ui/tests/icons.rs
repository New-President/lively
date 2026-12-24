//! `third_party/resvg` only draws what icons are made of. Every picture that is built into the
//! interface, by Lively or by Slint's own controls, has to be one of those: Slint leaves out a
//! picture that it cannot read, and only logs it.
use slint::Image;

/// The SVG pictures in the code that Slint generated from the interface.
fn built_in_pictures() -> Vec<Vec<u8>> {
    let code = std::fs::read_to_string(env!("SLINT_INCLUDE_GENERATED")).unwrap();
    let mut pictures = Vec::new();
    for resource in code.split("static SLINT_EMBEDDED_RESOURCE_").skip(1) {
        let start = resource.find('"').unwrap();
        // Pictures of Slint's controls are in the code itself, Lively's are files.
        let is_file = resource[..start].contains("include_bytes");
        let mut text = String::new();
        let mut characters = resource[start + 1..].chars();
        loop {
            match characters.next().unwrap() {
                '"' => break,
                '\\' => text.push(match characters.next().unwrap() {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    same @ ('"' | '\'' | '\\') => same,
                    other => panic!("\\{other}"),
                }),
                other => text.push(other),
            }
        }
        if !is_file {
            pictures.push(text.into_bytes());
        } else if text.ends_with(".svg") {
            pictures.push(std::fs::read(text).unwrap());
        }
    }
    pictures
}

#[test]
fn every_icon_of_the_interface_can_be_drawn() {
    let pictures = built_in_pictures();
    assert!(pictures.len() >= 20, "only {} found", pictures.len());
    for svg in pictures {
        let name = String::from_utf8_lossy(&svg).into_owned();
        let image = Image::load_from_svg_data(&svg).unwrap_or_else(|_| panic!("{name}"));
        let pixels = image.to_rgba8().unwrap();
        let seen = pixels.as_slice().iter().filter(|pixel| pixel.a > 100);
        assert!(seen.count() > 4, "nothing to see in {name}");
    }
}
