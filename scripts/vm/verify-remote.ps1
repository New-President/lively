<#
.SYNOPSIS
Checks PAUSE-06 with a real RDP connection inside the disposable test VM.
.DESCRIPTION
Run through run-guest.ps1 on the clean snapshot.
Inputs: lively_installer.exe and lively-rdp-check.exe.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
if ($env:COMPUTERNAME -ne 'LIVELYTEST' -or (Get-CimInstance Win32_ComputerSystem).Manufacturer -ne 'VMware, Inc.') {
    throw 'Run this only inside the LIVELYTEST VMware guest.'
}
. (Join-Path $PSScriptRoot 'guest-common.ps1')
if (Restart-Elevated $PSCommandPath $InputDirectory $OutputDirectory $Only) { return }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Core = $script:Cli = ''
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Evidence = [Collections.Generic.List[string]]::new()
$script:SessionId = [Diagnostics.Process]::GetCurrentProcess().SessionId
$client = Join-Path $InputDirectory 'lively-rdp-check.exe'
$certificateFile = Join-Path $OutputDirectory 'rdp-server.cer'
$firewallName = "LivelyVmRdp-$PID"
$holdSeconds = 35

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class RemoteCheck {
    [DllImport("wtsapi32.dll", CharSet = CharSet.Unicode)]
    static extern bool WTSQuerySessionInformationW(IntPtr server, int id, int info, out IntPtr data, out int size);
    [DllImport("wtsapi32.dll")] static extern void WTSFreeMemory(IntPtr data);
    [DllImport("kernel32.dll")] public static extern uint WTSGetActiveConsoleSessionId();

    public sealed class Session {
        public int State, LockFlag, Protocol;
    }
    public static Session Read() {
        IntPtr data; int size;
        if (!WTSQuerySessionInformationW(IntPtr.Zero, -1, 25, out data, out size))
            throw new InvalidOperationException("WTS session information is unavailable");
        var result = new Session();
        try {
            // WTSINFOEXW level 1 on the x64 test guest.
            if (size < 20 || Marshal.ReadInt32(data) != 1)
                throw new InvalidOperationException("Unexpected WTS session information");
            result.State = Marshal.ReadInt32(data, 12);
            result.LockFlag = Marshal.ReadInt32(data, 16);
        } finally { WTSFreeMemory(data); }
        result.Protocol = -1;
        if (result.State != 0) return result;
        if (!WTSQuerySessionInformationW(IntPtr.Zero, -1, 16, out data, out size))
            throw new InvalidOperationException("WTS client protocol is unavailable");
        try {
            if (size < 2) throw new InvalidOperationException("Unexpected WTS client protocol");
            result.Protocol = Marshal.ReadInt16(data);
        } finally { WTSFreeMemory(data); }
        return result;
    }
}
"@

function Get-SessionState {
    $state = [RemoteCheck]::Read()
    [pscustomobject]@{
        Remote = [Guest]::GetSystemMetrics(0x1000)
        Protocol = $state.Protocol
        State = $state.State
        LockFlag = $state.LockFlag
        Console = [RemoteCheck]::WTSGetActiveConsoleSessionId()
    }
}

function Test-SessionState {
    param($State, [bool]$Remote)
    if ($State.State -ne 0 -or $State.LockFlag -ne 1) { return $false }
    if ($Remote) { return ($State.Remote -eq 1 -and $State.Protocol -eq 2) }
    return ($State.Remote -eq 0 -and $State.Protocol -eq 0 -and $State.Console -eq $script:SessionId)
}

function Format-SessionState {
    param($State)
    "SM_REMOTESESSION=$($State.Remote), WTS protocol=$($State.Protocol), state=$($State.State), lock flag=$($State.LockFlag)"
}

function Write-Evidence {
    param([string]$Message)
    $entry = "$([DateTime]::UtcNow.ToString('HH:mm:ss.fff')) UTC $Message"
    $script:Evidence.Add($entry)
    Write-Host $entry
}

function Start-SystemTask {
    param([string]$Name, [string]$Program, [string]$Arguments, [string]$Log, [int]$Seconds)
    $action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\cmd.exe" -Argument "/d /s /c `"`"$Program`" $Arguments >`"$Log`" 2>&1`""
    $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Seconds $Seconds) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
    $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    $null = Register-ScheduledTask -TaskName $Name -Action $action -Settings $settings -Principal $principal
    Start-ScheduledTask -TaskName $Name
}

