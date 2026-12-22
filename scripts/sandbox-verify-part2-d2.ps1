<#
.SYNOPSIS
Guest-side Part 2 Batch D-2 automated parity verifier for Windows Sandbox.
.DESCRIPTION
Verifies START-15, TRAY-17, UI-56, LIB-14, LIB-29, PIC-03 inside Windows Sandbox.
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
        Add-Result -Row $Row -Status 'FAIL' -Detail "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber): $($_.InvocationInfo.Line.Trim()))"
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

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Part2D2Win32 {
    public delegate bool EnumWindowsProc(IntPtr hwnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    public struct Point { public int X, Y; }

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder sb, int cap);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr hwnd, StringBuilder sb, int cap);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hwnd, ref Point pt);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr hMenu);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetMenuString(IntPtr hMenu, uint pos, StringBuilder sb, int cap, uint flags);
    [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr hMenu, uint pos, uint flags);
    [DllImport("user32.dll")] public static extern bool GetMenuItemRect(IntPtr hwnd, IntPtr hMenu, uint pos, out Rect rect);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, int dx, int dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);

    public const uint WM_CLOSE = 0x0010;
    public const uint WM_KEYDOWN = 0x0100;
    public const uint MN_GETHMENU = 0x01E1;
    public const uint WM_RBUTTONUP = 0x0205;
    public const uint TRAY_CALLBACK = 0x8000 + 0x150;
    public const uint MF_BYPOSITION = 0x0400;
    public const uint MF_GRAYED = 0x0001;
    public const uint MF_DISABLED = 0x0002;
    public const uint MOUSEEVENTF_LEFTDOWN = 0x0002;
    public const uint MOUSEEVENTF_LEFTUP = 0x0004;
    public const uint KEYEVENTF_KEYUP = 0x0002;

    public static string ClassName(IntPtr hwnd) {
        var sb = new StringBuilder(256);
        GetClassName(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }
    public static string WindowTitle(IntPtr hwnd) {
        var sb = new StringBuilder(256);
        GetWindowText(hwnd, sb, sb.Capacity);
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
    public static IntPtr[] FindChildWindows(IntPtr parent, string className) {
        var list = new List<IntPtr>();
        EnumChildWindows(parent, (h, _) => {
            if (string.IsNullOrEmpty(className) || ClassName(h) == className) list.Add(h);
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }
    public static string MenuText(IntPtr hMenu, uint pos) {
        var sb = new StringBuilder(256);
        GetMenuString(hMenu, pos, sb, sb.Capacity, MF_BYPOSITION);
        return sb.ToString();
    }
    public static void ClickAt(int x, int y) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(60);
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(40);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, UIntPtr.Zero);
    }
    public static void PressKey(byte vk) {
        keybd_event(vk, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(40);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
    }
}
"@

$workRoot = 'C:\LivelyGuestP2D2'
$workPkg  = Join-Path $workRoot 'app'
$dataDir  = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$coreExe  = Join-Path $workPkg 'Lively.exe'
$cliExe   = Join-Path $workPkg 'Livelycu.exe'
$rpcExe   = Join-Path $workRoot 'sandbox_rpc.exe'
$toolsDir = Split-Path -Parent $RpcToolPath

. (Join-Path $PSScriptRoot 'sandbox-common.ps1')

function Stop-AllLively {
    Get-Process -Name 'Lively','Lively.TestUpdater','Lively.UI','Lively.Watchdog','Lively.Player.Web','Lively.Player.Media' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 600
}
function Test-CoreReady {
    $ErrorActionPreference = 'Continue'
    $null = & $cliExe app 2>&1
    return ($LASTEXITCODE -eq 0)
}
function Invoke-Rpc {
    param([string[]]$RpcArgs, [switch]$AllowError)
    $ErrorActionPreference = 'Continue'
    $out = & $rpcExe @RpcArgs 2>&1
    if (-not $AllowError -and $LASTEXITCODE -ne 0) {
        throw "sandbox_rpc $($RpcArgs -join ' ') failed ($LASTEXITCODE): $out"
    }
    return ($out -join "`n")
}
function Get-CoreLogText {
    $logDir = Join-Path $dataDir 'logs'
    if (-not (Test-Path $logDir)) { return '' }
    $files = Get-ChildItem -Path $logDir -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in '.txt','.log' } | Sort-Object LastWriteTime
    $sb = [System.Text.StringBuilder]::new()
    foreach ($f in $files) {
        try {
            $fs = [System.IO.File]::Open($f.FullName, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
            $sr = [System.IO.StreamReader]::new($fs)
            $null = $sb.AppendLine($sr.ReadToEnd())
            $sr.Close(); $fs.Close()
        } catch {}
    }
    return $sb.ToString()
}
function Count-Matches {
    param([string]$Text, [string]$Pattern)
    return ([regex]::Matches($Text, $Pattern)).Count
}
function Capture-ClientBitmap {
    param([IntPtr]$Hwnd)
    $cr = New-Object Part2D2Win32+Rect
    $null = [Part2D2Win32]::GetClientRect($Hwnd, [ref]$cr)
    $pt = New-Object Part2D2Win32+Point
    $pt.X = 0; $pt.Y = 0
    $null = [Part2D2Win32]::ClientToScreen($Hwnd, [ref]$pt)
    $w = [Math]::Max(1, $cr.Right - $cr.Left)
    $h = [Math]::Max(1, $cr.Bottom - $cr.Top)
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($pt.X, $pt.Y, 0, 0, (New-Object System.Drawing.Size($w, $h)))
    $g.Dispose()
    return [pscustomobject]@{ Bitmap = $bmp; ScreenX = $pt.X; ScreenY = $pt.Y; Width = $w; Height = $h }
}
function Get-VisibleUiHwnd {
    $uiProc = Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $uiProc) { return $null }
    $h = [Part2D2Win32]::FindWindows([uint32]$uiProc.Id, $null) | Where-Object { [Part2D2Win32]::IsWindowVisible($_) } | Select-Object -First 1
    if (-not $h -or $h -eq [IntPtr]::Zero) { return $null }
    return $h
}

# Loopback release feed for TRAY-17
$updPort = 48729
$updListener = [System.Net.HttpListener]::new()
$updListener.Prefixes.Add("http://127.0.0.1:$updPort/")
$updListener.Start()
$releaseJson = '[{"tag_name":"v9.9.9.0","prerelease":false,"body":"Sandbox loopback test release 9.9.9.0","assets":[{"name":"lively_setup_x86_full.exe","browser_download_url":"http://127.0.0.1:' + $updPort + '/installer.exe","digest":"sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"}]}]'
$updJob = [PowerShell]::Create().AddScript({
    param($l, $body)
    while ($l.IsListening) {
        try {
            $ctx = $l.GetContext()
            $bytes = [System.Text.Encoding]::UTF8.GetBytes($body)
            $ctx.Response.StatusCode = 200
            $ctx.Response.ContentType = 'application/json'
            $ctx.Response.OutputStream.Write($bytes, 0, $bytes.Length)
            $ctx.Response.Close()
        } catch { break }
    }
}).AddArgument($updListener).AddArgument($releaseJson)
$updAsync = $updJob.BeginInvoke()

try {
    Stop-AllLively
    if ($InstallerPath -and (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
        $ip = Start-Process -FilePath $InstallerPath -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/NOAUTOLAUNCH') -Wait -PassThru
        Write-Host "VC++ runtime installer exit=$($ip.ExitCode)"
    }
    if (Test-Path -LiteralPath $workRoot) { Remove-Item -LiteralPath $workRoot -Recurse -Force }
    $null = New-Item -ItemType Directory -Path $workPkg -Force
    Copy-Item -Path (Join-Path $PackageDirectory '*') -Destination $workPkg -Recurse -Force
    Copy-Item -LiteralPath $RpcToolPath -Destination $rpcExe -Force

    # Phase 1: Run WITHOUT WEBVIEW2_BROWSER_EXECUTABLE_FOLDER so WebView2 Runtime is absent (for UI-56)
    # and WITH LIVELY_UPDATE_LOOPBACK_URL pointing at our loopback release feed (for TRAY-17).
    Remove-Item Env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER -ErrorAction SilentlyContinue
    $env:LIVELY_UPDATE_LOOPBACK_URL = "http://127.0.0.1:$updPort/releases"
    if (Test-Path $dataDir) { Remove-Item -Recurse -Force $dataDir }

    $script:coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
    $null = Wait-Cond 'core IPC ready (Phase 1)' { Test-CoreReady } -Seconds 45
    Start-Sleep -Seconds 1
    Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 600
    $script:shellHwnd = Wait-Cond 'LivelyRust.Shell.Window' {
        [Part2D2Win32]::FindWindows([uint32]$script:coreProc.Id, 'LivelyRust.Shell.Window') | Select-Object -First 1
    } -Seconds 10

    # 1. START-15: Missing wallpaper source triggers 4s "Error" tray balloon only when UI is closed
    # Also verify the release Lively.exe ignores LIVELY_UPDATE_LOOPBACK_URL (gated to test builds).
    Invoke-Check 'START-15' {
        $relUpd = Invoke-Rpc -RpcArgs @('check-update') -AllowError
        if ($relUpd -match '9\.9\.9\.0') {
            throw "Release build Lively.exe honored LIVELY_UPDATE_LOOPBACK_URL (got: $relUpd)"
        }

        $missingDir = Join-Path $workRoot 'missing-wp'
        $null = New-Item -ItemType Directory -Path $missingDir -Force
        '{"AppVersion":"2.0.0.0","Title":"Missing Test","Type":5,"FileName":"does_not_exist.mp4","IsAbsolutePath":false}' | Set-Content -LiteralPath (Join-Path $missingDir 'LivelyInfo.json') -Encoding UTF8

        # Case A: UI closed -> Shell_NotifyIconW NIF_INFO balloon with title="Error" and requested timeout=4000ms
        $beforeClosed = Count-Matches (Get-CoreLogText) 'tray balloon shown'
        $null = Invoke-Rpc -RpcArgs @('set-wallpaper', $missingDir) -AllowError
        $logAfterClosed = Wait-Cond 'Error tray balloon in core log' {
            $txt = Get-CoreLogText
            $cnt = Count-Matches $txt 'tray balloon shown'
            if ($cnt -gt $beforeClosed -and $txt -match 'tray balloon shown' -and $txt -match 'title="Error"' -and $txt -match 'milliseconds=4000') {
                return $txt
            }
            return $null
        } -Seconds 10

        # Check Windows notification/toast surface if visible (Windows controls actual display duration independently of uTimeout=4000ms)
        $toastSeen = $false
        $toastWnds = [Part2D2Win32]::FindWindows(0, 'Windows.UI.Core.CoreWindow') | Where-Object { [Part2D2Win32]::IsWindowVisible($_) }
        foreach ($tw in $toastWnds) {
            $tt = (Get-LivelyUiaTexts -Hwnd $tw) -join ' '
            if ($tt -match 'Error|Lively|Missing') { $toastSeen = $true; break }
        }

        # Case B: Open UI -> missing source must NOT fire tray balloon
        $null = & $cliExe app --showApp true 2>&1
        $null = Wait-Cond 'visible Lively.UI window' { Get-VisibleUiHwnd } -Seconds 15
        Start-Sleep -Milliseconds 600
        $beforeOpen = Count-Matches (Get-CoreLogText) 'tray balloon shown'
        $null = Invoke-Rpc -RpcArgs @('set-wallpaper', $missingDir) -AllowError
        Start-Sleep -Milliseconds 2500
        $afterOpen = Count-Matches (Get-CoreLogText) 'tray balloon shown'
        if ($afterOpen -ne $beforeOpen) {
            throw "Expected no tray balloon while UI is open (before=$beforeOpen, after=$afterOpen)"
        }
        Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 500
        return "Release core ignored loopback updater; missing source fired Shell_NotifyIconW Error balloon (requested_timeout_ms=4000; display duration is Windows-controlled; toast_uia_seen=$toastSeen) when UI closed ($beforeClosed->$beforeOpen) and suppressed balloon when UI open (stayed $afterOpen)"
    }

    # 2. TRAY-17: Loopback release feed (via test-loopback-updater build) enables tray update item and opens Updates page showing v9.9.9.0
    Invoke-Check 'TRAY-17' {
        $testUpdaterSrc = Join-Path $toolsDir 'Lively.TestUpdater.exe'
        if (-not (Test-Path -LiteralPath $testUpdaterSrc -PathType Leaf)) {
            throw "Missing test-loopback-updater core binary at $testUpdaterSrc (release Lively.exe gates LIVELY_UPDATE_LOOPBACK_URL)"
        }
        Stop-AllLively
        $testCoreExe = Join-Path $workPkg 'Lively.TestUpdater.exe'
        Copy-Item -LiteralPath $testUpdaterSrc -Destination $testCoreExe -Force
        $script:coreProc = Start-Process -FilePath $testCoreExe -WorkingDirectory $workPkg -PassThru
        $null = Wait-Cond 'test-loopback-updater core IPC ready' { Test-CoreReady } -Seconds 45
        Start-Sleep -Seconds 1
        Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 600
        $script:shellHwnd = Wait-Cond 'LivelyRust.Shell.Window (test updater)' {
            [Part2D2Win32]::FindWindows([uint32]$script:coreProc.Id, 'LivelyRust.Shell.Window') | Select-Object -First 1
        } -Seconds 10

        $updOut = Invoke-Rpc -RpcArgs @('check-update')
        if ($updOut -notmatch 'status=1' -or $updOut -notmatch 'version=v?9\.9\.9') {
            throw "Unexpected check-update output: $updOut"
        }
        Start-Sleep -Milliseconds 600

        # Open tray menu and verify update item is enabled, then click it
        $null = [Part2D2Win32]::PostMessage($script:shellHwnd, [Part2D2Win32]::TRAY_CALLBACK, [IntPtr]1, [IntPtr][Part2D2Win32]::WM_RBUTTONUP)
        $menuWnd = Wait-Cond 'tray popup menu (#32768)' {
            [Part2D2Win32]::FindWindows([uint32]$script:coreProc.Id, '#32768') | Where-Object { [Part2D2Win32]::IsWindowVisible($_) } | Select-Object -First 1
        } -Seconds 8
        $hMenu = [Part2D2Win32]::SendMessage($menuWnd, [Part2D2Win32]::MN_GETHMENU, [IntPtr]::Zero, [IntPtr]::Zero)
        if ($hMenu -eq [IntPtr]::Zero) { throw 'MN_GETHMENU returned null' }
        $count = [Part2D2Win32]::GetMenuItemCount($hMenu)
        $updIdx = -1
        $updLabel = ''
        $updState = 0
        for ($i = 0; $i -lt $count; $i++) {
            $lbl = [Part2D2Win32]::MenuText($hMenu, [uint32]$i)
            if ($lbl -match 'Update') {
                $updIdx = $i
                $updLabel = $lbl
                $updState = [Part2D2Win32]::GetMenuState($hMenu, [uint32]$i, [Part2D2Win32]::MF_BYPOSITION)
                break
            }
        }
        if ($updIdx -lt 0) { throw "No Update menu item found in tray menu ($count items)" }
        if (($updState -band ([Part2D2Win32]::MF_GRAYED -bor [Part2D2Win32]::MF_DISABLED)) -ne 0) {
            throw "Tray update item '$updLabel' was disabled (state=$updState)"
        }
        $rect = New-Object Part2D2Win32+Rect
        $okRect = [Part2D2Win32]::GetMenuItemRect([IntPtr]::Zero, $hMenu, [uint32]$updIdx, [ref]$rect)
        if (-not $okRect) { throw 'GetMenuItemRect failed for Update item' }
        $cx = [int](($rect.Left + $rect.Right) / 2)
        $cy = [int](($rect.Top + $rect.Bottom) / 2)
        [Part2D2Win32]::ClickAt($cx, $cy)

        # Wait for Lively.UI to open the actual Updates page and verify version/action in UIA tree
        $uiHwnd = Wait-Cond 'Lively.UI window opened by tray update item' { Get-VisibleUiHwnd } -Seconds 15
        $null = [Part2D2Win32]::SetForegroundWindow($uiHwnd)
        Start-Sleep -Milliseconds 400
        $uiProc = Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
        $cmdLine = (Get-CimInstance Win32_Process -Filter "ProcessId=$($uiProc.Id)").CommandLine
        $updUia = Wait-Cond 'Updates page content (9.9.9.0 / Download / Update) in UIA tree' {
            $curHwnd = Get-VisibleUiHwnd
            if (-not $curHwnd) { return $null }
            $t = (Get-LivelyUiaTexts -Hwnd $curHwnd) -join ' | '
            if ($t -match '9\.9\.9\.0' -or ($t -match 'Update' -and $t -match 'Download|Install')) { return $t }
            return $null
        } -Seconds 25
        return "Loopback feed (test-loopback-updater build) returned status=1 v9.9.9.0; tray item '$updLabel' enabled and click opened Updates page ($cmdLine) with UIA content verified"
    }

    # 3. UI-56: Without WebView2 Runtime, Updates page renders fallback message and install-runtime button
    Invoke-Check 'UI-56' {
        $uiHwnd = Wait-Cond 'visible Lively.UI on Updates page' { Get-VisibleUiHwnd } -Seconds 10
        $null = [Part2D2Win32]::SetForegroundWindow($uiHwnd)
        Start-Sleep -Milliseconds 800

        $webChildren = [Part2D2Win32]::FindChildWindows($uiHwnd, 'Chrome_WidgetWin_0')
        if ($webChildren.Length -gt 0) {
            throw "Expected no WebView2 Chrome_WidgetWin_0 child without WebView2 Runtime, found $($webChildren.Length)"
        }
        $uiaNodes = Wait-Cond 'WebView2 fallback message and install button in UIA tree' {
            $nodes = Get-LivelyUiaNodes -Hwnd $uiHwnd
            $joined = ($nodes | ForEach-Object { $_.Name }) -join ' | '
            if ($joined -match 'WebView2' -and $joined -match 'Download|Install') { return $nodes }
            return $null
        } -Seconds 15
        $msgNode = $uiaNodes | Where-Object { $_.Name -match 'WebView2' } | Select-Object -First 1
        $btnNode = $uiaNodes | Where-Object { $_.Name -match 'Download|Install' -and $_.ControlType -match 'Button' } | Select-Object -First 1
        if (-not $btnNode) {
            $btnNode = $uiaNodes | Where-Object { $_.Name -match 'Download|Install' } | Select-Object -First 1
        }
        if (-not $msgNode -or -not $btnNode) {
            throw "Missing WebView2 fallback text or install button in UIA tree"
        }
        return "No WebView2 Chrome_WidgetWin_0 child; UIA verified fallback message ('$($msgNode.Name)') and install button ('$($btnNode.Name)')"
    }

    # 4. LIB-14: Elevated core + UI shows drag-and-drop warning on Add Wallpaper and Browse opens classic Win32 dialog
    Invoke-Check 'LIB-14' {
        $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
        if (-not $isAdmin) { throw 'Guest process is not running elevated as Administrator' }

        $null = [Part2D2Win32]::SetProcessDPIAware()
        $uiHwnd = Wait-Cond 'visible Lively.UI' { Get-VisibleUiHwnd } -Seconds 10
        $null = [Part2D2Win32]::SetForegroundWindow($uiHwnd)
        Start-Sleep -Milliseconds 400

        # Navigate to Library -> Add wallpaper using UIA InvokePattern (with DPI-aware ClickAt fallback)
        $libBtn = Wait-Cond 'Library nav button in UIA tree' {
            Get-LivelyUiaNodes -Hwnd $uiHwnd | Where-Object { $_.Name -eq 'Library' -and $_.ControlType -match 'Button' -and $_.Rect.Width -gt 0 } | Select-Object -First 1
        } -Seconds 10
        $invokedLib = $false
        try {
            $lpat = $libBtn.Element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
            if ($lpat) { $lpat.Invoke(); $invokedLib = $true }
        } catch {}
        if (-not $invokedLib) {
            [Part2D2Win32]::ClickAt([int]($libBtn.Rect.Left + $libBtn.Rect.Width / 2), [int]($libBtn.Rect.Top + $libBtn.Rect.Height / 2))
        }
        Start-Sleep -Milliseconds 600

        $addBtn = Wait-Cond 'Add wallpaper button in UIA tree' {
            Get-LivelyUiaNodes -Hwnd $uiHwnd | Where-Object { $_.Name -match 'Add wallpaper' -and $_.ControlType -match 'Button' -and $_.Rect.Width -gt 0 } | Select-Object -First 1
        } -Seconds 10
        $invokedAdd = $false
        try {
            $pat = $addBtn.Element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
            if ($pat) { $pat.Invoke(); $invokedAdd = $true }
        } catch {}
        if (-not $invokedAdd) {
            [Part2D2Win32]::ClickAt([int]($addBtn.Rect.Left + $addBtn.Rect.Width / 2), [int]($addBtn.Rect.Top + $addBtn.Rect.Height / 2))
        }
        Start-Sleep -Milliseconds 800

        # Verify actual elevation warning text and Browse button via UIA
        $addNodes = $null
        try {
            $addNodes = Wait-Cond 'admin drag-and-drop warning text and Browse button in UIA tree' {
                $nodes = Get-LivelyUiaNodes -Hwnd $uiHwnd
                $warn = $nodes | Where-Object { $_.Name -match 'administrator|elevated|drag' } | Select-Object -First 1
                $browse = $nodes | Where-Object { $_.Name -match '\bBrowse\b|^Open$' -and $_.ControlType -match 'Button' -and $_.Rect.Width -gt 0 } | Select-Object -First 1
                if ($warn -and $browse) { return [pscustomobject]@{ Warn = $warn; Browse = $browse } }
                return $null
            } -Seconds 12
        } catch {
            $dump = (Get-LivelyUiaNodes -Hwnd $uiHwnd | Where-Object { -not [string]::IsNullOrWhiteSpace($_.Name) } | ForEach-Object { "$($_.ControlType):$($_.Name)" }) -join ' || '
            throw "$($_.Exception.Message) [UIA=$dump]"
        }

        $uiProc = Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Select-Object -First 1
        $invokedBrowse = $false
        try {
            $bpat = $addNodes.Browse.Element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
            if ($bpat) { $bpat.Invoke(); $invokedBrowse = $true }
        } catch {}
        if (-not $invokedBrowse) {
            $br = $addNodes.Browse.Rect
            [Part2D2Win32]::ClickAt([int]($br.Left + $br.Width / 2), [int]($br.Top + $br.Height / 2))
        }
        $dlg = Wait-Cond 'classic Win32 #32770 Open File dialog' {
            [Part2D2Win32]::FindWindows([uint32]$uiProc.Id, '#32770') | Where-Object { [Part2D2Win32]::IsWindowVisible($_) } | Select-Object -First 1
        } -Seconds 8
        $dlgTitle = [Part2D2Win32]::WindowTitle($dlg)
        $null = [Part2D2Win32]::PostMessage($dlg, [Part2D2Win32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 400
        return "UIA verified elevation warning ('$($addNodes.Warn.Name)') and Browse button ('$($addNodes.Browse.Name)') opened classic Win32 #32770 dialog ('$dlgTitle')"
    }

    # Phase 2: Restart core WITH WebView2 Runtime for PIC-03 and LIB-29
    # Disable RemoteDesktopPause so animated wallpapers keep rendering inside Windows Sandbox's RDP session.
    Stop-AllLively
    Remove-Item Env:LIVELY_UPDATE_LOOPBACK_URL -ErrorAction SilentlyContinue
    if ($WebView2Path -and (Test-Path $WebView2Path)) {
        $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $WebView2Path
    }
    $settingsPath = Join-Path $dataDir 'Settings.json'
    if (Test-Path -LiteralPath $settingsPath -PathType Leaf) {
        $sObj = Get-Content -LiteralPath $settingsPath -Raw | ConvertFrom-Json
        $sObj | Add-Member -NotePropertyName 'RemoteDesktopPause' -NotePropertyValue 1 -Force
        ($sObj | ConvertTo-Json -Depth 10) | Set-Content -LiteralPath $settingsPath -Encoding UTF8
    }
    $script:coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
    $null = Wait-Cond 'core IPC ready (Phase 2)' { Test-CoreReady } -Seconds 45
    Start-Sleep -Milliseconds 800
    Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400

    # 5. PIC-03: Opening preview of an already-running animated wallpaper draws live moving DWM thumbnail without spawning second player
    Invoke-Check 'PIC-03' {
        $webDir = Join-Path $workRoot 'pic03-web'
        $null = New-Item -ItemType Directory -Path $webDir -Force
        @'
<!doctype html>
<html>
<body style="margin:0;overflow:hidden;background:#0b132b">
<canvas id="c" style="width:100vw;height:100vh;display:block"></canvas>
<script>
const c = document.getElementById('c');
const ctx = c.getContext('2d');
let t = 0;
function draw() {
  if (c.width !== innerWidth || c.height !== innerHeight) { c.width = innerWidth; c.height = innerHeight; }
  ctx.fillStyle = (Math.floor(t / 12) % 2 === 0) ? '#0b132b' : '#1c2541';
  ctx.fillRect(0, 0, c.width, c.height);
  const x = ((t * 14) % Math.max(1, c.width - 120));
  ctx.fillStyle = '#ffbe0b';
  ctx.fillRect(x, 40, 120, Math.max(80, c.height - 80));
  t++;
  requestAnimationFrame(draw);
}
draw();
</script>
</body>
</html>
'@ | Set-Content -LiteralPath (Join-Path $webDir 'index.html') -Encoding UTF8
        '{"AppVersion":"2.0.0.0","Title":"PIC03 Animated Web","Type":2,"FileName":"index.html","IsAbsolutePath":false}' | Set-Content -LiteralPath (Join-Path $webDir 'LivelyInfo.json') -Encoding UTF8

        $null = Invoke-Rpc -RpcArgs @('set-wallpaper', $webDir)
        $null = Wait-Cond 'Lively.Player.Web running' { @(Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue).Count -ge 1 } -Seconds 20
        Start-Sleep -Seconds 2
        $beforePlayers = @(Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue).Count
        $beforeThumbLog = Count-Matches (Get-CoreLogText) 'preview attached via DWM thumbnail without spawning second player'

        $null = Invoke-Rpc -RpcArgs @('preview', $webDir)
        $null = Wait-Cond 'DWM thumbnail preview log entry' {
            (Count-Matches (Get-CoreLogText) 'preview attached via DWM thumbnail without spawning second player') -gt $beforeThumbLog
        } -Seconds 15
        $previewHwnd = Wait-Cond 'visible preview viewer window' {
            [Part2D2Win32]::FindWindows([uint32]$script:coreProc.Id, $null) |
                Where-Object { [Part2D2Win32]::IsWindowVisible($_) -and ([Part2D2Win32]::ClassName($_) -ne 'LivelyRust.Shell.Window') } |
                Select-Object -First 1
        } -Seconds 10
        $null = [Part2D2Win32]::SetForegroundWindow($previewHwnd)
        Start-Sleep -Milliseconds 500
        $capA = Capture-ClientBitmap -Hwnd $previewHwnd
        Start-Sleep -Milliseconds 700
        $capB = Capture-ClientBitmap -Hwnd $previewHwnd
        try {
            $movingPx = 0
            $w = [Math]::Min($capA.Width, $capB.Width)
            $h = [Math]::Min($capA.Height, $capB.Height)
            for ($y = 10; $y -lt ($h - 10); $y += 8) {
                for ($x = 10; $x -lt ($w - 10); $x += 8) {
                    $c1 = $capA.Bitmap.GetPixel($x, $y)
                    $c2 = $capB.Bitmap.GetPixel($x, $y)
                    if ([Math]::Abs([int]$c1.R - [int]$c2.R) + [Math]::Abs([int]$c1.G - [int]$c2.G) + [Math]::Abs([int]$c1.B - [int]$c2.B) -gt 24) {
                        $movingPx++
                    }
                }
            }
            $capA.Bitmap.Save((Join-Path $OutputDirectory 'pic03_frame_a.png'))
            $capB.Bitmap.Save((Join-Path $OutputDirectory 'pic03_frame_b.png'))
            if ($movingPx -lt 10) {
                throw "Preview window did not show moving DWM thumbnail pixels (movingPx=$movingPx)"
            }
        } finally {
            $capA.Bitmap.Dispose()
            $capB.Bitmap.Dispose()
        }
        $afterPlayers = @(Get-Process -Name 'Lively.Player.Web' -ErrorAction SilentlyContinue).Count
        if ($afterPlayers -ne $beforePlayers) {
            throw "Expected no second player process (before=$beforePlayers, after=$afterPlayers)"
        }
        $null = [Part2D2Win32]::PostMessage($previewHwnd, [Part2D2Win32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 400
        $null = Invoke-Rpc -RpcArgs @('close-all')
        return "Live DWM thumbnail registered for running wallpaper with moving preview pixels ($movingPx changed samples) and player count unchanged ($beforePlayers -> $afterPlayers)"
    }

    # 6. LIB-29: Real video import preview marks both tray icon and UI busy while active, and clears both after close
    Invoke-Check 'LIB-29' {
        $null = & $cliExe app --showApp true 2>&1
        $uiHwnd = Wait-Cond 'visible Lively.UI for LIB-29' { Get-VisibleUiHwnd } -Seconds 15
        Start-Sleep -Milliseconds 800

        $srcFile = Join-Path $toolsDir 'sample_lib29.mp4'
        if (-not (Test-Path -LiteralPath $srcFile -PathType Leaf)) {
            $libRoot = Join-Path $dataDir 'Library'
            $sampleMedia = Get-ChildItem -Path $libRoot -Include '*.mp4','*.webm','*.mkv' -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
            if (-not $sampleMedia) { throw "Missing real video fixture for LIB-29 at $srcFile" }
            $srcFile = $sampleMedia.FullName
        }

        $beforeBusyTrue  = Count-Matches (Get-CoreLogText) 'tray busy state changed.*busy=true'
        $beforeBusyFalse = Count-Matches (Get-CoreLogText) 'tray busy state changed.*busy=false'
        $capIdle = Capture-ClientBitmap -Hwnd $uiHwnd
        $rpcOutFile = Join-Path $OutputDirectory 'lib29_create_stdout.txt'
        $rpcErrFile = Join-Path $OutputDirectory 'lib29_create_stderr.txt'

        $createProc = Start-Process -FilePath $rpcExe -ArgumentList @('create-wallpaper', "`"$srcFile`"", '7') -PassThru -WindowStyle Hidden -RedirectStandardOutput $rpcOutFile -RedirectStandardError $rpcErrFile
        $null = $createProc.Handle
        try {
            $null = Wait-Cond 'tray busy=true in core log' {
                (Count-Matches (Get-CoreLogText) 'tray busy state changed.*busy=true') -gt $beforeBusyTrue
            } -Seconds 20
            $videoProc = Wait-Cond 'real video preview player (mpv or Lively.Player.Media) running' {
                Get-Process -Name 'mpv','Lively.Player.Media' -ErrorAction SilentlyContinue | Select-Object -First 1
            } -Seconds 20

            # Verify visible UI busy/preview state via both UIA (Cancel/Save/Title preview dialog) and bitmap diff
            $busyUia = Wait-Cond 'visible UI import preview / busy controls in UIA tree' {
                $t = (Get-LivelyUiaTexts -Hwnd $uiHwnd) -join ' | '
                if ($t -match 'Cancel' -and ($t -match 'Save|OK|Title|Please wait')) { return $t }
                return $null
            } -Seconds 15

            $capBusy = Capture-ClientBitmap -Hwnd $uiHwnd
            $diffPx = 0
            $w = [Math]::Min($capIdle.Width, $capBusy.Width)
            $h = [Math]::Min($capIdle.Height, $capBusy.Height)
            for ($y = 40; $y -lt $h; $y += 10) {
                for ($x = 40; $x -lt $w; $x += 10) {
                    $c1 = $capIdle.Bitmap.GetPixel($x, $y)
                    $c2 = $capBusy.Bitmap.GetPixel($x, $y)
                    if ([Math]::Abs([int]$c1.R - [int]$c2.R) + [Math]::Abs([int]$c1.G - [int]$c2.G) + [Math]::Abs([int]$c1.B - [int]$c2.B) -gt 20) {
                        $diffPx++
                    }
                }
            }
            $capBusy.Bitmap.Save((Join-Path $OutputDirectory 'lib29_preview_busy.png'))
            $capBusy.Bitmap.Dispose()
            if ($diffPx -lt 15) {
                throw "UI did not visibly transition to busy/preview state (diffPx=$diffPx)"
            }

            # Close preview by invoking Cancel button via UIA InvokePattern (or ClickAt / Escape fallback)
            $cancelNode = Get-LivelyUiaNodes -Hwnd $uiHwnd | Where-Object { $_.Name -match '^Cancel' -and $_.ControlType -match 'Button' -and $_.Rect.Width -gt 0 } | Select-Object -First 1
            $null = [Part2D2Win32]::SetForegroundWindow($uiHwnd)
            Start-Sleep -Milliseconds 300
            $invokedCancel = $false
            if ($cancelNode) {
                try {
                    $cpat = $cancelNode.Element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
                    if ($cpat) { $cpat.Invoke(); $invokedCancel = $true }
                } catch {}
                if (-not $invokedCancel) {
                    [Part2D2Win32]::ClickAt([int]($cancelNode.Rect.Left + $cancelNode.Rect.Width / 2), [int]($cancelNode.Rect.Top + $cancelNode.Rect.Height / 2))
                }
            } else {
                [Part2D2Win32]::PressKey(0x1B)
            }

            $null = Wait-Cond 'tray busy=false in core log after preview close' {
                (Count-Matches (Get-CoreLogText) 'tray busy state changed.*busy=false') -gt $beforeBusyFalse
            } -Seconds 20
            $null = Wait-Cond 'create-wallpaper RPC process exited' { $createProc.HasExited } -Seconds 15
            $createProc.WaitForExit()
            $null = Wait-Cond 'UI preview/busy dialog cleared in UIA tree' {
                $t = (Get-LivelyUiaTexts -Hwnd $uiHwnd) -join ' | '
                if ($t -notmatch 'Please wait' -and $t -match 'Library') { return $true }
                return $false
            } -Seconds 10
            $rpcStdout = if (Test-Path $rpcOutFile) { [System.IO.File]::ReadAllText($rpcOutFile).Trim() } else { '' }
            $rpcStderr = if (Test-Path $rpcErrFile) { [System.IO.File]::ReadAllText($rpcErrFile).Trim() } else { '' }
            if ($createProc.ExitCode -ne 0 -and $rpcStderr -notmatch 'cancel') {
                throw "create-wallpaper failed unexpectedly (exit=$($createProc.ExitCode)): stdout='$rpcStdout' stderr='$rpcStderr'"
            }
            return "Real video import ($srcFile) launched $($videoProc.ProcessName), toggled tray busy=true -> busy=false and UI busy/preview state ($diffPx changed samples, UIA preview dialog verified & cleared), create-wallpaper exit=$($createProc.ExitCode) ('$rpcStdout')"
        } finally {
            $capIdle.Bitmap.Dispose()
            if (-not $createProc.HasExited) { $createProc.Kill() }
        }
    }
} finally {
    Stop-AllLively
    try {
        $srcLogs = Join-Path $dataDir 'logs'
        if (Test-Path $srcLogs) { Copy-Item -Path $srcLogs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    } catch {}
    try { $updListener.Stop(); $updListener.Close() } catch {}
    try { $updJob.Dispose() } catch {}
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
    Stop-Transcript | Out-Null
}
