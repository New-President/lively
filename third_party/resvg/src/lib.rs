//! The part of resvg that Slint uses, for simple icons. See README.md.
#![forbid(unsafe_code)]

pub mod tiny_skia;
pub mod usvg;

use usvg::{Paint, Shape};
use zeno::{Mask, Style};

/// Where parts of a stroke overlap, zeno adds up how much of a pixel each covers. In a finer mask
/// this only happens at the rims of the overlap.
const FINER: usize = 4;

/// Draws the picture over what is in `target`.
pub fn render(
    tree: &usvg::Tree,
    transform: tiny_skia::Transform,
    target: &mut tiny_skia::PixmapMut<'_>,
) {
    let finer = FINER as f32;
    let transform = tree
        .view
        .then_scale(transform.across * finer, transform.down * finer);
    let (width, height) = (target.width as usize * FINER, target.height as usize * FINER);
    let mut mask = Vec::new();
    for Shape {
        path,
        paint,
        multiply,
    } in &tree.shapes
    {
        let (style, color): (Style, _) = match paint {
            Paint::Fill(color, rule) => ((*rule).into(), color),
            Paint::Stroke(color, stroke) => ((*stroke).into(), color),
        };
        mask.clear();
        mask.resize(width * height, 0);
        Mask::new(path)
            .style(style)
            .transform(Some(transform))
            .size(width as u32, height as u32)
            .render_into(&mut mask, None);
        for (i, pixel) in target.pixels.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % target.width as usize, i / target.width as usize);
            let coverage: u32 = (0..FINER)
                .flat_map(|row| &mask[(y * FINER + row) * width + x * FINER..][..FINER])
                .map(|part| u32::from(*part))
                .sum();
            if coverage != 0 {
                let whole = 255.0 * finer * finer;
                blend(pixel, *color, coverage as f32 / whole, *multiply);
            }
        }
    }
}

/// Colours are multiplied by their opacity, as everywhere in Slint.
fn blend(pixel: &mut [u8], color: [f32; 4], coverage: f32, multiply: bool) {
    let source = color.map(|part| part * coverage);
    let below = [pixel[0], pixel[1], pixel[2], pixel[3]].map(|part| f32::from(part) / 255.0);
    for i in 0..4 {
        let result = if multiply && i < 3 {
            source[i] * below[i] + source[i] * (1.0 - below[3]) + below[i] * (1.0 - source[3])
        } else {
            source[i] + below[i] * (1.0 - source[3])
        };
        pixel[i] = (result * 255.0).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(svg: &str, width: u32, height: u32, scale: f32) -> Vec<u8> {
        let tree = usvg::Tree::from_data(svg.as_bytes(), &Default::default()).unwrap();
        let mut pixels = vec![0; width as usize * height as usize * 4];
        let mut target = tiny_skia::PixmapMut::from_bytes(&mut pixels, width, height).unwrap();
        let transform = tiny_skia::Transform::from_scale(scale, scale);
        render(&tree, transform, &mut target);
        pixels
    }

    #[test]
    fn the_view_box_fills_the_picture_and_strokes_grow_with_it() {
        // A square of 2 x 2 in the middle of 4 x 4, moved by the view box.
        let square = r##"<svg xmlns="x" viewBox="10 -4 4 4" width="8px" height="8">
            <path fill="#ff0000" d="M11-3h2v2h-2z"/></svg>"##;
        for scale in [1, 2] {
            let side = 8 * scale;
            let pixels = draw(square, side, side, scale as f32);
            for (i, pixel) in pixels.chunks(4).enumerate() {
                let (x, y) = (i as u32 % side, i as u32 / side);
                let inside = |at| (side / 4..side * 3 / 4).contains(&at);
                let expected = if inside(x) && inside(y) { 255 } else { 0 };
                assert_eq!(pixel, [expected, 0, 0, expected], "{x} {y}");
            }
        }
        let line = r##"<svg viewBox="0 0 4 4" width="4" height="4" fill="none" stroke="#00f"
            stroke-width="2"><path d="M0 2h4"/></svg>"##;
        let pixels = draw(line, 8, 8, 2.0);
        let rows: Vec<_> = pixels.chunks(32).map(|row| row[3]).collect();
        assert_eq!(rows, [0, 0, 255, 255, 255, 255, 0, 0]);
    }

    #[test]
    fn repeated_arcs_need_no_letter() {
        // Two half circles make a whole one, whatever separates the numbers.
        let circle = |path| {
            format!(
                r##"<svg viewBox="0 0 8 8" width="8" height="8"><path d="{path}"/></svg>"##
            )
        };
        let expected = draw(&circle("M1 4A3 3 0 0 1 7 4A3 3 0 0 1 1 4"), 8, 8, 1.0);
        assert_eq!(expected[(4 * 8 + 4) * 4 + 3], 255);
        for path in [
            "M1 4a3 3 0 0 1 6 0 3 3 0 0 1-6 0",
            "M1 4a3 3 0 016 0,3,3 0 01-6 0z",
        ] {
            assert_eq!(draw(&circle(path), 8, 8, 1.0), expected, "{path}");
        }
    }

    #[test]
    fn colours_that_multiply_darken_each_other() {
        let shape = |color| {
            format!(
                r##"<g style="mix-blend-mode:multiply"><path fill="{color}" d="M0 0h1v1H0z"/></g>"##
            )
        };
        let svg = |inner| format!(r#"<svg viewBox="0 0 1 1" width="1" height="1">{inner}</svg>"#);
        assert_eq!(draw(&svg(shape("#ff8000")), 1, 1, 1.0), [255, 128, 0, 255]);
        let both = shape("#ff8000") + &shape("#808080");
        assert_eq!(draw(&svg(both), 1, 1, 1.0), [128, 64, 0, 255]);
    }

    #[test]
    fn half_transparent_colours_are_premultiplied() {
        let svg = r##"<svg viewBox="0 0 1 1" width="1" height="1">
            <path fill="#ff0000" fill-opacity="0.5" d="M0 0h1v1H0z"/></svg>"##;
        assert_eq!(draw(svg, 1, 1, 1.0), [128, 0, 0, 128]);
    }

    #[test]
    fn what_cannot_be_drawn_is_an_error_that_names_it() {
        for (part, name) in [
            (r#"<text>a</text>"#, "text"),
            (r#"<path transform="scale(2)" d="M0 0z"/>"#, "transform"),
            (r#"<path fill="url(#a)" d="M0 0z"/>"#, "url(#a)"),
            (r#"<path d="M0 0 nonsense"/>"#, "nonsense"),
            (r#"<g opacity=".5"/>"#, "opacity"),
            (r#"<g style="filter:none"/>"#, "filter"),
            (
                r#"<g style="mix-blend-mode:multiply"><path d="M0 0z"/><path d="M0 0z"/></g>"#,
                "mix-blend-mode",
            ),
        ] {
            let svg = format!(r#"<svg viewBox="0 0 1 1" width="1" height="1">{part}</svg>"#);
            let error = usvg::Tree::from_data(svg.as_bytes(), &Default::default())
                .err()
                .unwrap_or_else(|| panic!("{part} was accepted"));
            assert!(error.to_string().contains(name), "{error}");
        }
    }
}
