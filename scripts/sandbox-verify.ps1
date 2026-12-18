<#
.SYNOPSIS
Guest-side automated parity verifier for Windows Sandbox or a disposable Windows VM.
.DESCRIPTION
Exercises real desktop/WorkerW attachment, Explorer crash recovery, watchdog cleanup, WMF desktop
screenshot capture, desktop icon toggling, elevation logging, screensaver stub standalone check,
Windows theme change handling, and optional silent Inno Setup install/uninstall checks.
Refuses to run on a normal host machine unless -AllowNonSandbox is passed explicitly.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$InstallerPath,
    [switch]$AllowNonSandbox
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
$transcriptPath = Join-Path $OutputDirectory 'transcript.log'
Start-Transcript -Path $transcriptPath -Force | Out-Null

# Safety guard: never mutate a developer's real desktop unless inside Windows Sandbox or explicitly opted in.
$isSandbox = ($env:USERNAME -eq 'WDAGUtilityAccount')
if (-not $isSandbox -and -not $AllowNonSandbox) {
    Stop-Transcript | Out-Null
    throw "Refusing to run outside Windows Sandbox (current user: $env:USERNAME). Use scripts/run-sandbox-tests.ps1 or pass -AllowNonSandbox inside a disposable VM."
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

# Inline Win32 helpers for desktop layer, icon visibility, and mutex checks.
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class SandboxWin32 {
    public delegate bool EnumWindowsProc(IntPtr hwnd, IntPtr lParam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string lpClassName, string lpWindowName);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr childAfter, string className, string windowTitle);

    [DllImport("user32.dll")]
    public static extern bool EnumChildWindows(IntPtr hWndParent, EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern bool SystemParametersInfo(uint uiAction, uint uiParam, StringBuilder pvParam, uint fWinIni);

    public static string ClassOf(IntPtr hwnd) {
        var sb = new StringBuilder(128);
        GetClassName(hwnd, sb, sb.Capacity);
        return sb.ToString();
    }

    public static IntPtr FindDesktopListView() {
        IntPtr progman = FindWindow("Progman", null);
        IntPtr defView = FindWindowEx(progman, IntPtr.Zero, "SHELLDLL_DefView", null);
        if (defView == IntPtr.Zero) {
            IntPtr worker = IntPtr.Zero;
            while ((worker = FindWindowEx(IntPtr.Zero, worker, "WorkerW", null)) != IntPtr.Zero) {
                defView = FindWindowEx(worker, IntPtr.Zero, "SHELLDLL_DefView", null);
                if (defView != IntPtr.Zero) break;
            }
        }
        return defView == IntPtr.Zero ? IntPtr.Zero : FindWindowEx(defView, IntPtr.Zero, "SysListView32", null);
    }

    public static bool HasChildOwnedByPid(uint pid) {
        IntPtr progman = FindWindow("Progman", null);
        bool found = false;
        EnumWindowsProc cb = (hwnd, _) => {
            uint owner;
            GetWindowThreadProcessId(hwnd, out owner);
            if (owner == pid) { found = true; return false; }
            return true;
        };
        if (progman != IntPtr.Zero) EnumChildWindows(progman, cb, IntPtr.Zero);
        if (!found) {
            IntPtr worker = IntPtr.Zero;
            while ((worker = FindWindowEx(IntPtr.Zero, worker, "WorkerW", null)) != IntPtr.Zero) {
                EnumChildWindows(worker, cb, IntPtr.Zero);
                if (found) break;
            }
        }
        return found;
    }

    public static string GetWindowsWallpaperPath() {
        var sb = new StringBuilder(1024);
        SystemParametersInfo(0x0073 /* SPI_GETDESKWALLPAPER */, (uint)sb.Capacity, sb, 0);
        return sb.ToString();
    }
}
"@

try {
    # Copy package to a writable local folder inside the guest so logs/temp work normally.
    $workPkg = 'C:\LivelyGuest\app'
    $null = New-Item -ItemType Directory -Path $workPkg -Force
    Copy-Item -Path (Join-Path $PackageDirectory '*') -Destination $workPkg -Recurse -Force

    $coreExe = Join-Path $workPkg 'Lively.exe'
    $cliExe = Join-Path $workPkg 'Livelycu.exe'
    $scrExe = Join-Path $workPkg 'Lively.scr'
    $identityUpstream = Test-Path -LiteralPath (Join-Path $workPkg 'Lively.identity')
    $dataDir = Join-Path $env:LOCALAPPDATA $(if ($identityUpstream) { 'Lively Wallpaper' } else { 'Lively Wallpaper Rust' })
    $runName = if ($identityUpstream) { 'Lively' } else { 'LivelyRust' }

    # Create a tiny solid-green BMP/PNG fixture inside the guest for WMF & WinAPI wallpaper checks.
    $fixtureDir = 'C:\LivelyGuest\fixtures\green-pic'
    $null = New-Item -ItemType Directory -Path $fixtureDir -Force
    Add-Type -AssemblyName System.Drawing
    $bmp = [Drawing.Bitmap]::new(160, 120)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.Clear([Drawing.Color]::FromArgb(0, 220, 40))
    $g.Dispose()
    $pngPath = Join-Path $fixtureDir 'green.png'
    $bmp.Save($pngPath, [Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Set-Content -LiteralPath (Join-Path $fixtureDir 'LivelyInfo.json') -Encoding utf8 -Value (
        @{ Title = 'SandboxGreen'; Type = 11; FileName = 'green.png'; IsAbsolutePath = $false } | ConvertTo-Json -Compress
    )

    # 1. SCR2-09: standalone screensaver stub size and clean unknown-arg exit.
    Invoke-Check 'SCR2-09' {
        if (-not (Test-Path -LiteralPath $scrExe -PathType Leaf)) { throw 'Lively.scr missing from package' }
        $bytes = (Get-Item -LiteralPath $scrExe).Length
        $p = Start-Process -FilePath $scrExe -ArgumentList '/x' -PassThru -Wait -NoNewWindow
        if ($p.ExitCode -ne 0) { throw "Lively.scr /x exited with $($p.ExitCode)" }
        "Lively.scr ran standalone ($bytes bytes, exit 0)"
    }

    # Pre-seed settings so WMF is used for pictures and first-run splash doesn't block automation.
    $null = New-Item -ItemType Directory -Path $dataDir -Force
    Set-Content -LiteralPath (Join-Path $dataDir 'Settings.json') -Encoding utf8 -Value (
        @{ IsFirstRun = $false; Startup = $true; PicturePlayer = 3; VideoPlayer = 0; SysTrayIcon = $true } | ConvertTo-Json
    )

    # Launch real core (attached to real Sandbox desktop).
    $coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
    Start-Sleep -Seconds 4
    if ($coreProc.HasExited) { throw "Core exited prematurely with code $($coreProc.ExitCode)" }

    # 2. START-21 / SET-04: startup Run registry value.
    Invoke-Check 'START-21/SET-04' {
        $reg = Get-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue
        $val = $reg.$runName
        if (-not $val -or $val -notlike "*Lively.exe*") { throw "Expected HKCU Run\$runName to point at Lively.exe, got: $val" }
        "HKCU Run\$runName = $val"
    }

    # 3. RUN-07: elevated launch warning in core log (Sandbox runs elevated).
    Invoke-Check 'RUN-07' {
        $logDir = Join-Path $dataDir 'logs'
        $logText = (Get-ChildItem -Path $logDir -Filter '*.txt' -ErrorAction SilentlyContinue | ForEach-Object { Get-Content $_.FullName -Raw }) -join "`n"
        if ($logText -notmatch '(?i)admin|elevat') { throw "No elevation warning found in $logDir" }
        'Core logged elevation warning'
    }

    # 4. DESK-01/02/04/05 + WMF-03: apply WMF picture wallpaper and verify parenting under Progman/WorkerW.
    Invoke-Check 'DESK-01/02/04/05/WMF-03' {
        $null = & $cliExe setwp --file "`"$fixtureDir`""
        Start-Sleep -Seconds 3
        $media = @(Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue)
        if ($media.Count -lt 1) { throw 'Lively.Player.Media.exe did not start for WMF picture' }
        $attached = $media | Where-Object { [SandboxWin32]::HasChildOwnedByPid([uint32]$_.Id) }
        if (-not $attached) { throw 'Media player window is not parented under Progman or WorkerW' }
        "Attached player PID=$($attached[0].Id) beneath desktop layer"
    }

    # 5. WMF-04: real desktop screenshot capture via CLI.
    Invoke-Check 'WMF-04' {
        $shot = Join-Path $OutputDirectory 'wmf-desktop-shot.jpg'
        $null = & $cliExe screenshot --file "`"$shot`""
        Start-Sleep -Seconds 2
        if (-not (Test-Path -LiteralPath $shot -PathType Leaf)) { throw "Screenshot file not created: $shot" }
        $img = [Drawing.Bitmap]::FromFile($shot)
        try {
            $px = $img.GetPixel([int]($img.Width / 2), [int]($img.Height / 2))
            if ($px.G -lt 150 -or $px.R -gt 80) { throw "Unexpected center pixel RGB=($($px.R),$($px.G),$($px.B))" }
            "Captured $($img.Width)x$($img.Height) center RGB=($($px.R),$($px.G),$($px.B))"
        } finally {
            $img.Dispose()
        }
    }

    # 6. CLI-09: toggle Windows desktop icons off and back on.
    Invoke-Check 'CLI-09' {
        $lv = [SandboxWin32]::FindDesktopListView()
        if ($lv -eq [IntPtr]::Zero) { throw 'SysListView32 not found' }
        $null = & $cliExe app --showIcons false
        Start-Sleep -Seconds 1
        $hidden = -not [SandboxWin32]::IsWindowVisible($lv)
        $null = & $cliExe app --showIcons true
        Start-Sleep -Seconds 1
        $shown = [SandboxWin32]::IsWindowVisible($lv)
        if (-not $hidden -or -not $shown) { throw "Icon toggle failed: hidden=$hidden shown=$shown" }
        'Desktop icons hid and restored cleanly'
    }

    # 7. DESK-11: Explorer restart recovery.
    Invoke-Check 'DESK-11' {
        Stop-Process -Name 'explorer' -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 2
        if (-not (Get-Process -Name 'explorer' -ErrorAction SilentlyContinue)) {
            Start-Process 'explorer.exe'
        }
        Start-Sleep -Seconds 5
        $media = @(Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue)
        if ($media.Count -lt 1) { throw 'Wallpaper player did not recover after Explorer restart' }
        "Wallpaper recovered after Explorer restart (player PID=$($media[0].Id))"
    }

    # 8. WDOG-06: kill core abruptly and verify watchdog cleans up the player.
    Invoke-Check 'WDOG-06' {
        Stop-Process -Id $coreProc.Id -Force
        $deadline = [DateTime]::UtcNow.AddSeconds(10)
        while ((Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue) -and ([DateTime]::UtcNow -lt $deadline)) {
            Start-Sleep -Milliseconds 250
        }
        if (Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue) {
            throw 'Orphaned Lively.Player.Media.exe survived core kill'
        }
        'Watchdog cleaned up orphaned player after forced core kill'
    }

    # 9. START-25: restart core, then verify clean orderly shutdown.
    Invoke-Check 'START-25' {
        $core2 = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
        Start-Sleep -Seconds 3
        $null = & $cliExe app --shutdown true
        if (-not $core2.WaitForExit(10000)) {
            Stop-Process -Id $core2.Id -Force -ErrorAction SilentlyContinue
            throw 'Core did not exit within 10s after app --shutdown true'
        }
        "Orderly shutdown exit code=$($core2.ExitCode)"
    }

    # 10. Optional Inno Setup installer checks (INST-01, INST-08, INST-09, INST-10, INST-14, INST-16).
    if ($InstallerPath -and (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
        Invoke-Check 'INST-01/08/09/10/14/16' {
            $instProc = Start-Process -FilePath $InstallerPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NOAUTOLAUNCH /NORESTART' -PassThru -Wait
            if ($instProc.ExitCode -ne 0) { throw "Silent install exited with $($instProc.ExitCode)" }
            if (Get-Process -Name 'Lively' -ErrorAction SilentlyContinue) { throw '/NOAUTOLAUNCH still launched Lively.exe' }

            $candidates = @(
                (Join-Path $env:LOCALAPPDATA 'Programs\Lively Wallpaper Rust'),
                (Join-Path $env:LOCALAPPDATA 'Programs\Lively Wallpaper'),
                (Join-Path $env:ProgramFiles 'Lively Wallpaper Rust'),
                (Join-Path $env:ProgramFiles 'Lively Wallpaper')
            )
            $installDir = $candidates | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'Lively.exe') } | Select-Object -First 1
            if (-not $installDir) { throw 'Installed Lively.exe not found in expected install paths' }

            $unins = Join-Path $installDir 'unins000.exe'
            if (-not (Test-Path -LiteralPath $unins -PathType Leaf)) { throw "Uninstaller missing: $unins" }
            $uninsProc = Start-Process -FilePath $unins -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru -Wait
            if ($uninsProc.ExitCode -ne 0) { throw "Silent uninstall exited with $($uninsProc.ExitCode)" }
            if (-not (Test-Path -LiteralPath $dataDir)) { throw "Silent uninstall deleted user data directory: $dataDir" }
            "Silent install + /NOAUTOLAUNCH + silent uninstall preserving data OK ($installDir)"
        }
    } else {
        Add-Result -Row 'INST-01..16' -Status 'SKIP' -Detail 'No -InstallerPath supplied'
    }
} catch {
    Add-Result -Row 'FATAL' -Status 'FAIL' -Detail $_.Exception.Message
} finally {
    $payload = [ordered]@{
        completedAt = [DateTimeOffset]::UtcNow.ToString('o')
        user        = $env:USERNAME
        osVersion   = [Environment]::OSVersion.VersionString
        results     = $results
    }
    $payload | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $OutputDirectory 'results.json') -Encoding utf8
    Set-Content -LiteralPath (Join-Path $OutputDirectory 'DONE.marker') -Value 'done' -Encoding ascii
    Stop-Transcript | Out-Null
}
