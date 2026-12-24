#requires -Version 7.2
<#
.SYNOPSIS
Measures both apps one after the other on a rented GitHub computer (.github/workflows/benchmark.yml).
.DESCRIPTION
Runs the same guest script as the benchmark in Windows Sandbox (bench/WHOLE_APP.md). The computer
has no graphics card and other people's work runs beside it, so its figures only show which change
helps. They are no results. It installs and removes Lively: never run it on a computer in use.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$UpstreamInstaller,
    [Parameter(Mandatory)][string]$RewriteInstaller,
    [Parameter(Mandatory)][string]$RewritePackage,
    [Parameter(Mandatory)][string]$Video,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [ValidateSet('both', 'upstream', 'rewrite')][string]$App = 'both',
    [switch]$RewriteFirst,
    [int]$Seconds = 15,
    [int]$Repeats = 3
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Only for computers of GitHub.' }
$work = 'C:\LivelyBench'
$data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$repo = Split-Path -Parent $PSScriptRoot

# The screen starts at 1024x768, where the cards of the library do not fit beside each other.
powershell.exe -NoProfile -Command 'Set-DisplayResolution -Width 1920 -Height 1080 -Force'
if ($LASTEXITCODE) { throw 'The screen could not be set' }
# Only the desktop itself may be on the screen.
(New-Object -ComObject Shell.Application).MinimizeAll()

$apps = if ($App -ne 'both') { , $App } elseif ($RewriteFirst) { 'rewrite', 'upstream' } else { 'upstream', 'rewrite' }
$failed = @()
$queue = [Collections.Generic.Queue[string]]::new([string[]]$apps)
$again = $false
while ($queue.Count) {
    $one = $queue.Dequeue()
    $null = New-Item -ItemType Directory -Force "$work\inputs", "$work\out", "$work\installer"
    Copy-Item -LiteralPath $Video "$work\inputs\loop.mp4"
    Copy-Item "$repo\bench\fixtures\sandbox\index.html", "$PSScriptRoot\sandbox-bench-guest*.ps1", "$PSScriptRoot\sandbox-common.ps1" "$work\inputs"
    $installer = "$work\installer\$one.exe"
    Copy-Item -LiteralPath $(if ($one -eq 'upstream') { $UpstreamInstaller } else { $RewriteInstaller }) $installer
    if ($one -eq 'rewrite') { Copy-Item -LiteralPath $RewritePackage "$work\package" -Recurse }
    # Windows Server brings WebView2, so the installer of the runtime is never started. The web page stands for it.
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$work\inputs\sandbox-bench-guest.ps1" -App $one -Index ([array]::IndexOf(@('upstream', 'rewrite'), $one) + 1) `
        -Installer $installer -WebViewInstaller "$work\inputs\index.html" -Seconds $Seconds -Repeats $Repeats -Smoke
    Copy-Item -LiteralPath "$work\out" (Join-Path $OutputDirectory $one) -Recurse
    $result = Get-Content -LiteralPath "$work\out\results.json" -Raw | ConvertFrom-Json
    if ($result.error -and $one -eq 'upstream' -and !$again) {
        # The original fails here now and then, which says nothing about the rewrite. It gets a second
        # try, and what the first one left is kept. A failure of the rewrite always counts.
        $again = $true
        Write-Host "::warning::The original failed and is measured again: $($result.error)"
        Move-Item -LiteralPath (Join-Path $OutputDirectory $one) (Join-Path $OutputDirectory "$one-failed")
        $queue.Enqueue($one)
    } elseif ($result.error) { $failed += "$one`: $($result.error)" }

    # Leave nothing behind for the other app.
    Get-Process -Name 'Lively*', mpv, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    $uninstaller = Get-ChildItem "$work\App\unins*.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($uninstaller) {
        $null = (Start-Process $uninstaller.FullName '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru).WaitForExit(120000)
    }
    foreach ($try in 1..10) {
        $left = @($work, $data) + @(Get-ChildItem -LiteralPath $env:TEMP -Directory -Filter '*Lively*').FullName | Where-Object { $_ -and (Test-Path -LiteralPath $_) }
        if (!$left) { break }
        $left | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 1
    }
    if ($left) { throw "Could not remove $($left -join ', ')" }
}
if ($failed) { throw ($failed -join "`n") }
