<#
.SYNOPSIS
Tray menu, player start, grid overlay, displays at mixed scaling and the screensaver on Windows 10.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). Installs the candidate, then observes the
installed app from outside. Each row starts the app itself, so any row can run alone with -Only.
Inputs: lively_installer.exe, sandbox_rpc.exe, sample.mp4, Lively.scr.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
. (Join-Path $PSScriptRoot 'sandbox-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Rpc = Join-Path $InputDirectory 'sandbox_rpc.exe'
$script:Core = $script:Cli = ''
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public struct Box { public int Left, Top, Right, Bottom; public override string ToString() { return Left + "," + Top + " " + (Right - Left) + "x" + (Bottom - Top); } }
public static class Desk {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box r);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongW")] public static extern int StyleOf(IntPtr h, int index);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int g, bool p);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Pt p);
    struct Pt { public int X, Y; }
    public static IntPtr At(int x, int y) { return WindowFromPoint(new Pt { X = x, Y = y }); }
    public static Box RectOf(IntPtr h) { Box r; GetWindowRect(h, out r); return r; }
    static string ClassOf(IntPtr h) { var s = new StringBuilder(128); GetClassNameW(h, s, 128); return s.ToString(); }
    public static IntPtr[] Children(IntPtr parent, string cls) {
        var l = new List<IntPtr>();
        EnumChildWindows(parent, (h, x) => { if (ClassOf(h) == cls) l.Add(h); return true; }, IntPtr.Zero);
        return l.ToArray();
    }

    // Where the taskbar shows an icon, as Windows itself tells it.
    [StructLayout(LayoutKind.Sequential)] struct IconId { public int Size; public IntPtr Window; public uint Id; public Guid Item; }
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref IconId i, out Box r);
    public static Box IconRect(IntPtr window, uint id) {
        var i = new IconId { Size = Marshal.SizeOf(typeof(IconId)), Window = window, Id = id }; Box r;
        return Shell_NotifyIconGetRect(ref i, out r) == 0 ? r : new Box();
    }

    // Looks for visible top-level windows of the players on the screen, as often as it can.
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
    [DllImport("user32.dll")] static extern IntPtr GetDesktopWindow();
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool QueryFullProcessImageNameW(IntPtr h, uint f, StringBuilder s, ref int n);
    // .NET's own way lists every process first. That takes so long that a window can come and go meanwhile.
    static string NameOf(uint pid) {
        IntPtr h = OpenProcess(0x1000, false, pid); if (h == IntPtr.Zero) return "";
        try { var s = new StringBuilder(1024); int n = s.Capacity; return QueryFullProcessImageNameW(h, 0, s, ref n) ? System.IO.Path.GetFileNameWithoutExtension(s.ToString()) : ""; }
        finally { CloseHandle(h); }
    }
    static Thread watcher; static volatile bool stop; static List<string> seen; static int rounds; static HashSet<string> all;
    static long longest; public static double LongestGapMs { get { return longest * 1000.0 / Stopwatch.Frequency; } }
    public static void Watch(string[] processes) {
        seen = new List<string>(); all = new HashSet<string>(); rounds = 0; stop = false; longest = 0;
        var wanted = new HashSet<string>(processes, StringComparer.OrdinalIgnoreCase);
        var names = new Dictionary<uint, string>(); var known = new Dictionary<IntPtr, string>(); var last = new Dictionary<IntPtr, Box>(); var shown = new Dictionary<IntPtr, bool>();
        int left = GetSystemMetrics(76), top = GetSystemMetrics(77), right = left + GetSystemMetrics(78), bottom = top + GetSystemMetrics(79);
        var clock = Stopwatch.StartNew(); IntPtr desktop = GetDesktopWindow();
        watcher = new Thread(() => {
            long before = Stopwatch.GetTimestamp();
            while (!stop) {
                EnumWindows((h, x) => {
                    uint pid; string name; GetWindowThreadProcessId(h, out pid);
                    if (!names.TryGetValue(pid, out name)) names[pid] = name = NameOf(pid);
                    if (!wanted.Contains(name)) return true;
                    // EnumWindows walks a list made before: a window can be on the desktop by now, and is then no window of its own any more.
                    bool own = GetAncestor(h, 1) == desktop;
                    Box r; GetWindowRect(h, out r); bool visible = IsWindowVisible(h);
                    own = own && GetAncestor(h, 1) == desktop;
                    Box old; bool was; string cls;
                    if (last.TryGetValue(h, out old) && shown.TryGetValue(h, out was) && was == (visible && own) && old.Left == r.Left && old.Top == r.Top && old.Right == r.Right && old.Bottom == r.Bottom) return true;
                    last[h] = r; shown[h] = visible && own;
                    if (!known.TryGetValue(h, out cls)) known[h] = cls = ClassOf(h);
                    all.Add(name + " " + cls + (own ? "" : " already on the desktop,") + (visible ? " shown at " : " hidden at ") + r);
                    if (visible && own && r.Left < right && r.Right > left && r.Top < bottom && r.Bottom > top && r.Right > r.Left && r.Bottom > r.Top)
                        if (seen.Count < 50) seen.Add(clock.ElapsedMilliseconds + "ms " + name + " " + cls + " " + r);
                    return true;
                }, IntPtr.Zero);
                rounds++; long now = Stopwatch.GetTimestamp(); longest = Math.Max(longest, now - before); before = now; Thread.Sleep(0);
            }
        });
        watcher.Priority = ThreadPriority.Highest; watcher.Start();
    }
    public static string[] Seen() { return seen.ToArray(); }
    public static string[] All() { return new List<string>(all).ToArray(); }
    public static int Unwatch() { stop = true; watcher.Join(); return rounds; }

    // The scale of a display, as Windows Settings changes it.
    [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint f, out uint p, out uint m);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint f, ref uint p, byte[] paths, ref uint m, byte[] modes, IntPtr t);
    [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(byte[] b);
    [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(byte[] b);
    static readonly int[] Scales = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };
    static byte[] Request(byte[] paths, int at, int type, int size) {
        var b = new byte[size]; BitConverter.GetBytes(type).CopyTo(b, 0); BitConverter.GetBytes(size).CopyTo(b, 4);
        Array.Copy(paths, at, b, 8, 12); return b;
    }
    public static string SetScale(string device, int percent) {
        uint p, m; GetDisplayConfigBufferSizes(2, out p, out m);
        var paths = new byte[p * 72]; var modes = new byte[m * 64];
        int e = QueryDisplayConfig(2, ref p, paths, ref m, modes, IntPtr.Zero);
        if (e != 0) return "QueryDisplayConfig " + e;
        for (int i = 0; i < p; i++) {
            var name = Request(paths, i * 72, 1, 84);
            if (DisplayConfigGetDeviceInfo(name) != 0 || Encoding.Unicode.GetString(name, 20, 64).TrimEnd('\0') != device) continue;
            var get = Request(paths, i * 72, -3, 32);
            e = DisplayConfigGetDeviceInfo(get); if (e != 0) return "get scale " + e;
            int low = BitConverter.ToInt32(get, 20), high = BitConverter.ToInt32(get, 28);
            int relative = Array.IndexOf(Scales, percent) + low;
            if (relative < low || relative > high) return percent + " % is not offered (" + low + ".." + high + ")";
            var set = Request(paths, i * 72, -4, 24); BitConverter.GetBytes(relative).CopyTo(set, 20);
            e = DisplayConfigSetDeviceInfo(set); return e == 0 ? null : "set scale " + e;
        }
        return "no display " + device;
    }
}
"@
# Physical pixels on every display, whatever its scaling.
[Desk]::SetThreadDpiAwarenessContext([IntPtr](-4)) | Out-Null
Add-Type -AssemblyName System.Windows.Forms

