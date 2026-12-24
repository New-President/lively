# tiff for Lively

[`tiff`](https://crates.io/crates/tiff) 0.11.3 with one changed line, marked with "Changed for
Lively" in `src/decoder/image.rs`: JPEG data in a TIFF file goes to the JPEG decoder as a slice
instead of a vector. The decoder is generic, so the original brings a second copy of all of it,
about 0.2 MB in each of `Lively.UI.exe` and `Lively.exe`.

For another version: copy its `src`, `LICENSE` and `Cargo.toml` and change this line again, or
drop this folder and its entry in the workspace's `Cargo.toml` if the original does it by then.
