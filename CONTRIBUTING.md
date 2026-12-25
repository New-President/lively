# Contributing

[docs/BUILD.md](docs/BUILD.md) says how to build Lively, [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) how it works and
[docs/TESTING.md](docs/TESTING.md) how to test it.

## Behaviour

- The original's C# source on the branch `old-lively` decides how a feature behaves. Read it before you change one.
- Do not copy its faults. If you differ from it on purpose, add the reason to
  [ARCHITECTURE.md](docs/ARCHITECTURE.md#differences-from-upstream).
- When you add or change a behaviour, update its row in [PARITY.md](docs/PARITY.md) and name the test that proves it.

## Code

- Every `unsafe` block needs a `// SAFETY:` comment. Windows handles are closed by `Drop`.
- No stubs, no silent fallbacks, no tests that prove nothing.
- Versions of shared dependencies are in the `Cargo.toml` at the root. After a change of `Cargo.lock`, run
  `python scripts/third-party-licenses.py`.
- No new dependencies in `crates/lively-screensaver`: `Lively.scr` has no Rust runtime and must stay below 32 KB.

## Tests

- A test never touches an installed Lively, its data, the startup entries of Windows or the real desktop. It uses temporary
  folders and pipes of its own.
- A test that needs more is marked `#[ignore = "<reason>"]`.
- Before a pull request, run the [checks of every change](docs/TESTING.md#every-change).
