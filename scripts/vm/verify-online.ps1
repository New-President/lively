<#
.SYNOPSIS
Sound, web sites and the download of mpv on Windows 10: APP-06, WEB-06, WEB-03, WEB-04, WEB-17.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). The sound is read from Windows' audio
sessions, whose level does not depend on the speaker volume, so the VM's speakers are muted. The
pages are read over WebView2's own debugging port, which an environment variable of WebView2
switches on; the app itself is unchanged. WEB-03, WEB-04 and WEB-17 need internet.
Inputs: lively_installer.exe, sandbox_rpc.exe, sample.mp4.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Rpc = Join-Path $InputDirectory 'sandbox_rpc.exe'
$script:Core = $script:Cli = ''
$debugPort = 9333
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class DeviceEnumerator { }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("A95664D2-9614-4F35-A746-DE8DB63617E6")]
interface IDevices { int Enum(int flow, int state, out IntPtr all); int Default(int flow, int role, out IDevice device); }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("D666063F-1587-4E43-81F1-B948E807363F")]
interface IDevice { int Activate(ref Guid id, int context, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o); }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F")]
interface IManager { int a(); int b(); int Sessions(out ISessions s); }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8")]
interface ISessions { int Count(out int n); int Get(int i, [MarshalAs(UnmanagedType.IUnknown)] out object s); }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("BFB7FF88-7239-4FC9-8FA2-07C950BE9C6D")]
interface IControl { int State(out int s); int a(); int b(); int c(); int d(); int e(); int f(); int g(); int h(); int i(); int j(); int Pid(out uint p); }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8")]
interface IVolume { int Set(float v, ref Guid c); int Get(out float v); int SetMute([MarshalAs(UnmanagedType.Bool)] bool m, ref Guid c); int GetMute([MarshalAs(UnmanagedType.Bool)] out bool m); }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064")]
interface IMeter { int Peak(out float p); }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("5CDF2C82-841E-4546-9722-0CF74078229A")]
interface IEndpoint { int a(); int b(); int c(); int d(); int e(); int f(); int g(); int h(); int i(); int j(); int k(); int SetMute([MarshalAs(UnmanagedType.Bool)] bool m, ref Guid c); }
public class Session { public uint Pid; public float Volume, Peak; public bool Mute; public int State; }
public static class Audio {
    static object Open(string id) {
        IDevice d; Marshal.ThrowExceptionForHR(((IDevices)new DeviceEnumerator()).Default(0, 1, out d));
        Guid g = new Guid(id); object o; Marshal.ThrowExceptionForHR(d.Activate(ref g, 23, IntPtr.Zero, out o)); return o;
    }
    public static void MuteSpeakers() { Guid g = Guid.Empty; Marshal.ThrowExceptionForHR(((IEndpoint)Open("5CDF2C82-841E-4546-9722-0CF74078229A")).SetMute(true, ref g)); }
    public static Session[] Sessions() {
        ISessions all; Marshal.ThrowExceptionForHR(((IManager)Open("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F")).Sessions(out all));
        int n; all.Count(out n); var list = new List<Session>();
        for (int i = 0; i < n; i++) {
            object o; if (all.Get(i, out o) != 0) continue;
            var s = new Session();
            ((IControl)o).Pid(out s.Pid); ((IControl)o).State(out s.State); ((IVolume)o).Get(out s.Volume); ((IVolume)o).GetMute(out s.Mute); ((IMeter)o).Peak(out s.Peak);
            list.Add(s);
        }
        return list.ToArray();
    }
}
"@

