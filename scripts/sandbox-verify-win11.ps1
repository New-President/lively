<#
.SYNOPSIS
What only Windows 11 shows: the own title bar (UI-02), Mica (THEME-14) and the desktop layer (DESK-01).
Also the now-playing feed used again after a pause (NP-01), because Windows 10 and the PC itself keep
the DLL loaded that is unloaded here.
.DESCRIPTION
Runs inside Windows Sandbox only (see run-sandbox-tests.ps1), which has the host's Windows version.
Uses the staged package as a person does: real mouse input, and the colours on the screen.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string[]]$Only = @()
)
$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
Start-Transcript -Path (Join-Path $OutputDirectory 'transcript.log') -Force | Out-Null
if ($env:USERNAME -ne 'WDAGUtilityAccount') {
    Stop-Transcript | Out-Null
    throw 'Refusing to run outside Windows Sandbox.'
}
. (Join-Path $PSScriptRoot 'sandbox-common.ps1')
. (Join-Path $PSScriptRoot 'vm/guest-common.ps1')
$script:OutputDirectory = $OutputDirectory
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Core = Join-Path $PackageDirectory 'Lively.exe'
$script:Cli = Join-Path $PackageDirectory 'Livelycu.exe'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
public static class Look {
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int g, bool p);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(uint a, uint n, string s, uint f);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Pt p);
    [DllImport("user32.dll")] static extern int GetDpiForWindow(IntPtr h);
    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h, uint a, ref int v, int n);
    [DllImport("dwmapi.dll")] static extern int DwmExtendFrameIntoClientArea(IntPtr h, ref Rect margins);
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Pt { public int X, Y; }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Pt p);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Pt p);
    /// The window that a click at the pointer goes to, and where the pointer is.
    public static IntPtr UnderPointer(out string where) { Pt p; GetCursorPos(out p); where = p.X + "," + p.Y; return WindowFromPoint(p); }
    /// The window's own three buttons, 46 wide and 48 high at the right end of the page, seen from the window.
    public static Rect Buttons(IntPtr h) {
        Rect c, w; GetClientRect(h, out c); GetWindowRect(h, out w);
        Pt p = new Pt(); ClientToScreen(h, ref p);
        int dpi = GetDpiForWindow(h); Rect r;
        r.Right = p.X - w.Left + c.Right; r.Left = r.Right - 138 * dpi / 96; r.Top = p.Y - w.Top; r.Bottom = r.Top + 48 * dpi / 96;
        return r;
    }
    public static bool Background(string path) { return SystemParametersInfoW(20, 0, path, 3); }
    public static void Drag(int x, int y, int dx, int dy) {
        SetCursorPos(x, y); Thread.Sleep(100); mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(100);
        for (int i = 1; i <= 10; i++) { SetCursorPos(x + dx * i / 10, y + dy * i / 10); Thread.Sleep(30); }
        mouse_event(4, 0, 0, 0, IntPtr.Zero);
    }
    /// An empty window with the same material, made by this script: what Mica looks like on this PC.
    static Form control;
    public static IntPtr Control() {
        var ready = new ManualResetEvent(false); IntPtr handle = IntPtr.Zero;
        var t = new Thread(() => {
            control = new Form { Text = "Mica control", BackColor = System.Drawing.Color.Black, StartPosition = FormStartPosition.Manual, Left = 40, Top = 20, Width = 900, Height = 640 };
            control.Shown += (s, e) => {
                int kind = 2, light = 0; var all = new Rect { Left = -1, Top = -1, Right = -1, Bottom = -1 };
                DwmSetWindowAttribute(control.Handle, 20, ref light, 4);
                DwmExtendFrameIntoClientArea(control.Handle, ref all);
                DwmSetWindowAttribute(control.Handle, 38, ref kind, 4);
                handle = control.Handle; ready.Set();
            };
            Application.Run(control);
        });
        t.SetApartmentState(ApartmentState.STA); t.IsBackground = true; t.Start(); ready.WaitOne(20000);
        return handle;
    }
    public static void EndControl() { if (control != null) control.BeginInvoke((Action)(() => control.Close())); }
}
"@

