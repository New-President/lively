# Contributing to `lively-rs`

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/RUST_BUILD.md](docs/RUST_BUILD.md) before making changes.

## Reference and parity

- The C# source in `src/` (and on the `old-lively` branch) defines upstream Lively Wallpaper 2.2.1.0 behaviour. Read it before porting a feature, and do not edit `src/`.
- Port behaviour, not bugs. When you differ from upstream on purpose, state why in the pull request and record it in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#differences-from-upstream).
- Check [docs/PARITY.md](docs/PARITY.md), [docs/AUTOMATED_CHECKS.md](docs/AUTOMATED_CHECKS.md), and [docs/MANUAL_CHECKS.md](docs/MANUAL_CHECKS.md) for open work. When a row becomes `verified`, add its evidence line to [docs/PARITY_VERIFIED.md](docs/PARITY_VERIFIED.md).

## Code and safety rules

- Root `Cargo.toml` enforces `unsafe_op_in_unsafe_fn = "deny"`, `unused_must_use = "deny"`, and `clippy::undocumented_unsafe_blocks = "warn"`. Every `unsafe` block needs a `// SAFETY:` comment, and Win32 handles must be closed by `Drop`.
- Do not leave stubs, silent fallbacks, or tests that assert nothing. Leave out what does not work and state it clearly.
- Keep shared dependency versions in the root `Cargo.toml`. When `Cargo.lock` changes, update `installer/THIRD_PARTY.md` so `installer/tests/test_package.py` stays green.
- Keep new dependencies out of `crates/lively-screensaver`: `Lively.scr` has no Rust runtime and must stay at or under 32 KB.

## Test isolation

- Tests must never touch an installed Lively, `%LOCALAPPDATA%\Lively Wallpaper`, the Windows Run keys, or the live desktop wallpaper. Use temporary directories and private named pipes.
- Mark tests that spawn external processes, require extra runtimes/hardware, or modify the real desktop with `#[ignore = "<reason>"]`.
- Do not build or run tests while `bench/QUIET` exists: a benchmark measurement is running. A `bench/QUIET` file older than 25 minutes is stale (the collector lease is 20 minutes) and can be ignored.

## Before opening a pull request

Run the same checks that `.github/workflows/ci.yml` executes:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python -m unittest discover -s bench -p "test_*.py" -v
python -m unittest discover -s installer/tests -p "test_*.py" -v
```
