#requires -Version 7.2
<#
.SYNOPSIS
Runs Group B desktop, shell, watchdog, elevation, and installer parity checks inside Windows Sandbox.
.DESCRIPTION
Never modifies the host desktop, registry, or installed Lively. Maps the staged Rust package
(and optional Inno Setup installer) read-only into Windows Sandbox alongside a fresh output folder,
launches WindowsSandbox.exe with a generated .wsb manifest, waits for results.json, and prints
a per-row pass/fail summary. Use -Plan to generate and inspect the plan without launching Sandbox.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [string]$InstallerPath,
    [string]$WebView2Path,
    [string]$OutputDirectory,
    [string]$VerifyScript = 'sandbox-verify.ps1',
    [int]$TimeoutSeconds = 300,
    [switch]$Plan
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repo = Split-Path -Parent $PSScriptRoot
$PackageDirectory = [IO.Path]::GetFullPath($PackageDirectory)
$verifyScriptPath = Join-Path $PSScriptRoot $VerifyScript

if (-not (Test-Path -LiteralPath $verifyScriptPath -PathType Leaf)) {
    throw "Missing guest verification script: $verifyScriptPath"
}
if ($InstallerPath) {
    $InstallerPath = [IO.Path]::GetFullPath($InstallerPath)
}
if ($WebView2Path) {
    $WebView2Path = [IO.Path]::GetFullPath($WebView2Path)
}

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
if (-not $OutputDirectory) {
    $OutputDirectory = Join-Path $repo ".runs/sandbox-$stamp"
}
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)

$installedData = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'))
if ($OutputDirectory.Equals($installedData, [StringComparison]::OrdinalIgnoreCase) -or
    $OutputDirectory.StartsWith($installedData + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'OutputDirectory must be outside the installed Lively data directory.'
}

$wsbPath = Join-Path $OutputDirectory 'lively-parity.wsb'
$resultsPath = Join-Path $OutputDirectory 'results.json'
$doneMarker = Join-Path $OutputDirectory 'DONE.marker'

function New-WsbXml {
    param(
        [string]$PkgDir,
        [string]$ScriptsDir,
        [string]$OutDir,
        [string]$InstallerDir,
        [string]$InstallerLeaf,
        [string]$Wv2Dir
    )
    $escape = { param($s) [Security.SecurityElement]::Escape($s) }
    $installerFolderXml = ''
    $installerArg = ''
    if ($InstallerDir -and $InstallerLeaf) {
        $installerFolderXml = @"
    <MappedFolder>
      <HostFolder>$(& $escape $InstallerDir)</HostFolder>
      <SandboxFolder>C:\LivelySandbox\installer</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
"@
        $installerArg = " -InstallerPath `"C:\LivelySandbox\installer\$InstallerLeaf`""
    }
    $wv2FolderXml = ''
    $wv2Arg = ''
    if ($Wv2Dir) {
        $wv2FolderXml = @"
    <MappedFolder>
      <HostFolder>$(& $escape $Wv2Dir)</HostFolder>
      <SandboxFolder>C:\LivelySandbox\webview2</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
"@
        $wv2Arg = " -WebView2Path `"C:\LivelySandbox\webview2`""
    }

    $logonCmd = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"C:\LivelySandbox\scripts\$VerifyScript`" -PackageDirectory `"C:\LivelySandbox\package`" -OutputDirectory `"C:\LivelySandbox\out`"$installerArg$wv2Arg"

    return @"
<Configuration>
  <VGpu>Enable</VGpu>
  <Networking>Disable</Networking>
  <AudioInput>Disable</AudioInput>
  <VideoInput>Disable</VideoInput>
  <ProtectedClient>Enable</ProtectedClient>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <MappedFolders>
    <MappedFolder>
      <HostFolder>$(& $escape $PkgDir)</HostFolder>
      <SandboxFolder>C:\LivelySandbox\package</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
    <MappedFolder>
      <HostFolder>$(& $escape $ScriptsDir)</HostFolder>
      <SandboxFolder>C:\LivelySandbox\scripts</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
    <MappedFolder>
      <HostFolder>$(& $escape $OutDir)</HostFolder>
      <SandboxFolder>C:\LivelySandbox\out</SandboxFolder>
      <ReadOnly>false</ReadOnly>
    </MappedFolder>
$installerFolderXml$wv2FolderXml  </MappedFolders>
  <LogonCommand>
    <Command>$(& $escape $logonCmd)</Command>
  </LogonCommand>
</Configuration>
"@
}

$installerDir = if ($InstallerPath) { Split-Path -Parent $InstallerPath } else { '' }
$installerLeaf = if ($InstallerPath) { Split-Path -Leaf $InstallerPath } else { '' }
$wsbXml = New-WsbXml -PkgDir $PackageDirectory -ScriptsDir $PSScriptRoot -OutDir $OutputDirectory -InstallerDir $installerDir -InstallerLeaf $installerLeaf -Wv2Dir $WebView2Path

$sandboxExe = Join-Path $env:SystemRoot 'System32\WindowsSandbox.exe'
$sandboxAvailable = Test-Path -LiteralPath $sandboxExe -PathType Leaf

if ($Plan) {
    [pscustomobject]@{
        PackageDirectory = $PackageDirectory
        InstallerPath    = $InstallerPath
        OutputDirectory  = $OutputDirectory
        WsbPath          = $wsbPath
        SandboxExe       = $sandboxExe
        SandboxAvailable = $sandboxAvailable
        WsbPreview       = $wsbXml
    }
    return
}

foreach ($required in @('Lively.exe', 'Livelycu.exe', 'Lively.Watchdog.exe', 'Lively.Player.Media.exe')) {
    $candidate = Join-Path $PackageDirectory $required
    if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
        throw "Missing required staged binary: $candidate"
    }
}
if ($InstallerPath -and -not (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
    throw "InstallerPath does not exist: $InstallerPath"
}
if (-not $sandboxAvailable) {
    throw "WindowsSandbox.exe not found at $sandboxExe. Enable the Windows Sandbox optional feature or run sandbox-verify.ps1 inside a disposable VM with -AllowNonSandbox."
}

$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
Set-Content -LiteralPath $wsbPath -Value $wsbXml -Encoding utf8

Write-Host "Launching Windows Sandbox: $wsbPath"
$proc = Start-Process -FilePath $sandboxExe -ArgumentList @("`"$wsbPath`"") -PassThru

$deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
while (-not (Test-Path -LiteralPath $doneMarker -PathType Leaf)) {
    if ([DateTime]::UtcNow -ge $deadline) {
        throw "Timed out after ${TimeoutSeconds}s waiting for $doneMarker. Check $OutputDirectory\transcript.log."
    }
    Start-Sleep -Seconds 2
}

if (-not (Test-Path -LiteralPath $resultsPath -PathType Leaf)) {
    throw "Sandbox completed without writing $resultsPath. Check $OutputDirectory\transcript.log."
}

$report = Get-Content -LiteralPath $resultsPath -Raw | ConvertFrom-Json
$passed = @($report.results | Where-Object { $_.status -eq 'PASS' }).Count
$failed = @($report.results | Where-Object { $_.status -eq 'FAIL' }).Count
$skipped = @($report.results | Where-Object { $_.status -eq 'SKIP' }).Count

$report.results | Format-Table -AutoSize row, status, detail
Write-Host "Summary: $passed passed, $failed failed, $skipped skipped (output: $OutputDirectory)"

if ($failed -gt 0) {
    exit 1
}