function Get-Ui {
    foreach ($p in @(Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue)) {
        $w = @([Guest]::TopLevel($p.Id, $null) | Where-Object { [Guest]::IsWindowVisible($_) -and ([Look]::IsIconic($_) -or ([Guest]::RectOf($_).Right - [Guest]::RectOf($_).Left) -gt 300) }) | Select-Object -First 1
        if ($w) { return $w }
    }
}
function Open-Ui {
    Invoke-Cli @('app', '--showApp', 'true')
    $w = Wait-Cond 'the interface' { Get-Ui } -Seconds 60
    $null = [Look]::MoveWindow($w, 40, 20, 900, 720, $true)
    $null = [Look]::SetForegroundWindow($w)
    $null = Wait-Cond 'the interface to answer' { @(Get-LivelyUiaNodes -Hwnd $w).Count -gt 5 } -Seconds 30
    Start-Sleep -Seconds 1
    return $w
}
# The most common colour of a free part at the window's lower left, and how many there are.
function Get-PageColor {
    param([IntPtr]$Window)
    $r = [Guest]::RectOf($Window); $bmp = Get-Screen ($r.Left + 20) ($r.Bottom - 90) 160 60; $count = @{}
    for ($x = 0; $x -lt 160; $x += 4) { for ($y = 0; $y -lt 60; $y += 4) { $p = $bmp.GetPixel($x, $y); $k = "$($p.R),$($p.G),$($p.B)"; $count[$k] = 1 + $count[$k] } }
    $bmp.Dispose(); $top = $count.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1
    return [pscustomobject]@{ Color = [int[]]($top.Key -split ','); Kinds = $count.Count }
}
function New-Background {
    param([string]$Name, [int]$R, [int]$G, [int]$B)
    $path = Join-Path $env:TEMP "$Name.bmp"
    $bmp = [Drawing.Bitmap]::new(640, 400); $g2 = [Drawing.Graphics]::FromImage($bmp)
    $g2.Clear([Drawing.Color]::FromArgb($R, $G, $B)); $g2.Dispose(); $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Bmp); $bmp.Dispose()
    return $path
}
# The colour over a red and over a blue desktop picture. Mica takes its tint from there.
function Get-Tints {
    param([IntPtr]$Window)
    foreach ($picture in $red, $blue) {
        if (-not [Look]::Background($picture)) { throw 'Windows refused the desktop picture' }
        $null = [Look]::SetForegroundWindow($Window)
        Start-Sleep -Seconds 3
        Get-PageColor $Window
    }
}
function Get-Distance { param($A, $B) (0..2 | ForEach-Object { [Math]::Abs($A.Color[$_] - $B.Color[$_]) } | Measure-Object -Maximum).Maximum }

