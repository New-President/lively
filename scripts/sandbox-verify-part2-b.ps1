<#
.SYNOPSIS
Guest-side Part 2 Batch B automated parity verifier for Windows Sandbox.
.DESCRIPTION
Verifies TRAY-01, START-25, WDOG-06, TRAY-13, PROP-37, DESK-10, DESK-17, DESK-24, SET-57,
PAUSE-23, INP-02, INP-03, INP-09, SCR-17, SCR-18 inside Windows Sandbox.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$InstallerPath,
    [string]$WebView2Path,
    [string[]]$Only = @(),
    [switch]$AllowNonSandbox
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$Only = @($Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })

$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
$transcriptPath = Join-Path $OutputDirectory 'transcript.log'
Start-Transcript -Path $transcriptPath -Force | Out-Null

$isSandbox = ($env:USERNAME -eq 'WDAGUtilityAccount')
if (-not $isSandbox -and -not $AllowNonSandbox) {
    Stop-Transcript | Out-Null
    throw "Refusing to run outside Windows Sandbox (current user: $env:USERNAME)."
}

$results = [Collections.Generic.List[object]]::new()
function Add-Result {
    param([string]$Row, [ValidateSet('PASS', 'FAIL', 'SKIP')][string]$Status, [string]$Detail)
    $results.Add([ordered]@{ row = $Row; status = $Status; detail = $Detail })
    Write-Host "[$Status] $Row - $Detail"
}

function Invoke-Check {
    param([string]$Row, [scriptblock]$Body)
    if ($Only.Count -gt 0 -and ($Only -notcontains $Row)) { return }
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

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Part2BWin32 {
    public delegate bool EnumWindowsProc(IntPtr hwnd, IntPtr lParam);
    public const uint WM_APP = 0x8000;
    public const uint TRAY_CALLBACK = WM_APP + 0x150;
    public const uint WM_RBUTTONUP = 0x0205;
    public const uint WM_COMMAND = 0x0111;
    public const uint WM_CLOSE = 0x0010;
    public const uint WM_CANCELMODE = 0x001F;
    public const uint MN_GETHMENU = 0x01E1;
    public const uint MF_BYPOSITION = 0x00000400;
    public const uint SPI_GETWORKAREA = 0x0030;
    public const uint SPI_SETDESKWALLPAPER = 0x0014;
    public const uint SPI_GETDESKWALLPAPER = 0x0073;
    public const uint SPI_GETHIGHCONTRAST = 0x0042;
    public const uint SPI_SETHIGHCONTRAST = 0x0043;
    public const uint HCF_HIGHCONTRASTON = 0x00000001;

    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    public struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)]
    public struct NotifyIconId {
        public uint cbSize;
        public IntPtr hWnd;
        public uint uID;
        public Guid guidItem;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct HighContrast {
        public uint cbSize;
        public uint dwFlags;
        public IntPtr lpszDefaultScheme;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct MouseInput { public int X, Y; public uint Data, Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Sequential)]
    private struct KeyInput { public ushort Key, Scan; public uint Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Explicit)]
    private struct InputData {
        [FieldOffset(0)] public MouseInput Mouse;
        [FieldOffset(0)] public KeyInput Key;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct Input { public uint Kind; public InputData Data; }

    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int nIndex);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point pt);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr hMenu);
    [DllImport("user32.dll")] public static extern uint GetMenuItemID(IntPtr hMenu, int nPos);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetMenuStringW(IntPtr hMenu, uint uIDItem, StringBuilder lpString, int cchMax, uint flags);
    [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr hMenu, uint uId, uint uFlags);
    [DllImport("user32.dll")] public static extern bool GetMenuItemRect(IntPtr hWnd, IntPtr hMenu, uint uItem, out Rect lprcItem);
    [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint uCode, uint uMapType);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
    [DllImport("user32.dll")] private static extern uint SendInput(uint count, Input[] input, int size);
    [DllImport("shell32.dll")] public static extern int Shell_NotifyIconGetRect(ref NotifyIconId id, out Rect rect);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfoW(uint uiAction, uint uiParam, ref Rect pvParam, uint fWinIni);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfoW(uint uiAction, uint uiParam, string pvParam, uint fWinIni);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfoW(uint uiAction, uint uiParam, StringBuilder pvParam, uint fWinIni);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfoW(uint uiAction, uint uiParam, ref HighContrast pvParam, uint fWinIni);

    public static string ClassOf(IntPtr hwnd) {
        var sb = new StringBuilder(256);
        GetClassNameW(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }
    public static string TextOf(IntPtr hwnd) {
        var sb = new StringBuilder(512);
        GetWindowTextW(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }
    public static string[] ChildClasses(IntPtr parent) {
        var list = new List<string>();
        EnumChildWindows(parent, (h, _) => {
            uint p; GetWindowThreadProcessId(h, out p);
            list.Add(h.ToString() + ":" + ClassOf(h) + "(pid=" + p + ")");
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }
    public static IntPtr[] WindowsByPid(uint pid, string className) {
        var list = new List<IntPtr>();
        EnumWindows((h, _) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && (string.IsNullOrEmpty(className) || ClassOf(h) == className)) list.Add(h);
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }
    public static IntPtr[] VisibleWindowsByPid(uint pid) {
        var list = new List<IntPtr>();
        EnumWindows((h, _) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && IsWindowVisible(h)) list.Add(h);
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }
    public static bool HasTrayIcon(IntPtr shellHwnd, uint iconId) {
        var id = new NotifyIconId { cbSize = (uint)Marshal.SizeOf(typeof(NotifyIconId)), hWnd = shellHwnd, uID = iconId, guidItem = Guid.Empty };
        Rect r;
        return Shell_NotifyIconGetRect(ref id, out r) == 0;
    }
    public static Rect GetWorkArea() {
        Rect r = new Rect();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, ref r, 0);
        return r;
    }
    public static string GetDesktopWallpaper() {
        var sb = new StringBuilder(1024);
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, (uint)sb.Capacity, sb, 0);
        return sb.ToString();
    }
    [ComImport, Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IDesktopWallpaper {
        void SetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, [MarshalAs(UnmanagedType.LPWStr)] string wallpaper);
        [return: MarshalAs(UnmanagedType.LPWStr)]
        string GetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID);
        [return: MarshalAs(UnmanagedType.LPWStr)]
        string GetMonitorDevicePathAt(uint monitorIndex);
        uint GetMonitorDevicePathCount();
    }
    public static string GetDesktopWallpaperCom() {
        var type = Type.GetTypeFromCLSID(new Guid("C2CF3110-460E-4FC1-B9D0-8A1C0C9CC4BD"));
        var inst = (IDesktopWallpaper)Activator.CreateInstance(type);
        try {
            string all = inst.GetWallpaper(null);
            if (!string.IsNullOrEmpty(all)) return all;
            uint count = inst.GetMonitorDevicePathCount();
            for (uint i = 0; i < count; i++) {
                string mid = inst.GetMonitorDevicePathAt(i);
                if (!string.IsNullOrEmpty(mid) && !mid.StartsWith("legacy_monitor_")) {
                    string wp = inst.GetWallpaper(mid);
                    if (!string.IsNullOrEmpty(wp)) return wp;
                }
            }
            return count > 0 ? (inst.GetWallpaper(inst.GetMonitorDevicePathAt(0)) ?? string.Empty) : string.Empty;
        } finally {
            Marshal.ReleaseComObject(inst);
        }
    }
    public static void MinimizeConsoles() {
        EnumWindows((h, _) => {
            if (IsWindowVisible(h) && ClassOf(h) == "ConsoleWindowClass") {
                ShowWindow(h, 6); // SW_MINIMIZE
            }
            return true;
        }, IntPtr.Zero);
    }
    public static bool SetHighContrast(bool enabled) {
        var hc = new HighContrast { cbSize = (uint)Marshal.SizeOf(typeof(HighContrast)), dwFlags = enabled ? HCF_HIGHCONTRASTON : 0, lpszDefaultScheme = IntPtr.Zero };
        return SystemParametersInfoW(SPI_SETHIGHCONTRAST, hc.cbSize, ref hc, 0x03);
    }
    public static void SendMouseMove(int dx, int dy) {
        var inp = new Input[1];
        inp[0].Kind = 0;
        inp[0].Data.Mouse.X = dx;
        inp[0].Data.Mouse.Y = dy;
        inp[0].Data.Mouse.Flags = 0x0001; // MOUSEEVENTF_MOVE
        SendInput(1, inp, Marshal.SizeOf(typeof(Input)));
    }
    public static void SendMouseClick() {
        var inp = new Input[2];
        inp[0].Kind = 0; inp[0].Data.Mouse.Flags = 0x0002; // LEFTDOWN
        inp[1].Kind = 0; inp[1].Data.Mouse.Flags = 0x0004; // LEFTUP
        SendInput(2, inp, Marshal.SizeOf(typeof(Input)));
    }
    public static void SendMouseWheel(int delta) {
        var inp = new Input[1];
        inp[0].Kind = 0;
        inp[0].Data.Mouse.Data = unchecked((uint)delta);
        inp[0].Data.Mouse.Flags = 0x0800; // MOUSEEVENTF_WHEEL
        SendInput(1, inp, Marshal.SizeOf(typeof(Input)));
    }
    public static void SendKey(ushort vk) {
        ushort scan = (ushort)MapVirtualKeyW(vk, 0);
        var inp = new Input[2];
        inp[0].Kind = 1; inp[0].Data.Key.Key = vk; inp[0].Data.Key.Scan = scan; inp[0].Data.Key.Flags = 0;
        inp[1].Kind = 1; inp[1].Data.Key.Key = vk; inp[1].Data.Key.Scan = scan; inp[1].Data.Key.Flags = 0x0002; // KEYUP
        SendInput(2, inp, Marshal.SizeOf(typeof(Input)));
    }
    public static void ClickAt(int x, int y) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(40);
        SendMouseClick();
    }
    public static string[] ReadMenuItems(IntPtr hMenu) {
        int count = GetMenuItemCount(hMenu);
        var items = new List<string>();
        for (int i = 0; i < count; i++) {
            uint id = GetMenuItemID(hMenu, i);
            var sb = new StringBuilder(256);
            GetMenuStringW(hMenu, (uint)i, sb, sb.Capacity, MF_BYPOSITION);
            items.Add(id.ToString() + "|" + sb.ToString());
        }
        return items.ToArray();
    }
}
"@

