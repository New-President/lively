<#
.SYNOPSIS
Runs desktop, shell, watchdog, elevation, and installer parity checks inside Windows Sandbox.
.DESCRIPTION
Never modifies the host desktop, registry, or installed Lively. Maps the staged Rust package
(and optional Inno Setup installer, WebView2 runtime, and sandbox_rpc tool) read-only into
Windows Sandbox alongside a fresh output folder, launches Windows Sandbox with a generated .wsb
manifest, waits for DONE.marker + results.json, validates expected row IDs and candidate binary
SHA-256 hashes, and prints a per-row pass/fail summary. Use -Plan to inspect without launching.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [string]$InstallerPath,
    [string]$WebView2Path,
    [string]$RpcToolPath,
    [string]$OutputDirectory,
    [string]$VerifyScript = 'sandbox-verify.ps1',
    [string[]]$Only = @(),
    [string[]]$ExpectedRows = @(),
    [int]$TimeoutSeconds = 300,
    [switch]$Plan
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

. (Join-Path $PSScriptRoot 'sandbox-common.ps1')

$repo = Split-Path -Parent $PSScriptRoot
$PackageDirectory = [IO.Path]::GetFullPath($PackageDirectory)
$verifyScriptPath = Join-Path $PSScriptRoot $VerifyScript

if (-not (Test-Path -LiteralPath $verifyScriptPath -PathType Leaf)) {
    throw "Missing guest verification script: $verifyScriptPath"
}

$Only = @($Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
$ExpectedRows = @($ExpectedRows | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })

# Per-script required inputs and default expected row IDs
$scriptMeta = @{
    'sandbox-verify.ps1' = @{
        NeedsRpc       = $true
        NeedsInstaller = $false
        Rows           = @()
    }
    'sandbox-verify-part2.ps1' = @{
        NeedsRpc       = $false
        NeedsInstaller = $false
        Rows           = @('TRAY-25')
    }
    'sandbox-verify-part2-b.ps1' = @{
        NeedsRpc       = $false
        NeedsInstaller = $false
        Rows           = @('TRAY-01','START-25','WDOG-06','TRAY-13','PROP-37','DESK-10','DESK-17','DESK-24','SET-57','PAUSE-23','INP-02','INP-03','INP-09','SCR-17','SCR-18')
    }
    'sandbox-verify-part2-c.ps1' = @{
        NeedsRpc       = $false
        NeedsInstaller = $true
        Rows           = @('INST-01','INST-03','INST-11','START-13','FIRST-25','WEB-13')
    }
    'sandbox-verify-part2-d.ps1' = @{
        NeedsRpc       = $true
        NeedsInstaller = $false
        Rows           = @('SET-42','TRAY-03','TRAY-24','SET-03','THEME-03','SET-55','L10N-05')
    }
    'sandbox-verify-part2-d2.ps1' = @{
        NeedsRpc       = $true
        NeedsInstaller = $false
        Beside         = @('Lively.TestUpdater.exe', 'sample_lib29.mp4')
        Rows           = @('START-15','TRAY-17','UI-56','LIB-14','PIC-03','LIB-29')
    }
    'sandbox-verify-win11.ps1' = @{
        NeedsRpc       = $false
        NeedsInstaller = $false
        Rows           = @('UI-02','THEME-14','DESK-01','NP-01')
    }
    'sandbox-verify-gsmtc.ps1' = @{
        NeedsRpc       = $true
        NeedsInstaller = $true
        NeedsWebView2  = $true
        Beside         = @('gsmtc_publisher.exe')
        Rows           = @('NP-01','NP-03','SCR-05')
    }
}

$meta = $scriptMeta[$VerifyScript]
if ($meta) {
    if ($meta.NeedsRpc -and -not $RpcToolPath) {
        throw "$VerifyScript requires -RpcToolPath (path to sandbox_rpc.exe)."
    }
    if ($meta['NeedsWebView2'] -and -not $WebView2Path) {
        throw "$VerifyScript requires -WebView2Path (a fixed WebView2 runtime folder)."
    }
    if ($meta.NeedsInstaller -and -not $InstallerPath) {
        throw "$VerifyScript requires -InstallerPath (path to candidate Inno Setup installer)."
    }
}

if ($InstallerPath) { $InstallerPath = [IO.Path]::GetFullPath($InstallerPath) }
if ($WebView2Path)  { $WebView2Path  = [IO.Path]::GetFullPath($WebView2Path) }
if ($RpcToolPath)   { $RpcToolPath   = [IO.Path]::GetFullPath($RpcToolPath) }

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$nonce = [Guid]::NewGuid().ToString('N').Substring(0, 8)
if (-not $OutputDirectory) {
    $OutputDirectory = Join-Path $repo ".runs/sandbox-$stamp-$nonce"
}
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)

