[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$UpstreamInstaller,
    [Parameter(Mandatory)][string]$RewriteInstaller,
    [Parameter(Mandatory)][string]$WebViewInstaller,
    [Parameter(Mandatory)][string]$RewritePackage,
    [Parameter(Mandatory)][string]$Video,
    [ValidateRange(10,120)][int]$Seconds = 15,
    [ValidateRange(3,9)][int]$Repeats = 3,
    [ValidateRange(60,14400)][int]$WaitForSandboxSeconds = 1200,
    [switch]$Smoke,
    [ValidateSet('upstream','rewrite')][string]$SmokeApp
)
$ErrorActionPreference = 'Stop'
if ($SmokeApp -and !$Smoke) { throw '-SmokeApp requires -Smoke' }
$repo = Split-Path -Parent $PSScriptRoot
$wsb = (Get-Command wsb.exe).Source
# A smoke run takes the same path as a full one, with short windows. Its figures are no results.
$window = if ($Smoke) { 5 } else { $Seconds }
# Two, because a second start meets what the first one left behind.
$rounds = if ($Smoke) { 2 } else { $Repeats }
$settle = if ($Smoke) { 2 } else { 10 }
function SandboxIds {
    # The Sandbox service can refuse for a moment while a Sandbox starts or stops.
    for ($try = 1; $true; $try++) {
        $inventory = & $wsb list --raw
        if ($LASTEXITCODE -eq 0) { break }
        if ($try -eq 5) { throw 'wsb list failed' }
        Start-Sleep -Seconds 3
    }
    if ($inventory) { ($inventory | ConvertFrom-Json).WindowsSandboxEnvironments | ForEach-Object { $_.Id } }
}

# Another virtual machine would take processor time and memory from this one.
function Other-Machines {
    @(SandboxIds) + @(Get-Process -Name vmware-vmx -ErrorAction SilentlyContinue | ForEach-Object { "vmware-vmx $($_.Id)" })
}

# Check before doing any launch preparation. Recheck before every start.
$initial = @(Other-Machines)
if ($initial.Count) { Write-Host 'Another virtual machine is running. Waiting for it to finish.' }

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
    do {
        while (@(Other-Machines).Count) {
            if ([DateTime]::UtcNow -ge $deadline) { throw 'Another virtual machine is still running.' }
            Start-Sleep -Seconds 8
        }
        # Another check may be waiting for the same moment.
        Start-Sleep -Seconds (Get-Random -Minimum 1 -Maximum 4)
    } while (@(Other-Machines).Count)
}