[Part2BWin32]::SetProcessDPIAware() | Out-Null

# Install VC++ runtime via silent setup if InstallerPath is provided
$workRoot = Join-Path $env:TEMP 'lively-part2-b'
if (Test-Path $workRoot) { Remove-Item -Recurse -Force $workRoot }
$null = New-Item -ItemType Directory -Path $workRoot -Force

if ($InstallerPath -and (Test-Path $InstallerPath)) {
    Write-Host "Installing runtime prerequisites via silent setup..."
    $setupProc = Start-Process -FilePath $InstallerPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH' -PassThru -Wait
    Write-Host "Silent setup exit=$($setupProc.ExitCode)"
}

$workPkg = Join-Path $workRoot 'pkg'
Copy-Item -Recurse -Force $PackageDirectory $workPkg
$coreExe = Join-Path $workPkg 'Lively.exe'
$uiExe   = Join-Path $workPkg 'Lively.UI.exe'
$cliExe  = Join-Path $workPkg 'Livelycu.exe'
$dataDir = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'

function Stop-AllLively {
    Get-Process -Name 'Lively','Lively.UI','Lively.Watchdog','Lively.Player.Web','Lively.PlayerMpv','Lively.PlayerVlc','Lively.PlayerPicture' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 600
}

function Seed-Settings {
    param([hashtable]$Overrides = @{})
    $null = New-Item -ItemType Directory -Path $dataDir -Force
    $libDir = Join-Path $dataDir 'Library'
    $null = New-Item -ItemType Directory -Path (Join-Path $libDir 'wallpapers') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $dataDir 'Screenshots') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $dataDir 'temp') -Force
    $settingsPath = Join-Path $dataDir 'Settings.json'
    $obj = @{
        IsFirstRun = $false
        WallpaperDir = $libDir
        ApplicationTheme = 2
        SysTrayIcon = $true
        DesktopAutoWallpaper = $false
        InputForward = 0
        AppFocusPause = 1
        AppFullscreenPause = 1
        RemoteDesktopPause = 1
        DisplayPauseSettings = 0
    }
    foreach ($k in $Overrides.Keys) { $obj[$k] = $Overrides[$k] }
    ($obj | ConvertTo-Json -Depth 5) | Set-Content -LiteralPath $settingsPath -Encoding UTF8
    $layoutPath = Join-Path $dataDir 'WallpaperLayout.json'
    '[]' | Set-Content -LiteralPath $layoutPath -Encoding UTF8
}

