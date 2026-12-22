<#
.SYNOPSIS
Guest-side system media session checks (NP-01, NP-03, SCR-05) for Windows Sandbox.
.DESCRIPTION
Publishes real media sessions with gsmtc_publisher.exe and observes only the staged app: a web
wallpaper reports every livelyCurrentTrack call it receives, and the screensaver's own window
shows whether an idle start was suppressed.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$RpcToolPath,
    [Parameter(Mandatory)][string]$WebView2Path,
    [Parameter(Mandatory)][string]$InstallerPath,
    [string[]]$Only = @()
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'sandbox-common.ps1')
$Only = @($Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })

$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
Start-Transcript -Path (Join-Path $OutputDirectory 'transcript.log') -Force | Out-Null
if ($env:USERNAME -ne 'WDAGUtilityAccount') {
    Stop-Transcript | Out-Null
    throw "Refusing to run outside Windows Sandbox."
}

$results = [Collections.Generic.List[object]]::new()
function Invoke-Check {
    param([string]$Row, [scriptblock]$Body)
    if ($Only.Count -gt 0 -and $Only -notcontains $Row) { return }
    $status = 'PASS'
    try { $detail = [string](& $Body) } catch {
        $status = 'FAIL'
        $detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    }
    $results.Add([ordered]@{ row = $Row; status = $status; detail = $detail })
    Write-Host "[$status] $Row - $detail"
}
function Wait-Cond {
    param([string]$Desc, [scriptblock]$Cond, [int]$Seconds = 20, [int]$PollMs = 250)
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        $v = & $Cond
        if ($v) { return $v }
        Start-Sleep -Milliseconds $PollMs
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Desc"
}

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class GuestWin32 {
    delegate bool EnumProc(IntPtr hwnd, IntPtr l);
    [StructLayout(LayoutKind.Sequential)] struct LastInput { public uint Size; public uint Time; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LastInput i);
    [DllImport("kernel32.dll")] static extern uint GetTickCount();
    public static double IdleSeconds() {
        var i = new LastInput { Size = (uint)Marshal.SizeOf(typeof(LastInput)) };
        return GetLastInputInfo(ref i) ? unchecked(GetTickCount() - i.Time) / 1000.0 : 0;
    }
    public static int VisibleWindows(string cls, uint owner) {
        int n = 0;
        EnumWindows((h, l) => {
            uint pid; GetWindowThreadProcessId(h, out pid);
            var s = new StringBuilder(256); GetClassNameW(h, s, 256);
            if (pid == owner && s.ToString() == cls && IsWindowVisible(h)) n++;
            return true;
        }, IntPtr.Zero);
        return n;
    }
}
"@

$publisherExe = Join-Path (Split-Path -Parent $RpcToolPath) 'gsmtc_publisher.exe'
if (-not (Test-Path -LiteralPath $publisherExe -PathType Leaf)) { throw "Missing $publisherExe" }
$env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $WebView2Path

$coreExe = Join-Path $PackageDirectory 'Lively.exe'
$cliExe = Join-Path $PackageDirectory 'Livelycu.exe'
$identity = Join-Path $PackageDirectory 'Lively.identity'
$upstreamId = (Test-Path -LiteralPath $identity) -and ((Get-Content -LiteralPath $identity -Raw).Trim() -ceq 'upstream')
$dataDir = Join-Path $env:LOCALAPPDATA $(if ($upstreamId) { 'Lively Wallpaper' } else { 'Lively Wallpaper Rust' })
$workDir = Join-Path $env:TEMP 'lively-gsmtc'
$null = New-Item -ItemType Directory -Path $workDir -Force

function New-SolidPng {
    param([string]$Name, [int]$R, [int]$G, [int]$B)
    $path = Join-Path $workDir $Name
    $bmp = [System.Drawing.Bitmap]::new(64, 64)
    $gfx = [System.Drawing.Graphics]::FromImage($bmp)
    $gfx.Clear([System.Drawing.Color]::FromArgb($R, $G, $B))
    $gfx.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    return $path
}
$redPng = New-SolidPng 'red.png' 220 20 60
$bluePng = New-SolidPng 'blue.png' 65 105 225

