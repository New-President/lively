# icu_segmenter for Lively

[`icu_segmenter`](https://crates.io/crates/icu_segmenter) 2.4.0, which finds the places where
lines may break and where words end, with smaller word lists for Thai, Lao, Khmer, Burmese,
Chinese and Japanese: 1.5 instead of 3.0 MB in `Lively.UI.exe`. Slint uses it through parley.

The original lists carry a frequency for every word that the segmenter never reads. The files in
`data/` have the same words without it and share equal endings. They are read in place, so they
cost no memory and no time at the start.

Changes to the original, marked with "Not in the original crate":

- `src/provider/complex/words.rs`: reads the lists
- `src/provider/complex/dictionary.rs`, `src/complex/dictionary.rs`: one more kind of dictionary
- `src/complex/mod.rs`: the `new_dictionary` constructors use the files in `data/`
- `examples/pack_words.rs`: writes these files from the original lists and checks every word
- Left out: the original's tests, benchmarks and examples (22 MB)

`crates/lively-ui/tests/word_lists.rs` compares the breaks with those of the original lists.

For another version of the crate: copy its `src`, `LICENSE` and `Cargo.toml`, apply the changes
again and run `cargo run --release --example pack_words` in this folder.