function Get-Wallpapers {
    $holder = $null
    $worker = [Guest]::WallpaperWorker([ref]$holder)
    if ($worker -eq [IntPtr]::Zero) { return @() }
    return @([Guest]::ForeignChildren($worker) | Where-Object { [Guest]::IsWindowVisible($_) })
}
function Set-Page {
    param([string]$Directory, [int]$Monitor = 0)
    $name = Split-Path -Leaf $Directory
    $before = @(Get-Events | Where-Object { $_ -like "$name loaded*" }).Count
    $words = @('setwp', '--file', $Directory)
    if ($Monitor) { $words += @('--monitor', "$Monitor") }
    Invoke-Cli $words
    $null = Wait-Cond "$name to load" { @(Get-Events | Where-Object { $_ -like "$name loaded*" }).Count -gt $before } -Seconds 40
}
function Get-Shell { @([Guest]::TopLevel(@(Get-Process Lively)[0].Id, 'LivelyRust.Shell.Window'))[0] }
# Open the tray menu with the cursor at a point, as the icon's right click does.
function Open-TrayMenu {
    param([int]$X, [int]$Y)
    [Guest]::SetCursorPos($X, $Y) | Out-Null
    [Guest]::PostMessageW((Get-Shell), 0x8150, [IntPtr]1, [IntPtr]0x0205) | Out-Null
    return Wait-Menu
}
# Lively's own open menu. Another program's icon may have been hit, and its menu can stay open.
function Get-Menu { @([Guest]::TopLevel(@(Get-Process Lively)[0].Id, '#32768') | Where-Object { [Guest]::IsWindowVisible($_) }) | Select-Object -First 1 }
function Wait-Menu { param([int]$Seconds = 10) Wait-Cond 'the tray menu' { Get-Menu } -Seconds $Seconds -PollMs 50 }
function Close-Menu {
    [Guest]::Press(0x1B, $false, $false); [Guest]::Press(0x1B, $false, $true)
    $null = Wait-Cond 'the menu to close' { -not (Get-Menu) } -Seconds 5 -PollMs 50
}
# The most common colour of a window: its background.
function Get-Background {
    param([IntPtr]$Window)
    $r = [Desk]::RectOf($Window)
    $bmp = Get-Screen $r.Left $r.Top ($r.Right - $r.Left) ($r.Bottom - $r.Top)
    $count = @{}
    for ($x = 4; $x -lt $bmp.Width - 4; $x += 5) { for ($y = 4; $y -lt $bmp.Height - 4; $y += 5) { $p = $bmp.GetPixel($x, $y); $k = "$($p.R),$($p.G),$($p.B)"; $count[$k] = 1 + $count[$k] } }
    $bmp.Dispose()
    return ($count.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1).Key
}
function Restart-Explorer {
    $old = @(Get-Process explorer).Id
    Stop-Process -Id $old -Force
    $null = Wait-Cond 'the taskbar' { $t = [Guest]::FindWindowW('Shell_TrayWnd', $null); $t -ne [IntPtr]::Zero -and [Guest]::PidOf($t) -notin $old } -Seconds 40
    Start-Sleep -Seconds 4
}
function Get-Secondary { [Guest]::Displays() | Where-Object { -not $_.Primary } | Select-Object -First 1 }
# Every display at 100 %: Windows remembers the scale that an earlier row has set.
function Set-PlainDisplays {
    param([string[]]$Layout)
    Set-Displays $Layout
    foreach ($d in [Guest]::Displays()) { $failed = [Desk]::SetScale($d.Name, 100); if ($failed) { throw "$($d.Name): $failed" } }
    Start-Sleep -Seconds 1
}
function Get-Ui {
    foreach ($p in @(Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue)) {
        $w = @([Guest]::TopLevel($p.Id, $null) | Where-Object { [Guest]::IsWindowVisible($_) -and ([Guest]::RectOf($_).Right - [Guest]::RectOf($_).Left) -gt 300 }) | Select-Object -First 1
        if ($w) { return $w }
    }
}

