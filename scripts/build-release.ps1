#requires -Version 7.2
<#
.SYNOPSIS
Builds the seven programs for a release.
.DESCRIPTION
Each program is built on its own. In one `cargo build --workspace` every program would get the
library features of all of them: 1 MB more in the web player alone.
Source paths are shortened. Rust writes the path of a source file beside every check that can fail.
The downloaded crates lie in the user folder, so its name and 0.1 MB of repeated paths would be in
the programs. Cargo cannot shorten them by itself yet (its `trim-paths` is not stable).
.EXAMPLE
./scripts/build-release.ps1
.EXAMPLE
./scripts/build-release.ps1 -Programs lively-ui -CargoArguments '-j4'
#>
param(
    [string[]]$Programs = @('lively-core', 'lively-ui', 'lively-player-web', 'lively-player-media',
        'lively-cli', 'lively-watchdog', 'lively-screensaver'),
    [string[]]$CargoArguments = @()
)
$ErrorActionPreference = 'Stop'
# Cargo reads only one source of flags, and this variable comes first.
if ($env:RUSTFLAGS -or $env:CARGO_ENCODED_RUSTFLAGS) { throw 'Clear RUSTFLAGS: it replaces the flags of this build.' }
$cargoHome = $env:CARGO_HOME ? $env:CARGO_HOME : (Join-Path $env:USERPROFILE '.cargo')
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    # The folders of the crates exist only once they are downloaded.
    cargo fetch --locked
    if ($LASTEXITCODE) { throw 'The crates were not downloaded.' }
    $flags = @(Get-ChildItem -Directory (Join-Path $cargoHome 'registry/src') |
        ForEach-Object { "'--remap-path-prefix=$($_.FullName)='" })
    # Added to the flags in .cargo/config.toml.
    $config = "target.x86_64-pc-windows-msvc.rustflags=[$($flags -join ',')]"
    foreach ($program in $Programs) {
        cargo build --release --locked --bins --config $config --package $program @CargoArguments
        if ($LASTEXITCODE) { throw "$program was not built." }
    }
} finally {
    Pop-Location
}
