<#
.SYNOPSIS
START-14 and PLAY-13: signing out with a video wallpaper running.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1), in two parts: this script starts the video
and signs out; Windows starts it again after the host has signed in, and it reads what happened.
Windows' own audit log (process ends with their exit codes) tells who ended the player: a player
closed by the core ends with 0, one ended by Windows at sign-out with 1073807364 (0x40010004).
Inputs: lively_installer.exe, sample.mp4.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Core = $script:Cli = ''
$resume = Join-Path $InputDirectory 'resume.txt'
$state = Join-Path $OutputDirectory 'before.json'
$names = 'Lively.exe', 'mpv.exe', 'Lively.Player.Media.exe', 'Lively.Player.Web.exe', 'Lively.Watchdog.exe'

function Invoke-Admin {
    param([string]$Code)
    $p = Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -PassThru -Wait -ArgumentList "-NoProfile -Command $Code"
    if ($p.ExitCode -ne 0) { throw "'$Code' ended with $($p.ExitCode)" }
}
# The rounds still to do: the default player, then Windows Media Foundation, which PLAY-13 names.
$rounds = @(@{ Name = 'own'; Setting = 5; Process = 'Lively.Player.Media' }, @{ Name = 'wmf'; Setting = 0; Process = 'Lively.Player.Media' })

function Start-Round {
    param([int]$Index)
    $round = $rounds[$Index]
    Stop-Lively
    $desk = Get-Color 900 300
    $null = Start-Lively @{ VideoPlayer = $round.Setting }
    Invoke-Cli @('setwp', '--file', (Join-Path $InputDirectory 'sample.mp4'))
    $player = Wait-Cond "the $($round.Name) player" { @(Get-Process $round.Process -ErrorAction SilentlyContinue)[0] } -Seconds 40
    $null = Wait-Cond 'the video on the desktop' { -not (Test-Near (Get-Color 900 300) $desk) } -Seconds 30
    Save-Screen "before-$($round.Name)"
    [ordered]@{ Round = $Index; Player = $player.Id; Core = @(Get-Process Lively)[0].Id; Desktop = $desk; At = [DateTime]::Now.ToString('o') } |
        ConvertTo-Json | Set-Content -LiteralPath $state -Encoding UTF8
    Set-Content -LiteralPath $resume -Value 'signing out'
    # The next sign-in runs the whole script again; it finds resume.txt and goes on.
    Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce' LivelyCheck "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File $InputDirectory\run.ps1"
    # Windows signs in by itself after a start only, not after signing out.
    Request-Host 'signin'
    Start-Process shutdown.exe -ArgumentList '/l' -WindowStyle Hidden
    Start-Sleep -Seconds 60
    throw 'Windows did not sign out'
}
function Read-Round {
    $before = Get-Content -LiteralPath $state -Raw | ConvertFrom-Json
    $round = $rounds[$before.Round]
    Remove-Item -LiteralPath $resume
    $since = [DateTime]::Parse($before.At)
    # A security log is read by administrators only.
    $file = Join-Path $OutputDirectory "ends-$($round.Name).csv"
    Invoke-Admin "Get-WinEvent -FilterHashtable @{LogName='Security';Id=4689;StartTime='$($since.ToString('s'))'} | ForEach-Object { `$_.TimeCreated.ToString('o') + ',' + [Convert]::ToInt64(`$_.Properties[5].Value) + ',' + `$_.Properties[6].Value + ',' + `$_.Properties[4].Value } | Set-Content '$file'"
    $ends = @(Get-Content -LiteralPath $file | ForEach-Object {
        $time, $id, $path, $code = $_ -split ',', 4
        [pscustomobject]@{ Time = [DateTime]::Parse($time); Id = [int]$id; Name = Split-Path -Leaf $path; Code = $code }
    } | Sort-Object Time)
    $script:Ends = @($ends | Where-Object { $_.Name -in $names })
    $script:Player = @($ends | Where-Object Id -EQ $before.Player)[0]
    $script:CoreEnd = @($ends | Where-Object Id -EQ $before.Core)[0]
    $script:Before = $before; $script:Round = $round
    $script:Story = ($script:Ends | ForEach-Object { "$($_.Time.ToString('HH:mm:ss.fff')) $($_.Name) $($_.Code)" }) -join '; '
    if (-not $script:Player -or -not $script:CoreEnd) { throw "Windows logged no end of the player or the core: $script:Story" }
}

$signingOut = $false
try {
    Install-Candidate $InputDirectory
    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
    if (-not (Test-Path -LiteralPath $resume)) {
        Invoke-Admin "auditpol /set /subcategory:'{0CCE922C-69AE-11D9-BED3-505054503030}' /success:enable"
        $signingOut = $true
        Start-Round 0
    }
    $earlier = Join-Path $OutputDirectory 'results.json'
    if (Test-Path -LiteralPath $earlier) { foreach ($r in (Get-Content -LiteralPath $earlier -Raw | ConvertFrom-Json).results) { $script:Results.Add($r) } }
    Start-Sleep -Seconds 5
    Read-Round
    Save-Screen "after-$($script:Round.Name)"
    Invoke-Check 'PLAY-13' {
        if ($script:Player.Code -ne '0') { throw "$($script:Round.Name): the player ended with $($script:Player.Code), so not by the core's request. $script:Story" }
        if ($script:Player.Time -gt $script:CoreEnd.Time) { throw "$($script:Round.Name): the core ended before the player. $script:Story" }
        "$($script:Round.Name): $script:Story"
    }
    Invoke-Check 'START-14' {
        # The core quits inside WM_ENDSESSION (session_end.rs, the end handler in host.rs). Windows may end
        # the process once that has returned; anything else is a crash or a kill.
        if ($script:CoreEnd.Code -notin '0', '1073807364') { throw "$($script:Round.Name): the core ended with $($script:CoreEnd.Code). $script:Story" }
        if ($script:Player.Time -gt $script:CoreEnd.Time) { throw "$($script:Round.Name): the core ended before the player. $script:Story" }
        $left = @(Get-Process -Name 'Lively*', 'mpv' -ErrorAction SilentlyContinue)
        if ($left.Count) { throw "Running after signing in: $($left.ProcessName -join ', ')" }
        $now = Get-Color 900 300
        if (-not (Test-Near $now $script:Before.Desktop 6)) { throw "The desktop shows $($now -join ','), was $($script:Before.Desktop -join ',')" }
        $log = Get-ChildItem (Join-Path $script:Data 'logs\*.txt') | Sort-Object LastWriteTime | Select-Object -Last 1
        $bad = @(Get-Content -LiteralPath $log.FullName | Where-Object { $_ -match '\|(ERROR|FATAL)\||still closing' })
        if ($bad.Count) { throw "The core logged: $($bad -join ' / ')" }
        "$($script:Round.Name): the player ended first, then the core with $($script:CoreEnd.Code); after signing in no window or process is left and the user's own desktop shows. $script:Story"
    }
    Write-GuestResults
    if ($script:Before.Round + 1 -lt $rounds.Count) { $signingOut = $true; Start-Round ($script:Before.Round + 1) }
} catch {
    $signingOut = $false
    Save-Screen 'fatal'
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    if (-not $signingOut) {
        Remove-Item -LiteralPath $resume -ErrorAction SilentlyContinue
        Stop-Lively
        $logs = Join-Path $script:Data 'logs'
        if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
        Write-GuestResults
    }
}