# Everything the wallpaper page reports arrives here as a request URL.
$port = 48731
$listener = [System.Net.HttpListener]::new()
$listener.Prefixes.Add("http://127.0.0.1:$port/")
$listener.Start()
$received = [System.Collections.Concurrent.ConcurrentQueue[string]]::new()
$listenerJob = [PowerShell]::Create().AddScript({
    param($l, $q)
    while ($l.IsListening) {
        try {
            $ctx = $l.GetContext()
            $q.Enqueue([Uri]::UnescapeDataString($ctx.Request.Url.Query))
            $ctx.Response.Headers.Add('Access-Control-Allow-Origin', '*')
            $ctx.Response.Close()
        } catch { break }
    }
}).AddArgument($listener).AddArgument($received)
$null = $listenerJob.BeginInvoke()
function Get-PageEvents { return @($received.ToArray()) }

function Start-Publisher {
    $psi = [System.Diagnostics.ProcessStartInfo]::new($publisherExe)
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    Read-Reply $p 'READY'
    return $p
}
function Read-Reply {
    param($Publisher, [string]$Expected)
    $task = $Publisher.StandardOutput.ReadLineAsync()
    if (-not $task.Wait(10000)) { throw "Publisher did not answer '$Expected'" }
    if ($task.Result -ne $Expected) { throw "Publisher answered '$($task.Result)' instead of '$Expected'" }
}
function Send-Publisher {
    param($Publisher, [string]$Command, [string]$Expected = 'OK')
    $Publisher.StandardInput.WriteLine($Command)
    $Publisher.StandardInput.Flush()
    Read-Reply $Publisher $Expected
}

function Stop-AllLively {
    Get-Process -Name 'Lively', 'Lively.UI', 'Lively.Watchdog', 'Lively.Player.Media', 'Lively.Player.Web', 'gsmtc_publisher' -ErrorAction SilentlyContinue |
        Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 700
}
function Start-Core {
    param([hashtable]$Settings)
    $null = New-Item -ItemType Directory -Path (Join-Path $dataDir 'Library\wallpapers') -Force
    $all = @{ IsFirstRun = $false; WallpaperDir = (Join-Path $dataDir 'Library'); RemoteDesktopPause = 1; AppFocusPause = 1; AppFullscreenPause = 1 }
    foreach ($k in $Settings.Keys) { $all[$k] = $Settings[$k] }
    [IO.File]::WriteAllText((Join-Path $dataDir 'Settings.json'), ($all | ConvertTo-Json))
    [IO.File]::WriteAllText((Join-Path $dataDir 'WallpaperLayout.json'), '[]')
    $core = Start-Process -FilePath $coreExe -PassThru
    $null = Wait-Cond 'core RPC' {
        if ($core.HasExited) { throw "Lively.exe exited with $($core.ExitCode)" }
        $ErrorActionPreference = 'Continue'
        $null = & $cliExe app 2>&1
        return ($LASTEXITCODE -eq 0)
    } -Seconds 25
    return $core
}