# The loudest level of these processes' sound within some seconds; -1 without a session.
function Get-Peak {
    param([int[]]$Id, [double]$Seconds = 3)
    $best = -1; $until = [DateTime]::Now.AddSeconds($Seconds)
    while ([DateTime]::Now -lt $until) {
        foreach ($s in [Audio]::Sessions()) { if ($Id -contains [int]$s.Pid -and $s.State -eq 1 -and $s.Peak -gt $best) { $best = $s.Peak } }
        Start-Sleep -Milliseconds 40
    }
    return [Math]::Round($best, 4)
}
function Get-WebIds { @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like '*Lively*' } | ForEach-Object { [int]$_.ProcessId }) }
# A tone of ten seconds, 16 bit mono.
function New-Tone {
    param([string]$Path, [int]$Hertz)
    $rate = 22050; $n = $rate * 10; $m = [IO.MemoryStream]::new(); $w = [IO.BinaryWriter]::new($m)
    $w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int](36 + $n * 2)); $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $w.Write(16)
    $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]$rate); $w.Write([int]($rate * 2)); $w.Write([int16]2); $w.Write([int16]16)
    $w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]($n * 2))
    for ($i = 0; $i -lt $n; $i++) { $w.Write([int16](12000 * [Math]::Sin(2 * [Math]::PI * $Hertz * $i / $rate))) }
    [IO.File]::WriteAllBytes($Path, $m.ToArray())
}

# One question to the page through the DevTools protocol.
function Invoke-Page {
    param([string]$Script, [string]$Method = 'Runtime.evaluate', [int]$Seconds = 15)
    $page = @(Invoke-RestMethod "http://127.0.0.1:$debugPort/json" -TimeoutSec 5 | ForEach-Object { $_ } | Where-Object { $_.type -eq 'page' })[0]
    if (-not $page) { throw 'The player shows no page' }
    $socket = [Net.WebSockets.ClientWebSocket]::new(); $stop = [Threading.CancellationTokenSource]::new($Seconds * 1000)
    try {
        $null = $socket.ConnectAsync([Uri]$page.webSocketDebuggerUrl, $stop.Token).GetAwaiter().GetResult()
        $ask = @{ id = 1; method = $Method; params = $(if ($Script) { @{ expression = $Script; returnByValue = $true; awaitPromise = $true } } else { @{} }) } | ConvertTo-Json -Depth 5 -Compress
        $null = $socket.SendAsync([ArraySegment[byte]]::new([Text.Encoding]::UTF8.GetBytes($ask)), 'Text', $true, $stop.Token).GetAwaiter().GetResult()
        $buffer = [byte[]]::new(65536); $text = ''
        do { $got = $socket.ReceiveAsync([ArraySegment[byte]]::new($buffer), $stop.Token).GetAwaiter().GetResult(); $text += [Text.Encoding]::UTF8.GetString($buffer, 0, $got.Count) } until ($got.EndOfMessage)
        $answer = $text | ConvertFrom-Json
        if ($answer.PSObject.Properties['error']) { throw "The browser answered: $($answer.error.message)" }
        if ($answer.result.PSObject.Properties['exceptionDetails']) { throw "The page answered: $($answer.result.exceptionDetails.exception.description)" }
        if ($answer.result.PSObject.Properties['result'] -and $answer.result.result.PSObject.Properties['value']) { return $answer.result.result.value }
    } finally { $socket.Dispose(); $stop.Dispose() }
}
function Start-Site {
    param([string]$Url)
    Stop-Lively
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$debugPort"
    $null = Start-Lively @{ AudioVolumeGlobal = 75 }
    # The command line takes files and folders only, as the original's does. This is what the library keeps for a link.
    $site = Join-Path $script:Library 'wallpapers\site'; $null = New-Item -ItemType Directory -Path $site -Force
    [IO.File]::WriteAllText("$site\LivelyInfo.json", (@{ AppVersion = '1.0.0.0'; Title = 'site'; Thumbnail = ''; Preview = ''; Desc = ''; Author = ''; License = ''; Contact = ''; Type = 3; FileName = $Url; IsAbsolutePath = $true; Arguments = '' } | ConvertTo-Json))
    Invoke-Cli @('setwp', '--file', $site)
    $script:Why = ''
    try { $null = Wait-Cond 'the page' { try { (Invoke-Page 'document.readyState') -eq 'complete' } catch { $script:Why = "$_" } } -Seconds 60 -PollMs 1000 } catch { throw "$_ ($script:Why)" }
    $line = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like '*--autoplay-policy*' -and $_.CommandLine -notlike '*--type=*' })[0].CommandLine
    if ($line -notlike '*HardwareMediaKeyHandling*') { throw "The app's own browser arguments are gone: $line" }
}
function Test-Internet { param([string]$Url) try { $null = Invoke-WebRequest $Url -UseBasicParsing -TimeoutSec 25; $true } catch { $_.Exception -is [Net.WebException] -and $null -ne $_.Exception.Response } }

