# resvg for Lively

Slint's window code always brings SVG support along, about 1 MB of it: a parser for all of SVG,
text in pictures, filters, and one more JPEG decoder. Lively and Slint's controls only show a
few icons made of paths and circles.

This crate has the part of [`resvg`](https://crates.io/crates/resvg)'s interface that Slint uses
and draws such icons with `zeno`, which draws the text anyway. Anything else in an SVG file is an
error that names it, so an icon cannot look wrong unnoticed. `crates/lively-ui/tests/icons.rs`
loads every icon that is built into the interface.

It can draw: `path` and `circle` in nested `g`, a solid fill and a stroke, and the blend mode
`multiply`.

The application never shows SVG files from outside.