try {
    # A clean guest has no VC++ runtime; Setup supplies it.
    $setup = Start-Process -FilePath $InstallerPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH' -PassThru -Wait
    if ($setup.ExitCode -ne 0) { throw "Setup exited with $($setup.ExitCode)" }
    Stop-AllLively
    if ($Only.Count -eq 0 -or $Only -contains 'NP-01' -or $Only -contains 'NP-03') {
        $fixture = Join-Path $dataDir 'Library\wallpapers\media-fixture'
        $null = New-Item -ItemType Directory -Path $fixture -Force
        [IO.File]::WriteAllText((Join-Path $fixture 'LivelyInfo.json'), (@{
            AppVersion = '1.0.0.0'; Title = 'Media fixture'; Thumbnail = ''; Preview = ''; Desc = ''; Author = ''
            License = ''; Contact = ''; Type = 1; FileName = 'index.html'; IsAbsolutePath = $false
            Arguments = '--system-nowplaying true'
        } | ConvertTo-Json))
        # The artwork is decoded by the page, so a track counts only with its real picture.
        [IO.File]::WriteAllText((Join-Path $fixture 'index.html'), @"
<!doctype html><meta charset="utf-8"><body style="background:#224488"><script>
const send = q => { const x = new XMLHttpRequest(); x.open('GET', 'http://127.0.0.1:$port/?' + encodeURIComponent(q), false); x.send(); };
send('loaded');
function livelyCurrentTrack(text) {
  const t = JSON.parse(text);
  if (t === null) { send('track=null'); return; }
  const head = 'track=' + t.Title + '|' + t.Artist + '|';
  if (!t.Thumbnail) { send(head + 'none'); return; }
  const i = new Image();
  i.onload = () => {
    const c = document.createElement('canvas'); c.width = c.height = 1;
    const g = c.getContext('2d'); g.drawImage(i, 0, 0, 1, 1);
    send(head + [...g.getImageData(0, 0, 1, 1).data].slice(0, 3).join(','));
  };
  i.onerror = () => send(head + 'undecodable');
  i.src = 'data:image/png;base64,' + t.Thumbnail;
}
</script>
"@)
        $null = Start-Core @{}
        $ErrorActionPreference = 'Continue'
        $out = & $cliExe setwp --file $fixture 2>&1
        $ErrorActionPreference = 'Stop'
        if ($LASTEXITCODE -ne 0) { throw "setwp failed: $out" }
        $null = Wait-Cond 'wallpaper page' { (Get-PageEvents) -contains '?loaded' } -Seconds 30
        $publisher = Start-Publisher

        function Wait-Track {
            param([string]$Title, [string]$Artist, [int[]]$Rgb)
            $prefix = "?track=$Title|$Artist|"
            Wait-Cond "wallpaper to receive $Title with its artwork" {
                foreach ($e in Get-PageEvents) {
                    if (-not $e.StartsWith($prefix)) { continue }
                    $seen = $e.Substring($prefix.Length) -split ','
                    if ($seen.Count -ne 3) { continue }
                    $far = 0..2 | Where-Object { [Math]::Abs([int]$seen[$_] - $Rgb[$_]) -gt 4 }
                    if (-not $far) { return $e }
                }
            } -Seconds 20
        }
        Invoke-Check 'NP-01' {
            Send-Publisher $publisher "TRACK Track One|Artist Alpha|$redPng"
            $one = Wait-Track 'Track One' 'Artist Alpha' 220, 20, 60
            Send-Publisher $publisher "TRACK Track Two|Artist Beta|$bluePng"
            $two = Wait-Track 'Track Two' 'Artist Beta' 65, 105, 225
            "Wallpaper received $one then $two"
        }
        Invoke-Check 'NP-03' {
            $before = @(Get-PageEvents)
            if ($before.Count -eq 0 -or $before[-1] -notlike '?track=Track Two|*') { throw "Last event before closing is '$($before[-1])'" }
            Send-Publisher $publisher 'QUIT' 'BYE'
            $null = Wait-Cond 'wallpaper to receive a null track' {
                $now = @(Get-PageEvents)
                $now.Count -gt $before.Count -and $now[-1] -eq '?track=null'
            } -Seconds 20
            'Wallpaper received a null track after the only session closed'
        }
    }

    Invoke-Check 'SCR-05' {
        Stop-AllLively
        $publisher = Start-Publisher
        Send-Publisher $publisher "TRACK Idle Guard|Artist|$redPng"
        $core = Start-Core @{ ScreensaverIdleDelay = 1; ScreensaverType = 0; ScreensaverAudioIdleCheck = $false; ScreensaverLockOnResume = $false; ScreensaverFadeIn = $false }
        $cover = 'LivelyRust.Screensaver.Cover'
        # One minute of delay plus the 30 s timer: by 100 s an unsuppressed saver has started.
        $deadline = [DateTime]::UtcNow.AddSeconds(100)
        while ([DateTime]::UtcNow -lt $deadline) {
            if ([GuestWin32]::VisibleWindows($cover, $core.Id) -gt 0) { throw 'Screensaver started while media was playing' }
            Start-Sleep -Seconds 1
        }
        $idle = [GuestWin32]::IdleSeconds()
        if ($idle -lt 95) { throw "The guest was idle for only ${idle}s" }
        Send-Publisher $publisher 'QUIT' 'BYE'
        $stopped = [DateTime]::UtcNow
        $null = Wait-Cond 'screensaver after the session closed' { [GuestWin32]::VisibleWindows($cover, $core.Id) -gt 0 } -Seconds 45
        $after = [Math]::Round(([DateTime]::UtcNow - $stopped).TotalSeconds, 1)
        "Suppressed for $([Math]::Round($idle)) s of idle time with media playing; started $after s after the session closed"
    }
} catch {
    $results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    Stop-AllLively
    $listener.Stop()
    Get-PageEvents | Set-Content -LiteralPath (Join-Path $OutputDirectory 'page-events.log') -Encoding UTF8
    $logs = Join-Path $dataDir 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    Write-LivelySandboxCompletion -OutputDirectory $OutputDirectory -Summary ([ordered]@{
        completed_at     = [DateTimeOffset]::UtcNow.ToString('o')
        candidate_hashes = (Get-LivelyCandidateHashes -PackageDirectory $PackageDirectory -InstallerPath $InstallerPath -RpcToolPath $RpcToolPath)
        results          = @($results)
    })
    Stop-Transcript | Out-Null
}