try {
    Install-Candidate $InputDirectory
    Stop-Lively
    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
    Start-EventServer
    $red = New-PageWallpaper 'red' 'rgb(200,30,30)'
    $blue = New-PageWallpaper 'blue' 'rgb(40,60,200)'
    $white = New-PageWallpaper 'white' 'rgb(255,255,255)'
    Add-Content -LiteralPath (Join-Path $white 'index.html') -Value '<script>let scale=devicePixelRatio;setInterval(()=>{if(devicePixelRatio!=scale){scale=devicePixelRatio;send("scale "+scale)}},200)</script>'
    # Two colours in turn, four times a second.
    $moving = New-PageWallpaper 'moving' 'rgb(200,30,200)'
    Add-Content -LiteralPath (Join-Path $moving 'index.html') -Value '<script>setInterval(()=>document.body.style.background=(window.n=!window.n)?"rgb(20,160,60)":"rgb(200,30,200)",250)</script>'
    $video = Join-Path $InputDirectory 'sample.mp4'

    # A core with its own data folder, as run-isolated.ps1 -Desktop starts it: not a row of PARITY.md.
    Invoke-Check 'SEPARATE' {
        Set-Displays '0 0 1280 800'
        Stop-Lively
        $data = Join-Path $env:TEMP 'separate'; Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
        # Only wallpapers of its own library can be shown.
        $own = Join-Path $data 'Library\wallpapers\red'; $null = New-Item -ItemType Directory -Force (Split-Path $own); Copy-Item $red $own -Recurse
        $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
        $entries = { $key = Get-Item $run; @($key.GetValueNames() | ForEach-Object { "$_ = $($key.GetValue($_))" }) }
        $before = & $entries
        Clear-Events
        $env:LIVELY_UI = Join-Path (Split-Path $script:Core) 'Lively.UI.exe'
        try { $core = Start-Process $script:Core -PassThru -ArgumentList '--data-dir', $data, '--ipc-pipe', '\\.\pipe\Lively.Test.Separate', 'setwp', '--file', $own } finally { $env:LIVELY_UI = $null }
        $null = $core.Handle # keeps the exit code
        $null = Wait-Cond 'its interface' { Get-Ui } -Seconds 40
        $null = Wait-Cond 'the wallpaper behind the icons' { @(Get-Wallpapers).Count -eq 1 } -Seconds 40
        # Right of the interface, where the desktop is free.
        $null = Wait-Cond 'its colour on the desktop' { Test-Near (Get-Color 1240 300) @(200, 30, 30) } -Seconds 30
        $icon = Wait-Cond 'the tray icon' { $r = [Desk]::IconRect((Get-Shell), 1); if ($r.Right -gt $r.Left) { "$r" } } -Seconds 15
        Save-Screen 'separate'
        [Guest]::PostMessageW((Get-Ui), 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
        $null = Wait-Cond 'the interface to close' { -not (Get-Ui) } -Seconds 15
        [Guest]::PostMessageW((Get-Shell), 0x8150, [IntPtr]1, [IntPtr]0x0203) | Out-Null
        $null = Wait-Cond 'the interface to open from the tray' { Get-Ui } -Seconds 30
        $null = Open-TrayMenu 700 400
        # The last entry: Exit.
        foreach ($key in 0x26, 0x0D) { [Guest]::Press($key, $false, $false); [Guest]::Press($key, $false, $true); Start-Sleep -Milliseconds 200 }
        if (-not $core.WaitForExit(20000)) { throw 'It did not exit' }
        if ($core.ExitCode) { throw "It exited with $($core.ExitCode)" }
        if (@(Get-Process -Name 'Lively', 'Lively.*' -ErrorAction SilentlyContinue).Count) { throw 'A program of Lively still runs' }
        # Windows' own programs may add or remove theirs meanwhile.
        $changed = @(Compare-Object @($before) @(& $entries) | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" })
        if (@($changed | Where-Object { $_ -match 'lively' }).Count) { throw "The startup entries changed: $($changed -join '; ')" }
        "Wallpaper seen behind the icons, tray icon at $icon; the interface closed, opened again from the tray, and Exit ended every program; no startup entry of Lively changed$(if ($changed) { ", others did: $($changed -join '; ')" })"
    }

    Invoke-Check 'TRAY-22' {
        Set-Displays '0 0 1280 800'
        $personal = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
        $null = Start-Lively @{ ApplicationTheme = 1 }
        $seen = [ordered]@{}
        foreach ($case in @('Light', 1, $null), @('Dark', 2, $null), @('System with Windows light', 0, 1), @('System with Windows dark', 0, 0), @('System with Windows light again', 0, 1)) {
            if ($null -ne $case[2]) {
                Set-ItemProperty $personal AppsUseLightTheme $case[2]
                # What Settings sends when the mode is changed.
                $null = [Guest]::SendSettingChange('ImmersiveColorSet')
            }
            $ErrorActionPreference = 'Continue'; $null = & $script:Rpc set-theme $case[1] 2>&1; $ErrorActionPreference = 'Stop'
            Start-Sleep -Seconds 1
            $menu = Open-TrayMenu 700 400
            Start-Sleep -Milliseconds 500
            $seen[$case[0]] = Get-Background $menu
            Save-Screen "menu-$($case[0] -replace ' ', '-')"
            Close-Menu
        }
        $text = ($seen.GetEnumerator() | ForEach-Object { "$($_.Key) $($_.Value)" }) -join '; '
        foreach ($e in $seen.GetEnumerator()) {
            $level = [int]($e.Value -split ',')[0]
            if (($e.Key -like '*light*') -ne ($level -gt 200) -or ($e.Key -like '*dark*') -ne ($level -lt 70)) { throw $text }
        }
        "Background of the menu: $text"
    }
    Invoke-Check 'TRAY-23' {
        Set-PlainDisplays '0 0 1280 800', '1280 0 1024 768'
        # Every notification icon on the taskbar itself, so that Lively's can be clicked.
        Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer' EnableAutoTray 0
        $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3'
        $text = [Collections.Generic.List[string]]::new()
        function Test-Placement {
            param([string]$What, [int]$X, [int]$Y)
            Start-Sleep -Milliseconds 300
            $m = [Desk]::RectOf((Get-Menu))
            $s = @([Guest]::Displays() | ForEach-Object Bounds | Where-Object { $X -ge $_.Left -and $X -lt $_.Right -and $Y -ge $_.Top -and $Y -lt $_.Bottom })[0]
            $left = $X -lt ($s.Left + $s.Right) / 2; $top = $Y -lt ($s.Top + $s.Bottom) / 2
            $near = 12
            $h = if ($left) { [Math]::Abs($m.Left - $X) } else { [Math]::Abs($m.Right - $X) }
            $v = if ($top) { [Math]::Abs($m.Top - $Y) } else { [Math]::Abs($m.Bottom - $Y) }
            $inside = $m.Left -ge $s.Left -and $m.Right -le $s.Right -and $m.Top -ge $s.Top -and $m.Bottom -le $s.Bottom
            Save-Screen "menu-at-$($What -replace '\W+', '-')"
            Close-Menu
            if ($h -gt $near -or $v -gt $near -or -not $inside) { throw "$What`: cursor $X,$Y on $s, menu $m" }
            $text.Add("$What cursor $X,$Y menu $m")
        }
        function Set-Taskbar {
            param([int]$Edge)
            $bytes = (Get-ItemProperty $key).Settings; $bytes[12] = $Edge
            Set-ItemProperty $key Settings $bytes
            Restart-Explorer
        }
        try {
            foreach ($edge in @('left', 0), @('top', 1), @('right', 2), @('bottom', 3)) {
                Stop-Lively
                Set-Taskbar $edge[1]
                $null = Start-Lively
                # The icons move until Explorer has put all of them there, sometimes just before the click.
                foreach ($try in 1..5) {
                    $script:IconAt = ''; $script:Same = 0
                    $icon = Wait-Cond "Lively's icon with the taskbar at the $($edge[0])" {
                        $bar = [Desk]::RectOf([Guest]::FindWindowW('Shell_TrayWnd', $null)); $r = [Desk]::IconRect((Get-Shell), 1)
                        if ($r.Right -gt $r.Left -and $r.Left -ge $bar.Left -and $r.Right -le $bar.Right -and $r.Top -ge $bar.Top -and $r.Bottom -le $bar.Bottom) {
                            if ($script:IconAt -eq "$r") { $script:Same++ } else { $script:IconAt = "$r"; $script:Same = 0 }
                            if ($script:Same -ge 3) { $r }
                        }
                    } -Seconds 40 -PollMs 1000
                    $x = [int](($icon.Left + $icon.Right) / 2); $y = [int](($icon.Top + $icon.Bottom) / 2)
                    [Guest]::RightClickAt($x, $y)
                    try { $null = Wait-Menu 5; break } catch {
                        $now = [Desk]::IconRect((Get-Shell), 1)
                        Write-Host "Taskbar $($edge[0]), click $try at $x,$y`: no menu; the icon is at $now"
                        # Only a click that missed the icon is repeated.
                        if ("$now" -eq "$icon" -or $try -eq 5) { throw }
                    }
                }
                Test-Placement "taskbar $($edge[0])" $x $y
            }
        } finally {
            # The other rows expect the taskbar at the bottom.
            if ((Get-ItemProperty $key).Settings[12] -ne 3) { Stop-Lively; Set-Taskbar 3 }
        }
        if (-not (Get-Process Lively -ErrorAction SilentlyContinue)) { $null = Start-Lively }
        # At the edges Windows turns a menu round by itself. Beside the middle there is room on every side,
        # so only the app decides where it opens.
        $s = (Get-Secondary).Bounds; $w = $s.Right - $s.Left; $g = $s.Bottom - $s.Top
        foreach ($p in @('left top', 30, 30), @('right top', ($w - 30), 30), @('left bottom', 30, ($g - 30)), @('right bottom', ($w - 30), ($g - 30)),
                @('middle left top', ($w / 2 - 20), ($g / 2 - 20)), @('middle right top', ($w / 2 + 20), ($g / 2 - 20)), @('middle left bottom', ($w / 2 - 20), ($g / 2 + 20)), @('middle right bottom', ($w / 2 + 20), ($g / 2 + 20))) {
            $menu = Open-TrayMenu ($s.Left + $p[1]) ($s.Top + $p[2])
            $m = [Desk]::RectOf($menu)
            if ($p[0] -like 'middle*' -and ($m.Bottom - $m.Top -gt $g / 2 - 20 -or $m.Right - $m.Left -gt $w / 2 - 20)) { Close-Menu; throw "The menu ($m) has no room on every side of the middle, so this shows nothing" }
            Test-Placement "second display $($p[0])" ($s.Left + $p[1]) ($s.Top + $p[2])
        }
        $text -join '; '
    }
    Invoke-Check 'PLAY-04' {
        Set-Displays '0 0 1280 800'
        $picture = Join-Path $env:TEMP 'picture.png'
        $bmp = [Drawing.Bitmap]::new(640, 400); $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::FromArgb(200, 160, 20)); $g.Dispose(); $bmp.Save($picture); $bmp.Dispose()
        $text = foreach ($case in @('picture', $picture, 5, 'Lively.Player.Media'), @('video', $video, 5, 'Lively.Player.Media'), @('video (WMF)', $video, 0, 'Lively.Player.Media'), @('web page', $red, 5, 'Lively.Player.Web')) {
            # Windows sometimes gives the watching thread no time for a moment. If the window was not
            # seen off screen either, that round shows nothing and is repeated.
            for ($round = 1; $true; $round++) {
                Stop-Lively
                $null = Start-Lively @{ VideoPlayer = $case[2] }
                $before = Get-Color 900 300
                [Desk]::Watch([string[]]('mpv', 'Lively.Player.Media', 'Lively.Player.Web', 'msedgewebview2'))
                $clock = [Diagnostics.Stopwatch]::StartNew()
                Invoke-Cli @('setwp', '--file', $case[1])
                $null = Wait-Cond "the $($case[0])" { @(Get-Wallpapers).Count -eq 1 -and -not (Test-Near (Get-Color 900 300) $before) } -Seconds 40
                if (-not (Get-Process $case[3] -ErrorAction SilentlyContinue)) { throw "$($case[0]) is not shown by $($case[3])" }
                Start-Sleep -Seconds 1
                $rounds = [Desk]::Unwatch(); $rate = [int]($rounds / $clock.Elapsed.TotalSeconds); $gap = [int][Desk]::LongestGapMs
                $all = [Desk]::All()
                "$($case[0]), round $round, $rate looks a second, longest gap $gap ms:", $all, 'on the screen as its own window:', [Desk]::Seen() | Out-String | Add-Content (Join-Path $OutputDirectory 'player-windows.txt')
                if ([Desk]::Seen().Count) { throw "$($case[0]) flashed: $([Desk]::Seen() -join '; ')" }
                if ($rate -ge 120 -and (@($all | Where-Object { $_ -match '-\d{4}' }).Count -or $gap -le 16)) { break }
                if ($round -eq 5) { throw "$($case[0]): five rounds show nothing. Last: $rate looks a second, longest gap $gap ms, $($all -join '; ')" }
            }
            "$($case[0]): $rate looks a second, longest gap $gap ms"
        }
        "No player window was visible on the screen before it was on the desktop. $($text -join '; ')"
    }
    Invoke-Check 'DESK-01' {
        Set-Displays '0 0 1280 800'
        $null = Start-Lively
        Set-Page $moving
        # Colours seen beside an icon and on it (the Recycle Bin, top left) over two seconds.
        function Get-Colors {
            param([int]$X, [int]$Y)
            $set = @{}; $until = [DateTime]::Now.AddSeconds(2)
            while ([DateTime]::Now -lt $until) { $set[(Get-Color $X $Y 2) -join ','] = 1; Start-Sleep -Milliseconds 40 }
            return , @($set.Keys)
        }
        $beside = Get-Colors 600 300
        $icon = Get-Colors 38 24
        Save-Screen 'icons'
        Invoke-Cli @('app', '--showIcons', 'false'); Start-Sleep -Seconds 1
        $without = Get-Colors 38 24
        Invoke-Cli @('app', '--showIcons', 'true'); Start-Sleep -Seconds 1
        $again = Get-Colors 38 24
        $holder = $null; $worker = [Guest]::WallpaperWorker([ref]$holder)
        if ('200,30,200' -notin $beside -or '20,160,60' -notin $beside) { throw "The wallpaper does not move: $($beside -join ' ')" }
        if ('200,30,200' -notin $without -or '20,160,60' -notin $without) { throw "Without icons the wallpaper does not show there: $($without -join ' ')" }
        if (@($icon | Where-Object { $_ -in $beside }).Count -or @($again | Where-Object { $_ -in $beside }).Count) { throw "The icon is covered: $($icon -join ' ')" }
        "On Windows $([Environment]::OSVersion.Version) the page changes colour beside the icon ($($beside -join ' and ')) while the icon stays on top ($($icon -join ' ')); without icons the page shows there. The layer is the $([Guest]::ClassOf($worker)) behind the $holder with the icons"
    }
    Invoke-Check 'WDOG-06' {
        Set-Displays '0 0 1280 800'
        Stop-Lively; Start-Sleep -Seconds 1
        $points = @(700, 300), @(300, 600), @(1100, 120)
        $own = @($points | ForEach-Object { (Get-Color $_[0] $_[1]) -join ',' })
        $text = foreach ($case in @('page', $blue, 'Lively.Player.Web'), @('video', $video, 'Lively.Player.Media')) {
            $core = Start-Lively
            Invoke-Cli @('setwp', '--file', $case[1])
            $null = Wait-Cond "the $($case[0])" { -not @(foreach ($i in 0..2) { if (Test-Near (Get-Color $points[$i][0] $points[$i][1]) @($own[$i] -split ',' | ForEach-Object { [int]$_ })) { $i } }).Count } -Seconds 40
            Start-Sleep -Seconds 1
            if (Get-Process 'Lively.Watchdog' -ErrorAction SilentlyContinue) { throw "A watchdog runs for the $($case[0])" }
            $clock = [Diagnostics.Stopwatch]::StartNew()
            Stop-Process -Id $core.Id -Force
            $null = Wait-Cond "the desktop's own picture after the $($case[0])" { -not (Compare-Object $own @($points | ForEach-Object { (Get-Color $_[0] $_[1]) -join ',' }) -SyncWindow 0) } -Seconds 15 -PollMs 50
            $back = $clock.ElapsedMilliseconds
            $null = Wait-Cond "the end of $($case[2])" { -not (Get-Process $case[2], 'msedgewebview2' -ErrorAction SilentlyContinue) } -Seconds 10
            "$($case[0]): the picture is back after $back ms, no process after $($clock.ElapsedMilliseconds) ms"
        }
        "The core was ended by force. $($text -join '; '). No watchdog ran"
    }
    Invoke-Check 'UI-61' {
        Set-PlainDisplays '0 0 1280 800', '1280 0 1024 768'
        $null = Start-Lively @{ ProcessMonitorGridTileSize = 100; ProcessTimerInterval = 500 }
        Set-Page $white 1; Set-Page $white 2
        # The icons lie on the tiles whose colour is read.
        Invoke-Cli @('app', '--showIcons', 'false')
        $menu = Open-TrayMenu 700 400
        $handle = [Guest]::SendMessageW($menu, 0x01E1, [IntPtr]::Zero, [IntPtr]::Zero)
        $item = 0..([Guest]::MenuCount($handle) - 1) | Where-Object { [Guest]::MenuText($handle, $_) -match 'bug' } | Select-Object -First 1
        $r = [Guest]::MenuRect($handle, $item)
        [Guest]::ClickAt([int](($r.Left + $r.Right) / 2), [int](($r.Top + $r.Bottom) / 2))
        $window = Wait-Cond 'the diagnostics window' { $w = [Guest]::FindWindowW('LivelyRust.Diagnostics', $null); if ($w -ne [IntPtr]::Zero) { $w } }
        $null = [Desk]::MoveWindow($window, 900, 500, 316, 289, $true)
        $button = [Guest]::FindWindowExW($window, [IntPtr]::Zero, 'BUTTON', 'Grid Detection Overlay')
        $null = [Guest]::PostMessageW($button, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)
        $grids = Wait-Cond 'a grid on each display' { $g = @([Guest]::TopLevel(0, 'LivelyRust.Diagnostics.Grid') | Where-Object { [Guest]::IsWindowVisible($_) }); if ($g.Count -eq 2) { , $g } }
        $grids = @($grids)
        foreach ($g in $grids) { if (([Desk]::StyleOf($g, -20) -band 0x20) -eq 0) { throw 'A grid is not click-through' } }
        $areas = @([Guest]::Displays() | ForEach-Object { "$($_.Work)" })
        foreach ($g in $grids) { if ("$([Desk]::RectOf($g))" -notin $areas) { throw "A grid is at $([Desk]::RectOf($g)), the work areas are $($areas -join ' and ')" } }
        # A window over tiles 2-3 / 1-2 of a display; the middle of each tile tells its colour on the white page.
        $form = [Windows.Forms.Form]@{ Text = 'cover'; FormBorderStyle = 'None'; StartPosition = 'Manual'; ShowInTaskbar = $false; BackColor = 'White'; TopMost = $false }
        $form.Show()
        # The right and bottom edges of a tile, where its line runs, and its middle.
        function Get-Tiles {
            param([int]$Left)
            foreach ($y in 0..4) { -join $(foreach ($x in 0..6) { $c = Get-Color ($Left + $x * 100 + 45) ($y * 100 + 45) 4; if ($c[0] -gt 240 -and $c[1] -lt 225 -and $c[1] -gt 180) { 'R' } elseif ($c[1] -gt 240) { '.' } else { '?' } }) }
        }
        $times = foreach ($left in 0, 1280) {
            $null = [Desk]::MoveWindow($form.Handle, $left + 210, 110, 180, 180, $true)
            [Windows.Forms.Application]::DoEvents()
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $want = '.......', '..RR...', '..RR...', '.......', '.......'
            try { $null = Wait-Cond 'red tiles' { [Windows.Forms.Application]::DoEvents(); (@(Get-Tiles $left) -join '/') -eq ($want -join '/') } -Seconds 5 -PollMs 50 }
            catch { Save-Screen 'grid-wrong'; throw "Display at $left shows $(@(Get-Tiles $left) -join ' / '), expected $($want -join ' / ')" }
            $clock.ElapsedMilliseconds
            Save-Screen "grid-$left"
        }
        $line = Get-Color 599 50 1; $inside = Get-Color 550 50 1
        # A click on the grid reaches what is below it.
        $script:Clicked = 0; $form.Add_MouseDown({ $script:Clicked++ })
        [Guest]::ClickAt(1280 + 300, 200)
        foreach ($i in 1..10) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 50 }
        $form.Close()
        if (-not $script:Clicked) { throw 'The click did not reach the window below the grid' }
        $null = [Guest]::PostMessageW($button, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)
        $null = Wait-Cond 'the grids to close' { -not @([Guest]::TopLevel(0, 'LivelyRust.Diagnostics.Grid')).Count }
        Invoke-Cli @('app', '--showIcons', 'true')
        "Tiles of 100 pixels over both work areas; exactly the 4 tiles below a window turned red, on the first and then the second display, seen after $($times -join ' and ') ms with an interval of 500 ms. The click went through. Tile edge $($line -join ','), inside $($inside -join ',')"
    }

    Invoke-Check 'PAUSE-15' {
        Set-PlainDisplays '0 0 1280 800', '1280 0 1280 800'
        # Its colour is another one each second.
        $clip = Join-Path $env:TEMP 'clip.avi'; New-Clip $clip
        $null = Start-Lively @{ WallpaperArrangement = 2; DisplayPauseSettings = 0; AppFullscreenPause = 0; ProcessTimerInterval = 500 }
        Invoke-Cli @('app', '--showIcons', 'false')
        Invoke-Cli @('setwp', '--file', $clip)
        # The green part, at the right edge of both displays.
        $both = { foreach ($x in 1270, 2550) { (Get-Color $x 300)[1] } }
        $clipColour = { param($x) $c = Get-Color $x 300; [Math]::Abs($c[2] - 200) -lt 12 -and [Math]::Abs($c[0] - 60) -lt 12 }
        $null = Wait-Cond 'the clip on both displays' { (& $clipColour 1270) -and (& $clipColour 2550) } -Seconds 40
        Start-Sleep -Seconds 2
        # A window over the second display. It leaves a strip that shows whether the copy stands.
        $form = [Windows.Forms.Form]@{ Text = 'cover'; FormBorderStyle = 'None'; StartPosition = 'Manual'; ShowInTaskbar = $false; BackColor = 'White'; TopMost = $true }
        $form.Show(); $null = [Desk]::MoveWindow($form.Handle, 1280, 0, 1260, 800, $true); [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Seconds 3
        # Longer than the ten seconds after which a paused player gives everything back.
        $seen = @(foreach ($i in 1..26) { [Windows.Forms.Application]::DoEvents(); , @(& $both); Start-Sleep -Milliseconds 480 })
        Save-Screen 'duplicate-one-covered'
        $form.Close(); [Windows.Forms.Application]::DoEvents()
        $free = @($seen | ForEach-Object { $_[0] } | Sort-Object -Unique).Count; $covered = @($seen | ForEach-Object { $_[1] } | Sort-Object -Unique).Count
        if ($free -lt 8) { throw "The copy on the free display showed only $free pictures in 13 seconds" }
        if ($covered -ne 1) { throw "The covered copy showed $covered pictures, it did not pause" }
        $stood = $seen[0][1]
        $null = Wait-Cond 'the covered copy to go on' { [Math]::Abs((& $both)[1] - $stood) -gt 5 } -Seconds 10
        Start-Sleep -Seconds 1
        $after = @(foreach ($i in 1..30) { , @(& $both); Start-Sleep -Milliseconds 170 })
        Save-Screen 'duplicate-together'
        $same = @($after | Where-Object { [Math]::Abs($_[0] - $_[1]) -lt 6 }).Count
        # Only a look at the moment of a change may find two pictures.
        if ($same -lt 22) { throw "The copies show different pictures: $(($after | ForEach-Object { $_ -join '/' }) -join ' ')" }
        Invoke-Cli @('app', '--showIcons', 'true')
        "One of two displays covered for 16 seconds: its copy stood, the other one showed $free pictures. After that both were at the same picture in $same of 30 looks"
    }

    # The rows with two displays at different scaling.
    function Set-MixedScale {
        Set-Displays '0 0 1280 800', '1280 0 1920 1200'
        $failed = [Desk]::SetScale((Get-Secondary).Name, 150)
        if ($failed) { throw $failed }
        Start-Sleep -Seconds 3
    }
    function Assert-Filled {
        param([string]$What)
        $script:Seen = ''
        try {
            $null = Wait-Cond $What {
                $have = @(Get-Wallpapers | ForEach-Object { "$([Desk]::RectOf($_))" } | Sort-Object)
                $want = @([Guest]::Monitors() | ForEach-Object { "$_" } | Sort-Object)
                $script:Seen = "windows [$($have -join '; ')], displays [$($want -join '; ')]"
                ($have -join ';') -eq ($want -join ';')
            } -Seconds 20 -PollMs 300
        } catch { throw "$What`: $script:Seen" }
        # The corners too, except where the taskbar and icons are.
        foreach ($s in [Guest]::Displays()) {
            $color = if ($s.Primary) { @(200, 30, 30) } else { @(40, 60, 200) }
            foreach ($p in @(($s.Bounds.Right - 8), ($s.Bounds.Top + 2)), @(($s.Bounds.Left + 2), ($s.Work.Bottom - 8)), @((($s.Bounds.Left + $s.Bounds.Right) / 2), (($s.Bounds.Top + $s.Bounds.Bottom) / 2))) {
                $script:Corner = $null
                try { $null = Wait-Cond 'the colour' { $script:Corner = Get-Color $p[0] $p[1] 4; Test-Near $script:Corner $color } -Seconds 8 } catch { throw "$What`: $($p -join ',') shows $($script:Corner -join ','), expected $($color -join ',')" }
            }
        }
        return $script:Seen
    }
    function Set-Both {
        # Which number is the primary display.
        Set-Page $red 1
        $first = [Desk]::RectOf(@(Wait-Cond 'a wallpaper' { Get-Wallpapers | Select-Object -First 1 })[0])
        $script:OnPrimary = if ($first.Left -eq 0 -and $first.Top -eq 0) { 1 } else { 2 }
        Set-Page $red $script:OnPrimary
        Set-Page $blue (3 - $script:OnPrimary)
    }
    Invoke-Check 'DISP-05' {
        Set-MixedScale
        $null = Start-Lively
        Set-Both
        $text = Assert-Filled 'two displays at 100 % and 150 %'
        Save-Screen 'mixed-scaling'
        $text
    }
    Invoke-Check 'WEB-21' {
        Set-MixedScale
        $null = Start-Lively
        Clear-Events
        Set-Both
        $told = @(Get-Events | Where-Object { $_ -like '*loaded*' })
        $redAt = @($told | Where-Object { $_ -like 'red loaded*' })[-1]; $blueAt = @($told | Where-Object { $_ -like 'blue loaded*' })[-1]
        if ($redAt -notlike '*1280x800 dpr 1' -or $blueAt -notlike '*1920x1200 dpr 1.5') { throw "The pages report: $redAt; $blueAt" }
        # A preview is an ordinary window and follows the display it is on.
        Clear-Events
        $ErrorActionPreference = 'Continue'; $null = & $script:Rpc preview $white 2>&1; $ErrorActionPreference = 'Stop'
        $window = Wait-Cond 'the preview window' { @([Guest]::TopLevel(0, 'LivelyRust.Core.WallpaperPreview') | Where-Object { [Guest]::IsWindowVisible($_) })[0] } -Seconds 30
        $preview = Wait-Cond 'the previewed page' { @(Get-Events | Where-Object { $_ -like 'white loaded*' })[-1] } -Seconds 30
        if ($preview -notlike '*dpr 1') { throw "The preview on the 100 % display reports: $preview" }
        Save-Screen 'preview'
        # A fixed scale would stay as it is; without one the page takes that of the other display.
        $null = [Desk]::MoveWindow($window, 1400, 60, 900, 700, $true)
        try { $other = Wait-Cond 'the preview to take the scale of the other display' { @(Get-Events | Where-Object { $_ -like 'white scale 1.5' })[-1] } -Seconds 15 } finally { Save-Screen 'preview-moved' }
        $null = [Guest]::PostMessageW($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        "Two displays: $redAt; $blueAt. Preview: $preview, and after moving it to the 150 % display: $other"
    }
    Invoke-Check 'DISP-16' {
        Set-MixedScale
        $null = Start-Lively
        Set-Both
        $text = @("start: $(Assert-Filled 'start')")
        $pids = @((Get-Players).Id | Sort-Object) -join ','
        Set-Displays '0 0 1024 768', '1024 0 1600 1200'
        $text += "smaller: $(Assert-Filled 'after changing both resolutions')"
        $moved = [Guest]::MoveSecondary(-1600, 100); if ($moved) { throw $moved }
        Start-Sleep -Seconds 2
        $text += "left: $(Assert-Filled 'after moving the second display to the left')"
        Save-Screen 'moved-left'
        if ((@((Get-Players).Id | Sort-Object) -join ',') -ne $pids) { throw 'The players were started again' }
        $text -join '. '
    }
    Invoke-Check 'DISP-01' {
        Set-MixedScale
        $null = Start-Lively
        Set-Both
        $null = Assert-Filled 'two displays'
        # The display map of the open interface has to follow too.
        Invoke-Cli @('app', '--showApp', 'true')
        $ui = Wait-Cond 'the interface' { Get-Ui } -Seconds 60
        $null = [Desk]::MoveWindow($ui, 40, 20, 1120, 720, $true)
        $button = Wait-Cond 'the Control Panel button' { Get-LivelyUiaNodes -Hwnd $ui | Where-Object { $_.Name -like 'Control Panel*' -and $_.ControlType -eq 'ControlType.Button' -and $_.Rect.Width -gt 0 } | Select-Object -First 1 } -Seconds 30 -PollMs 500
        [Guest]::ClickAt([int]($button.Rect.X + $button.Rect.Width / 2), [int]($button.Rect.Y + $button.Rect.Height / 2))
        function Wait-Map {
            param([int]$Count, [string]$When)
            $script:Tiles = @()
            try { $null = Wait-Cond 'the map' { $script:Tiles = @(Get-LivelyUiaNodes -Hwnd $ui | Where-Object { $_.Name -match '^[1-9]$' -and $_.ControlType -match 'Button|CheckBox' -and $_.Rect.Width -gt 20 } | ForEach-Object Name | Sort-Object -Unique); $script:Tiles.Count -eq $Count } -Seconds 20 -PollMs 500 }
            catch { throw "$When the display map shows [$($script:Tiles -join ', ')], expected $Count" }
            Save-Screen "map-$($When -replace ' ', '-')"
        }
        Wait-Map 2 'before'
        Set-Displays '0 0 1280 800'
        $null = Wait-Cond 'the wallpaper of the removed display to end' { @(Get-Wallpapers).Count -eq 1 } -Seconds 20
        $one = "$([Desk]::RectOf(@(Get-Wallpapers)[0]))"
        Wait-Map 1 'after unplugging'
        Set-Displays '0 0 1280 800', '1280 0 1920 1200'
        $null = Wait-Cond 'the wallpaper to return with its display' { @(Get-Wallpapers).Count -eq 2 } -Seconds 40
        Wait-Map 2 'after plugging in again'
        Invoke-Cli @('app', '--showApp', 'false'); $null = Wait-Cond 'the interface to close' { -not (Get-Ui) } -Seconds 20
        "$one alone after the second display was removed; back with it: $(Assert-Filled 'the display is back'). The display map of the open interface went from 2 to 1 to 2 displays"
    }

    Invoke-Check 'SCR-24' {
        Set-Displays '0 0 1280 800'
        # Windows starts Lively.scr for the preview, and that a short-lived second Lively.exe.
        $core = @(Start-Lively)[-1]
        Start-Process cmd.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList "/c copy /y $InputDirectory\Lively.scr %SystemRoot%\System32\Lively.scr"
        Set-ItemProperty 'HKCU:\Control Panel\Desktop' 'SCRNSAVE.EXE' "$env:SystemRoot\System32\Lively.scr"
        Start-Process rundll32.exe 'shell32.dll,Control_RunDLL desk.cpl,,1'
        $dialog = Wait-Cond "Windows' screen saver settings" { @([Guest]::TopLevel(0, '#32770') | Where-Object { [Guest]::IsWindowVisible($_) -and @([Desk]::Children($_, 'SSDemoParent')).Count })[0] } -Seconds 30
        $box = @([Desk]::Children($dialog, 'SSDemoParent'))[0]
        $preview = Wait-Cond "Lively's preview" { @([Desk]::Children($box, 'LivelyRust.Screensaver.Preview'))[0] } -Seconds 30
        $owner = [Guest]::PidOf($preview)
        if ($owner -ne $core.Id) { throw "The preview belongs to process $owner, the core is $($core.Id); running: $(@(Get-Process Lively* | ForEach-Object { "$($_.Name) $($_.Id)" }) -join ', ')" }
        $r = [Desk]::RectOf($preview)
        if ("$r" -ne "$([Desk]::RectOf($box))") { throw "The preview is $r, the box $([Desk]::RectOf($box))" }
        # The same place at different times: a picture that turns once in ten seconds.
        $shots = foreach ($i in 0..5) { $b = Get-Screen $r.Left $r.Top ($r.Right - $r.Left) ($r.Bottom - $r.Top); $b.Save((Join-Path $OutputDirectory "preview-$i.png")); , $b; Start-Sleep -Milliseconds 1000 }
        $changes = foreach ($i in 1..5) {
            $n = 0; for ($x = 0; $x -lt $shots[0].Width; $x += 2) { for ($y = 0; $y -lt $shots[0].Height; $y += 2) { if ($shots[$i].GetPixel($x, $y) -ne $shots[$i - 1].GetPixel($x, $y)) { $n++ } } }; $n
        }
        Save-Screen 'screensaver-dialog'
        if (@($changes | Where-Object { $_ -lt 20 }).Count) { throw "The icon does not turn: $($changes -join ', ') changed pixels" }
        $null = [Guest]::PostMessageW($dialog, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        $null = Wait-Cond 'the preview to close with the dialog' { @([Guest]::TopLevel(0, 'SSDemoParent')).Count -eq 0 -and [Guest]::PidOf($preview) -eq 0 } -Seconds 10
        if (-not (Get-Process Lively -ErrorAction SilentlyContinue)) { throw 'The core ended with the dialog' }
        Remove-ItemProperty 'HKCU:\Control Panel\Desktop' 'SCRNSAVE.EXE'
        "In Windows' own dialog the core's window fills the preview box ($r) and changes each second ($($changes -join ', ') sampled pixels); it closed with the dialog and the core kept running"
    }
    Invoke-Check 'SCR-16' {
        Set-Displays '0 0 1280 800'
        $null = Start-Lively @{ ScreensaverIdleDelay = 1; ScreensaverFadeIn = $true }
        Set-Page $white
        # Real mouse input, which starts Windows' idle time anew; placing the pointer alone does not.
        [Guest]::MoveTo(640, 400)
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $points = [Collections.Generic.List[object]]::new()
        $dark = 0
        # The app looks at the idle time every 30 s, as the original does: up to 90 s, then the fade.
        while ($clock.Elapsed.TotalSeconds -lt 130) {
            $level = (Get-Color 900 300 2)[0]
            $points.Add([pscustomobject]@{ T = [Math]::Round($clock.Elapsed.TotalSeconds, 3); Level = $level })
            if ($level -lt 5) { $dark = $clock.Elapsed.TotalSeconds }
            if ($dark -and $level -gt 250 -and $clock.Elapsed.TotalSeconds - $dark -gt 1.5) { break }
            Start-Sleep -Milliseconds 20
        }
        $points | Export-Csv -NoTypeInformation -LiteralPath (Join-Path $OutputDirectory 'fade.csv')
        $saver = @([Guest]::TopLevel(0, 'LivelyRust.Screensaver.Cover')).Count
        [Guest]::ClickAt(400, 300)
        $black = @($points | Where-Object Level -LT 5)
        if (-not $black.Count) { throw 'The screen never became black' }
        # The easing begins slowly, so the first change is about half a second after the start of the fade.
        $fadeStart = @($points | Where-Object Level -LT 255)[0].T
        if ($fadeStart -lt 55) { throw "The fade began $fadeStart s after the last input, the setting is one minute" }
        $in = $black[0].T - $fadeStart
        $after = @($points | Where-Object { $_.T -gt $black[-1].T })
        $full = @($after | Where-Object Level -GT 250)
        if (-not $full.Count) { throw 'The screensaver did not appear behind the black layer' }
        $out = $full[0].T - $black[-1].T
        # A busy VM reads a colour only twice a second. The fade then lasted anything from the readings
        # inside it to the readings around it.
        $outInside = @($points | Where-Object { $_.T -lt $full[0].T })[-1].T - $after[0].T
        $middle = @($points | Where-Object { $_.T -gt $fadeStart -and $_.T -lt $black[0].T })
        # The fade never loses more than 40 a second. The VM can stop for a moment while a colour is read,
        # so the time counts from the end of the reading before the last one.
        for ($i = 2; $i -lt $middle.Count; $i++) {
            $allowed = [Math]::Max(30, 45 * ($middle[$i].T - $middle[$i - 2].T))
            if ($middle[$i - 1].Level - $middle[$i].Level -gt $allowed) { throw "A jump from $($middle[$i - 1].Level) to $($middle[$i].Level) at $($middle[$i].T) s" }
        }
        $text = "idle fade began $fadeStart s after the last input, black after $([Math]::Round($in, 2)) s in $($middle.Count) steps, the saver shown after a fade of $([Math]::Round([Math]::Max(0, $outInside), 2)) to $([Math]::Round($out, 2)) s"
        if ($in -lt 9 -or $in -gt 11 -or $out -lt 0.25 -or $outInside -gt 0.9 -or -not $saver) { throw $text }
        $text
    }
} catch {
    Save-Screen 'fatal'
    Write-Host "[FATAL] $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    Stop-Lively
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    if ($script:Events) { Get-Events | Set-Content -LiteralPath (Join-Path $OutputDirectory 'events.log') -Encoding UTF8 }
    Write-GuestResults
}
