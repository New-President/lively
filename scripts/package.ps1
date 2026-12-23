#requires -Version 7.2
<#
.SYNOPSIS
Stages already built Rust executables with their runtime filenames.
.DESCRIPTION
Never builds. Takes a release build unless -Profile debug is given.
Creates a new directory without replacing an older package.
-Plan shows the source paths without writing any files. The package manifest records
input filenames and file hashes. It does not certify feature parity.
-Identity Rust (default) is a separate product: the app uses its own "Lively Wallpaper Rust"
data folder, temp cache and Run value. -Identity Upstream is a deliberate replacement of an
installed upstream Lively: the package carries Lively.identity beside Lively.exe, which makes
the app use upstream's data folder and Run value. Setup's /DRelease requires that marker and
/DSideBySide refuses it. Nothing is migrated or written outside the package.
VLC is left out by default, as in upstream's releases: the app offers its two VLC players once a
VLC is in plugins/vlc. -IncludeVlc ships it, with VLC and libVLC sharing that one folder.
mpv is left out too: the app plays with its own player and fetches mpv from the address in
installer/mpv-download.json for the few wallpapers that need it. The Microsoft DLLs that mpv
imports are staged, which is why mpv.exe is an input. -IncludeMpv ships mpv for use offline.
Release staging uses Visual Studio's dumpbin and x64 redistributable files to
ship app-local MSVC CRT dependencies for the supplied native payload.
#>
[CmdletBinding()]
param(
    [ValidateSet('debug', 'release')][string]$Profile = 'release',
    [string]$TargetDirectory,
    [string]$CoreExecutable,
    [string]$OutputDirectory,
    [switch]$NoBuild, # Accepted for old command lines; the script never builds.
    [string]$RuntimeDirectory,
    [ValidateSet('Rust', 'Upstream')][string]$Identity = 'Rust',
    [switch]$IncludeVlc,
    [switch]$IncludeMpv,
    [switch]$UseAgentTargets,
    [switch]$Plan
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = Split-Path -Parent $PSScriptRoot
if ($CoreExecutable) { $CoreExecutable = [IO.Path]::GetFullPath($CoreExecutable) }
if (-not $TargetDirectory) { $TargetDirectory = Join-Path $repo 'target' }
$TargetDirectory = [IO.Path]::GetFullPath($TargetDirectory)
if (-not $OutputDirectory) {
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
    $OutputDirectory = Join-Path $repo "dist/lively-rs-$Profile-$stamp"
}
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
$resources = Join-Path $repo 'crates/lively-ui/resources'
if ($OutputDirectory.StartsWith($resources + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'The package output cannot be inside the UI resources directory.'
}
$binaries = @(
    @{ Crate = 'lively-core'; Source = 'Lively.exe'; Name = 'Lively.exe' }
    @{ Crate = 'lively-ui'; Source = 'lively-ui.exe'; Name = 'Lively.UI.exe' }
    @{ Crate = 'lively-player-web'; Source = 'lively-player-web.exe'; Name = 'Lively.Player.Web.exe' }
    @{ Crate = 'lively-player-media'; Source = 'Lively_Player_Media.exe'; Name = 'Lively.Player.Media.exe' }
    @{ Crate = 'lively-cli'; Source = 'Livelycu.exe'; Name = 'Livelycu.exe' }
    @{ Crate = 'lively-cli'; Source = 'lively-watchdog.exe'; Name = 'Lively.Watchdog.exe' }
    @{ Crate = 'lively-cli'; Source = 'lively-screensaver.exe'; Name = 'Lively.scr' }
)
$files = foreach ($binary in $binaries) {
    $target = if ($UseAgentTargets) { Join-Path $repo "target-$($binary.Crate)" } else { $TargetDirectory }
    [pscustomobject]@{
        Source = if ($CoreExecutable -and $binary.Name -eq 'Lively.exe') { $CoreExecutable } else { Join-Path $target "$Profile/$($binary.Source)" }
        Destination = Join-Path $OutputDirectory $binary.Name
    }
}
if ($Plan) {
    [pscustomobject]@{ Profile = $Profile; Identity = $Identity; Output = $OutputDirectory; Files = @($files) }
    return
}
if (Test-Path -LiteralPath $OutputDirectory) { throw "Output already exists: $OutputDirectory. Choose a new directory." }
# Check every input before creating the package, so missing binaries fail visibly.
$required = @($files.Source) + @((Join-Path $resources 'en-US.json'), (Join-Path $repo 'LICENSE'), (Join-Path $repo 'docs/RUST_BUILD.md'), (Join-Path $repo 'docs/REWRITE_STATUS.md'))
$runtimeRequired = @('lively-ffmpeg.dll', 'plugins/mpv/mpv.exe')
if ($IncludeVlc) { $runtimeRequired += @('plugins/vlc/vlc.exe', 'libvlc/win-x64/libvlc.dll', 'libvlc/win-x64/libvlccore.dll', 'libvlc/win-x64/plugins') }
# The core unpacks the bundled wallpapers and themes from these zip folders on first run.
$bundleRequired = @('bundle/wallpapers', 'bundle/themes')
if ($Profile -eq 'release' -and -not $RuntimeDirectory) { $required += @(($runtimeRequired + $bundleRequired) | ForEach-Object { "-RuntimeDirectory/$_" }) }
if ($RuntimeDirectory) {
    $RuntimeDirectory = [IO.Path]::GetFullPath($RuntimeDirectory)
    $required += @($runtimeRequired | ForEach-Object { Join-Path $RuntimeDirectory $_ })
    $required += Join-Path $RuntimeDirectory 'THIRD_PARTY_NOTICES.txt'
    if ($Profile -eq 'release') { $required += @($bundleRequired | ForEach-Object { Join-Path $RuntimeDirectory $_ }) }
    # Refuse collisions: optional payload may never replace app binaries/resources.
    foreach ($entry in Get-ChildItem -LiteralPath $RuntimeDirectory -ErrorAction SilentlyContinue) {
        if ($entry.Name -notin @('plugins','libvlc','THIRD_PARTY_NOTICES.txt','bundle','licenses','lively-ffmpeg.dll')) { throw "Unexpected runtime payload entry: $($entry.Name)" }
    }
}
$missing = @($required | Where-Object { -not (Test-Path -LiteralPath $_) })
if ($missing.Count) { throw ("Missing required files:`n" + ($missing -join "`n")) }
# Both backends need the same VLC distribution. Validate every overlap before writing
# anything; preserve libVLC-only plugins and licences when merging the two payloads.
if ($IncludeVlc -and -not $RuntimeDirectory) { throw '-IncludeVlc requires -RuntimeDirectory.' }
$vlcFiles = @()
if ($IncludeVlc) {
    $libraryRoot = Join-Path $RuntimeDirectory 'libvlc/win-x64'
    $vlcRoot = Join-Path $RuntimeDirectory 'plugins/vlc'
    $vlcFiles = @(Get-ChildItem -LiteralPath $libraryRoot -File -Recurse | ForEach-Object {
        $relative = [IO.Path]::GetRelativePath($libraryRoot, $_.FullName)
        $existing = Join-Path $vlcRoot $relative
        if ((Test-Path -LiteralPath $existing) -and
            ((Get-FileHash -LiteralPath $_.FullName).Hash -ne (Get-FileHash -LiteralPath $existing).Hash)) {
            throw "VLC distributions differ at $relative. Supply matching VLC and libVLC versions."
        }
        [pscustomobject]@{ Source = $_.FullName; Relative = $relative }
    })
}
# Directory.CreateDirectory would silently accept an existing directory; New-Item refuses it.
$null = New-Item -ItemType Directory -Path $OutputDirectory
foreach ($file in $files) { Copy-Item -LiteralPath $file.Source -Destination $file.Destination }
Copy-Item -LiteralPath $resources -Destination (Join-Path $OutputDirectory 'resources') -Recurse
Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination (Join-Path $OutputDirectory 'LICENSE')
Copy-Item -LiteralPath (Join-Path $repo 'docs/RUST_BUILD.md') -Destination (Join-Path $OutputDirectory 'RUST_BUILD.md')
Copy-Item -LiteralPath (Join-Path $repo 'docs/REWRITE_STATUS.md') -Destination (Join-Path $OutputDirectory 'REWRITE_STATUS.md')
if ($RuntimeDirectory) {
    Get-ChildItem -LiteralPath $RuntimeDirectory |
        Where-Object Name -NotIn 'libvlc', 'plugins' |
        Copy-Item -Destination $OutputDirectory -Recurse
    # Licences only of what the package contains.
    Get-ChildItem -Path (Join-Path $OutputDirectory 'licenses/*') -File -ErrorAction SilentlyContinue |
        Where-Object { (-not $IncludeVlc -and $_.Name -like 'VLC-*') -or (-not $IncludeMpv -and $_.Name -match '^(mpv|Vulkan-Loader)-') } |
        Remove-Item
    $null = New-Item -ItemType Directory -Path (Join-Path $OutputDirectory 'plugins')
    Get-ChildItem -LiteralPath (Join-Path $RuntimeDirectory 'plugins') |
        Where-Object { ($IncludeVlc -or $_.Name -ne 'vlc') -and ($IncludeMpv -or $_.Name -ne 'mpv') } |
        Copy-Item -Destination (Join-Path $OutputDirectory 'plugins') -Recurse
    if (-not $IncludeMpv) {
        $null = New-Item -ItemType Directory -Path (Join-Path $OutputDirectory 'plugins/mpv')
        Copy-Item -LiteralPath (Join-Path $repo 'installer/mpv-download.json') -Destination (Join-Path $OutputDirectory 'plugins/mpv/download.json')
    }
    foreach ($file in $vlcFiles) {
        $destination = Join-Path $OutputDirectory "plugins/vlc/$($file.Relative)"
        if (-not (Test-Path -LiteralPath $destination)) {
            $null = New-Item -ItemType Directory -Path (Split-Path -Parent $destination) -Force
            Copy-Item -LiteralPath $file.Source -Destination $destination
        }
    }
    if ($IncludeVlc) {
        # Retain notices outside win-x64 too; none of this changes the caller's payload.
        Get-ChildItem -LiteralPath (Join-Path $RuntimeDirectory 'libvlc') |
            Where-Object Name -ne 'win-x64' |
            ForEach-Object {
                $noticeDir = Join-Path $OutputDirectory 'licenses/libvlc'
                $null = New-Item -ItemType Directory -Path $noticeDir -Force
                Copy-Item -LiteralPath $_.FullName -Destination $noticeDir -Recurse
            }
    }
}
Copy-Item -LiteralPath (Join-Path $repo 'installer/THIRD_PARTY.md') -Destination $OutputDirectory
if ($Profile -eq 'release') {
    . (Join-Path $repo 'installer/AppLocalCrt.ps1')
    $payload = @(Get-ChildItem -LiteralPath $OutputDirectory -File -Recurse | ForEach-Object {
        [pscustomobject]@{
            Source = $_.FullName
            Destination = [IO.Path]::GetRelativePath($OutputDirectory, $_.FullName)
        }
    })
    if (-not $IncludeMpv) {
        $payload += [pscustomobject]@{ Source = Join-Path $RuntimeDirectory 'plugins/mpv/mpv.exe'; Destination = 'plugins\mpv\mpv.exe' }
    }
    foreach ($file in Get-AppLocalCrtFiles $payload) {
        Copy-Item -LiteralPath $file.Source -Destination (Join-Path $OutputDirectory $file.Destination)
    }
}
# The marker the app reads (lively_common::identity::MARKER_FILE); absent means the Rust identity.
if ($Identity -eq 'Upstream') { Set-Content -LiteralPath (Join-Path $OutputDirectory 'Lively.identity') -Value 'upstream' -Encoding ascii }
$hashes = @(Get-ChildItem -LiteralPath $OutputDirectory -File -Recurse | Sort-Object FullName | ForEach-Object {
    [ordered]@{
        path = [IO.Path]::GetRelativePath($OutputDirectory, $_.FullName).Replace('\', '/')
        bytes = $_.Length
        sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    }
})
$manifest = [ordered]@{
    createdAt = [DateTimeOffset]::UtcNow.ToString('o')
    profile = $Profile
    identity = $Identity
    prebuiltInputs = $true
    vlc = [bool]$IncludeVlc
    mpv = [bool]$IncludeMpv
    appLocalCrt = $Profile -eq 'release'
    binaryInputs = @($files | ForEach-Object {
        [ordered]@{ name = [IO.Path]::GetFileName($_.Destination); source = [IO.Path]::GetFileName($_.Source) }
    })
    status = 'Development package; feature parity and the performance target remain under validation.'
    limitationsFile = 'REWRITE_STATUS.md'
    requirements = @('Windows x64', 'Evergreen WebView2 Runtime for web wallpapers') + @(if ($Profile -eq 'debug') {
        'Microsoft Visual C++ x64 runtime for dynamically linked native components'
    })
    optionalComponents = if ($RuntimeDirectory) { 'Native runtime payload supplied by caller; see THIRD_PARTY_NOTICES.txt. Model weights are separately licensed and not supplied automatically.' } else { 'Debug checkpoint: native optional runtimes absent.' }
    files = $hashes
}
$manifest | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $OutputDirectory 'package.json') -Encoding utf8
Write-Output "Package: $OutputDirectory"
