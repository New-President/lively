# Rules for agents working in this repository

- Read `docs/ARCHITECTURE.md` first. The C# in `src/` defines the behaviour;
  read the files your brief names before writing.
- Edit only the crates your brief assigns. Do not edit `src/`, the root
  `Cargo.toml`, `docs/ARCHITECTURE.md` or another agent's crate. If you need a
  change there, say so in your report.
- Do not commit, push, switch branches, stash or reset. The orchestrator commits.
- Build with your own target directory, so agents do not block each other:
  set `CARGO_TARGET_DIR=D:\lively-rs\target-<your crate>`.
  Cargo is at `%USERPROFILE%\.cargo\bin`; add it to PATH if it is missing.
- Quiet lock: while the file `bench/QUIET` exists, do not start cargo, rustc, tests
  or any other heavy work; read and edit instead, and check again later. Only the
  performance agent creates it, for at most 20 minutes, and it always removes it.
  A lock older than 25 minutes is stale: ignore it and say so in your report.
- The user's own Lively 2.2.1.0 is installed and running. Never stop, restart,
  reconfigure or write to it, to `%LOCALAPPDATA%\Lively Wallpaper`, to the
  registry Run keys, or to the desktop wallpaper. Tests use temp directories.
  A test that needs the real desktop is `#[ignore]` with the reason.
- No stubs presented as finished: no `todo!()`, no silent fallbacks, no tests
  that assert nothing. If something cannot be done, leave it out and report it.
- Port behaviour, not bugs. If you fix an upstream bug, list it in your report.
- Every `unsafe` block has a `// SAFETY:` comment. Handles are closed by `Drop`.
- Finish with `cargo fmt`, `cargo clippy -p <crate> --all-targets -- -D warnings`
  and `cargo test -p <crate>` passing.
- Report: what is done, each upstream behaviour covered (file -> Rust item),
  what is missing or differs, the test count, and the exact command output tail.
