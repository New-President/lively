# Cargo crate names cannot contain dots; package the required upstream filename.
param([string]$Profile = 'release')
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$target = Join-Path $repo 'target-lively-ui'
$source = Join-Path $target "$Profile/lively-ui.exe"
if (-not (Test-Path -LiteralPath $source)) { throw "Build lively-ui in $target first" }
Copy-Item -LiteralPath $source -Destination (Join-Path $target "$Profile/Lively.UI.exe")
# UI-only development helper. The unified release script is /scripts/package.ps1.
$resourceDestination = Join-Path $target "$Profile/resources"
New-Item -ItemType Directory -Path $resourceDestination -Force | Out-Null
Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot '../resources') -Filter '*.json' -File |
    Copy-Item -Destination $resourceDestination -Force
