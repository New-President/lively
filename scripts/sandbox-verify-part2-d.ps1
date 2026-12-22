<#
.SYNOPSIS
Guest-side Part 2 Batch D-1 automated parity verifier for Windows Sandbox.
.DESCRIPTION
Verifies SET-42, TRAY-03, TRAY-24, SET-03, THEME-03, SET-55, L10N-05 inside Windows Sandbox.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$RpcToolPath,
    [string]$InstallerPath,
    [string]$WebView2Path,
    [string[]]$Only,
    [switch]$AllowNonSandbox
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
$transcriptPath = Join-Path $OutputDirectory 'transcript.log'
Start-Transcript -Path $transcriptPath -Force | Out-Null

$isSandbox = ($env:USERNAME -eq 'WDAGUtilityAccount')
if (-not $isSandbox -and -not $AllowNonSandbox) {
    Stop-Transcript | Out-Null
    throw "Refusing to run outside Windows Sandbox (current user: $env:USERNAME)."
}

$onlySet = @{}
if ($Only) { foreach ($r in $Only) { $onlySet[$r.Trim().ToUpperInvariant()] = $true } }
function Should-Run { param([string]$Row) if ($onlySet.Count -eq 0) { return $true }; return $onlySet.ContainsKey($Row.ToUpperInvariant()) }

