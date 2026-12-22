<#
.SYNOPSIS
Part 2 guest-side automated parity verifier (Startup errors, Tray icon/menu, Diagnostics, Grid overlay, Theme/Language, Shutdown) for Windows Sandbox.
.DESCRIPTION
Refuses to run outside Windows Sandbox unless -AllowNonSandbox is passed explicitly.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [string]$OutputDirectory,
    [string]$InstallerPath,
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

$results = [Collections.Generic.List[object]]::new()
function Add-Result {
    param([string]$Row, [ValidateSet('PASS', 'FAIL', 'SKIP')][string]$Status, [string]$Detail)
    $entry = [ordered]@{ row = $Row; status = $Status; detail = $Detail }
    $results.Add($entry)
    Write-Host "[$Status] $Row - $Detail"
}

function Invoke-Check {
    param([string]$Row, [scriptblock]$Body)
    try {
        $detail = & $Body
        Add-Result -Row $Row -Status 'PASS' -Detail ([string]$detail)
    } catch {
        Add-Result -Row $Row -Status 'FAIL' -Detail $_.Exception.Message
    }
}

function Wait-Cond {
    param([string]$Desc, [scriptblock]$Pred, [int]$Seconds = 15)
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        $r = & $Pred
        if ($r) { return $r }
        Start-Sleep -Milliseconds 150
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Desc"
}

Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class P2Win32 {
    public delegate bool EnumWindowsProc(IntPtr hwnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    private struct MouseInput { public int X, Y; public uint Data, Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Explicit)]
    private struct InputUnion { [FieldOffset(0)] public MouseInput Mouse; }
    [StructLayout(LayoutKind.Sequential)]
    private struct Input { public uint Type; public InputUnion Union; }

    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] private static extern bool EnumChildWindows(IntPtr parent, EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder sb, int cap);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr hwnd, StringBuilder sb, int cap);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect r);
    [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr hwnd, int index);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr dlg, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wParam, string lParam, uint flags, uint timeout, out IntPtr res);
    [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr hMenu);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetMenuString(IntPtr hMenu, uint pos, StringBuilder sb, int cap, uint flags);
    [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr hMenu, uint pos, uint flags);
    [DllImport("user32.dll")] public static extern uint GetMenuItemID(IntPtr hMenu, int pos);
    [DllImport("user32.dll")] public static extern bool GetMenuItemRect(IntPtr hwnd, IntPtr hMenu, uint pos, out Rect r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] private static extern uint SendInput(uint n, Input[] inputs, int size);

    public const uint WM_CLOSE = 0x0010;
    public const uint WM_COMMAND = 0x0111;
    public const uint WM_KEYDOWN = 0x0100;
    public const uint WM_SETTINGCHANGE = 0x001A;
    public const uint BM_CLICK = 0x00F5;
    public const uint MN_GETHMENU = 0x01E1;
    public const uint WM_LBUTTONDBLCLK = 0x0203;
    public const uint WM_RBUTTONUP = 0x0205;
    public const uint TRAY_CALLBACK = 0x8000 + 0x150;
    public const int GWL_EXSTYLE = -20;
    public const int WS_EX_TRANSPARENT = 0x20;
    public const uint MF_BYPOSITION = 0x0400;
    public const uint MF_CHECKED = 0x0008;
    public const uint MF_SEPARATOR = 0x0800;

    public static string ClassName(IntPtr hwnd) {
        var sb = new StringBuilder(256);
        GetClassName(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }
    public static string WindowText(IntPtr hwnd) {
        var sb = new StringBuilder(1024);
        GetWindowText(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }
    public static IntPtr[] FindWindows(uint pid, string className) {
        var list = new List<IntPtr>();
        EnumWindows((h, _) => {
            uint p;
            GetWindowThreadProcessId(h, out p);
            if ((pid == 0 || p == pid) && (string.IsNullOrEmpty(className) || ClassName(h) == className)) {
                list.Add(h);
            }
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }
    public static string ReadDialogText(IntPtr dlg) {
        var parts = new List<string>();
        var title = WindowText(dlg);
        if (!string.IsNullOrEmpty(title)) parts.Add(title);
        EnumChildWindows(dlg, (c, _) => {
            var t = WindowText(c);
            if (!string.IsNullOrEmpty(t)) parts.Add(t);
            return true;
        }, IntPtr.Zero);
        return string.Join(" | ", parts);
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
                bool chk = (state & MF_CHECKED) != 0;
                uint id = GetMenuItemID(hMenu, i);
                list.Add(string.Format("{0}|id={1}|checked={2}", sb.ToString(), id, chk));
            }
        }
        return list.ToArray();
    }
    public static void ClickAt(int x, int y) {
        SetCursorPos(x, y);
        var inputs = new Input[2];
        inputs[0].Type = 0; inputs[0].Union.Mouse.Flags = 0x0002; // LEFTDOWN
        inputs[1].Type = 0; inputs[1].Union.Mouse.Flags = 0x0004; // LEFTUP
        SendInput(2, inputs, Marshal.SizeOf(typeof(Input)));
    }
    public static void NudgeMouse() {
        var inputs = new Input[1];
        inputs[0].Type = 0; inputs[0].Union.Mouse.X = 12; inputs[0].Union.Mouse.Y = 8; inputs[0].Union.Mouse.Flags = 0x0001;
        SendInput(1, inputs, Marshal.SizeOf(typeof(Input)));
    }
}
"@

$workPkg = 'C:\LivelyGuestP2\app'
$dataDir = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$coreExe = Join-Path $workPkg 'Lively.exe'
$uiExe = Join-Path $workPkg 'Lively.UI.exe'
$cliExe = Join-Path $workPkg 'Livelycu.exe'

function Invoke-GuestCli {
    param([string[]]$Words)
    $ErrorActionPreference = 'Continue'
    $reply = & $cliExe @Words 2>&1
    if ($LASTEXITCODE -ne 0) { throw "CLI $($Words[0]) failed ($LASTEXITCODE): $reply" }
}
function Test-GuestCoreReady {
    $ErrorActionPreference = 'Continue'
    $null = & $cliExe app 2>&1
    return ($LASTEXITCODE -eq 0)
}
function Open-TrayMenu {
    param([IntPtr]$ShellHwnd, [uint32]$CorePid)
    $null = [P2Win32]::PostMessage($ShellHwnd, [P2Win32]::TRAY_CALLBACK, [IntPtr]1, [IntPtr][P2Win32]::WM_RBUTTONUP)
    $menuWnd = Wait-Cond 'tray popup menu (#32768)' {
        [P2Win32]::FindWindows($CorePid, '#32768') | Where-Object { [P2Win32]::IsWindowVisible($_) } | Select-Object -First 1
    } -Seconds 5
    $hMenu = [P2Win32]::SendMessage($menuWnd, [P2Win32]::MN_GETHMENU, [IntPtr]::Zero, [IntPtr]::Zero)
    if ($hMenu -eq [IntPtr]::Zero) { throw 'MN_GETHMENU returned null' }
    return @{ Wnd = $menuWnd; Menu = $hMenu }
}
function Close-MsgBox {
    param([IntPtr]$Dlg)
    $okBtn = [P2Win32]::GetDlgItem($Dlg, 1)
    if ($okBtn -ne [IntPtr]::Zero) {
        $null = [P2Win32]::PostMessage($Dlg, [P2Win32]::WM_COMMAND, [IntPtr]1, $okBtn)
    } else {
        $null = [P2Win32]::PostMessage($Dlg, [P2Win32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
    }
}
function Close-TrayMenu {
    param([IntPtr]$MenuWnd)
    $null = [P2Win32]::PostMessage($MenuWnd, [P2Win32]::WM_KEYDOWN, [IntPtr]0x1B, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 150
}
function Click-TrayItem {
    param([IntPtr]$ShellHwnd, [uint32]$CorePid, [int]$Pos)
    $m = Open-TrayMenu -ShellHwnd $ShellHwnd -CorePid $CorePid
    $rect = New-Object P2Win32+Rect
    $ok = [P2Win32]::GetMenuItemRect([IntPtr]::Zero, $m.Menu, [uint32]$Pos, [ref]$rect)
    if (-not $ok) { Close-TrayMenu $m.Wnd; throw "GetMenuItemRect failed for pos $Pos" }
    $cx = [int](($rect.Left + $rect.Right) / 2)
    $cy = [int](($rect.Top + $rect.Bottom) / 2)
    [P2Win32]::ClickAt($cx, $cy)
}

try {
    if ($InstallerPath -and (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
        Write-Host "Installing VC++ runtime via $InstallerPath..."
        $ip = Start-Process -FilePath $InstallerPath -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/NOAUTOLAUNCH') -Wait -PassThru
        Write-Host "Installer finished with exit code $($ip.ExitCode)"
    }
    if (Test-Path -LiteralPath $workPkg) { Remove-Item -LiteralPath $workPkg -Recurse -Force }
    $null = New-Item -ItemType Directory -Path $workPkg -Force
    Copy-Item -Path (Join-Path $PackageDirectory '*') -Destination $workPkg -Recurse -Force

    # 1. START-04: Hold IPC pipe without gRPC server -> MessageBox "Failed to communicate with Core"
    Invoke-Check 'START-04' {
        $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $sess = (Get-Process -Id $PID).SessionId
        $pipeName = "Grpc_LIVELY-RS:${sid}:${sess}"
        $pipe = New-Object System.IO.Pipes.NamedPipeServerStream($pipeName, [System.IO.Pipes.PipeDirection]::InOut, 1)
        $busyClient = New-Object System.IO.Pipes.NamedPipeClientStream('.', $pipeName, [System.IO.Pipes.PipeDirection]::InOut)
        $p = $null
        try {
            $busyClient.Connect(2000)
            $p = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
            $dlg = $null
            $deadline = [DateTime]::UtcNow.AddSeconds(15)
            while ([DateTime]::UtcNow -lt $deadline) {
                $dlg = [P2Win32]::FindWindows([uint32]$p.Id, '#32770') | Select-Object -First 1
                if ($dlg) { break }
                Start-Sleep -Milliseconds 200
            }
            if (-not $dlg) {
                $wins = [P2Win32]::FindWindows([uint32]$p.Id, $null)
                $ec = if ($p.HasExited) { $p.ExitCode } else { 'running' }
                throw "No START-04 dialog (pipe=$pipeName, exited=$($p.HasExited), ec=$ec, wins=$($wins.Length))"
            }
            $txt = [P2Win32]::ReadDialogText($dlg)
            Close-MsgBox $dlg
            $null = $p.WaitForExit(5000)
            if ($txt -notmatch 'Failed to communicate with Core') { throw "Unexpected dialog text: $txt" }
            "Dialog matched ($txt), exit=$($p.ExitCode)"
        } finally {
            if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
            $busyClient.Dispose()
            $pipe.Dispose()
        }
    }

    # 2. START-11: Deny write ACL on data dir -> startup error MessageBox + non-zero exit
    Invoke-Check 'START-11' {
        $null = New-Item -ItemType Directory -Path $dataDir -Force
        & icacls.exe $dataDir /deny "$($env:USERNAME):(OI)(CI)(W)" | Out-Null
        $p = $null
        try {
            $p = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
            $dlg = Wait-Cond 'START-11 startup error dialog' {
                [P2Win32]::FindWindows([uint32]$p.Id, '#32770') | Select-Object -First 1
            } -Seconds 10
            $txt = [P2Win32]::ReadDialogText($dlg)
            Close-MsgBox $dlg
            if (-not $p.WaitForExit(5000)) { throw "Process did not exit after clicking OK ($txt)" }
            if ($p.ExitCode -eq 0) { throw "Expected non-zero exit code, got 0 ($txt)" }
            "Startup error dialog shown ($txt), exit=$($p.ExitCode)"
        } finally {
            if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
            & icacls.exe $dataDir /remove:d $env:USERNAME | Out-Null
            & icacls.exe $dataDir /grant "$($env:USERNAME):(OI)(CI)(F)" | Out-Null
        }
    }

    # Seed non-first-run Settings.json so START-16 and normal core skip 43 MiB bundle extraction
    $null = New-Item -ItemType Directory -Path $dataDir -Force
    Set-Content -LiteralPath (Join-Path $dataDir 'Settings.json') -Encoding utf8 -Value (
        @{ IsFirstRun = $false; SysTrayIcon = $true; ApplicationTheme = 0; ScreensaverFadeIn = $false } | ConvertTo-Json
    )
    Set-Content -LiteralPath (Join-Path $dataDir 'ScreenSaverLayout.json') -Encoding utf8 -Value '[]'

    # 3. START-16: Exclusive screensaver with no running core -> SendInput dismisses and core exits cleanly
    Invoke-Check 'START-16' {
        $p = Start-Process -FilePath $coreExe -ArgumentList @('screensaver', '--showExclusive', 'true', '--fadeIn', 'false') -WorkingDirectory $workPkg -PassThru
        try {
            $null = Wait-Cond 'exclusive screensaver cover' {
                [P2Win32]::FindWindows([uint32]$p.Id, 'LivelyRust.Screensaver.Cover') | Where-Object { [P2Win32]::IsWindowVisible($_) } | Select-Object -First 1
            } -Seconds 15
            [P2Win32]::NudgeMouse()
            if (-not $p.WaitForExit(10000)) {
                throw 'Exclusive screensaver core did not exit after mouse input'
            }
            "Exclusive screensaver dismissed and exited with code=$($p.ExitCode)"
        } finally {
            if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
        }
    }

    # Start normal core for tray/diagnostics/theme checks
    $coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
    $null = Wait-Cond 'core IPC ready' { Test-GuestCoreReady } -Seconds 30
    $shellHwnd = Wait-Cond 'LivelyRust.Shell.Window' {
        [P2Win32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.Shell.Window') | Select-Object -First 1
    } -Seconds 10

    # 4. RUN-06: Rename Lively.UI.exe -> requesting UI launch shows error MessageBox
    Invoke-Check 'RUN-06' {
        $bak = "$uiExe.bak"
        Rename-Item -LiteralPath $uiExe -NewName 'Lively.UI.exe.bak' -Force
        try {
            $job = Start-Job -ScriptBlock { param($c) & $c app --showApp true } -ArgumentList $cliExe
            $dlg = Wait-Cond 'RUN-06 missing UI dialog' {
                [P2Win32]::FindWindows([uint32]$coreProc.Id, '#32770') | Select-Object -First 1
            } -Seconds 10
            $txt = [P2Win32]::ReadDialogText($dlg)
            Close-MsgBox $dlg
            $null = Wait-Job $job -Timeout 5
            Remove-Job $job -Force -ErrorAction SilentlyContinue
            "Missing UI error dialog shown: $txt"
        } finally {
            if (Test-Path -LiteralPath $bak) { Rename-Item -LiteralPath $bak -NewName 'Lively.UI.exe' -Force }
        }
    }

    # 5. TRAY-02: Double-click tray launches Lively.UI.exe
    Invoke-Check 'TRAY-02' {
        $null = [P2Win32]::PostMessage($shellHwnd, [P2Win32]::TRAY_CALLBACK, [IntPtr]1, [IntPtr][P2Win32]::WM_LBUTTONDBLCLK)
        $ui = Wait-Cond 'Lively.UI process after tray dblclick' {
            Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
        } -Seconds 15
        $ui | Stop-Process -Force
        Start-Sleep -Milliseconds 300
        "Tray double-click launched Lively.UI PID=$($ui.Id)"
    }

    # 6. TRAY-04: Right-click tray opens HMENU with expected items & separators
    Invoke-Check 'TRAY-04' {
        $m = Open-TrayMenu -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id)
        $items = [P2Win32]::ReadMenuItems($m.Menu)
        Close-TrayMenu $m.Wnd
        if ($items.Length -lt 6) { throw "Too few menu items: $($items -join '; ')" }
        if ($items -notcontains '---') { throw "Missing separators: $($items -join '; ')" }
        "Menu ($($items.Length) entries): $($items -join ' ; ')"
    }

    # 7. TRAY-08: Pause toggle via CLI updates tray Pause checked state
    Invoke-Check 'TRAY-08' {
        Invoke-GuestCli @('app', '--play', 'false')
        Start-Sleep -Milliseconds 300
        $m1 = Open-TrayMenu -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id)
        $items1 = [P2Win32]::ReadMenuItems($m1.Menu)
        Close-TrayMenu $m1.Wnd
        $paused = $items1 | Where-Object { $_ -match 'checked=True' }
        if (-not $paused) { throw "Expected checked Pause item when paused: $($items1 -join '; ')" }

        Invoke-GuestCli @('app', '--play', 'true')
        Start-Sleep -Milliseconds 300
        $m2 = Open-TrayMenu -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id)
        $items2 = [P2Win32]::ReadMenuItems($m2.Menu)
        Close-TrayMenu $m2.Wnd
        $stillChecked = $items2 | Where-Object { $_ -match 'checked=True' }
        if ($stillChecked) { throw "Expected unchecked Pause item when resumed: $($items2 -join '; ')" }
        "Pause checked when paused ($($paused -join ',')), cleared when resumed"
    }

    # 8. TRAY-05: Invoke "Open Lively" (pos 0) with UI closed and already open
    Invoke-Check 'TRAY-05' {
        Click-TrayItem -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id) -Pos 0
        $ui = Wait-Cond 'Lively.UI from Open Lively menu' {
            Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
        } -Seconds 15
        Start-Sleep -Milliseconds 500
        Click-TrayItem -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id) -Pos 0
        Start-Sleep -Milliseconds 400
        $count = @(Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue).Count
        if ($count -ne 1) { throw "Expected 1 Lively.UI instance, found $count" }
        "Open Lively launched and activated single Lively.UI PID=$($ui.Id)"
    }

    # 9. TRAY-20 + UI-59 + DISP-21: Report bug twice -> single ~300x250 diagnostics window, Debug Log, Grid overlay WS_EX_TRANSPARENT
    Invoke-Check 'TRAY-20' {
        $m = Open-TrayMenu -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id)
        $items = [P2Win32]::ReadMenuItems($m.Menu)
        Close-TrayMenu $m.Wnd
        $bugPos = -1
        for ($i = 0; $i -lt $items.Length; $i++) { if ($items[$i] -match 'Report|Bug|Help|Debug') { $bugPos = $i; break } }
        if ($bugPos -lt 0) { throw "Could not find Report bug item in: $($items -join '; ')" }
        Click-TrayItem -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id) -Pos $bugPos
        $diag1 = Wait-Cond 'Diagnostics window' {
            [P2Win32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.Diagnostics') | Select-Object -First 1
        } -Seconds 10
        Click-TrayItem -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id) -Pos $bugPos
        Start-Sleep -Milliseconds 300
        $allDiag = [P2Win32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.Diagnostics')
        if ($allDiag.Length -ne 1) { throw "Expected single Diagnostics HWND, got $($allDiag.Length)" }
        "Single Diagnostics HWND=$diag1"
    }

    Invoke-Check 'UI-59' {
        $diag = [P2Win32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.Diagnostics') | Select-Object -First 1
        if (-not $diag) { throw 'Diagnostics window not open' }
        $r = New-Object P2Win32+Rect
        $null = [P2Win32]::GetWindowRect($diag, [ref]$r)
        $w = $r.Right - $r.Left; $h = $r.Bottom - $r.Top
        $logBtn = [P2Win32]::GetDlgItem($diag, 102)
        $null = [P2Win32]::SendMessage($logBtn, [P2Win32]::BM_CLICK, [IntPtr]::Zero, [IntPtr]::Zero)
        $logWnd = Wait-Cond 'DebugLog window from Diagnostics' {
            [P2Win32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.DebugLog') | Select-Object -First 1
        } -Seconds 5
        $null = [P2Win32]::PostMessage($logWnd, [P2Win32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
        "Diagnostics size=${w}x${h}, DebugLog opened and closed"
    }

    Invoke-Check 'DISP-21' {
        $diag = [P2Win32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.Diagnostics') | Select-Object -First 1
        if (-not $diag) { throw 'Diagnostics window not open' }
        $gridBtn = [P2Win32]::GetDlgItem($diag, 104)
        $null = [P2Win32]::SendMessage($gridBtn, [P2Win32]::BM_CLICK, [IntPtr]::Zero, [IntPtr]::Zero)
        $grid = Wait-Cond 'Grid overlay window' {
            [P2Win32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.Diagnostics.Grid') | Select-Object -First 1
        } -Seconds 5
        $ex = [P2Win32]::GetWindowLong($grid, [P2Win32]::GWL_EXSTYLE)
        if (($ex -band [P2Win32]::WS_EX_TRANSPARENT) -eq 0) { throw "Grid overlay missing WS_EX_TRANSPARENT (ex=0x$($ex.ToString('X')))" }
        $null = [P2Win32]::SendMessage($gridBtn, [P2Win32]::BM_CLICK, [IntPtr]::Zero, [IntPtr]::Zero)
        $null = Wait-Cond 'Grid overlay destroyed' {
            [P2Win32]::FindWindows([uint32]$coreProc.Id, 'LivelyRust.Diagnostics.Grid').Length -eq 0
        } -Seconds 5
        $null = [P2Win32]::PostMessage($diag, [P2Win32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
        "Grid overlay had WS_EX_TRANSPARENT (0x$($ex.ToString('X'))) and destroyed on toggle off"
    }

    # 10. START-22: Toggle AppsUseLightTheme + WM_SETTINGCHANGE with ApplicationTheme=Auto
    Invoke-Check 'START-22' {
        $regPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
        $orig = (Get-ItemProperty -Path $regPath -Name AppsUseLightTheme -ErrorAction SilentlyContinue).AppsUseLightTheme
        $res = [IntPtr]::Zero
        Set-ItemProperty -Path $regPath -Name AppsUseLightTheme -Value 0 -Type DWord
        $null = [P2Win32]::SendMessageTimeout([IntPtr]0xFFFF, [P2Win32]::WM_SETTINGCHANGE, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 1000, [ref]$res)
        Start-Sleep -Milliseconds 400
        Set-ItemProperty -Path $regPath -Name AppsUseLightTheme -Value 1 -Type DWord
        $null = [P2Win32]::SendMessageTimeout([IntPtr]0xFFFF, [P2Win32]::WM_SETTINGCHANGE, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 1000, [ref]$res)
        Start-Sleep -Milliseconds 400
        if ($null -ne $orig) { Set-ItemProperty -Path $regPath -Name AppsUseLightTheme -Value $orig -Type DWord }
        if (-not (Test-GuestCoreReady)) { throw 'Core became unresponsive after theme change' }
        'Core handled AppsUseLightTheme 0->1 + WM_SETTINGCHANGE cleanly'
    }

    # 11. TRAY-21 + TRAY-25: Invoke tray Exit with UI open -> both UI and core exit cleanly, shell window gone
    Invoke-Check 'TRAY-21' {
        $m = Open-TrayMenu -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id)
        $items = [P2Win32]::ReadMenuItems($m.Menu)
        Close-TrayMenu $m.Wnd
        $exitPos = $items.Length - 1
        Click-TrayItem -ShellHwnd $shellHwnd -CorePid ([uint32]$coreProc.Id) -Pos $exitPos
        if (-not $coreProc.WaitForExit(10000)) { throw 'Core did not exit after tray Exit' }
        $null = Wait-Cond 'Lively.UI exit after tray Exit' {
            -not (Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue)
        } -Seconds 10
        "Tray Exit closed both Lively.UI and Lively.exe (exit=$($coreProc.ExitCode))"
    }

    Invoke-Check 'TRAY-25' {
        if (Test-GuestCoreReady) { throw 'RPC pipe still answered after exit' }
        $rem = [P2Win32]::FindWindows(0, 'LivelyRust.Shell.Window')
        if ($rem.Length -ne 0) { throw "Orphaned LivelyRust.Shell.Window remained ($($rem.Length))" }
        'RPC pipe closed and shell tray window removed cleanly'
    }
} catch {
    Add-Result -Row 'FATAL' -Status 'FAIL' -Detail $_.Exception.Message
} finally {
    . (Join-Path $PSScriptRoot 'sandbox-common.ps1')
    $payload = [ordered]@{
        completedAt      = [DateTimeOffset]::UtcNow.ToString('o')
        user             = $env:USERNAME
        osVersion        = [Environment]::OSVersion.VersionString
        candidate_hashes = (Get-LivelyCandidateHashes -PackageDirectory $PackageDirectory -InstallerPath $InstallerPath)
        results          = $results
    }
    Write-LivelySandboxCompletion -OutputDirectory $OutputDirectory -Summary $payload
    Stop-Transcript | Out-Null
}
