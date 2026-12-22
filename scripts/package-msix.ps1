#requires -Version 7.2
<#
.SYNOPSIS
Builds an x64 MSIX from a release staged by package.ps1 -Identity Upstream.
.DESCRIPTION
Uses the installed Windows SDK. Sign with -PfxPath and, when needed, set
LIVELY_MSIX_PFX_PASSWORD in the invoking process. No package or certificate
registration is performed. -Plan shows the inputs and layout without writing files.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [string]$OutputPath,
    [version]$Version,
    [string]$PfxPath,
    [switch]$Plan
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = Split-Path -Parent $PSScriptRoot
[xml]$manifest = Get-Content -Raw -LiteralPath (Join-Path $repo 'installer/AppxManifest.xml')
$identity = $manifest.Package.Identity
if (-not $Version) { $Version = [version]$identity.Version }
if ($Version.Major -lt 1 -or $Version.Revision -lt 0 -or
    @($Version.Major, $Version.Minor, $Version.Build, $Version.Revision).Where({ $_ -gt 65535 }).Count) {
    throw '-Version must contain four components in 0..65535 and a nonzero major version.'
}
$identity.Version = $Version.ToString()
$PackageDirectory = [IO.Path]::GetFullPath($PackageDirectory).TrimEnd('\')
if (-not $OutputPath) { $OutputPath = Join-Path $repo "dist/lively-$Version-x64.msix" }
$OutputPath = [IO.Path]::GetFullPath($OutputPath)
if ([IO.Path]::GetExtension($OutputPath) -ine '.msix' -or
    $OutputPath.StartsWith($PackageDirectory + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw '-OutputPath must be an .msix file outside the staged package.'
}
if ($PfxPath) { $PfxPath = [IO.Path]::GetFullPath($PfxPath) }

. (Join-Path $repo 'installer/AppLocalCrt.ps1')
# The screensaver stays at the root so its Inno sibling lookup cannot find Build\Lively.exe.
# With no Inno installation, it then uses the App AUMID when the core is running.
$rootFiles = @('Lively.UI.exe', 'Lively.scr', 'Lively.identity', 'onnxruntime.dll', 'onnxruntime_providers_shared.dll')
$assetNames = @('StoreLogo', 'Square150x150Logo', 'Square44x44Logo', 'Wide310x150Logo', 'SmallTile', 'LargeTile', 'SplashScreen')
$assets = Join-Path $repo 'src/Lively/Lively.UI.WinUI/Assets'
if ($Plan) {
    [pscustomobject]@{
        Stage = $PackageDirectory
        Output = $OutputPath
        Identity = $identity.Name
        Publisher = $identity.Publisher
        Version = $identity.Version
        Application = 'Build\Lively.exe'
        PackageRootFiles = $rootFiles + @('resources\', 'Assets\')
        Pfx = $PfxPath
    }
    return
}
if (Test-Path -LiteralPath $OutputPath) { throw "Output already exists: $OutputPath" }
if ($PfxPath -and -not (Test-Path -LiteralPath $PfxPath -PathType Leaf)) { throw "PFX file not found: $PfxPath" }
$stage = Get-Content -Raw -LiteralPath (Join-Path $PackageDirectory 'package.json') | ConvertFrom-Json -AsHashtable
if ($stage.profile -ne 'release' -or $stage.identity -ne 'Upstream') {
    throw 'Stage a release with package.ps1 -Identity Upstream.'
}
$required = $rootFiles | Where-Object { $_ -ne 'onnxruntime_providers_shared.dll' }
$required += @('Lively.exe', 'Lively.Player.Web.exe', 'Lively.Player.Media.exe', 'Lively.Watchdog.exe', 'Livelycu.exe',
    'resources\en-US.json', 'plugins\mpv\mpv.exe', 'plugins\vlc\vlc.exe')
foreach ($file in $required) {
    if (-not (Test-Path -LiteralPath (Join-Path $PackageDirectory $file) -PathType Leaf)) {
        throw "Staged file is missing: $file"
    }
}
if ((Get-Content -Raw -LiteralPath (Join-Path $PackageDirectory 'Lively.identity')).Trim() -cne 'upstream') {
    throw 'Lively.identity must contain upstream.'
}

function Get-SdkTool([string]$Name) {
    $inPath = Get-Command $Name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($inPath) { return $inPath.Source }
    $kits = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits/10/bin'
    $tools = Get-ChildItem -LiteralPath $kits -Directory |
        Where-Object Name -Match '^\d+\.\d+\.\d+\.\d+$' | Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "x64/$Name" }
    $tool = $tools | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    if (-not $tool) { throw "Install the Windows SDK with $Name." }
    $tool
}

$makeappx = Get-SdkTool 'makeappx.exe'
if ($PfxPath) { $signtool = Get-SdkTool 'signtool.exe' }
$crtStaged = $stage.Contains('appLocalCrt') -and $stage.appLocalCrt
$files = @(foreach ($file in Get-ChildItem -LiteralPath $PackageDirectory -File -Recurse) {
    $relative = [IO.Path]::GetRelativePath($PackageDirectory, $file.FullName)
    # The flat stage inventory no longer describes the remapped MSIX. MakeAppx writes its block map.
    if ($relative -eq 'package.json') { continue }
    $atRoot = $relative -in $rootFiles -or $relative.StartsWith('resources\', [StringComparison]::OrdinalIgnoreCase)
    if ($atRoot -or $relative -match "^$vcCrtPattern$") {
        [pscustomobject]@{ Source = $file.FullName; Destination = $relative }
    }
    if (-not $atRoot -or $relative -eq 'Lively.identity') {
        [pscustomobject]@{ Source = $file.FullName; Destination = "Build\$relative" }
    }
})
# Pre-CRT staging (including older release candidates) needs the import scan after remapping.
if (-not $crtStaged) { $files += @(Get-AppLocalCrtFiles $files) }
foreach ($name in $assetNames) {
    $files += [pscustomobject]@{ Source = Join-Path $assets "$name.scale-100.png"; Destination = "Assets\$name.png" }
}

$outputDirectory = Split-Path -Parent $OutputPath
$null = [IO.Directory]::CreateDirectory($outputDirectory)
$scratch = Join-Path $outputDirectory ('.msix-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $scratch
try {
    $manifestPath = Join-Path $scratch 'AppxManifest.xml'
    $manifest.Save($manifestPath)
    $mapPath = Join-Path $scratch 'mapping.txt'
    $map = @('[Files]', ('"{0}" "AppxManifest.xml"' -f $manifestPath))
    $map += @(foreach ($file in $files) { '"{0}" "{1}"' -f $file.Source, $file.Destination })
    Set-Content -LiteralPath $mapPath -Value $map -Encoding unicode
    $temporaryPackage = Join-Path $scratch 'lively.msix'
    & $makeappx pack /no /h SHA256 /f $mapPath /p $temporaryPackage
    if ($LASTEXITCODE -ne 0) { throw "MakeAppx failed (exit $LASTEXITCODE)." }
    if ($PfxPath) {
        $signArgs = @('sign', '/fd', 'SHA256', '/f', $PfxPath)
        if ($env:LIVELY_MSIX_PFX_PASSWORD) { $signArgs += @('/p', $env:LIVELY_MSIX_PFX_PASSWORD) }
        & $signtool @signArgs $temporaryPackage
        if ($LASTEXITCODE -ne 0) { throw "SignTool failed (exit $LASTEXITCODE)." }
    }
    [IO.File]::Move($temporaryPackage, $OutputPath)
} finally {
    # The scratch directory was created by this invocation. Remove only its known files.
    foreach ($name in 'AppxManifest.xml','mapping.txt','lively.msix') {
        $path = Join-Path $scratch $name
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    Remove-Item -LiteralPath $scratch
}
Write-Output "MSIX: $OutputPath"
