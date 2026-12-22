[CmdletBinding()]
param(
    [string]$UpstreamInstaller = 'target-vm-verify-ba2b47af/upgrade-input/upstream.exe',
    [string]$RewriteInstaller = 'target-parity-bcd6e0ba/cand-inst/lively_installer.exe',
    [string]$WebViewInstaller = 'target-vm-verify-ba2b47af/upgrade-input/webview-offline.exe',
    [string]$RewritePackage = 'target-parity-bcd6e0ba/cand-pkg',
    [string]$Video = 'target-parity-bcd6e0ba/cand-tools/sample_lib29.mp4',
    [ValidateRange(10,120)][int]$Seconds = 15,
    [ValidateRange(3,9)][int]$Repeats = 3,
    [ValidateRange(60,3600)][int]$WaitForSandboxSeconds = 1200,
    [switch]$Smoke,
    [ValidateSet('upstream','rewrite')][string]$SmokeApp
)
$ErrorActionPreference = 'Stop'
if ($SmokeApp -and !$Smoke) { throw '-SmokeApp requires -Smoke' }
$repo = Split-Path -Parent $PSScriptRoot
$wsb = (Get-Command wsb.exe).Source
function SandboxIds {
    $inventory = & $wsb list --raw
    if ($LASTEXITCODE -ne 0) { throw 'wsb list failed' }
    if ($inventory) { ($inventory | ConvertFrom-Json).WindowsSandboxEnvironments | ForEach-Object { $_.Id } }
}

# Check before doing any launch preparation. Recheck before every start.
$initial = @(SandboxIds)
if ($initial.Count) { Write-Host 'A different Windows Sandbox is running. Waiting for it to finish.' }

function Resolve-Input([string]$Path) {
    if (![IO.Path]::IsPathRooted($Path)) { $Path = Join-Path $repo $Path }
    (Resolve-Path -LiteralPath $Path).ProviderPath
}
function Map-Folder([string]$HostPath, [string]$GuestPath, [bool]$ReadOnly) {
    '<MappedFolder><HostFolder>{0}</HostFolder><SandboxFolder>{1}</SandboxFolder><ReadOnly>{2}</ReadOnly></MappedFolder>' -f
        [Security.SecurityElement]::Escape($HostPath), $GuestPath, $ReadOnly.ToString().ToLowerInvariant()
}
function Wait-Free {
    $deadline = [DateTime]::UtcNow.AddSeconds($WaitForSandboxSeconds)
    while (@(SandboxIds).Count) {
        if ([DateTime]::UtcNow -ge $deadline) { throw 'Another Sandbox is still running.' }
        Start-Sleep -Seconds 8
    }
}

$installers = @{ upstream = (Resolve-Input $UpstreamInstaller); rewrite = (Resolve-Input $RewriteInstaller) }
$webView = Resolve-Input $WebViewInstaller
$package = Resolve-Input $RewritePackage
$videoFile = Resolve-Input $Video
$suite = Join-Path $repo ('bench/results/sandbox-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [Guid]::NewGuid().ToString('N').Substring(0,8))
$inputs = (New-Item -ItemType Directory (Join-Path $suite 'inputs')).FullName
Copy-Item -LiteralPath $videoFile -Destination (Join-Path $inputs 'loop.mp4')
Copy-Item -LiteralPath (Join-Path $repo 'bench/fixtures/sandbox/index.html') -Destination $inputs
Copy-Item -Path (Join-Path $PSScriptRoot 'sandbox-bench-guest*.ps1') -Destination $inputs
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'sandbox-common.ps1') -Destination $inputs
$sequence = @(if ($SmokeApp) { $SmokeApp } elseif ($Smoke) { 'upstream','rewrite' } else { 'upstream','rewrite','rewrite','upstream','upstream','rewrite' })
$python = (Get-Command python.exe).Source
$summary = Join-Path $repo 'bench/whole_app.py'
$profiles = @()
$smokeErrors = @()
Write-Host "Results directory $suite"