try {
    Install-Candidate $InputDirectory
    Stop-Lively
    [Net.ServicePointManager]::SecurityProtocol = 'Tls12'
    [Audio]::MuteSpeakers()
    Start-EventServer
    # WebView2 itself listens on the network for some sites; Windows' question about it would cover the wallpaper.
    Start-Process netsh.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList 'advfirewall set allprofiles settings inboundusernotification disable'
    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force

    Invoke-Check 'APP-06' {
        $dir = Join-Path $script:Library 'wallpapers\sounding'
        $null = New-Item -ItemType Directory -Path $dir -Force
        New-Tone "$dir\tone.wav" 330
        Add-Type -OutputType WindowsApplication -OutputAssembly "$dir\sounding.exe" -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @"
using System; using System.IO; using System.Media; using System.Windows.Forms;
static class Program { [STAThread] static void Main() {
    var p = new SoundPlayer(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "tone.wav")); p.PlayLooping();
    Application.Run(new Form { Text = "sounding", Width = 640, Height = 480, BackColor = System.Drawing.Color.Teal });
    GC.KeepAlive(p); } }
"@
        [IO.File]::WriteAllText("$dir\LivelyInfo.json", (@{ AppVersion = '1.0.0.0'; Title = 'sounding'; Thumbnail = ''; Preview = ''; Desc = ''; Author = ''; License = ''; Contact = ''; Type = 0; FileName = 'sounding.exe'; IsAbsolutePath = $false; Arguments = '' } | ConvertTo-Json))
        $null = Start-Lively @{ AudioVolumeGlobal = 60 }
        Invoke-Cli @('setwp', '--file', $dir)
        $id = Wait-Cond 'the program' { @(Get-Process sounding -ErrorAction SilentlyContinue | ForEach-Object Id)[0] } -Seconds 30
        $null = Wait-Cond "the program's audio session" { @([Audio]::Sessions() | Where-Object Pid -EQ $id).Count } -Seconds 20
        $text = foreach ($value in 80, 25, 0, 100) {
            Invoke-Cli @('app', '--volume', "$value")
            $script:Now = -1
            try { $null = Wait-Cond 'the mixer' { foreach ($s in [Audio]::Sessions()) { if ($s.Pid -eq $id) { $script:Now = $s.Volume } }; [Math]::Abs($script:Now - $value / 100) -lt 0.006 } -Seconds 10 }
            catch { throw "Volume $value`: the program's session is at $script:Now" }
            "$value -> $([Math]::Round($script:Now, 2)) (peak $(Get-Peak $id 1.5))"
        }
        "The program's own mixer session followed the setting: $($text -join '; ')"
    }

    # A wallpaper with mpv's own arguments: Lively's player shows it until mpv has been downloaded.
    Invoke-Check 'MPV-DOWNLOAD' {
        if (-not (Test-Internet 'https://github.com')) { throw 'No internet' }
        $dir = Join-Path $script:Library 'wallpapers\arguments'
        $null = New-Item -ItemType Directory -Path $dir -Force
        Copy-Item (Join-Path $InputDirectory 'sample.mp4') $dir
        [IO.File]::WriteAllText("$dir\LivelyInfo.json", (@{ AppVersion = '1.0.0.0'; Title = 'arguments'; Thumbnail = ''; Preview = ''; Desc = ''; Author = ''; License = ''; Contact = ''; Type = 7; FileName = 'sample.mp4'; IsAbsolutePath = $false; Arguments = '--contrast=20' } | ConvertTo-Json))
        $null = Start-Lively
        if (Test-Path "$script:Data\plugins\mpv-*") { throw 'mpv is there before anything needs it' }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Invoke-Cli @('setwp', '--file', $dir)
        $null = Wait-Cond "Lively's player" { Get-Process Lively.Player.Media -ErrorAction SilentlyContinue } -Seconds 30 -PollMs 50
        if (-not (Test-Playing)) { throw 'The video stands still while mpv is downloaded' }
        $first = $clock.Elapsed.TotalSeconds
        $mpv = Wait-Cond 'mpv' { @(Get-Process mpv -ErrorAction SilentlyContinue)[0] } -Seconds 180
        $after = $clock.Elapsed.TotalSeconds
        if ($mpv.Path -notlike "$script:Data\plugins\mpv-*\mpv.exe") { throw "mpv runs from $($mpv.Path)" }
        $null = Wait-Cond 'mpv to play' { try { Test-Playing } catch { $false } } -Seconds 30
        if (Get-Process Lively.Player.Media -ErrorAction SilentlyContinue) { throw 'Both players run' }
        Invoke-Cli @('closewp', '--monitor', '-1')
        $null = Wait-Cond 'mpv to end' { -not (Get-Process mpv -ErrorAction SilentlyContinue) } -Seconds 15
        Invoke-Cli @('setwp', '--file', $dir)
        $null = Wait-Cond 'mpv again' { Get-Process mpv -ErrorAction SilentlyContinue } -Seconds 30 -PollMs 50
        if (Get-Process Lively.Player.Media -ErrorAction SilentlyContinue) { throw 'The own player started although mpv is there' }
        "Lively's player showed the video after $([Math]::Round($first, 1)) s, mpv from the profile took over after $([Math]::Round($after, 1)) s; the next time mpv started at once"
    }

    Invoke-Check 'WEB-06' {
        # Windows' list of players that media keys go to.
        Add-Type -AssemblyName System.Runtime.WindowsRuntime
        $null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
        $null = [Windows.Media.Playback.MediaPlayer, Windows.Media.Playback, ContentType = WindowsRuntime]
        $null = [Windows.Media.Core.MediaSource, Windows.Media.Core, ContentType = WindowsRuntime]
        $as = @([WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
        $manager = $as.MakeGenericMethod([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]).Invoke($null, @([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync())).Result
        function Get-Players { @($manager.GetSessions() | ForEach-Object { "$($_.SourceAppUserModelId) $($_.GetPlaybackInfo().PlaybackStatus)" }) }
        function Press-PlayPause { [Guest]::Press(0xB3, $true, $false); [Guest]::Press(0xB3, $true, $true); Start-Sleep -Seconds 3 }

        $dir = New-PageWallpaper 'music' 'rgb(90,40,140)'
        New-Tone "$dir\tone.wav" 440
        Add-Content -LiteralPath "$dir\index.html" -Value '<audio id="a" src="tone.wav" autoplay loop></audio><script>for (const t of ["play","pause"]) a.addEventListener(t, () => send("audio " + t)); setInterval(() => send("at " + a.paused + " " + a.currentTime), 1000)</script>'
        function Get-Page { (@(Get-Events | Where-Object { $_ -like 'music at *' })[-1] -split ' ')[2] }

        # The same page in an ordinary browser does take the keys, so this test can see it.
        $edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe" | Where-Object { Test-Path $_ })[0]
        Start-Process $edge "--no-first-run --user-data-dir=$env:TEMP\edge-control --autoplay-policy=no-user-gesture-required file:///$($dir -replace '\\', '/' -replace ' ', '%20')/index.html"
        $null = Wait-Cond 'the browser to play' { (Get-Page) -eq 'false' -and @(Get-Players).Count } -Seconds 60
        Start-Sleep -Seconds 3; $players = @(Get-Players); Press-PlayPause
        if ((Get-Page) -ne 'true') { throw "In the browser the key did nothing either, so this shows nothing (players: $($players -join ', '))" }
        Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 3
        $control = "In Edge the key paused the page ($($players -join ', '))"

        $null = Start-Lively @{ AudioVolumeGlobal = 75 }
        Clear-Events
        Invoke-Cli @('setwp', '--file', $dir)
        $null = Wait-Cond 'the wallpaper to play' { (Get-Page) -eq 'false' } -Seconds 60
        Start-Sleep -Seconds 8
        $peak = Get-Peak (Get-WebIds)
        if ($peak -le 0) { throw "The wallpaper makes no sound ($peak)" }
        $players = @(Get-Players); if ($players.Count) { throw "With the wallpaper playing, Windows lists: $($players -join ', ')" }
        Press-PlayPause
        if ((Get-Page) -ne 'false') { throw 'The key paused the wallpaper' }

        $music = [Windows.Media.Playback.MediaPlayer]::new()
        New-Tone "$env:TEMP\music.wav" 550
        $music.IsLoopingEnabled = $true; $music.Source = [Windows.Media.Core.MediaSource]::CreateFromUri([Uri]"file:///$($env:TEMP -replace '\\', '/')/music.wav"); $music.Play()
        try {
            $null = Wait-Cond 'the music player' { "$($music.PlaybackSession.PlaybackState)" -eq 'Playing' -and @(Get-Players).Count } -Seconds 20
            Start-Sleep -Seconds 2
            foreach ($want in 'Paused', 'Playing') {
                Press-PlayPause
                if ("$($music.PlaybackSession.PlaybackState)" -ne $want) { throw "After the key the music is $($music.PlaybackSession.PlaybackState), expected $want" }
                if ((Get-Page) -ne 'false') { throw 'The key paused the wallpaper' }
            }
        } finally { $music.Pause(); $music.Dispose() }
        "$control. As a wallpaper it plays (peak $peak), is not in Windows' list, and Play/Pause paused and resumed the music player only"
    }

    Invoke-Check 'WEB-03' {
        if (-not (Test-Internet 'https://www.shadertoy.com/')) { throw 'Not possible: no connection to shadertoy.com' }
        Start-Site 'https://www.shadertoy.com/view/XsXXDn'
        Start-Sleep -Seconds 8
        Save-Screen 'shadertoy'
        $url = Invoke-Page 'location.href'; $title = Invoke-Page 'document.title'
        if ($url -ne 'https://www.shadertoy.com/embed/XsXXDn?gui=false&t=10&paused=false&muted=true') { throw "The page is $url" }
        $canvas = Invoke-Page 'JSON.stringify([...document.querySelectorAll("canvas")].map(c => { const r = c.getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)] }))'
        if ($canvas -eq '[]') { throw "No canvas; title '$title', text: $(Invoke-Page 'document.body.innerText.slice(0, 200)')" }
        $bar = Invoke-Page '(() => { const b = document.querySelector("#playerBar"); if (!b) return "absent"; const r = b.getBoundingClientRect(); return getComputedStyle(b).display == "none" || getComputedStyle(b).visibility == "hidden" || r.height == 0 || r.top >= innerHeight ? "hidden" : "visible " + r.top + " " + r.height })()'
        if ($bar -like 'visible*') { throw "The control bar is $bar" }
        # Without a real graphics card the shader takes a while to start.
        try { $null = Wait-Cond 'movement' { $script:Seen = @{}; foreach ($i in 1..12) { $script:Seen[(Get-Color 500 420 4) -join ','] = 1; Start-Sleep -Milliseconds 250 }; $script:Seen.Count -ge 4 } -Seconds 40 }
        catch { throw "The shader does not move: $($script:Seen.Keys -join ' '); title '$title', canvas $canvas, the page says: $(Invoke-Page 'document.body.innerText.slice(0, 200)')" }
        Save-Screen 'shadertoy-moving'
        $peak = Get-Peak (Get-WebIds); if ($peak -gt 0) { throw "It sounds ($peak)" }
        "$url, title '$title', canvas $canvas, control bar $bar, $($script:Seen.Count) different colours at one place in 3 s, no sound"
    }

    $video = 'JSON.stringify((v => v && { paused: v.paused, time: v.currentTime, length: v.duration, ready: v.readyState, muted: v.muted })(document.querySelector("video")))'
    function Get-Video { Invoke-Page $video | ConvertFrom-Json }
    function Open-Video {
        if (-not (Test-Internet 'https://www.youtube.com/')) { throw 'Not possible: no connection to youtube.com' }
        # A video of 19 seconds with sound.
        Start-Site 'https://www.youtube.com/watch?v=jNQXAC9IVRw'
        try { $null = Wait-Cond 'the video to play' { $v = Get-Video; $v -and -not $v.paused -and $v.time -gt 1 } -Seconds 45 -PollMs 1000 }
        catch { Save-Screen 'youtube-refused'; throw "$_; the page says: $(Invoke-Page 'document.body.innerText.slice(0, 300)')" }
    }
    Invoke-Check 'WEB-04' {
        Open-Video
        Save-Screen 'youtube'
        $url = Invoke-Page 'location.href'
        if ($url -notlike 'https://www.youtube.com/embed/jNQXAC9IVRw?*' -or $url -notlike '*autoplay=1*' -or $url -notlike '*loop=1*' -or $url -notlike '*controls=0*') { throw "The page is $url" }
        $controls = Invoke-Page '(() => { const b = document.querySelector(".ytp-chrome-bottom"); return b && getComputedStyle(b).display != "none" && b.getBoundingClientRect().height > 0 ? "visible" : "hidden" })()'
        $failed = Invoke-Page '(() => { const e = document.querySelector(".ytp-error"); return e ? e.innerText : "" })()'
        if ($controls -ne 'hidden' -or $failed) { throw "Controls $controls, error '$failed'" }
        $referrer = Invoke-Page 'document.referrer'
        # It starts again by itself.
        $last = (Get-Video).time; $again = $null; $until = [DateTime]::Now.AddSeconds(50)
        while ([DateTime]::Now -lt $until -and $null -eq $again) { Start-Sleep -Milliseconds 700; $v = Get-Video; if (-not $v) { continue }; if ($v.time -lt $last - 5) { $again = "$([Math]::Round($last, 1)) s to $([Math]::Round($v.time, 1)) s" }; $last = $v.time }
        if (-not $again) { throw "It did not start again; now at $last" }
        "$url played by itself, controls hidden, no error, referrer '$referrer', went from $again of $([Math]::Round((Get-Video).length, 1)) s"
    }
    Invoke-Check 'WEB-17' {
        Open-Video
        $loud = Get-Peak (Get-WebIds) 4
        if ($loud -le 0) { throw "The video makes no sound before pausing ($loud)" }
        Invoke-Cli @('app', '--play', 'false'); Start-Sleep -Seconds 3
        $silent = Get-Peak (Get-WebIds) 4
        # The page's own processes may be suspended while paused, and then answer only afterwards.
        $still = $null; $why = ''
        try { $still = Get-Video } catch { $why = "$_" }
        $during = if ($still) { "video paused $($still.paused) at $([Math]::Round($still.time, 2)) s" } else { "the page does not answer ($why)" }
        if ($silent -gt 0.001) { throw "Paused, but the sound goes on: $silent (before $loud); $during" }
        if ($still) {
            if (-not $still.paused) { throw "Only the rendering stopped: $during" }
            Start-Sleep -Seconds 4
            if ([Math]::Abs((Get-Video).time - $still.time) -gt 0.05) { throw 'The video time goes on' }
        }
        Invoke-Cli @('app', '--play', 'true')
        $null = Wait-Cond 'the video to go on' { try { $v = Get-Video; $v -and -not $v.paused } catch { $false } } -Seconds 30 -PollMs 500
        $again = Get-Peak (Get-WebIds) 4
        if ($again -le 0) { throw 'It stayed silent after resuming' }
        "Peak $loud while playing; paused: $silent, $during; resumed: $again"
    }
} catch {
    Save-Screen 'fatal'
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    Get-Process msedge, sounding -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Stop-Lively
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    if ($script:Events) { Get-Events | Set-Content -LiteralPath (Join-Path $OutputDirectory 'events.log') -Encoding UTF8 }
    Write-GuestResults
}