function Start-Core {
    $p = Start-Process -FilePath $coreExe -PassThru
    $null = Wait-Cond 'Lively core RPC ready' {
        $ErrorActionPreference = 'Continue'
        $null = & $cliExe app 2>&1
        return ($LASTEXITCODE -eq 0)
    } -Seconds 25
    return $p
}

function Invoke-Cli {
    param([string[]]$ArgsList)
    $ErrorActionPreference = 'Continue'
    $out = & $cliExe @ArgsList 2>&1
    if ($LASTEXITCODE -ne 0) { throw "CLI $($ArgsList -join ' ') failed ($LASTEXITCODE): $out" }
}

function Get-ShellHwnd {
    param([uint32]$CorePid)
    Wait-Cond 'LivelyRust.Shell.Window' {
        [Part2BWin32]::WindowsByPid($CorePid, 'LivelyRust.Shell.Window') | Select-Object -First 1
    } -Seconds 10
}

function Start-TestAppWindow {
    param([switch]$Maximized, [string]$Title = 'LivelyTestApp')
    $ws = if ($Maximized) { 'Maximized' } else { 'Normal' }
    $code = "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object System.Windows.Forms.Form; `$f.Text = '$Title'; `$f.Width = 600; `$f.Height = 400; `$f.WindowState = '$ws'; `$f.TopMost = `$false; [System.Windows.Forms.Application]::Run(`$f)"
    $enc = [Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($code))
    return Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile', '-WindowStyle', 'Hidden', '-EncodedCommand', $enc) -PassThru
}

function Invoke-TrayMenuByLabel {
    param([IntPtr]$ShellHwnd, [string]$LabelPattern)
    [Part2BWin32]::SetCursorPos(400, 400) | Out-Null
    Start-Sleep -Milliseconds 50
    [Part2BWin32]::PostMessageW($ShellHwnd, [Part2BWin32]::TRAY_CALLBACK, [IntPtr]1, [IntPtr][Part2BWin32]::WM_RBUTTONUP) | Out-Null
    $popup = Wait-Cond 'tray popup #32768' {
        $h = [Part2BWin32]::FindWindowW('#32768', $null)
        if ($h -ne [IntPtr]::Zero -and [Part2BWin32]::IsWindowVisible($h)) { return $h }
        return $null
    } -Seconds 5 -PollMs 100
    $hMenu = [Part2BWin32]::SendMessageW($popup, [Part2BWin32]::MN_GETHMENU, [IntPtr]::Zero, [IntPtr]::Zero)
    if ($hMenu -eq [IntPtr]::Zero) { throw 'MN_GETHMENU returned 0' }
    $items = [Part2BWin32]::ReadMenuItems($hMenu)
    $targetPos = -1
    for ($i = 0; $i -lt $items.Length; $i++) {
        $parts = $items[$i] -split '\|', 2
        if ($parts.Length -eq 2 -and $parts[1] -match $LabelPattern) {
            $targetPos = $i
            break
        }
    }
    if ($targetPos -lt 0) {
        [Part2BWin32]::SendKey(0x1B)
        Start-Sleep -Milliseconds 150
        throw "Menu item matching '$LabelPattern' not found in: $($items -join ', ')"
    }
    $state = [Part2BWin32]::GetMenuState($hMenu, [uint32]$targetPos, [Part2BWin32]::MF_BYPOSITION)
    if (($state -band 0x03) -ne 0) {
        [Part2BWin32]::SendKey(0x1B)
        Start-Sleep -Milliseconds 150
        throw "Menu item '$($items[$targetPos])' is disabled/grayed (state=0x$($state.ToString('X')))"
    }
    $r = New-Object Part2BWin32+Rect
    $ok = [Part2BWin32]::GetMenuItemRect([IntPtr]::Zero, $hMenu, [uint32]$targetPos, [ref]$r)
    if (-not $ok) {
        [Part2BWin32]::SendKey(0x1B)
        throw "GetMenuItemRect failed for pos=$targetPos"
    }
    $cx = [int](($r.Left + $r.Right) / 2)
    $cy = [int](($r.Top + $r.Bottom) / 2)
    [Part2BWin32]::ClickAt($cx, $cy)
    Start-Sleep -Milliseconds 250
    return $targetPos
}

# Start a loopback HTTP listener for web fixture event capture
$evPort = 48721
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

function Clear-WebEvents {
    $tmp = $null
    while ($receivedEvents.TryDequeue([ref]$tmp)) {}
}
function Get-WebEvents {
    return @($receivedEvents.ToArray())
}

# Create a customisable scrollable HTML wallpaper fixture inside the Lively Library
$fixtureDir = Join-Path $dataDir 'Library\wallpapers\sandbox-web-fixture'
$null = New-Item -ItemType Directory -Path $fixtureDir -Force
@"
{
  "AppVersion": "1.0.0.0",
  "Title": "Sandbox Web Fixture",
  "Thumbnail": "",
  "Preview": "",
  "Desc": "Sandbox verification wallpaper",
  "Author": "Test",
  "License": "",
  "Contact": "",
  "Type": 1,
  "FileName": "index.html",
  "Arguments": "--pause-event true",
  "IsAbsolutePath": false
}
"@ | Set-Content -LiteralPath (Join-Path $fixtureDir 'LivelyInfo.json') -Encoding UTF8

@"
{
  "speed": {
    "type": "slider",
    "text": "Speed",
    "value": 50,
    "min": 0,
    "max": 100,
    "step": 1
  }
}
"@ | Set-Content -LiteralPath (Join-Path $fixtureDir 'LivelyProperties.json') -Encoding UTF8