try {
    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
    $red = New-Background 'red' 220 30 30; $blue = New-Background 'blue' 30 60 220
    $settings = @{ ControlPanelOpened = $true; ApplicationTheme = 1; ApplicationThemeBackground = 0; ApplicationThemeBackgroundPath = '' }

    Invoke-Check 'UI-02' {
        $null = Start-Lively $settings
        $w = Open-Ui
        Save-Screen 'title-bar'
        $start = [Guest]::RectOf($w)
        $strip = $start.Top + 14
        # The page draws the strip: the app's name is part of the page, not a caption above it.
        $title = @(Get-LivelyUiaNodes -Hwnd $w | Where-Object { $_.Name -like 'Rustly*' -and $_.Rect.Y -lt $start.Top + 40 }).Count
        [Look]::Drag($start.Left + 700, $strip, 120, 60)
        $null = Wait-Cond 'the window to follow the title bar' { $r = [Guest]::RectOf($w); [Math]::Abs($r.Left - $start.Left - 120) -le 4 -and [Math]::Abs($r.Top - $start.Top - 60) -le 4 } -Seconds 15
        # Left to right: minimise, maximise, close.
        # What Windows is told for each line of a button, from the top of the screen or window down.
        function Get-HitMap {
            $r = [Guest]::RectOf($w); $b = [Look]::Buttons($w); $each = ($b.Right - $b.Left) / 3; $top = [Math]::Max(0, $r.Top)
            foreach ($i in 0..2) {
                $x = [int]($r.Left + $b.Left + $each * ($i + 0.5)); $runs = [Collections.Generic.List[string]]::new(); $last = $null
                foreach ($y in $top..($top + 44)) {
                    $hit = [Guest]::SendMessageW($w, 0x84, [IntPtr]::Zero, [IntPtr](($y -shl 16) -bor ($x -band 0xffff)))
                    if ("$hit" -ne $last) { $runs.Add("from $y`: $hit"); $last = "$hit" }
                }
                "button $i at x $x`: $($runs -join ', ')"
            }
        }
        function Press-Caption { param([int]$Index)
            $r = [Guest]::RectOf($w); $b = [Look]::Buttons($w); $each = ($b.Right - $b.Left) / 3
            $x = [int]($r.Left + $b.Left + $each * ($Index + 0.5)); $y = [int]($r.Top + ($b.Top + $b.Bottom) / 2)
            # What Windows is told lies there: 8 minimise, 9 maximise, 20 close.
            $hit = [Guest]::SendMessageW($w, 0x84, [IntPtr]::Zero, [IntPtr](($y -shl 16) -bor ($x -band 0xffff)))
            Write-Host "caption button $Index`: window $r, buttons $($b.Left),$($b.Top)-$($b.Right),$($b.Bottom), click $x,$y, hit $hit"
            [Guest]::ClickAt($x, $y)
            $where = $null; $under = [Look]::UnderPointer([ref]$where); $front = [Guest]::GetForegroundWindow()
            Write-Host "  pointer at $where over $([Guest]::ClassOf($under)) of process $([Guest]::PidOf($under)), in front $([Guest]::ClassOf($front)); the interface is process $([Guest]::PidOf($w))"
        }
        Press-Caption 0
        $null = Wait-Cond 'the window to minimise' { [Look]::IsIconic($w) } -Seconds 15
        $null = [Look]::ShowWindow($w, 9); $null = [Look]::SetForegroundWindow($w)
        $null = Wait-Cond 'the window to come back' { -not [Look]::IsIconic($w) } -Seconds 15
        Start-Sleep -Seconds 1
        Press-Caption 1
        $null = Wait-Cond 'the window to maximise' { [Look]::IsZoomed($w) } -Seconds 15
        Start-Sleep -Seconds 1; Save-Screen 'title-bar-maximised'
        $map = @(Get-HitMap); $map | ForEach-Object { Write-Host "  maximised, $_" }
        # The whole button works, up to the edge of the screen, where the pointer stops by itself.
        $wrong = @(8, 9, 20 | ForEach-Object { $n = [array]::IndexOf(@(8, 9, 20), $_); if ($map[$n] -notlike "*: from 0: $_*") { "$($map[$n])" } })
        Press-Caption 1
        try { $null = Wait-Cond 'the window to shrink again' { -not [Look]::IsZoomed($w) } -Seconds 15 } catch { throw "$_. Maximised, Windows is told: $($map -join '; ')" }
        if ($wrong.Count) { throw "Part of the maximised window's buttons is dead: $($wrong -join '; ')" }
        Start-Sleep -Seconds 1
        $r = [Guest]::RectOf($w)
        [Guest]::ClickAt($r.Left + 700, $r.Top + 14); [Guest]::ClickAt($r.Left + 700, $r.Top + 14)
        $null = Wait-Cond 'a double click to maximise' { [Look]::IsZoomed($w) } -Seconds 15
        $null = [Look]::ShowWindow($w, 9); Start-Sleep -Seconds 1
        Press-Caption 2
        $null = Wait-Cond 'the window to close' { -not (Get-Ui) } -Seconds 10
        if (-not (Get-Process -Name Lively -ErrorAction SilentlyContinue)) { throw 'Closing the window ended the app' }
        "Dragged by 120,60, minimised, maximised, restored, maximised by a double click and closed from the title bar ($title app name in the strip); the app went on"
    }

    Invoke-Check 'THEME-14' {
        $control = [Look]::Control()
        if ($control -eq [IntPtr]::Zero) { throw 'The control window did not open' }
        $sample = @(Get-Tints $control); Save-Screen 'mica-control'
        [Look]::EndControl()
        $want = Get-Distance $sample[0] $sample[1]
        $text = foreach ($theme in 1, 2) {
            $own = $settings.Clone(); $own.ApplicationTheme = $theme
            $null = Start-Lively $own
            $w = Open-Ui
            $seen = @(Get-Tints $w); Save-Screen "mica-$theme"
            foreach ($one in $seen) { if ($one.Kinds -gt 12) { throw "Theme $theme`: $($one.Kinds) colours where the plain material should be" } }
            $dark = ($seen[0].Color | Measure-Object -Maximum).Maximum
            if (($theme -eq 1) -ne ($dark -gt 160)) { throw "Theme $theme shows $($seen[0].Color -join ',')" }
            $shift = Get-Distance $seen[0] $seen[1]
            if ($want -ge 3 -and $shift -lt 3) { throw "Theme $theme takes no tint from the desktop ($($seen[0].Color -join ',') and $($seen[1].Color -join ',')), the control window does ($want)" }
            "$(if ($theme -eq 1) { 'light' } else { 'dark' }) $($seen[0].Color -join ',') over red, $($seen[1].Color -join ',') over blue"
        }
        # Without a tint in the control window this session shows Windows' plain replacement for Mica.
        if ($want -lt 3) { throw "Mica is off in this session (control window: $($sample[0].Color -join ',') and $($sample[1].Color -join ',')). The page: $($text -join '; ')" }
        "$($text -join '; '); control window differs by $want"
    }

    Invoke-Check 'DESK-01' {
        $null = [Look]::Background($blue)
        $clip = Join-Path $env:TEMP 'clip.avi'; New-Clip $clip 60
        $null = Start-Lively @{}
        $before = Get-Color 700 400
        # A new Windows reads mpv from the mapped folder for the first time here, which can outlast its start limit.
        try { Invoke-Cli @('setwp', '--file', $clip) } catch { Write-Host "first try: $_"; Invoke-Cli @('setwp', '--file', $clip) }
        $null = Wait-Cond 'the video on the desktop' { -not (Test-Near (Get-Color 700 400) $before) } -Seconds 40
        # The Recycle Bin is always the first icon, at the top left. UI Automation does not find the icons here.
        $colors = @{}; $over = 0
        $r = [pscustomobject]@{ X = 14; Y = 6; Width = 48; Height = 68; Bottom = 74 }
        foreach ($i in 1..8) {
            $plain = Get-Color ([int]($r.X + $r.Width / 2)) ([int]($r.Bottom + 500)) 2
            $colors[$plain -join ','] = 1
            $bmp = Get-Screen ([int]$r.X) ([int]$r.Y) ([int]$r.Width) ([int]$r.Height); $own = 0
            for ($x = 0; $x -lt $bmp.Width; $x += 2) { for ($y = 0; $y -lt $bmp.Height; $y += 2) { $p = $bmp.GetPixel($x, $y); if (-not (Test-Near @($p.R, $p.G, $p.B) $plain 40)) { $own++ } } }
            $bmp.Dispose()
            if ($own -gt 60) { $over++ }
            Start-Sleep -Milliseconds 900
        }
        Save-Screen 'desktop'
        # Without the icons the video shows at the same place.
        Invoke-Cli @('app', '--showIcons', 'false'); Start-Sleep -Seconds 1
        $bare = @{}
        foreach ($i in 1..4) { $plain = Get-Color 38 574 2; if (Test-Near (Get-Color 38 30 2) $plain 40) { $bare["$i"] = 1 }; Start-Sleep -Milliseconds 700 }
        Invoke-Cli @('app', '--showIcons', 'true')
        if ($bare.Count -lt 3) { Save-Screen 'desktop-no-icons'; throw "Without icons the video showed at the icon's place in $($bare.Count) of 4 looks" }
        if ($colors.Count -lt 3) { throw "The picture does not move: $($colors.Keys -join ' ')" }
        if ($over -lt 8) { throw "The icon was over the picture in $over of 8 looks" }
        $holder = $null; $null = [Guest]::WallpaperWorker([ref]$holder)
        "$($colors.Count) colours of the video in 8 looks with the icon in front each time; icons live in $(if ($holder) { $holder } else { 'an unknown window' }), Windows $([Environment]::OSVersion.Version)"
    }
    # Once the last wallpaper with this feed was gone for 20 s, the next one ended the app.
    Invoke-Check 'NP-01' {
        $runtime = @(Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe")[0]
        if (-not $runtime) { throw 'The guest has no WebView2 runtime' }
        $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $runtime.DirectoryName
        $pages = foreach ($page in @('first', 'rgb(200,30,30)', '--system-nowplaying'), @('other', 'rgb(30,160,30)', ''), @('second', 'rgb(30,60,200)', '--system-nowplaying')) {
            $dir = New-PageWallpaper $page[0] $page[1]
            $info = Get-Content -LiteralPath "$dir\LivelyInfo.json" -Raw | ConvertFrom-Json
            $info.Arguments = $page[2]
            [IO.File]::WriteAllText("$dir\LivelyInfo.json", ($info | ConvertTo-Json))
            [IO.File]::WriteAllText("$dir\index.html", "<!doctype html><body style='margin:0;background:$($page[1])'>")
            [pscustomobject]@{ Name = $page[0]; Dir = $dir; Color = [int[]]($page[1] -replace '[^0-9,]' -split ',') }
        }
        $app = Start-Lively @{}; $null = $app.Handle
        foreach ($page in $pages) {
            try { Invoke-Cli @('setwp', '--file', $page.Dir) } catch { Write-Host "first try: $_"; if (-not $app.HasExited) { Invoke-Cli @('setwp', '--file', $page.Dir) } }
            try { $null = Wait-Cond "the page '$($page.Name)'" { $app.HasExited -or (Test-Near (Get-Color 700 400) $page.Color) } -Seconds 40 } catch { throw "$_. The colour is $((Get-Color 700 400) -join ',')" }
            # Windows unloads the DLL about 20 s after the last use.
            Start-Sleep -Seconds $(if ($page.Name -eq 'other') { 45 } else { 5 })
            if ($app.HasExited) { throw ("The app ended with 0x{0:X8} at the page '{1}'" -f $app.ExitCode, $page.Name) }
        }
        'A second wallpaper with the feed runs 45 s after the first one was replaced'
    }
} catch {
    Save-Screen 'fatal'
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    Stop-Lively
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    Write-LivelySandboxCompletion -OutputDirectory $OutputDirectory -Summary ([ordered]@{
        completed_at     = [DateTimeOffset]::UtcNow.ToString('o')
        candidate_hashes = (Get-LivelyCandidateHashes -PackageDirectory $PackageDirectory)
        results          = @($script:Results)
    })
    Stop-Transcript | Out-Null
}