function Get-TaskExit {
    param([string]$Name)
    $info = Get-ScheduledTaskInfo -TaskName $Name
    if ($info.LastRunTime -gt [DateTime]::Today.AddDays(-1) -and (Get-ScheduledTask -TaskName $Name).State -eq 'Ready') {
        return $info
    }
}

function Remove-SystemTask {
    param([string]$Name)
    $task = Get-ScheduledTask -TaskName $Name -ErrorAction SilentlyContinue
    if ($task) {
        if ($task.State -in 'Queued', 'Running') { Stop-ScheduledTask -TaskName $Name }
        Unregister-ScheduledTask -TaskName $Name -Confirm:$false
    }
}

function Restore-Console {
    if (Test-SessionState (Get-SessionState) $false) { return }
    $name = "LivelyVmConsole-$PID"
    $consoleLog = Join-Path $OutputDirectory 'tscon.log'
    try {
        Start-SystemTask $name "$env:SystemRoot\System32\tscon.exe" "$script:SessionId /dest:console /password:tester" $consoleLog 15
        $done = Wait-Cond 'the SYSTEM tscon task to finish' { Get-TaskExit $name } -Seconds 20
        if ($done.LastTaskResult -ne 0) { throw "tscon exited with $($done.LastTaskResult). See tscon.log" }
        $null = Wait-Cond 'the original session to become the unlocked console after tscon' { Test-SessionState (Get-SessionState) $false } -Seconds 8
        Write-Evidence 'tscon returned the original session to the console'
    } catch {
        Write-Evidence "Console return needs the host to unlock. $($_.Exception.Message)"
        Request-Host 'unlock'
        $null = Wait-Cond 'the original session to become the unlocked console after the host unlock' { Test-SessionState (Get-SessionState) $false } -Seconds 20
    } finally { Remove-SystemTask $name }
}

function Get-MpvState {
    param([string]$PipeName)
    $pipe = [IO.Pipes.NamedPipeClientStream]::new('.', $PipeName, [IO.Pipes.PipeDirection]::InOut, [IO.Pipes.PipeOptions]::Asynchronous)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try {
        $pipe.Connect(500)
        $bytes = [Text.Encoding]::UTF8.GetBytes("{`"command`":[`"get_property`",`"pause`"],`"request_id`":1}`n{`"command`":[`"get_property`",`"time-pos`"],`"request_id`":2}`n")
        if (-not $pipe.WriteAsync($bytes, 0, $bytes.Length).Wait(500)) { throw 'Timed out sending mpv queries' }
        $reader = [IO.StreamReader]::new($pipe)
        $pause = $position = $null
        while ($clock.ElapsedMilliseconds -lt 1500) {
            $line = $reader.ReadLineAsync()
            if (-not $line.Wait([Math]::Max(0, 1500 - [int]$clock.ElapsedMilliseconds)) -or $null -eq $line.Result) { break }
            $answer = $line.Result | ConvertFrom-Json
            if (-not $answer.PSObject.Properties['request_id'] -or -not $answer.PSObject.Properties['data']) { continue }
            if ($answer.request_id -eq 1) { $pause = $answer.data }
            if ($answer.request_id -eq 2) { $position = $answer.data }
            if ($pause -is [bool] -and $null -ne $position) {
                return [pscustomobject]@{ Pause = $pause; Position = [double]$position }
            }
        }
        throw 'mpv did not report both pause and time-pos'
    } finally { $pipe.Dispose() }
}

function Confirm-Playback {
    param([string]$Phase, $Core, $Player, [string]$PipeName, [bool]$Remote, [bool]$Paused)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $first = $null
    $last = 'no samples'
    while ($clock.Elapsed.TotalSeconds -lt 13) {
        if ($Core.HasExited -or $Player.HasExited) { throw "$Phase lost the original Lively or mpv process" }
        $session = Get-SessionState
        $last = Format-SessionState $session
        if (Test-SessionState $session $Remote) {
            try { $mpv = Get-MpvState $PipeName } catch { $mpv = $null; $last += ", $($_.Exception.Message)" }
            $session = Get-SessionState
            if ($mpv -and (Test-SessionState $session $Remote)) {
                $last = "$(Format-SessionState $session), pause=$($mpv.Pause), time-pos=$($mpv.Position)s"
                if ($mpv.Pause -eq $Paused) {
                    if ($null -eq $first) {
                        $first = $mpv.Position
                        $since = $clock.Elapsed.TotalSeconds
                    }
                    $change = $mpv.Position - $first
                    $elapsed = $clock.Elapsed.TotalSeconds - $since
                    if ($Paused -and $change -ne 0) { throw "$Phase reported pause=true but moved from $first to $($mpv.Position)s" }
                    if ($elapsed -ge 2.5 -and ($Paused -or $change -ge 0.7)) {
                        Write-Evidence "$Phase ($([Math]::Round($elapsed, 1))s), $last, position from ${first}s"
                        return
                    }
                    Start-Sleep -Milliseconds 300
                    continue
                }
            }
        }
        $first = $null
        Start-Sleep -Milliseconds 300
    }
    throw "Timed out verifying $Phase (expected SM_REMOTESESSION=$([int]$Remote), unlocked and mpv pause=$Paused). Last sample: $last"
}