@"
<!doctype html>
<html>
<head><meta charset="utf-8"><title>Fixture</title>
<style>html,body{margin:0;padding:0;height:3000px;background:#224488;color:#fff;font-family:sans-serif;}</style>
</head>
<body>
<h1>Sandbox Web Fixture</h1>
<script>
const base = 'http://127.0.0.1:$evPort/ev?';
function ping(q) {
  const url = base + q + '&ts=' + Date.now();
  try { const x = new XMLHttpRequest(); x.open('GET', url, false); x.send(); return; } catch {}
  const i = new Image(); i.src = url;
}
ping('kind=loaded');
let lastMove = 0;
window.addEventListener('mousemove', (e) => {
  const now = Date.now();
  if (now - lastMove > 50) { lastMove = now; ping('kind=move&x=' + e.clientX + '&y=' + e.clientY); }
});
window.addEventListener('keydown', (e) => {
  ping('kind=key&key=' + encodeURIComponent(e.key) + '&code=' + encodeURIComponent(e.code));
});
window.addEventListener('wheel', (e) => {
  ping('kind=wheel&dy=' + e.deltaY + '&st=' + document.documentElement.scrollTop);
});
window.livelyWallpaperPlaybackChanged = function(data) {
  let obj = data;
  if (typeof data === 'string') { try { obj = JSON.parse(data); } catch {} }
  ping('kind=playback&paused=' + (obj && obj.IsPaused ? 'true' : 'false'));
};
window.livelyPropertyListener = function(name, val) {
  ping('kind=prop&name=' + encodeURIComponent(name) + '&val=' + encodeURIComponent(val));
};
</script>
</body>
</html>
"@ | Set-Content -LiteralPath (Join-Path $fixtureDir 'index.html') -Encoding UTF8

# Generate a solid BMP for DESK-10 Windows wallpaper change
$bmpPath = Join-Path $workRoot 'win-wall.bmp'
$bmp = New-Object System.Drawing.Bitmap(64, 64)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::FromArgb(40, 120, 60))
$g.Dispose()
$bmp.Save($bmpPath, [System.Drawing.Imaging.ImageFormat]::Bmp)
$bmp.Dispose()

