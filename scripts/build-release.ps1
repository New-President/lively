# Builds the seven programs for a release, each on its own. In one `cargo build --workspace` every
# program would get the library features of all of them: 1 MB more in the web player alone.
param([string[]]$CargoArguments = @())
$ErrorActionPreference = 'Stop'
$programs = 'lively-core', 'lively-ui', 'lively-player-web', 'lively-player-media', 'lively-cli',
    'lively-watchdog', 'lively-screensaver'
foreach ($program in $programs) {
    cargo build --release --locked --bins --package $program @CargoArguments
    if ($LASTEXITCODE) { throw "$program was not built." }
}
