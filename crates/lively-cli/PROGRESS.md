# Command utility recovery progress

The inherited grammar, help renderer, command types and oracle fixtures are preserved. Recovered the IPC verification and corrected forwarding parity: upstream renders local parse/help diagnostics and still forwards the original arguments to the running core, so help/version/invalid arguments now do so too.

## Runtime contract

Cargo binary `Livelycu.exe`. `lively_cli::parse` and all command/option types remain public for core automation handling. `lively_cli::client::{core_running,send,run}` use the current-user/session Rust named pipe from lively-ipc. `send(pipe, Vec<String>)` sends existing CommandsService.AutomationCommand once, with 5-second connect and 10-second request deadlines. No arguments are modified and the client never starts a core.

Exit codes are explicit Rust behavior: 0 success/help/version, 1 parse usage error, 2 core absent, 3 IPC failure. Upstream did not provide these distinct diagnostics. When absent, upstream's warning text is retained.

## Coverage and limits

- `Lively.Common/CommandlineArgs.cs`, CommandLineParser 2.9.1 -> `grammar.rs`, `options.rs`, `help.rs`: 351 included oracle fixture cases plus hand-authored grammar/semantic/help tests.
- `Lively.Utility.Commandline/Program.cs` -> `client::{run,send,core_running}` and `main.rs`: five private-pipe tests cover unchanged argument forwarding (including Unicode/whitespace), help/version/rejected forwarding, absent core warning, failed core request and executable exit status.
- CLI-01/02/03/05 grammar/client portions are covered. Most CLI rows describe core-owned effects and remain outside this crate.
- CLI-04: Rust uses its own user/session pipe and does not identify or interoperate with an installed legacy .NET 1.x core. Keep the legacy-mutex/version row open; upstream transport incompatibility is already documented in docs/PARITY.md.
- Prior agent reported 70k oracle matches, but only the 351-case fixture is currently reproducible from repository artifacts; the larger claim has not been independently revalidated.

## Verification

Verified on 2026-12-16; all helper artifacts are built under `target-lively-cli`, two build jobs:

```text
cargo fmt -p lively-cli -p lively-watchdog -p lively-screensaver
exit 0
cargo clippy -p lively-cli -p lively-watchdog -p lively-screensaver --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 28.34s
cargo test -p lively-cli -p lively-watchdog -p lively-screensaver
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.29s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test crates\lively-cli\src\lib.rs - (line 4) ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
cargo build -p lively-cli -p lively-watchdog -p lively-screensaver --bins
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.36s
```

Final CLI total: 11 passed (10 integration, one doctest), zero failures/ignored; the grammar oracle test checks all 351 included cases. Four existing unused-workspace-dependency manifest warnings; no code warnings. Debug binary at `target-lively-cli/debug/Livelycu.exe`. No performance benchmark run.