try {
    Stop-AllLively

    # 0. WEB-25: Clean sandbox without WebView2 reports "WebView2 not found" on HTML wallpaper
    Seed-Settings
    $coreProc = Start-Core
    Invoke-Check 'WEB-25' {
        $ErrorActionPreference = 'Continue'
        $out = (& $cliExe setwp --file $fixtureDir 2>&1) -join "`n"
        if ($LASTEXITCODE -eq 0 -or $out -notmatch 'WebView2 not found') {
            throw "Expected WebView2 not found error without runtime, got exit=$LASTEXITCODE out=$out"
        }
        return "Without WebView2 runtime, setwp returned: $($out.Trim())"
    }

    # Now enable mapped WebView2 runtime for subsequent web wallpaper checks
    if ($WebView2Path -and (Test-Path $WebView2Path)) {
        Stop-AllLively
        $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $WebView2Path
        Write-Host "Enabled WEBVIEW2_BROWSER_EXECUTABLE_FOLDER=$WebView2Path"
        Seed-Settings
        $coreProc = Start-Core
    }
    $shellHwnd = Get-ShellHwnd -CorePid ([uint32]$coreProc.Id)

    Invoke-Check 'TRAY-01' {
        $hasIcon = [Part2BWin32]::HasTrayIcon($shellHwnd, 1)
        if (-not $hasIcon) { throw "Shell_NotifyIconGetRect returned non-zero for shellHwnd=$shellHwnd" }
        $findInTree = {
            param([System.Windows.Automation.AutomationElement]$RootEl)
            $all = $RootEl.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
            for ($i = 0; $i -lt $all.Count; $i++) {
                $n = $all[$i].Current.Name
                if ($n -and $n -like '*Lively Wallpaper*') { return $n }
            }
            return $null
        }
        $foundName = $null
        $tray = [Part2BWin32]::FindWindowW('Shell_TrayWnd', $null)
        if ($tray -ne [IntPtr]::Zero) {
            $trayEl = [System.Windows.Automation.AutomationElement]::FromHandle($tray)
            $foundName = & $findInTree $trayEl
            if (-not $foundName) {
                # Click Show Hidden Icons chevron via its BoundingRectangle
                $all = $trayEl.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
                for ($i = 0; $i -lt $all.Count; $i++) {
                    $el = $all[$i]
                    if ($el.Current.AutomationId -eq 'SystemTrayIcon' -or $el.Current.Name -like '*Show Hidden Icons*') {
                        $br = $el.Current.BoundingRectangle
                        if ($br.Width -gt 0 -and $br.Height -gt 0) {
                            $cx = [int]($br.Left + $br.Width / 2)
                            $cy = [int]($br.Top + $br.Height / 2)
                            [Part2BWin32]::SetCursorPos($cx, $cy) | Out-Null
                            Start-Sleep -Milliseconds 100
                            [Part2BWin32]::SendMouseClick()
                            Start-Sleep -Milliseconds 900
                            break
                        }
                    }
                }
                foreach ($cls in @('TopLevelWindowForOverflowXamlIsland', 'NotifyIconOverflowWindow')) {
                    $ov = [Part2BWin32]::FindWindowW($cls, $null)
                    if ($ov -ne [IntPtr]::Zero) {
                        $foundName = & $findInTree ([System.Windows.Automation.AutomationElement]::FromHandle($ov))
                        if ($foundName) { break }
                    }
                }
                if (-not $foundName) {
                    $rootKids = [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
                        [System.Windows.Automation.TreeScope]::Children,
                        [System.Windows.Automation.Condition]::TrueCondition
                    )
                    for ($k = 0; $k -lt $rootKids.Count; $k++) {
                        $rk = $rootKids[$k]
                        $rcls = $rk.Current.ClassName
                        if ($rcls -like '*Overflow*' -or $rcls -like '*Tray*' -or $rk.Current.Name -like '*Overflow*') {
                            $foundName = & $findInTree $rk
                            if ($foundName) { break }
                        }
                    }
                }
                [Part2BWin32]::SendKey(0x1B) # VK_ESCAPE
                Start-Sleep -Milliseconds 200
            }
        }
        if (-not $foundName) {
            throw "Tray icon registered (Shell_NotifyIconGetRect=OK) but UIA button 'Lively Wallpaper' not found after clicking Show Hidden Icons"
        }
        return "Shell_NotifyIconGetRect=OK, UIA tooltip='$foundName'"
    }

    # 2. TRAY-13 & PROP-37: Customise wallpaper from tray with UI closed (--trayWidget) and open
    Clear-WebEvents
    Invoke-Cli @('setwp', '--file', $fixtureDir)
    $null = Wait-Cond 'web fixture loaded event' {
        @(Get-WebEvents | Where-Object { $_ -like '*kind=loaded*' }).Count -gt 0
    } -Seconds 25
    $playerBefore = Wait-Cond 'Lively.Player.Web process' {
        Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue | Select-Object -First 1
    } -Seconds 10

    Invoke-Check 'PROP-37' {
        Start-Sleep -Milliseconds 1000
        $null = Invoke-TrayMenuByLabel -ShellHwnd $shellHwnd -LabelPattern 'Customise'
        $uiProc = Wait-Cond 'Lively.UI.exe launched by tray Customise' {
            Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
        } -Seconds 15
        $cim = Get-CimInstance Win32_Process -Filter "ProcessId = $($uiProc.Id)"
        if ($cim.CommandLine -notmatch '--trayWidget') {
            throw "Expected --trayWidget in command line, got: $($cim.CommandLine)"
        }
        $uiHwnd = Wait-Cond 'visible Lively.UI trayWidget window' {
            [Part2BWin32]::VisibleWindowsByPid([uint32]$uiProc.Id) | Select-Object -First 1
        } -Seconds 15
        Start-Sleep -Milliseconds 500
        $rect = New-Object Part2BWin32+Rect
        [Part2BWin32]::GetWindowRect($uiHwnd, [ref]$rect) | Out-Null
        $wa = [Part2BWin32]::GetWorkArea()
        $dpi = [Part2BWin32]::GetDpiForWindow($uiHwnd)
        if ($dpi -eq 0) { $dpi = 96 }
        $scale = $dpi / 96.0
        $w = $rect.Right - $rect.Left
        $h = $rect.Bottom - $rect.Top
        $expectedW = [int][Math]::Round(375.0 * $scale)
        $expectedH = [int][Math]::Round(($wa.Bottom - $wa.Top) * 0.75)
        $rightDiff = [Math]::Abs($rect.Right - $wa.Right)
        $bottomDiff = [Math]::Abs($rect.Bottom - $wa.Bottom)
        $wDiff = [Math]::Abs($w - $expectedW)
        $hDiff = [Math]::Abs($h - $expectedH)
        if ($rightDiff -gt 30 -or $bottomDiff -gt 30 -or $wDiff -gt 40 -or $hDiff -gt 60) {
            throw "Tray widget rect=($($rect.Left),$($rect.Top),$($rect.Right),$($rect.Bottom)) ${w}x${h} dpi=$dpi vs workArea=($($wa.Left),$($wa.Top),$($wa.Right),$($wa.Bottom)) expected ~${expectedW}x${expectedH}"
        }
        # Verify standalone Customise controls and primary-display selection via UI Automation (no navigation sidebar)
        . (Join-Path $PSScriptRoot 'sandbox-common.ps1')
        $uiaTexts = Wait-Cond 'standalone Customise controls in trayWidget UIA tree' {
            $t = Get-LivelyUiaTexts -Hwnd $uiHwnd
            if (($t -join ' | ') -match 'Speed') { return $t }
            return $null
        } -Seconds 15
        $uiaJoined = $uiaTexts -join ' | '
        if ($uiaJoined -match '(^|\|\s*)Library(\s*\||$)' -or $uiaJoined -match '(^|\|\s*)Settings(\s*\||$)') {
            throw "Tray widget rendered full shell navigation sidebar instead of standalone Customise view: $uiaJoined"
        }
        [Part2BWin32]::PostMessageW($uiHwnd, [Part2BWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
        $null = Wait-Cond 'Lively.UI exits on trayWidget close' {
            $uiProc.HasExited
        } -Seconds 10
        return "cmd='--trayWidget', standalone Customise view rendered 'Speed' control without nav sidebar, rect=${w}x${h} at bottom-right (dpi=$dpi, rightDiff=$rightDiff, bottomDiff=$bottomDiff), exited cleanly on close"
    }

    Invoke-Check 'TRAY-13' {
        # Verify open-UI path: launch Lively.UI via Core (real user route), then invoke tray Customise -> same PID stays alive
        Invoke-Cli @('app', '--showApp', 'true')
        $uiProc = Wait-Cond 'normal Lively.UI process' {
            Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
        } -Seconds 15
        $uiHwnd = Wait-Cond 'normal Lively.UI window' {
            [Part2BWin32]::VisibleWindowsByPid([uint32]$uiProc.Id) | Select-Object -First 1
        } -Seconds 15
        Start-Sleep -Milliseconds 500
        $null = Invoke-TrayMenuByLabel -ShellHwnd $shellHwnd -LabelPattern 'Customise'
        Start-Sleep -Milliseconds 1000
        $allUi = @(Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue)
        if ($allUi.Count -ne 1 -or $allUi[0].Id -ne $uiProc.Id) {
            throw "Expected single existing Lively.UI PID=$($uiProc.Id), got: $(($allUi | ForEach-Object Id) -join ',')"
        }
        [Part2BWin32]::PostMessageW($uiHwnd, [Part2BWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
        $null = Wait-Cond 'normal Lively.UI closed' { $uiProc.HasExited } -Seconds 10
        return "Closed-UI launched --trayWidget (PROP-37) and open-UI reused PID=$($uiProc.Id)"
    }

    # 3. DESK-10: Windows wallpaper change while wallpaper runs -> stays attached & responsive
    Invoke-Check 'DESK-10' {
        $ok = [Part2BWin32]::SystemParametersInfoW([Part2BWin32]::SPI_SETDESKWALLPAPER, 0, $bmpPath, 0x03)
        if (-not $ok) { throw 'SPI_SETDESKWALLPAPER failed' }
        Start-Sleep -Milliseconds 1500
        $stillRunning = Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue
        if (-not $stillRunning) { throw 'Player exited after Windows wallpaper change' }
        Invoke-Cli @('app')
        return "SPI_SETDESKWALLPAPER triggered; player PID=$($stillRunning[0].Id) still running and core responsive"
    }

    # 4. SCR-18: Screensaver moves cursor off-screen
    Invoke-Check 'SCR-18' {
        $sw = [Part2BWin32]::GetSystemMetrics(0)
        $sh = [Part2BWin32]::GetSystemMetrics(1)
        [Part2BWin32]::SetCursorPos([int]($sw / 2), [int]($sh / 2)) | Out-Null
        Invoke-Cli @('screensaver', '--show', 'true', '--fadeIn', 'false')
        try {
            $null = Wait-Cond 'screensaver cover visible' {
                [Part2BWin32]::WindowsByPid([uint32]$coreProc.Id, 'LivelyRust.Screensaver.Cover') |
                    Where-Object { [Part2BWin32]::IsWindowVisible($_) } | Select-Object -First 1
            } -Seconds 10
            $pt = New-Object Part2BWin32+Point
            [Part2BWin32]::GetCursorPos([ref]$pt) | Out-Null
            if ($pt.X -lt ($sw - 4) -or $pt.Y -gt 4) {
                throw "Expected cursor moved off-screen near ($($sw-1),0), got ($($pt.X),$($pt.Y))"
            }
            return "Cursor moved from center to ($($pt.X),$($pt.Y)) on ${sw}x${sh} display"
        } finally {
            Invoke-Cli @('screensaver', '--show', 'false')
            $null = Wait-Cond 'screensaver cover gone' {
                [Part2BWin32]::WindowsByPid([uint32]$coreProc.Id, 'LivelyRust.Screensaver.Cover').Length -eq 0
            } -Seconds 5
        }
    }

    # 5. SCR-17: Idle fade-in cancelled by mouse move, click, and key press
    Invoke-Check 'SCR-17' {
        try {
            foreach ($action in @('move', 'click', 'key')) {
                Invoke-Cli @('screensaver', '--show', 'true', '--fadeIn', 'true')
                $null = Wait-Cond "screensaver fade cover for $action" {
                    [Part2BWin32]::WindowsByPid([uint32]$coreProc.Id, 'LivelyRust.Screensaver.Cover') |
                        Where-Object { [Part2BWin32]::IsWindowVisible($_) } | Select-Object -First 1
                } -Seconds 8 -PollMs 50
                Start-Sleep -Milliseconds 250
                if ($action -eq 'move') { [Part2BWin32]::SendMouseMove(25, 25) }
                elseif ($action -eq 'click') { [Part2BWin32]::SendMouseClick() }
                else { [Part2BWin32]::SendKey(0x20) } # VK_SPACE
                $null = Wait-Cond "screensaver fade cancelled by $action" {
                    [Part2BWin32]::WindowsByPid([uint32]$coreProc.Id, 'LivelyRust.Screensaver.Cover').Length -eq 0
                } -Seconds 8 -PollMs 100
                Start-Sleep -Milliseconds 300
            }
            return "Fade-in cancelled cleanly on move, click, and key"
        } finally {
            try { Invoke-Cli @('screensaver', '--show', 'false') } catch {}
        }
    }

    # 6. START-25: Quit core with wallpaper running -> player exits, pipe closes, tray icon removed
    Invoke-Check 'START-25' {
        Invoke-Cli @('app', '--shutdown', 'true')
        $null = Wait-Cond 'Lively.exe exits' { $coreProc.HasExited } -Seconds 15
        $null = Wait-Cond 'Lively.Player.Web exits' {
            @(Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue).Count -eq 0
        } -Seconds 10
        $ErrorActionPreference = 'Continue'
        $null = & $cliExe app 2>&1
        if ($LASTEXITCODE -eq 0) { throw 'RPC pipe still accepted connections after shutdown' }
        $hasIconAfter = [Part2BWin32]::HasTrayIcon($shellHwnd, 1)
        if ($hasIconAfter) { throw 'Tray icon still present after shutdown' }
        return "Core exited (code=$($coreProc.ExitCode)), player exited, RPC closed, tray icon removed"
    }

    # 7. WDOG-06: Abrupt termination of Lively.exe -> Watchdog closes player and exits
    Invoke-Check 'WDOG-06' {
        Stop-AllLively
        Seed-Settings
        $coreProc = Start-Core
        Invoke-Cli @('setwp', '--file', $fixtureDir)
        $player = Wait-Cond 'player running' {
            Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue | Select-Object -First 1
        } -Seconds 15
        $wdog = Wait-Cond 'watchdog running' {
            Get-Process -Name 'Lively.Watchdog' -ErrorAction SilentlyContinue | Select-Object -First 1
        } -Seconds 10
        Stop-Process -Id $coreProc.Id -Force
        $null = Wait-Cond 'player terminated by watchdog' {
            @(Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue).Count -eq 0
        } -Seconds 15
        $null = Wait-Cond 'watchdog exited after cleanup' {
            @(Get-Process -Name 'Lively.Watchdog' -ErrorAction SilentlyContinue).Count -eq 0
        } -Seconds 10
        return "Killed core PID=$($coreProc.Id); Watchdog PID=$($wdog.Id) cleaned up player PID=$($player.Id) and exited"
    }

    # 8. DESK-17: High-contrast mode logs a warning and still applies wallpaper
    Invoke-Check 'DESK-17' {
        Stop-AllLively
        $logsDir = Join-Path $dataDir 'logs'
        if (Test-Path $logsDir) { Remove-Item -Recurse -Force $logsDir }
        Seed-Settings
        $hcOn = [Part2BWin32]::SetHighContrast($true)
        if (-not $hcOn) { throw 'SPI_SETHIGHCONTRAST(true) failed' }
        try {
            $coreProc = Start-Core
            Invoke-Cli @('setwp', '--file', $fixtureDir)
            $player = Wait-Cond 'player running under High Contrast' {
                Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue | Select-Object -First 1
            } -Seconds 15
            Start-Sleep -Milliseconds 500
            $logFiles = @(Get-ChildItem -Path $logsDir -Filter '*.txt' -ErrorAction SilentlyContinue)
            $foundWarn = $false
            foreach ($lf in $logFiles) {
                $txt = Get-Content -LiteralPath $lf.FullName -Raw -ErrorAction SilentlyContinue
                if ($txt -match 'High contrast mode is enabled') { $foundWarn = $true; break }
            }
            if (-not $foundWarn) { throw "Expected 'High contrast mode is enabled' in logs ($($logFiles.Count) files)" }
            return "High-contrast warning logged and player PID=$($player.Id) applied"
        } finally {
            Stop-AllLively
            [Part2BWin32]::SetHighContrast($false) | Out-Null
            Start-Sleep -Milliseconds 500
        }
    }

    # 9. DESK-24 & SET-57: DesktopAutoWallpaper default false, and when true sets Windows desktop wallpaper to captured frame
    Invoke-Check 'SET-57' {
        Stop-AllLively
        $settingsPath = Join-Path $dataDir 'Settings.json'
        if (Test-Path $settingsPath) { Remove-Item -Force $settingsPath }
        $coreProc = Start-Core
        $raw = Wait-Cond 'default Settings.json created' {
            if (Test-Path $settingsPath) { Get-Content -LiteralPath $settingsPath -Raw } else { $null }
        } -Seconds 15
        $json = $raw | ConvertFrom-Json
        if ($json.DesktopAutoWallpaper -ne $false) {
            throw "Expected default DesktopAutoWallpaper=false, got $($json.DesktopAutoWallpaper)"
        }
        Stop-AllLively
        return "Default DesktopAutoWallpaper=false verified"
    }

    Invoke-Check 'DESK-24' {
        Stop-AllLively
        Seed-Settings @{ DesktopAutoWallpaper = $true }
        [Part2BWin32]::SystemParametersInfoW([Part2BWin32]::SPI_SETDESKWALLPAPER, 0, $bmpPath, 0x03) | Out-Null
        $coreProc = Start-Core
        Clear-WebEvents
        Invoke-Cli @('setwp', '--file', $fixtureDir)
        $null = Wait-Cond 'web fixture loaded for DesktopAutoWallpaper' {
            @(Get-WebEvents | Where-Object { $_ -like '*kind=loaded*' }).Count -gt 0
        } -Seconds 25
        $lastCur = ''
        $lastErr = ''
        try {
            $captured = Wait-Cond 'Windows wallpaper updated to Lively captured frame' {
                try { $lastCur = [Part2BWin32]::GetDesktopWallpaperCom() } catch { $lastErr = $_.Exception.Message }
                if ($lastCur -and $lastCur -ne $bmpPath -and $lastCur -like '*Lively Wallpaper*' -and (Test-Path $lastCur)) { return $lastCur }
                return $null
            } -Seconds 20 -PollMs 500
        } catch {
            $shots = @(Get-ChildItem -Path (Join-Path $dataDir 'Screenshots') -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name) -join ','
            throw "$($_.Exception.Message) (lastCur='$lastCur' lastErr='$lastErr' shots=[$shots])"
        }
        Invoke-Cli @('app', '--shutdown', 'true')
        $null = Wait-Cond 'core exited after DesktopAutoWallpaper' { $coreProc.HasExited } -Seconds 15
        $afterQuit = [Part2BWin32]::GetDesktopWallpaperCom()
        if ($afterQuit -ne $captured) { throw "After quit wallpaper changed from '$captured' to '$afterQuit'" }
        return "IDesktopWallpaper::GetWallpaper updated to captured frame '$captured' and persisted after quit"
    }

    # 10. PAUSE-23: Maximised/focused window pauses wallpaper and closing resumes automatically
    Invoke-Check 'PAUSE-23' {
        Stop-AllLively
        $conHwnd = [Part2BWin32]::GetConsoleWindow()
        if ($conHwnd -ne [IntPtr]::Zero) { [Part2BWin32]::ShowWindow($conHwnd, 6) | Out-Null } # SW_MINIMIZE
        Seed-Settings @{ AppFocusPause = 0; AppFullscreenPause = 0; DisplayPauseSettings = 1 }
        $coreProc = Start-Core
        Clear-WebEvents
        Invoke-Cli @('setwp', '--file', $fixtureDir)
        $null = Wait-Cond 'web fixture loaded for PAUSE-23' {
            @(Get-WebEvents | Where-Object { $_ -like '*kind=loaded*' }).Count -gt 0
        } -Seconds 25
        # Focus desktop so wallpaper starts unpaused
        [Part2BWin32]::MinimizeConsoles()
        Start-Sleep -Milliseconds 300
        [Part2BWin32]::ClickAt(200, 200)
        Start-Sleep -Milliseconds 1200
        Clear-WebEvents
        $np = Start-TestAppWindow -Maximized -Title 'LivelyPauseTest'
        try {
            $npHwnd = Wait-Cond 'maximized test app window' {
                [Part2BWin32]::VisibleWindowsByPid([uint32]$np.Id) | Select-Object -First 1
            } -Seconds 15
            [Part2BWin32]::ShowWindow($npHwnd, 3) | Out-Null # SW_MAXIMIZE
            [Part2BWin32]::SetForegroundWindow($npHwnd) | Out-Null
            $null = Wait-Cond 'livelyWallpaperPlaybackChanged paused=true' {
                @(Get-WebEvents | Where-Object { $_ -like '*kind=playback&paused=true*' }).Count -gt 0
            } -Seconds 15
            Clear-WebEvents
            Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue
            $np = $null
            Start-Sleep -Milliseconds 300
            [Part2BWin32]::ClickAt(200, 200)
            $null = Wait-Cond 'livelyWallpaperPlaybackChanged paused=false' {
                @(Get-WebEvents | Where-Object { $_ -like '*kind=playback&paused=false*' }).Count -gt 0
            } -Seconds 15
            return "Maximised window triggered paused=true; closing resumed paused=false"
        } finally {
            if ($np -and -not $np.HasExited) { Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue }
        }
    }

    # 11. INP-02, INP-09, INP-03: Mouse forwarding, wheel suppression, and desktop-only focus gating
    if ($Only.Count -eq 0 -or ($Only -contains 'INP-02') -or ($Only -contains 'INP-09') -or ($Only -contains 'INP-03')) {
    Stop-AllLively
    $conHwnd = [Part2BWin32]::GetConsoleWindow()
    if ($conHwnd -ne [IntPtr]::Zero) { [Part2BWin32]::ShowWindow($conHwnd, 6) | Out-Null } # SW_MINIMIZE
    Seed-Settings @{ InputForward = 2 } # mouse + keyboard
    $coreProc = Start-Core
    Clear-WebEvents
    Invoke-Cli @('setwp', '--file', $fixtureDir)
    $null = Wait-Cond 'web fixture loaded for input tests' {
        @(Get-WebEvents | Where-Object { $_ -like '*kind=loaded*' }).Count -gt 0
    } -Seconds 25
    Start-Sleep -Milliseconds 1000

    # Diagnostic: inspect Lively.Player.Web window & child HWND tree (including reparented under Progman/WorkerW)
    $wpProc = Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue | Select-Object -First 1
    $progmanH = [Part2BWin32]::FindWindowW('Progman', $null)
    if ($wpProc -and $progmanH -ne [IntPtr]::Zero) {
        $allKids = [Part2BWin32]::ChildClasses($progmanH) | Where-Object { $_ -match 'LivelyRustWeb|Chrome_' }
        Write-Host "INP Progman web descendants: [$($allKids -join ', ')]"
    }

    # Click empty desktop space so Progman/WorkerW is the foreground window
    [Part2BWin32]::MinimizeConsoles()
    Start-Sleep -Milliseconds 300
    [Part2BWin32]::ClickAt(200, 200)
    Start-Sleep -Milliseconds 400
    $fg = [Part2BWin32]::GetForegroundWindow()
    Write-Host "INP desktop foreground: hwnd=$fg class='$([Part2BWin32]::ClassOf($fg))' text='$([Part2BWin32]::TextOf($fg))'"

    Invoke-Check 'INP-02' {
        Clear-WebEvents
        $sw = [Part2BWin32]::GetSystemMetrics(0)
        $sh = [Part2BWin32]::GetSystemMetrics(1)
        [Part2BWin32]::SetCursorPos([int]($sw / 2), [int]($sh / 2)) | Out-Null
        for ($i = 0; $i -lt 5; $i++) {
            [Part2BWin32]::SendMouseMove(15, 10)
            Start-Sleep -Milliseconds 120
        }
        try {
            $moves = Wait-Cond 'mousemove events on web fixture' {
                $m = @(Get-WebEvents | Where-Object { $_ -like '*kind=move*' })
                if ($m.Count -gt 0) { return $m }
                return $null
            } -Seconds 10
            return "Received $($moves.Count) mousemove events behind desktop icons (first: $($moves[0]))"
        } catch {
            # Diagnostic: test direct PostMessageW(WM_MOUSEMOVE) to each Chrome_* child under Progman
            $pm = [Part2BWin32]::FindWindowW('Progman', $null)
            foreach ($entry in ([Part2BWin32]::ChildClasses($pm) | Where-Object { $_ -match 'Chrome_' })) {
                if ($entry -match '^(\d+):([^(\s]+)') {
                    $ch = [IntPtr]([long]$Matches[1]); $cn = $Matches[2]
                    Clear-WebEvents
                    [Part2BWin32]::PostMessageW($ch, 0x0200, [IntPtr]0, [IntPtr]((222 -shl 16) -bor 333)) | Out-Null
                    Start-Sleep -Milliseconds 250
                    $got = @(Get-WebEvents | Where-Object { $_ -like '*kind=move*' }).Count
                    Write-Host "INP-02 direct post to $ch ($cn) -> moves=$got"
                }
            }
            throw
        }
    }

    Invoke-Check 'INP-09' {
        Clear-WebEvents
        for ($i = 0; $i -lt 4; $i++) {
            [Part2BWin32]::SendMouseWheel(-120)
            Start-Sleep -Milliseconds 150
        }
        Start-Sleep -Milliseconds 600
        $wheels = @(Get-WebEvents | Where-Object { $_ -like '*kind=wheel*' })
        $scrolled = @($wheels | Where-Object { $_ -notlike '*st=0*' })
        if ($scrolled.Count -gt 0) {
            throw "Desktop wallpaper scrolled on wheel: $($scrolled -join ', ')"
        }
        return "Sent 4 wheel events over scrollable fixture; scrollTop remained 0 (wheel events seen: $($wheels.Count))"
    }

    Invoke-Check 'INP-03' {
        # Focus test window and send 'A' (0x41) -> fixture must NOT receive 'a'/'A'
        $np = Start-TestAppWindow -Title 'LivelyInputTest'
        try {
            $npHwnd = Wait-Cond 'test app window for INP-03' {
                [Part2BWin32]::VisibleWindowsByPid([uint32]$np.Id) | Select-Object -First 1
            } -Seconds 15
            [Part2BWin32]::SetForegroundWindow($npHwnd) | Out-Null
            Start-Sleep -Milliseconds 400
            Clear-WebEvents
            [Part2BWin32]::SendKey(0x41) # 'A'
            Start-Sleep -Milliseconds 700
            $leaked = @(Get-WebEvents | Where-Object { $_ -like '*kind=key*' })
        } finally {
            if ($np -and -not $np.HasExited) { Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue }
        }
        if ($leaked.Count -gt 0) {
            throw "Wallpaper received key while test app was focused: $($leaked -join ', ')"
        }
        # Click empty desktop space to focus Progman, then click again so Lively forwards the click to WebView2, then send 'B' (0x42)
        [Part2BWin32]::MinimizeConsoles()
        Start-Sleep -Milliseconds 200
        [Part2BWin32]::ClickAt(200, 200)
        Start-Sleep -Milliseconds 350
        [Part2BWin32]::ClickAt(200, 200)
        Start-Sleep -Milliseconds 300
        Clear-WebEvents
        [Part2BWin32]::SendKey(0x42) # 'B'
        $keys = Wait-Cond 'keydown event when desktop focused' {
            $k = @(Get-WebEvents | Where-Object { $_ -like '*kind=key*' })
            if ($k.Count -gt 0) { return $k }
            return $null
        } -Seconds 10
        return "Non-desktop focused leaked 0 keys; desktop focused delivered $(@($keys)[0])"
    }
    }

    Stop-AllLively
} finally {
    Stop-AllLively
    try {
        $srcLogs = Join-Path $dataDir 'logs'
        if (Test-Path $srcLogs) {
            $dstLogs = Join-Path $OutputDirectory 'logs'
            if (Test-Path $dstLogs) { Remove-Item -Recurse -Force $dstLogs }
            Copy-Item -Recurse -Force $srcLogs $dstLogs
        }
    } catch {}
    try { $listener.Stop(); $listener.Close() } catch {}
    try { $listenerJob.Dispose() } catch {}
    . (Join-Path $PSScriptRoot 'sandbox-common.ps1')
    $summary = [ordered]@{
        completed_at     = [DateTimeOffset]::UtcNow.ToString('o')
        candidate_hashes = (Get-LivelyCandidateHashes -PackageDirectory $PackageDirectory -InstallerPath $InstallerPath)
        passed           = @($results | Where-Object { $_.status -eq 'PASS' }).Count
        failed           = @($results | Where-Object { $_.status -eq 'FAIL' }).Count
        skipped          = @($results | Where-Object { $_.status -eq 'SKIP' }).Count
        results          = @($results)
    }
    Write-LivelySandboxCompletion -OutputDirectory $OutputDirectory -Summary $summary
    Write-Host "SUMMARY: passed=$($summary.passed) failed=$($summary.failed) skipped=$($summary.skipped)"
    Stop-Transcript | Out-Null
}
