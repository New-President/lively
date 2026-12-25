#requires -Version 7.2
<#
.SYNOPSIS
Runs a staged Rust core in ordinary windows with a fresh profile and private pipe.
.DESCRIPTION
No desktop attachment. The profile is retained for inspection after the run.
Use -ShowUi to also open the packaged UI. -Plan starts nothing and writes nothing.
-Desktop shows the wallpapers on the real desktop, behind its icons, and the tray icon. Quit there;
no other Lively may run. The Startup setting still registers nothing.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [string]$DataDirectory,
    [switch]$ShowUi,
    [switch]$Desktop,
    [switch]$Plan
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = Split-Path -Parent $PSScriptRoot
$PackageDirectory = [IO.Path]::GetFullPath($PackageDirectory)
$runId = [Guid]::NewGuid().ToString('N')
if (-not $DataDirectory) { $DataDirectory = Join-Path $repo ".runs/$runId" }
$DataDirectory = [IO.Path]::GetFullPath($DataDirectory)
$installedData = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'))
if ($DataDirectory.Equals($installedData, [StringComparison]::OrdinalIgnoreCase) -or
    $DataDirectory.StartsWith($installedData + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Choose a profile outside the installed Lively data directory.'
}
$pipe = "\\.\pipe\Lively.Rust.Dev.$runId"
$corePath = Join-Path $PackageDirectory 'Lively.exe'
$uiPath = Join-Path $PackageDirectory 'Lively.UI.exe'
$coreArgs = @(if (-not $Desktop) { '--no-desktop' }) + @('--data-dir', $DataDirectory, '--ipc-pipe', $pipe)
if ($Plan) {
    [pscustomobject]@{ Core = $corePath; Arguments = $coreArgs; DataDirectory = $DataDirectory; Pipe = $pipe; ShowUi = [bool]$ShowUi }
    return
}
foreach ($exe in @($corePath) + $(if ($ShowUi) { @($uiPath) } else { @() })) {
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Missing packaged executable: $exe" }
}
# A fresh directory prevents this development launcher from opening existing user data.
if (Test-Path -LiteralPath $DataDirectory) { throw "Profile already exists: $DataDirectory. Choose a new directory." }
$library = Join-Path $DataDirectory 'Library/wallpapers'
$null = New-Item -ItemType Directory -Path $library -Force
function New-RunProcess([string]$Executable, [string[]]$Arguments) {
    $start = [Diagnostics.ProcessStartInfo]::new($Executable)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WorkingDirectory = $PackageDirectory
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $start.Environment['LIVELY_DATA_DIR'] = $DataDirectory
    $start.Environment['LIVELY_WEB_PLAYER'] = Join-Path $PackageDirectory 'Lively.Player.Web.exe'
    $start.Environment['LIVELY_UI_TEST_PIPE'] = $pipe
    # The core opens the UI that it is told of at its first start, and again from the tray icon.
    if ($Desktop -and $ShowUi) { $start.Environment['LIVELY_UI'] = $uiPath }
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $start
    if (-not $process.Start()) { throw "Could not start $Executable" }
    return $process
}
$core = $null
$ui = $null
try {
    $core = New-RunProcess $corePath $coreArgs
    Write-Output "Isolated profile: $DataDirectory"
    Write-Output "Pipe: $pipe"
    Write-Output "Core PID: $($core.Id). $(if ($Desktop) { 'Quit it by its tray icon.' } else { "Stop with Ctrl+C or the core's shutdown command." })"
    if ($ShowUi -and -not $Desktop) {
        $ready = [IO.Pipes.NamedPipeClientStream]::new('.', $pipe.Substring('\\.\pipe\'.Length), [IO.Pipes.PipeDirection]::InOut)
        try { $ready.Connect(10000) } finally { $ready.Dispose() }
        $ui = New-RunProcess $uiPath @()
    }
    $core.WaitForExit()
    if ($core.ExitCode -ne 0) { throw "Core exited with code $($core.ExitCode)." }
} finally {
    foreach ($process in @($ui, $core)) {
        if ($null -ne $process) {
            try { if (-not $process.HasExited) { $process.Kill($true); $process.WaitForExit() } }
            finally { $process.Dispose() }
        }
    }
}