function Test-RemoteRule {
    param([string]$Mode, [int]$Rule, [string]$Clip)
    # Span keeps the same player when Windows replaces the console display with an RDP display.
    $core = Start-Lively @{
        RemoteDesktopPause = $Rule; VideoPlayer = 5; WallpaperArrangement = 1; DisplayPauseSettings = 1
        AppFocusPause = 1; AppFullscreenPause = 1; BatteryPause = 1; PowerSaveModePause = 1
        ProcessMonitorAlgorithm = 0; IsRestartAfterLockscreen = $false; ScreensaverIdleDelay = 0
    }
    Invoke-Cli @('setwp', '--file', $Clip)
    $player = Wait-Cond 'mpv in the original user session' {
        Get-Process -Name mpv -ErrorAction SilentlyContinue | Where-Object SessionId -eq $script:SessionId | Select-Object -First 1
    } -Seconds 40
    $process = Get-CimInstance Win32_Process -Filter "ProcessId=$($player.Id)"
    if ($process.CommandLine -notmatch '(mpvsocket[0-9a-f{}-]+)(?=["\s]|$)') { throw 'mpv has no IPC pipe in its command line' }
    $pipe = $Matches[1]
    Write-Evidence "$Mode in session $script:SessionId, Lively PID $($core.Id), mpv PID $($player.Id)"
    Confirm-Playback "$Mode before RDP" $core $player $pipe $false $false

    $name = "LivelyVmRdp-$Mode-$PID"
    $logName = "rdp-$Mode.log"
    $log = Join-Path $OutputDirectory $logName
    try {
        Start-SystemTask $name $client "127.0.0.2:3389 LIVELYTEST tester tester `"$certificateFile`" $holdSeconds" $log 75
        $null = Wait-Cond "same-session RDP, unlocked (see $logName)" {
            $ended = Get-TaskExit $name
            if ($ended) { throw "RDP client exited with $($ended.LastTaskResult) before the session was observed. See $logName" }
            (Test-SessionState (Get-SessionState) $true) -and (Test-Path -LiteralPath $log) -and
                (Select-String -LiteralPath $log -Pattern '^RDP active for ' -Quiet)
        } -Seconds 35
        Confirm-Playback "$Mode while connected" $core $player $pipe $true ($Rule -eq 0)
        $done = Wait-Cond "the RDP client to disconnect (see $logName)" { Get-TaskExit $name } -Seconds 55
        if ($done.LastTaskResult -ne 0 -or -not (Select-String -LiteralPath $log -Pattern '^RDP disconnected$' -Quiet)) {
            throw "RDP client did not finish its hold and disconnect (exit $($done.LastTaskResult)). See $logName"
        }
        $disconnected = Wait-Cond 'Windows to report the RDP disconnect' {
            $state = Get-SessionState
            if ($state.State -eq 4 -or (Test-SessionState $state $false)) { $state }
        } -Seconds 10
        Write-Evidence "$Mode after client disconnect, $(Format-SessionState $disconnected)"
    } finally {
        try { Remove-SystemTask $name } finally { Restore-Console }
    }
    Confirm-Playback "$Mode after console return" $core $player $pipe $false $false
}

$savedRdp = $null
$cim = $null
$firewallAdded = $false
$appStarted = $false
try {
    if ($script:Only.Count -and $script:Only -notcontains 'PAUSE-06') { return }
    if (-not (Test-Path -LiteralPath $client -PathType Leaf)) { throw "Missing guest input $client" }
    $user = [Security.Principal.WindowsIdentity]::GetCurrent()
    if ($user.Name -ine 'LIVELYTEST\tester' -or -not ([Security.Principal.WindowsPrincipal]::new($user)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Run in the elevated tester desktop session.'
    }
    if (-not (Test-SessionState (Get-SessionState) $false)) { throw 'The tester session must start at the unlocked console.' }

    Install-Candidate $InputDirectory
    $appStarted = $true
    Stop-Lively
    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
    [IO.File]::WriteAllText((Join-Path $script:Data 'AppRules.json'), '[]')
    $clip = Join-Path $script:Library 'rdp-check.avi'
    New-Clip $clip -Seconds 120

    $namespace = 'root\cimv2\TerminalServices'
    $cim = New-CimSession -SessionOption (New-CimSessionOption -PacketPrivacy -Impersonation Impersonate)
    $rdp = Get-CimInstance -CimSession $cim -Namespace $namespace -ClassName Win32_TerminalServiceSetting -OperationTimeoutSec 10
    $savedRdp = $rdp.AllowTSConnections
    # Updates fDenyTSConnections and the listener without opening the built-in firewall group.
    $result = Invoke-CimMethod -CimSession $cim -InputObject $rdp -MethodName SetAllowTSConnections -OperationTimeoutSec 10 -Arguments @{ AllowTSConnections = [uint32]1; ModifyFirewallException = [uint32]0 }
    if ($result.ReturnValue -ne 0) { throw "Enabling RDP returned $($result.ReturnValue)" }
    $null = New-NetFirewallRule -Name $firewallName -DisplayName 'Lively VM RDP check' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 3389 -LocalAddress 127.0.0.2 -RemoteAddress 127.0.0.0/8
    $firewallAdded = $true
    Start-Service TermService
    $null = Wait-Cond 'TermService to listen on TCP port 3389' {
        Get-NetTCPConnection -State Listen -LocalPort 3389 -ErrorAction SilentlyContinue
    } -Seconds 25
    $cert = Wait-Cond 'the guest RDP listener certificate' {
        $listener = Get-CimInstance -CimSession $cim -Namespace $namespace -ClassName Win32_TSGeneralSetting -Filter "TerminalName='RDP-tcp'" -OperationTimeoutSec 5
        $certs = @(Get-ChildItem -LiteralPath 'Cert:\LocalMachine\Remote Desktop' -ErrorAction SilentlyContinue)
        if ($listener -and $listener.SSLCertificateSHA1Hash) {
            $certs += @(Get-ChildItem -LiteralPath 'Cert:\LocalMachine\My')
            $certs = @($certs | Where-Object Thumbprint -eq $listener.SSLCertificateSHA1Hash)
        }
        $now = Get-Date
        $certs | Where-Object { $_.NotBefore -le $now -and $_.NotAfter -gt $now } | Sort-Object NotBefore -Descending | Select-Object -First 1
    } -Seconds 25
    [IO.File]::WriteAllBytes($certificateFile, $cert.RawData)

    Test-RemoteRule 'pause' 0 $clip
    Test-RemoteRule 'ignore' 1 $clip
    $detail = 'Focus, fullscreen, power and per-app pauses disabled. WTS lock flag 1 means unlocked. ' + ($script:Evidence -join ' | ')
    $script:Results.Add([ordered]@{ row = 'PAUSE-06'; status = 'PASS'; detail = $detail })
} catch {
    $detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    if ($script:Evidence.Count) { $detail += ' | ' + ($script:Evidence -join ' | ') }
    $script:Results.Add([ordered]@{ row = 'PAUSE-06'; status = 'FAIL'; detail = $detail })
} finally {
    try {
        if ($firewallAdded) { Remove-NetFirewallRule -Name $firewallName }
        if ($null -ne $savedRdp) {
            $result = Invoke-CimMethod -CimSession $cim -InputObject $rdp -MethodName SetAllowTSConnections -OperationTimeoutSec 10 -Arguments @{ AllowTSConnections = [uint32]$savedRdp; ModifyFirewallException = [uint32]0 }
            if ($result.ReturnValue -ne 0) { throw "Restoring the RDP setting returned $($result.ReturnValue)" }
        }
        if ($appStarted) {
            Stop-Lively
            $logs = Join-Path $script:Data 'logs'
            if (Test-Path -LiteralPath $logs) { Copy-Item -LiteralPath $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
        }
    } catch {
        $script:Results.Add([ordered]@{ row = 'CLEANUP'; status = 'FAIL'; detail = $_.Exception.Message })
    } finally {
        if ($cim) { Remove-CimSession $cim -ErrorAction SilentlyContinue }
        Write-GuestResults
    }
}