# The guest's screen follows the size of its window here. Every run needs the same.
Add-Type -Namespace Bench -Name Window -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int command);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
'@
function Set-SandboxWindow([DateTime]$Since) {
    for ($attempt = 0; $attempt -lt 60; $attempt++) {
        $session = Get-Process -Name WindowsSandboxRemoteSession -ErrorAction SilentlyContinue |
            Where-Object { $_.StartTime -ge $Since -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
        if ($session) {
            # Restore without taking the focus, then size without moving it to the front.
            $null = [Bench.Window]::ShowWindow($session.MainWindowHandle, 4)
            $null = [Bench.Window]::SetWindowPos($session.MainWindowHandle, [IntPtr]::Zero, 0, 0, 1536, 864, 0x14)
            return
        }
        Start-Sleep -Milliseconds 500
    }
    Write-Warning 'The Sandbox window was not found. Its size stays as it is.'
}

# What only the PC itself can see: its power, and the GPU work of the virtual machine.
$powerRecorder = {
    param([string]$File, [string]$Stop)
    'utc,watts' | Set-Content -LiteralPath $File -Encoding ascii
    $path = (Get-Counter -ListSet 'Energy Meter' -ErrorAction SilentlyContinue).PathsWithInstances |
        Where-Object { $_ -match 'RAPL_Package\d+_PKG\)\\Power$' }
    if (!$path) { return }
    while (!(Test-Path -LiteralPath $Stop)) {
        $power = ((Get-Counter -Counter $path).CounterSamples | Measure-Object CookedValue -Sum).Sum / 1000
        "$([DateTime]::UtcNow.ToString('o')),$power" | Add-Content -LiteralPath $File -Encoding ascii
    }
}
$gpuRecorder = {
    param([string]$File, [string]$Stop)
    'utc,gpuPercent,videoMiB' | Set-Content -LiteralPath $File -Encoding ascii
    # The worker process of the Sandbox does its GPU work. Leave out those of machines started before.
    $others = @(Get-Process -Name vmwp -ErrorAction SilentlyContinue | ForEach-Object Id)
    while (!(Test-Path -LiteralPath $Stop)) {
        $paths = @(Get-Process -Name vmwp -ErrorAction SilentlyContinue | Where-Object { $_.Id -notin $others } | ForEach-Object {
            "\GPU Engine(pid_$($_.Id)_*)\Utilization Percentage"
            "\GPU Process Memory(pid_$($_.Id)_*)\Dedicated Usage"; "\GPU Process Memory(pid_$($_.Id)_*)\Shared Usage" })
        $samples = if ($paths) { (Get-Counter -Counter $paths -ErrorAction SilentlyContinue).CounterSamples }
        $gpu = @($samples | Where-Object { $_.Path -like '*\utilization percentage' })
        # Integrated graphics use shared memory only.
        $memory = @($samples | Where-Object { $_.Path -like '*\* usage' })
        if ($gpu -and $memory) {
            $load = ($gpu | Measure-Object CookedValue -Sum).Sum
            $used = ($memory | Measure-Object CookedValue -Sum).Sum / 1MB
            "$([DateTime]::UtcNow.ToString('o')),$load,$used" | Add-Content -LiteralPath $File -Encoding ascii
        } else { Start-Sleep -Seconds 1 }
    }
}

$installers = @{ upstream = (Resolve-Input $UpstreamInstaller); rewrite = (Resolve-Input $RewriteInstaller) }
$webView = Resolve-Input $WebViewInstaller
$package = Resolve-Input $RewritePackage
$videoFile = Resolve-Input $Video
# A clip of a few pictures measures the jump back to its start, not a video wallpaper.
if ((Get-Item -LiteralPath $videoFile).Length -lt 5MB) { throw "$videoFile is not the test video that bench/WHOLE_APP.md describes." }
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
$suiteSize = $null
$sizeRetries = 0
$rejected = 0
Write-Host "Results directory $suite"

for ($i = 0; $i -lt $sequence.Count; $i++) {
    $app = $sequence[$i]
    $index = $i + 1
    $installer = $installers[$app]
    $out = (New-Item -ItemType Directory -Force (Join-Path $suite "$index-$app")).FullName
    $profiles = @($profiles | Select-Object -First $i) + (Join-Path $out 'results.json')
    $guest = 'C:\LivelyBench'
    $mode = if ($Smoke) { ' -Smoke' } else { '' }
    $command = "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File $guest\inputs\sandbox-bench-guest.ps1 -App $app -Index $index -Installer '$guest\installer\$(Split-Path -Leaf $installer)' -WebViewInstaller '$guest\webview\$(Split-Path -Leaf $webView)' -Seconds $window -Repeats $rounds -Settle $settle$mode"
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
    $disturbed = $giveWay = $false
    $size = $null
    $sizeFile = Join-Path $out 'screen.txt'
    if (Test-Path -LiteralPath $sizeFile) { Remove-Item -LiteralPath $sizeFile }
    $stopFile = Join-Path $out 'host.stop'
    $recording = @(
        Start-ThreadJob -ScriptBlock $powerRecorder -ArgumentList (Join-Path $out 'host-power.csv'),$stopFile
        Start-ThreadJob -ScriptBlock $gpuRecorder -ArgumentList (Join-Path $out 'host-gpu.csv'),$stopFile)
    try {
        Write-Host "Starting $index/$($sequence.Count) $app"
        $started = & $wsb start --config $xml --raw
        if ($LASTEXITCODE -ne 0 -or !$started) { throw "wsb start failed: $started" }
        $id = ($started | ConvertFrom-Json).Id
        if (!$id) { throw "wsb start returned no session ID: $started" }
        # If another machine started at the same moment, give way before the guest does anything.
        for ($check = 0; $check -lt 5; $check++) {
            Start-Sleep -Seconds 3
            if (@(Other-Machines | Where-Object { $_ -ne $id })) { $giveWay = $true; break }
        }
        if ($giveWay) { Write-Host 'Another machine started at the same moment. Waiting again.'; $i--; continue }
        Set-Content -LiteralPath (Join-Path $out 'session-id.txt') -Value $id -Encoding ascii
        $connecting = Get-Date
        $null = Start-Process -FilePath $wsb -ArgumentList @('connect','--id',$id) -WindowStyle Hidden
        Set-SandboxWindow $connecting
        $deadline = [DateTime]::UtcNow.AddMinutes(20)
        while (!(Test-Path -LiteralPath (Join-Path $out 'DONE.marker'))) {
            if ([DateTime]::UtcNow -ge $deadline) { throw "Guest timed out. See $out\guest.log" }
            if (!$size -and (Test-Path -LiteralPath $sizeFile)) {
                # The guest may still be writing it.
                $text = Get-Content -LiteralPath $sizeFile -Raw -ErrorAction SilentlyContinue
                if ($text -match '^\d+x\d+') { $size = $Matches[0] }
            }
            if ($size) {
                if (!$suiteSize) { $suiteSize = $size }
                if ($size -ne $suiteSize) { $giveWay = $true; break }
            }
            $others = @(Other-Machines | Where-Object { $_ -ne $id })
            if ($others -and !$disturbed) {
                $disturbed = $true
                if (!$Smoke) { throw "Another virtual machine started during the measurement: $others" }
                Write-Warning "Another virtual machine started during this run: $others"
            }
            Start-Sleep -Seconds 3
        }
        if ($giveWay) {
            if (++$sizeRetries -gt 3) { throw "The Sandbox screen is $size instead of $suiteSize." }
            Write-Host "The Sandbox screen is $size instead of $suiteSize. Starting this run again."
            $i--; continue
        }
    } finally {
        $null = New-Item -ItemType File -Path $stopFile -Force
        $null = $recording | Wait-Job -Timeout 20
        $recording | Receive-Job -ErrorAction Continue
        $recording | Remove-Job -Force
        Remove-Item -LiteralPath $stopFile
        if ($id) {
            for ($attempt = 0; $attempt -lt 3; $attempt++) {
                & $wsb stop --id $id | Out-Null
                if ($id -notin @(SandboxIds)) { break }
                Start-Sleep -Seconds 3
            }
            if ($id -in @(SandboxIds)) { throw "Failed to stop Sandbox $id" }
        }
    }
    $options = @(if ($Smoke) { '--smoke' })
    & $python $summary sandbox-validate $profiles[-1] --app $app --index $index --seconds $window --repeats $rounds --installer $installer --runtime $webView --video $videoFile --web (Join-Path $inputs 'index.html') @options
    if ($LASTEXITCODE -ne 0) {
        if ($Smoke) { $smokeErrors += "Smoke failed in $out."; continue }
        if (++$rejected -gt 2) { throw "Rejected guest result in $out." }
        # A run that failed has no figures to choose from. It is kept to see why it failed.
        Write-Host "Rejected guest result in $out. Starting this run again."
        Move-Item -LiteralPath $out -Destination "$out-rejected-$rejected"
        $i--
    }
}
if ($smokeErrors.Count) { throw ($smokeErrors -join "`n") }
if (!$SmokeApp) {
    $options = @(if ($Smoke) { '--smoke' })
    $table = & $python $summary sandbox-compare @profiles @options
    if ($LASTEXITCODE -ne 0) { throw "Rejected comparison in $suite." }
    $table | Set-Content -LiteralPath (Join-Path $suite 'comparison.md') -Encoding UTF8
    $table
}