for ($i = 0; $i -lt $sequence.Count; $i++) {
    $app = $sequence[$i]
    $index = $i + 1
    $installer = $installers[$app]
    $out = (New-Item -ItemType Directory (Join-Path $suite "$index-$app")).FullName
    $profiles += Join-Path $out 'results.json'
    $guest = 'C:\LivelyBench'
    $mode = if ($Smoke) { ' -Smoke' } else { '' }
    $command = "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File $guest\inputs\sandbox-bench-guest.ps1 -App $app -Index $index -Installer '$guest\installer\$(Split-Path -Leaf $installer)' -WebViewInstaller '$guest\webview\$(Split-Path -Leaf $webView)' -Seconds $Seconds -Repeats $Repeats$mode"
    # LogonCommand is a CreateProcess command line. The -File path arguments are double-quoted.
    $command = $command.Replace("'", '"')
    $maps = @(
        (Map-Folder $inputs "$guest\inputs" $true)
        (Map-Folder (Split-Path -Parent $installer) "$guest\installer" $true)
        (Map-Folder (Split-Path -Parent $webView) "$guest\webview" $true)
        (Map-Folder $out "$guest\out" $false)
    )
    if ($app -eq 'rewrite') { $maps += Map-Folder $package "$guest\package" $true }
    $xml = @"
<Configuration>
  <VGpu>Enable</VGpu><Networking>Disable</Networking>
  <AudioInput>Disable</AudioInput><VideoInput>Disable</VideoInput>
  <ProtectedClient>Enable</ProtectedClient><ClipboardRedirection>Disable</ClipboardRedirection>
  <MappedFolders>$($maps -join "`n")</MappedFolders>
  <LogonCommand><Command>$([Security.SecurityElement]::Escape($command))</Command></LogonCommand>
</Configuration>
"@
    Set-Content -LiteralPath (Join-Path $out 'session.wsb') -Value $xml -Encoding UTF8
    Wait-Free
    $id = $null
    try {
        Write-Host "Starting $index/$($sequence.Count) $app"
        $started = & $wsb start --config $xml --raw
        if ($LASTEXITCODE -ne 0 -or !$started) { throw "wsb start failed: $started" }
        $id = ($started | ConvertFrom-Json).Id
        if (!$id) { throw "wsb start returned no session ID: $started" }
        Set-Content -LiteralPath (Join-Path $out 'session-id.txt') -Value $id -Encoding ascii
        $null = Start-Process -FilePath $wsb -ArgumentList @('connect','--id',$id) -WindowStyle Hidden
        $deadline = [DateTime]::UtcNow.AddMinutes(20)
        while (!(Test-Path -LiteralPath (Join-Path $out 'DONE.marker'))) {
            if ([DateTime]::UtcNow -ge $deadline) { throw "Guest timed out. See $out\guest.log" }
            Start-Sleep -Seconds 3
        }
    } finally {
        if ($id) {
            for ($attempt = 0; $attempt -lt 3; $attempt++) {
                & $wsb stop --id $id | Out-Null
                if ($id -notin @(SandboxIds)) { break }
                Start-Sleep -Seconds 3
            }
            if ($id -in @(SandboxIds)) { throw "Failed to stop Sandbox $id" }
        }
    }
    if ($Smoke) {
        $report = Get-Content -LiteralPath $profiles[-1] -Raw | ConvertFrom-Json
        if ($report.error -or $report.app -ne $app -or !$report.proof.paused) {
            $message = "Smoke failed in $out. $($report.error)"
            Write-Warning $message
            $smokeErrors += $message
        } else {
            Write-Host "Smoke passed in $out"
        }
    } else {
        & $python $summary sandbox-validate $profiles[-1] --app $app --index $index --seconds $Seconds --repeats $Repeats --installer $installer --runtime $webView --video $videoFile --web (Join-Path $inputs 'index.html')
        if ($LASTEXITCODE -ne 0) { throw "Rejected guest result in $out." }
    }
}
if ($smokeErrors.Count) { throw ($smokeErrors -join "`n") }
if (!$Smoke) {
    $table = & $python $summary sandbox-compare @profiles
    if ($LASTEXITCODE -ne 0) { throw "Rejected comparison in $suite." }
    $table | Set-Content -LiteralPath (Join-Path $suite 'comparison.md') -Encoding UTF8
    $table
}