$results = [Collections.Generic.List[object]]::new()
function Add-Result {
    param([string]$Row, [ValidateSet('PASS', 'FAIL', 'SKIP')][string]$Status, [string]$Detail)
    $results.Add([ordered]@{ row = $Row; status = $Status; detail = $Detail })
    Write-Host "[$Status] $Row - $Detail"
}
function Invoke-Check {
    param([string]$Row, [scriptblock]$Body)
    if (-not (Should-Run $Row)) { return }
    try {
        $detail = & $Body
        Add-Result -Row $Row -Status 'PASS' -Detail ([string]$detail)
    } catch {
        Add-Result -Row $Row -Status 'FAIL' -Detail $_.Exception.Message
    }
}
function Wait-Cond {
    param([string]$Desc, [scriptblock]$Cond, [int]$Seconds = 20, [int]$PollMs = 200)
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        $v = & $Cond
        if ($v) { return $v }
        Start-Sleep -Milliseconds $PollMs
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Desc"
}

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Part2DWin32 {
    public delegate bool EnumWindowsProc(IntPtr hwnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    public struct NotifyIconIdentifier {
        public uint cbSize;
        public IntPtr hWnd;
        public uint uID;
        public Guid guidItem;
    }

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder sb, int cap);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wParam, string lParam, uint flags, uint timeout, out IntPtr res);
    [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr hMenu);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetMenuString(IntPtr hMenu, uint pos, StringBuilder sb, int cap, uint flags);
    [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr hMenu, uint pos, uint flags);
    [DllImport("shell32.dll")]
    private static extern int Shell_NotifyIconGetRect(ref NotifyIconIdentifier identifier, out Rect iconLocation);

    public const uint WM_KEYDOWN = 0x0100;
    public const uint WM_SETTINGCHANGE = 0x001A;
    public const uint MN_GETHMENU = 0x01E1;
    public const uint WM_RBUTTONUP = 0x0205;
    public const uint TRAY_CALLBACK = 0x8000 + 0x150;
    public const uint MF_BYPOSITION = 0x0400;
    public const uint MF_SEPARATOR = 0x0800;

    public static string ClassName(IntPtr hwnd) {
        var sb = new StringBuilder(256);
        GetClassName(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }
    public static IntPtr[] FindWindows(uint pid, string className) {
        var list = new List<IntPtr>();
        EnumWindows((h, _) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if ((pid == 0 || p == pid) && (string.IsNullOrEmpty(className) || ClassName(h) == className)) list.Add(h);
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }
    public static bool HasTrayIcon(IntPtr shellHwnd, uint iconId) {
        var id = new NotifyIconIdentifier { cbSize = (uint)Marshal.SizeOf(typeof(NotifyIconIdentifier)), hWnd = shellHwnd, uID = iconId, guidItem = Guid.Empty };
        Rect r;
        int hr = Shell_NotifyIconGetRect(ref id, out r);
        return hr == 0;
    }
    public static string[] ReadMenuItems(IntPtr hMenu) {
        int count = GetMenuItemCount(hMenu);
        var list = new List<string>();
        for (int i = 0; i < count; i++) {
            uint state = GetMenuState(hMenu, (uint)i, MF_BYPOSITION);
            if ((state & MF_SEPARATOR) != 0) {
                list.Add("---");
            } else {
                var sb = new StringBuilder(256);
                GetMenuString(hMenu, (uint)i, sb, sb.Capacity, MF_BYPOSITION);
                list.Add(sb.ToString());
            }
        }
        return list.ToArray();
    }
}
"@

$workPkg = 'C:\LivelyGuestP2D\app'
$dataDir = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$coreExe = Join-Path $workPkg 'Lively.exe'
$cliExe  = Join-Path $workPkg 'Livelycu.exe'
$rpcExe  = 'C:\LivelyGuestP2D\sandbox_rpc.exe'

function Stop-AllLively {
    Get-Process -Name 'Lively','Lively.UI','Lively.Watchdog','Lively.Player.Web','Lively.Player.Media' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 600
}
function Test-CoreReady {
    $ErrorActionPreference = 'Continue'
    $null = & $cliExe app 2>&1
    return ($LASTEXITCODE -eq 0)
}
function Invoke-Rpc {
    param([string[]]$RpcArgs)
    $ErrorActionPreference = 'Continue'
    $out = & $rpcExe @RpcArgs 2>&1
    if ($LASTEXITCODE -ne 0) { throw "sandbox_rpc $($RpcArgs -join ' ') failed ($LASTEXITCODE): $out" }
    return ($out -join "`n")
}
function Read-TrayMenuLabels {
    param([IntPtr]$ShellHwnd, [uint32]$CorePid)
    $null = [Part2DWin32]::PostMessage($ShellHwnd, [Part2DWin32]::TRAY_CALLBACK, [IntPtr]1, [IntPtr][Part2DWin32]::WM_RBUTTONUP)
    $menuWnd = Wait-Cond 'tray popup menu (#32768)' {
        [Part2DWin32]::FindWindows($CorePid, '#32768') | Where-Object { [Part2DWin32]::IsWindowVisible($_) } | Select-Object -First 1
    } -Seconds 8
    $hMenu = [Part2DWin32]::SendMessage($menuWnd, [Part2DWin32]::MN_GETHMENU, [IntPtr]::Zero, [IntPtr]::Zero)
    if ($hMenu -eq [IntPtr]::Zero) { throw 'MN_GETHMENU returned null' }
    $items = [Part2DWin32]::ReadMenuItems($hMenu)
    $null = [Part2DWin32]::PostMessage($menuWnd, [Part2DWin32]::WM_KEYDOWN, [IntPtr]0x1B, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 200
    return $items
}
function Get-UiTextSnapshot {
    param([uint32]$UiPid)
    $hwnd = Wait-Cond 'visible Lively.UI window' {
        [Part2DWin32]::FindWindows($UiPid, $null) | Where-Object { [Part2DWin32]::IsWindowVisible($_) } | Select-Object -First 1
    } -Seconds 15
    $el = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $all = $el.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $names = [Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt $all.Count; $i++) {
        $n = $all[$i].Current.Name
        if ($n -and $n.Trim().Length -gt 0) { $names.Add($n.Trim()) }
    }
    return ($names -join ' | ')
}

# Loopback HTTP listener for SET-55 web prefers-color-scheme
$evPort = 48724
$listener = [System.Net.HttpListener]::new()
$listener.Prefixes.Add("http://127.0.0.1:$evPort/")
$listener.Start()
$receivedEvents = [System.Collections.Concurrent.ConcurrentQueue[string]]::new()
$listenerJob = [PowerShell]::Create().AddScript({
    param($l, $q)
    while ($l.IsListening) {
        try {
            $ctx = $l.GetContext()
            $q.Enqueue($ctx.Request.RawUrl)
            $bytes = [System.Text.Encoding]::UTF8.GetBytes('ok')
            $ctx.Response.StatusCode = 200
            $ctx.Response.Headers.Add('Access-Control-Allow-Origin', '*')
            $ctx.Response.OutputStream.Write($bytes, 0, $bytes.Length)
            $ctx.Response.Close()
        } catch { break }
    }
}).AddArgument($listener).AddArgument($receivedEvents)
$listenerAsync = $listenerJob.BeginInvoke()
function Clear-WebEvents { $tmp = $null; while ($receivedEvents.TryDequeue([ref]$tmp)) {} }
function Get-WebEvents { return @($receivedEvents.ToArray()) }

try {
    Stop-AllLively
    if ($InstallerPath -and (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
        $ip = Start-Process -FilePath $InstallerPath -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/NOAUTOLAUNCH') -Wait -PassThru
        Write-Host "VC++ runtime installer exit=$($ip.ExitCode)"
    }
    if (Test-Path -LiteralPath 'C:\LivelyGuestP2D') { Remove-Item -LiteralPath 'C:\LivelyGuestP2D' -Recurse -Force }
    $null = New-Item -ItemType Directory -Path $workPkg -Force
    Copy-Item -Path (Join-Path $PackageDirectory '*') -Destination $workPkg -Recurse -Force
    Copy-Item -LiteralPath $RpcToolPath -Destination $rpcExe -Force

    if ($WebView2Path -and (Test-Path $WebView2Path)) {
        $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $WebView2Path
    }

    # 1. SET-42 & TRAY-03: Default SysTrayIcon=true on fresh Settings.json, toggling hides/shows tray icon immediately
    $script:coreProc = $null
    $script:shellHwnd = [IntPtr]::Zero
    Invoke-Check 'SET-42' {
        if (Test-Path $dataDir) { Remove-Item -Recurse -Force $dataDir }
        $script:coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
        $null = Wait-Cond 'core IPC ready (fresh Settings.json)' { Test-CoreReady } -Seconds 45
        # Close auto-opened first-run UI if any
        Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        $settingsFile = Join-Path $dataDir 'Settings.json'
        $json = Get-Content -LiteralPath $settingsFile -Raw | ConvertFrom-Json
        if ($json.SysTrayIcon -ne $true) { throw "Expected default SysTrayIcon=true, got $($json.SysTrayIcon)" }
        $script:shellHwnd = Wait-Cond 'LivelyRust.Shell.Window' {
            [Part2DWin32]::FindWindows([uint32]$script:coreProc.Id, 'LivelyRust.Shell.Window') | Select-Object -First 1
        } -Seconds 10
        $null = Wait-Cond 'tray icon initially present' { [Part2DWin32]::HasTrayIcon($script:shellHwnd, 1) } -Seconds 10
        return "Fresh Settings.json defaulted SysTrayIcon=true and tray icon is visible in notification area"
    }

    Invoke-Check 'TRAY-03' {
        if (-not $script:coreProc -or $script:coreProc.HasExited) { throw 'Core not running' }
        Invoke-Rpc @('set-tray', 'false') | Out-Null
        $null = Wait-Cond 'tray icon hidden after SysTrayIcon=false' { -not [Part2DWin32]::HasTrayIcon($script:shellHwnd, 1) } -Seconds 10
        Invoke-Rpc @('set-tray', 'true') | Out-Null
        $null = Wait-Cond 'tray icon restored after SysTrayIcon=true' { [Part2DWin32]::HasTrayIcon($script:shellHwnd, 1) } -Seconds 10
        return "Toggling SysTrayIcon via RPC immediately hid and restored the live notification area icon"
    }

    # 2. TRAY-24 & SET-03: Switching Language updates tray HMENU labels and UI strings immediately
    Invoke-Check 'TRAY-24' {
        Invoke-Rpc @('set-language', 'en-US') | Out-Null
        Start-Sleep -Milliseconds 400
        $enLabels = Read-TrayMenuLabels -ShellHwnd $script:shellHwnd -CorePid ([uint32]$script:coreProc.Id)
        $enJoin = $enLabels -join ' ; '
        if ($enJoin -notmatch 'Open Lively' -or $enJoin -notmatch 'Exit') {
            throw "Expected English tray labels, got: $enJoin"
        }
        Invoke-Rpc @('set-language', 'de-DE') | Out-Null
        Start-Sleep -Milliseconds 500
        $deLabels = Read-TrayMenuLabels -ShellHwnd $script:shellHwnd -CorePid ([uint32]$script:coreProc.Id)
        $deJoin = $deLabels -join ' ; '
        if ($deJoin -eq $enJoin -or $deJoin -match 'Open Lively') {
            throw "Tray labels did not re-localise to de-DE: $deJoin"
        }
        return "Tray HMENU updated immediately: en-US ('$($enLabels[0])'..'$($enLabels[-1])') -> de-DE ('$($deLabels[0])'..'$($deLabels[-1])')"
    }

    Invoke-Check 'SET-03' {
        . (Join-Path $PSScriptRoot 'sandbox-common.ps1')
        if (-not $script:coreProc -or $script:coreProc.HasExited) {
            if (Test-Path $dataDir) { Remove-Item -Recurse -Force $dataDir }
            $script:coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
            $null = Wait-Cond 'core IPC ready (SET-03 standalone)' { Test-CoreReady } -Seconds 45
            Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
            $script:shellHwnd = Wait-Cond 'LivelyRust.Shell.Window (SET-03)' {
                [Part2DWin32]::FindWindows([uint32]$script:coreProc.Id, 'LivelyRust.Shell.Window') | Select-Object -First 1
            } -Seconds 10
        }
        # Seed a localized wallpaper in the Library to verify live wallpaper metadata re-localization
        $locDir = Join-Path $dataDir 'Library\wallpapers\sandbox-set03-loc'
        $null = New-Item -ItemType Directory -Path $locDir -Force
        $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
        [System.IO.File]::WriteAllText((Join-Path $locDir 'index.html'), '<!doctype html><html><body>SET-03</body></html>', $utf8NoBom)
        [System.IO.File]::WriteAllText((Join-Path $locDir 'LivelyInfo.json'), '{"AppVersion":"2.0.0.0","Title":"English Fixture Title","Desc":"English description","Type":1,"FileName":"index.html","IsAbsolutePath":false}', $utf8NoBom)
        [System.IO.File]::WriteAllText((Join-Path $locDir 'LivelyInfo.loc.json'), '{"Languages":{"de-DE":{"Title":"Deutscher Fixture Titel","Desc":"Deutsche Beschreibung"}}}', $utf8NoBom)

        # Start in en-US and keep Lively.UI open (same PID) across en-US -> de-DE -> en-US
        Invoke-Rpc @('set-language', 'en-US') | Out-Null
        Start-Sleep -Milliseconds 400
        Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 400
        & $cliExe app --showApp true | Out-Null
        $uiProc = Wait-Cond 'Lively.UI running for live SET-03' {
            Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
        } -Seconds 15
        $uiPid = $uiProc.Id
        $script:lastUia = ''
        $uiHwnd = [IntPtr]::Zero
        try {
            $enTexts = Wait-Cond 'English UI labels and wallpaper metadata' {
                $wins = [Part2DWin32]::FindWindows([uint32]$uiPid, $null) | Where-Object { [Part2DWin32]::IsWindowVisible($_) }
                foreach ($w in $wins) {
                    $t = (Get-LivelyUiaTexts -Hwnd $w) -join ' | '
                    if (-not [string]::IsNullOrWhiteSpace($t)) {
                        $script:lastUia = "hwnd=$w class=$([Part2DWin32]::ClassName($w)) texts=$t"
                    }
                    if ($t -match 'Library' -and $t -match 'General' -and $t -match 'Performance' -and $t -match 'English Fixture Title') {
                        $script:set03Hwnd = $w
                        return $t
                    }
                }
                return $null
            } -Seconds 20
        } catch {
            throw "$($_.Exception.Message); observed='$($script:lastUia)'"
        }
        $uiHwnd = $script:set03Hwnd

        # Switch to de-DE WITHOUT restarting Lively.UI
        Invoke-Rpc @('set-language', 'de-DE') | Out-Null
        $script:lastUia = ''
        try {
            $deTexts = Wait-Cond 'live German UI labels and wallpaper metadata (same PID)' {
                $t = (Get-LivelyUiaTexts -Hwnd $uiHwnd) -join ' | '
                $script:lastUia = $t
                if ($t -match 'Bibliothek' -and $t -match 'Allgemein' -and $t -match 'Leistung' -and $t -match 'Deutscher Fixture Titel') { return $t }
                return $null
            } -Seconds 15
        } catch {
            throw "$($_.Exception.Message); observed='$($script:lastUia)'"
        }
        $uiNow = Get-Process -Id $uiPid -ErrorAction SilentlyContinue
        if (-not $uiNow -or $uiNow.HasExited) { throw "Lively.UI PID=$uiPid restarted or exited during en-US -> de-DE switch" }
        $deTray = (Read-TrayMenuLabels -ShellHwnd $script:shellHwnd -CorePid ([uint32]$script:coreProc.Id)) -join ' ; '
        if ($deTray -match 'Open Lively' -or $deTray -notmatch 'Beenden') {
            throw "Tray menu did not switch to de-DE: $deTray"
        }

        # Switch back to en-US WITHOUT restarting Lively.UI
        Invoke-Rpc @('set-language', 'en-US') | Out-Null
        $script:lastUia = ''
        try {
            $enTexts2 = Wait-Cond 'live English UI labels and wallpaper metadata restored (same PID)' {
                $t = (Get-LivelyUiaTexts -Hwnd $uiHwnd) -join ' | '
                $script:lastUia = $t
                if ($t -match 'Library' -and $t -match 'General' -and $t -match 'Performance' -and $t -match 'English Fixture Title') { return $t }
                return $null
            } -Seconds 15
        } catch {
            throw "$($_.Exception.Message); observed='$($script:lastUia)'"
        }
        $uiNow2 = Get-Process -Id $uiPid -ErrorAction SilentlyContinue
        if (-not $uiNow2 -or $uiNow2.HasExited) { throw "Lively.UI PID=$uiPid restarted or exited during de-DE -> en-US switch" }
        $enTray = (Read-TrayMenuLabels -ShellHwnd $script:shellHwnd -CorePid ([uint32]$script:coreProc.Id)) -join ' ; '
        if ($enTray -notmatch 'Open Lively' -or $enTray -notmatch 'Exit') {
            throw "Tray menu did not revert to en-US: $enTray"
        }
        $savedLang = (Get-Content -LiteralPath (Join-Path $dataDir 'Settings.json') -Raw | ConvertFrom-Json).Language
        if ($savedLang -ne 'en-US') { throw "Settings.json Language=$savedLang, expected en-US" }
        return "Live language switch (same Lively.UI PID=$uiPid) updated UI labels (Library/General/Performance <-> Bibliothek/Allgemein/Leistung), wallpaper metadata (English Fixture Title <-> Deutscher Fixture Titel), and tray HMENU without restarting UI"
    }

    # 3. THEME-03: Switching Light/Dark with UI open restarts Lively.UI.exe with a new PID
    Invoke-Check 'THEME-03' {
        Invoke-Rpc @('set-theme', '2') | Out-Null
        Start-Sleep -Milliseconds 600
        $ui1 = Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $ui1) {
            & $cliExe app --showApp true | Out-Null
            $ui1 = Wait-Cond 'Lively.UI open before theme switch' {
                Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
            } -Seconds 15
        }
        $pid1 = $ui1.Id
        Invoke-Rpc @('set-theme', '1') | Out-Null
        $ui2 = Wait-Cond 'new Lively.UI PID after Dark->Light' {
            Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $pid1 } | Select-Object -First 1
        } -Seconds 15
        $pid2 = $ui2.Id
        Invoke-Rpc @('set-theme', '2') | Out-Null
        $ui3 = Wait-Cond 'new Lively.UI PID after Light->Dark' {
            Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $pid2 } | Select-Object -First 1
        } -Seconds 15
        return "ApplicationTheme switch restarted Lively.UI cleanly: Dark PID=$pid1 -> Light PID=$pid2 -> Dark PID=$($ui3.Id)"
    }

    # 4. SET-55: ApplicationTheme Dark (2), Light (1), Auto (0) + Windows AppsUseLightTheme -> web prefers-color-scheme matches
    Invoke-Check 'SET-55' {
        $themeDir = Join-Path $dataDir 'Library\wallpapers\sandbox-theme-fixture'
        $null = New-Item -ItemType Directory -Path $themeDir -Force
        @"
{"AppVersion":"1.0.0.0","Title":"Theme Fixture","Thumbnail":"","Preview":"","Desc":"Test","Author":"Test","License":"","Contact":"","Type":1,"FileName":"index.html","Arguments":"","IsAbsolutePath":false}
"@ | Set-Content -LiteralPath (Join-Path $themeDir 'LivelyInfo.json') -Encoding UTF8
        @"
<!doctype html>
<html><body><script>
const mq = window.matchMedia('(prefers-color-scheme: dark)');
function report(tag) {
  try { const x = new XMLHttpRequest(); x.open('GET', 'http://127.0.0.1:$evPort/theme?tag=' + tag + '&dark=' + (mq.matches ? '1' : '0') + '&ts=' + Date.now(), false); x.send(); } catch(e){}
}
mq.addEventListener('change', () => report('change'));
report('init');
</script></body></html>
"@ | Set-Content -LiteralPath (Join-Path $themeDir 'index.html') -Encoding UTF8

        # Ensure RemoteDesktopPause=1 so web wallpaper runs unpaused
        Stop-AllLively
        $sPath = Join-Path $dataDir 'Settings.json'
        $sObj = Get-Content -LiteralPath $sPath -Raw | ConvertFrom-Json
        $sObj.RemoteDesktopPause = 1
        $sObj.ApplicationTheme = 2
        ($sObj | ConvertTo-Json -Depth 6) | Set-Content -LiteralPath $sPath -Encoding UTF8
        '[]' | Set-Content -LiteralPath (Join-Path $dataDir 'WallpaperLayout.json') -Encoding UTF8

        $coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
        $null = Wait-Cond 'core ready for SET-55' { Test-CoreReady } -Seconds 25
        Clear-WebEvents
        & $cliExe setwp --file $themeDir | Out-Null
        $null = Wait-Cond 'web fixture reported dark=1 under Dark theme' {
            @(Get-WebEvents | Where-Object { $_ -like '*dark=1*' }).Count -gt 0
        } -Seconds 25

        # Switch to Light (1) and re-apply or wait for live change
        Clear-WebEvents
        Invoke-Rpc @('set-theme', '1') | Out-Null
        $lightGot = $false
        $dl = [DateTime]::UtcNow.AddSeconds(5)
        while ([DateTime]::UtcNow -lt $dl) {
            if (@(Get-WebEvents | Where-Object { $_ -like '*dark=0*' }).Count -gt 0) { $lightGot = $true; break }
            Start-Sleep -Milliseconds 200
        }
        if (-not $lightGot) {
            & $cliExe closewp --monitor -1 | Out-Null
            Start-Sleep -Milliseconds 400
            & $cliExe setwp --file $themeDir | Out-Null
            $null = Wait-Cond 'web fixture reported dark=0 under Light theme' {
                @(Get-WebEvents | Where-Object { $_ -like '*dark=0*' }).Count -gt 0
            } -Seconds 20
        }

        # Switch to Auto (0) and toggle Windows AppsUseLightTheme: 0 (Dark) -> 1 (Light)
        $regPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
        $origLight = (Get-ItemProperty -Path $regPath -Name AppsUseLightTheme -ErrorAction SilentlyContinue).AppsUseLightTheme
        try {
            Set-ItemProperty -Path $regPath -Name AppsUseLightTheme -Value 0 -Type DWord
            $res = [IntPtr]::Zero
            $null = [Part2DWin32]::SendMessageTimeout([IntPtr]0xFFFF, [Part2DWin32]::WM_SETTINGCHANGE, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 1000, [ref]$res)
            Invoke-Rpc @('set-theme', '0') | Out-Null
            Clear-WebEvents
            & $cliExe closewp --monitor -1 | Out-Null
            Start-Sleep -Milliseconds 300
            & $cliExe setwp --file $themeDir | Out-Null
            $null = Wait-Cond 'web fixture reported dark=1 under Auto + Windows Dark' {
                @(Get-WebEvents | Where-Object { $_ -like '*dark=1*' }).Count -gt 0
            } -Seconds 20

            Set-ItemProperty -Path $regPath -Name AppsUseLightTheme -Value 1 -Type DWord
            $null = [Part2DWin32]::SendMessageTimeout([IntPtr]0xFFFF, [Part2DWin32]::WM_SETTINGCHANGE, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 1000, [ref]$res)
            Clear-WebEvents
            & $cliExe closewp --monitor -1 | Out-Null
            Start-Sleep -Milliseconds 300
            & $cliExe setwp --file $themeDir | Out-Null
            $null = Wait-Cond 'web fixture reported dark=0 under Auto + Windows Light' {
                @(Get-WebEvents | Where-Object { $_ -like '*dark=0*' }).Count -gt 0
            } -Seconds 20
        } finally {
            if ($null -ne $origLight) { Set-ItemProperty -Path $regPath -Name AppsUseLightTheme -Value $origLight -Type DWord }
        }
        return "prefers-color-scheme matched Dark (dark=1), Light (dark=0), Auto+WinDark (dark=1), and Auto+WinLight (dark=0)"
    }

    # 5. L10N-05: Empty Language setting resolves Windows UI language (en-US), NOT regional format (fr-FR)
    Invoke-Check 'L10N-05' {
        Stop-AllLively
        $intlKey = 'HKCU:\Control Panel\International'
        $origLocale = $null
        try { $origLocale = Get-ItemPropertyValue -Path $intlKey -Name LocaleName -ErrorAction Stop } catch {}
        try {
            New-ItemProperty -Path $intlKey -Name LocaleName -Value 'fr-FR' -PropertyType String -Force | Out-Null
            $sPath = Join-Path $dataDir 'Settings.json'
            $sObj = Get-Content -LiteralPath $sPath -Raw | ConvertFrom-Json
            $sObj.Language = ''
            ($sObj | ConvertTo-Json -Depth 6) | Set-Content -LiteralPath $sPath -Encoding UTF8
            '[]' | Set-Content -LiteralPath (Join-Path $dataDir 'WallpaperLayout.json') -Encoding UTF8

            $coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
            $null = Wait-Cond 'core ready for L10N-05' { Test-CoreReady } -Seconds 25
            $sh = Wait-Cond 'shell window for L10N-05' {
                [Part2DWin32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.Shell.Window') | Select-Object -First 1
            } -Seconds 10
            $labels = Read-TrayMenuLabels -ShellHwnd $sh -CorePid ([uint32]$coreProc.Id)
            $joined = $labels -join ' ; '
            if ($joined -notmatch 'Open Lively' -or $joined -notmatch 'Exit') {
                throw "Expected Windows UI language (en-US) labels despite LocaleName=fr-FR, got: $joined"
            }
            return "With Language='' and Regional LocaleName='fr-FR', core/tray resolved Windows UI language (en-US): '$($labels[0])'..'$($labels[-1])'"
        } finally {
            if ($null -ne $origLocale) { New-ItemProperty -Path $intlKey -Name LocaleName -Value $origLocale -PropertyType String -Force | Out-Null }
        }
    }

    Stop-AllLively
} finally {
    Stop-AllLively
    try { $listener.Stop(); $listener.Close() } catch {}
    try { $listenerJob.Dispose() } catch {}
    . (Join-Path $PSScriptRoot 'sandbox-common.ps1')
    $summary = [ordered]@{
        completed_at     = [DateTimeOffset]::UtcNow.ToString('o')
        candidate_hashes = (Get-LivelyCandidateHashes -PackageDirectory $PackageDirectory -InstallerPath $InstallerPath -RpcToolPath $RpcToolPath)
        passed           = @($results | Where-Object { $_.status -eq 'PASS' }).Count
        failed           = @($results | Where-Object { $_.status -eq 'FAIL' }).Count
        skipped          = @($results | Where-Object { $_.status -eq 'SKIP' }).Count
        results          = @($results)
    }
    Write-LivelySandboxCompletion -OutputDirectory $OutputDirectory -Summary $summary
    Write-Host "SUMMARY: passed=$($summary.passed) failed=$($summary.failed) skipped=$($summary.skipped)"
    Stop-Transcript | Out-Null
}
