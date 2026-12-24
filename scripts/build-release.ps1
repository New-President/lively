#requires -Version 7.2
<#
.SYNOPSIS
Builds the release programs with short source paths.
.DESCRIPTION
Rust writes the path of a source file beside every check that can fail. The downloaded crates lie in
the user folder, so its name and 0.1 MB of repeated paths would be in the programs. Cargo cannot
shorten them by itself yet (its `trim-paths` is not stable).
.EXAMPLE
./scripts/build-release.ps1
.EXAMPLE
./scripts/build-release.ps1 -p lively-ui -j 4
#>
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$cargoHome = $env:CARGO_HOME ? $env:CARGO_HOME : (Join-Path $env:USERPROFILE '.cargo')
$packages = $args ? $args : @('--workspace')
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    cargo fetch --locked
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $flags = @(Get-ChildItem -Directory (Join-Path $cargoHome 'registry/src') |
        ForEach-Object { "'--remap-path-prefix=$($_.FullName)='" })
    # Added to the flags in .cargo/config.toml.
    cargo build --release --locked --config "target.x86_64-pc-windows-msvc.rustflags=[$($flags -join ',')]" @packages
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