$installedData = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'))
if ($OutputDirectory.Equals($installedData, [StringComparison]::OrdinalIgnoreCase) -or
    $OutputDirectory.StartsWith($installedData + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'OutputDirectory must be outside the installed Lively data directory.'
}

$wsbPath     = Join-Path $OutputDirectory 'lively-parity.wsb'
$resultsPath = Join-Path $OutputDirectory 'results.json'
$doneMarker  = Join-Path $OutputDirectory 'DONE.marker'

if (-not $Plan -and ((Test-Path -LiteralPath $resultsPath) -or (Test-Path -LiteralPath $doneMarker))) {
    throw "OutputDirectory '$OutputDirectory' already contains previous run output (results.json or DONE.marker). Pass a fresh directory."
}

function New-WsbXml {
    param(
        [string]$PkgDir,
        [string]$ScriptsDir,
        [string]$OutDir,
        [string]$InstallerDir,
        [string]$InstallerLeaf,
        [string]$Wv2Dir,
        [string]$RpcDir,
        [string]$RpcLeaf,
        [string[]]$OnlyRows
    )
    $escape = { param($s) [Security.SecurityElement]::Escape($s) }
    $extraFolders = ''
    $extraArgs = ''
    if ($InstallerDir -and $InstallerLeaf) {
        $extraFolders += @"
    <MappedFolder>
      <HostFolder>$(& $escape $InstallerDir)</HostFolder>
      <SandboxFolder>C:\LivelySandbox\installer</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
"@
        $extraArgs += " -InstallerPath `"C:\LivelySandbox\installer\$InstallerLeaf`""
    }
    if ($Wv2Dir) {
        $extraFolders += @"
    <MappedFolder>
      <HostFolder>$(& $escape $Wv2Dir)</HostFolder>
      <SandboxFolder>C:\LivelySandbox\webview2</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
"@
        $extraArgs += " -WebView2Path `"C:\LivelySandbox\webview2`""
    }
    if ($RpcDir -and $RpcLeaf) {
        $extraFolders += @"
    <MappedFolder>
      <HostFolder>$(& $escape $RpcDir)</HostFolder>
      <SandboxFolder>C:\LivelySandbox\tools</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
"@
        $extraArgs += " -RpcToolPath `"C:\LivelySandbox\tools\$RpcLeaf`""
    }
    if ($OnlyRows -and $OnlyRows.Count -gt 0) {
        $joined = ($OnlyRows -join ',')
        $extraArgs += " -Only $joined"
    }

    $logonCmd = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"C:\LivelySandbox\scripts\$VerifyScript`" -PackageDirectory `"C:\LivelySandbox\package`" -OutputDirectory `"C:\LivelySandbox\out`"$extraArgs"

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
$extraFolders  </MappedFolders>
  <LogonCommand>
    <Command>$(& $escape $logonCmd)</Command>
  </LogonCommand>
</Configuration>
"@
}

# A script refuses to start with a parameter it does not know, and nobody sees that inside the Sandbox.
$knows = (Get-Command $verifyScriptPath).Parameters
if (-not $knows.ContainsKey('InstallerPath')) { $InstallerPath = '' }
if (-not $knows.ContainsKey('WebView2Path')) { $WebView2Path = '' }
if (-not $knows.ContainsKey('RpcToolPath')) { $RpcToolPath = '' }
if ($Only -and -not $knows.ContainsKey('Only')) { throw "$VerifyScript has no -Only." }

$installerDir  = if ($InstallerPath) { Split-Path -Parent $InstallerPath } else { '' }
$installerLeaf = if ($InstallerPath) { Split-Path -Leaf $InstallerPath } else { '' }
$rpcDir        = if ($RpcToolPath)   { Split-Path -Parent $RpcToolPath } else { '' }
$rpcLeaf       = if ($RpcToolPath)   { Split-Path -Leaf $RpcToolPath } else { '' }
$wsbXml = New-WsbXml -PkgDir $PackageDirectory -ScriptsDir $PSScriptRoot -OutDir $OutputDirectory `
    -InstallerDir $installerDir -InstallerLeaf $installerLeaf -Wv2Dir $WebView2Path `
    -RpcDir $rpcDir -RpcLeaf $rpcLeaf -OnlyRows $Only

$wsbCmd = Get-Command 'wsb.exe' -ErrorAction SilentlyContinue
$useWsb = $false
$sandboxExe = ''
$sandboxAvailable = $false
if ($wsbCmd -and (Test-Path -LiteralPath $wsbCmd.Source -PathType Leaf)) {
    $sandboxExe = $wsbCmd.Source
    $useWsb = $true
    $sandboxAvailable = $true
} else {
    $legacyExe = Join-Path $env:SystemRoot 'System32\WindowsSandbox.exe'
    if (Test-Path -LiteralPath $legacyExe -PathType Leaf) {
        $sandboxExe = $legacyExe
        $sandboxAvailable = $true
    }
}

$requiredRows = @()
if ($ExpectedRows.Count -gt 0) {
    $requiredRows = $ExpectedRows
} elseif ($Only.Count -gt 0) {
    $requiredRows = $Only
} elseif ($meta -and $meta.Rows.Count -gt 0) {
    $requiredRows = $meta.Rows
}

if ($Plan) {
    [pscustomobject]@{
        PackageDirectory = $PackageDirectory
        InstallerPath    = $InstallerPath
        RpcToolPath      = $RpcToolPath
        OutputDirectory  = $OutputDirectory
        WsbPath          = $wsbPath
        SandboxExe       = $sandboxExe
        SandboxAvailable = $sandboxAvailable
        ExpectedRows     = $requiredRows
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
if ($RpcToolPath -and -not (Test-Path -LiteralPath $RpcToolPath -PathType Leaf)) {
    throw "RpcToolPath does not exist: $RpcToolPath"
}
if ($meta -and $meta['Beside']) {
    foreach ($file in $meta['Beside']) {
        if (-not (Test-Path -LiteralPath (Join-Path $rpcDir $file) -PathType Leaf)) { throw "$file must be beside $RpcToolPath." }
    }
}
if (-not $sandboxAvailable) {
    throw "WindowsSandbox.exe / wsb.exe not found. Enable Windows Sandbox or run inside a disposable VM with -AllowNonSandbox."
}

$hostHashes = Get-LivelyCandidateHashes -PackageDirectory $PackageDirectory -InstallerPath $InstallerPath -RpcToolPath $RpcToolPath

$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
Set-Content -LiteralPath $wsbPath -Value $wsbXml -Encoding utf8

Write-Host "Launching Windows Sandbox: $wsbPath"
$wsbSessionId = $null
try {
    if ($useWsb) {
        $started = (& $sandboxExe start --config $wsbXml --raw | ConvertFrom-Json)
        $wsbSessionId = [string]$started.Id
        if (-not $wsbSessionId) {
            throw "wsb.exe start did not return a session Id."
        }
        $null = Start-Process -FilePath $sandboxExe -ArgumentList @('connect', '--id', $wsbSessionId)
    } else {
        $null = Start-Process -FilePath $sandboxExe -ArgumentList @("`"$wsbPath`"") -PassThru
    }

    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    while (-not (Test-Path -LiteralPath $doneMarker -PathType Leaf)) {
        $log = Join-Path $OutputDirectory 'transcript.log'
        if (Test-Path -LiteralPath $log -PathType Leaf) {
            # The marker is written before the transcript ends.
            if ((Get-Content -LiteralPath $log -Tail 3) -match '^End time: ' -and -not (Test-Path -LiteralPath $doneMarker -PathType Leaf)) {
                throw "$VerifyScript stopped without a result. Check $log."
            }
        } elseif ([DateTime]::UtcNow -ge $deadline.AddSeconds(180 - $TimeoutSeconds)) {
            throw "$VerifyScript did not start within 180 s."
        }
        if ([DateTime]::UtcNow -ge $deadline) {
            throw "Timed out after ${TimeoutSeconds}s waiting for $doneMarker. Check $OutputDirectory\transcript.log."
        }
        Start-Sleep -Seconds 2
    }
} finally {
    if ($useWsb -and $wsbSessionId) {
        try { & $sandboxExe stop --id $wsbSessionId | Out-Null } catch {}
    }
}

if (-not (Test-Path -LiteralPath $resultsPath -PathType Leaf)) {
    throw "Sandbox completed without writing $resultsPath. Check $OutputDirectory\transcript.log."
}

$report = Get-Content -LiteralPath $resultsPath -Raw | ConvertFrom-Json

# Validate candidate binary hashes recorded by the guest
$guestHashes = $report.PSObject.Properties['candidate_hashes']
if (-not $guestHashes -or $null -eq $guestHashes.Value) {
    throw "Refusing results: $resultsPath is missing 'candidate_hashes'."
}
foreach ($key in $hostHashes.Keys) {
    $prop = $guestHashes.Value.PSObject.Properties[$key]
    if (-not $prop -or [string]$prop.Value -ne [string]$hostHashes[$key]) {
        $actual = if ($prop) { [string]$prop.Value } else { '<missing>' }
        throw "Candidate hash mismatch for '$key': host=$($hostHashes[$key]) vs guest=$actual"
    }
}

$rows = @($report.results)
$fatal = @($rows | Where-Object { $_.row -eq 'FATAL' })
if ($fatal.Count -gt 0) {
    throw "Guest script recorded FATAL error: $($fatal[0].detail)"
}

# Validate expected row IDs
$seenRows = @{}
foreach ($r in $rows) { $seenRows[$r.row.ToUpperInvariant()] = $r.status }
$missingRows = @()
foreach ($req in $requiredRows) {
    if (-not $seenRows.ContainsKey($req.ToUpperInvariant())) {
        $missingRows += $req
    }
}

$passed  = @($rows | Where-Object { $_.status -eq 'PASS' }).Count
$failed  = @($rows | Where-Object { $_.status -eq 'FAIL' }).Count
$skipped = @($rows | Where-Object { $_.status -eq 'SKIP' }).Count

$rows | Format-Table -AutoSize row, status, detail
Write-Host "Verified $($hostHashes.Count) candidate SHA-256 hashes."
Write-Host "Summary: $passed passed, $failed failed, $skipped skipped (output: $OutputDirectory)"

if ($missingRows.Count -gt 0) {
    throw "Missing expected row IDs in results.json: $($missingRows -join ', ')"
}
if ($failed -gt 0) {
    exit 1
}
