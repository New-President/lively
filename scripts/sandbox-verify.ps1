<#
.SYNOPSIS
Guest-side automated parity verifier for Windows Sandbox or a disposable Windows VM.
.DESCRIPTION
Exercises real desktop/WorkerW attachment, Explorer crash recovery, watchdog cleanup, WMF desktop
screenshot capture, desktop icon toggling, elevation logging, standalone screensaver launch,
and optional silent Inno Setup install/uninstall checks.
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

function Invoke-GuestCli {
    param([string[]]$Words)
    $ErrorActionPreference = 'Continue'
    $reply = & $cliExe @Words 2>&1
    if ($LASTEXITCODE -ne 0) { throw "CLI $($Words[0]) failed with exit code ${LASTEXITCODE}: $reply" }
}

function Test-GuestCoreReady {
    $ErrorActionPreference = 'Continue'
    $null = & $cliExe app 2>&1
    return ($LASTEXITCODE -eq 0)
}

function Wait-GuestCondition {
    param([string]$Description, [scriptblock]$Condition, [int]$Seconds = 30)
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        $result = & $Condition
        if ($result) { return $result }
        Start-Sleep -Milliseconds 250
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Description"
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
    public static extern uint RegisterWindowMessage(string name);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wParam,
        IntPtr lParam, uint flags, uint timeout, out IntPtr result);

    public static IntPtr FindWindowByClass(string name) { return FindWindow(name, null); }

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
    $library = 'C:\LivelyGuest\Library'
    $fixtureDir = Join-Path $library 'wallpapers\green-pic'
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

    # 1. Part of SCR2-09: standalone screensaver launch and clean unknown-arg exit.
    Invoke-Check 'SCR2-09 (launch)' {
        if (-not (Test-Path -LiteralPath $scrExe -PathType Leaf)) { throw 'Lively.scr missing from package' }
        $bytes = (Get-Item -LiteralPath $scrExe).Length
        $p = Start-Process -FilePath $scrExe -ArgumentList '/x' -PassThru -Wait -NoNewWindow
        if ($p.ExitCode -ne 0) { throw "Lively.scr /x exited with $($p.ExitCode)" }
        "Lively.scr ran standalone ($bytes bytes, exit 0)"
    }

    # Pre-seed settings so WMF is used for pictures and first-run splash doesn't block automation.
    # With mpv installed, pictures use mpv at startup. Exercise the supported
    # WMF fallback without removing any files from the package.
    $env:LIVELY_MPV = Join-Path $workPkg 'absent-mpv-for-wmf-fixture.exe'
    $null = New-Item -ItemType Directory -Path $dataDir -Force
    Set-Content -LiteralPath (Join-Path $dataDir 'Settings.json') -Encoding utf8 -Value (
        @{ IsFirstRun = $false; Startup = $true; PicturePlayer = 3; VideoPlayer = 0; SysTrayIcon = $true; WallpaperDir = $library } | ConvertTo-Json
    )

    # Check install and uninstall first. Setup provisions the VC runtime needed by
    # the staged core and CLI in a clean guest.
    if ($InstallerPath -and (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
        $shortcutTrial = @{}
        Invoke-Check 'INST-01/09/10/14/16' {
            $profileFiles = @('Settings.json', 'AppRules.json', 'WallpaperLayout.json') |
                ForEach-Object { Join-Path $dataDir $_ } |
                Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
                ForEach-Object { Get-FileHash -LiteralPath $_ }
            if (-not $profileFiles) { throw 'No guest profile files to check for retention' }
            $setupLog = Join-Path $OutputDirectory 'setup.log'
            $instProc = Start-Process -FilePath $InstallerPath -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NOAUTOLAUNCH /NORESTART /TASKS=desktopicon /LOG=`"$setupLog`"" -PassThru -Wait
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
            $productName = Split-Path -Leaf $installDir
            foreach ($folder in 'Programs', 'DesktopDirectory') {
                $shortcut = Join-Path ([Environment]::GetFolderPath($folder)) "$productName.lnk"
                if (-not (Test-Path -LiteralPath $shortcut -PathType Leaf)) { throw "Missing shortcut: $shortcut" }
            }
            $registryPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
            $expected = '"' + (Join-Path $installDir 'Lively.exe') + '"'
            if ((Get-Item -LiteralPath $registryPath).GetValue($runName) -cne $expected) {
                throw 'Install did not register the quoted executable path'
            }
            $manifest = Get-Content -LiteralPath (Join-Path $installDir 'package.json') -Raw | ConvertFrom-Json
            foreach ($file in $manifest.files) {
                $installed = Join-Path $installDir $file.path
                if ((Get-FileHash -LiteralPath $installed).Hash -ne $file.sha256) { throw "Installed file differs: $($file.path)" }
            }

            $unins = Join-Path $installDir 'unins000.exe'
            if (-not (Test-Path -LiteralPath $unins -PathType Leaf)) { throw "Uninstaller missing: $unins" }
            $uninstallLog = Join-Path $OutputDirectory 'uninstall.log'
            $uninsProc = Start-Process -FilePath $unins -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=`"$uninstallLog`"" -PassThru -Wait
            if ($uninsProc.ExitCode -ne 0) { throw "Silent uninstall exited with $($uninsProc.ExitCode)" }
            if (Test-Path -LiteralPath (Join-Path $installDir 'Lively.exe')) { throw 'Uninstall left the executable' }
            $runKey = Get-Item -LiteralPath $registryPath -ErrorAction SilentlyContinue
            if ($null -ne $runKey -and $runKey.GetValue($runName)) { throw 'Uninstall left the Run value' }
            foreach ($file in $profileFiles) {
                if ((Get-FileHash -LiteralPath $file.Path).Hash -ne $file.Hash) { throw "Profile file changed: $($file.Path)" }
            }
            $shortcutTrial.ProductName = $productName
            $shortcutTrial.Uninstaller = $unins
            "Silent install and uninstall passed. $($manifest.files.Count) payload hashes, shortcuts, startup registration and profile retention checked."
        }
        Invoke-Check 'INST-08' {
            if ($shortcutTrial.Count -eq 0) { throw 'Install with the desktop icon task did not complete' }
            $productName = $shortcutTrial.ProductName
            $menuShortcut = Join-Path ([Environment]::GetFolderPath('Programs')) "$productName.lnk"
            $desktopShortcut = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) "$productName.lnk"
            foreach ($shortcut in $menuShortcut, $desktopShortcut) {
                if (Test-Path -LiteralPath $shortcut) { throw "Previous uninstall left $shortcut" }
            }
            $setupLog = Join-Path $OutputDirectory 'setup-no-desktop-icon.log'
            $instProc = Start-Process -FilePath $InstallerPath -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NOAUTOLAUNCH /NORESTART /TASKS=!desktopicon /LOG=`"$setupLog`"" -PassThru -Wait
            if ($instProc.ExitCode -ne 0) { throw "Install without desktop icon exited with $($instProc.ExitCode)" }
            try {
                if (-not (Test-Path -LiteralPath $menuShortcut -PathType Leaf)) { throw 'Install skipped the Start menu shortcut' }
                if (Test-Path -LiteralPath $desktopShortcut) { throw 'Install created an unwanted desktop shortcut' }
            } finally {
                $uninsProc = Start-Process -FilePath $shortcutTrial.Uninstaller -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru -Wait
                if ($uninsProc.ExitCode -ne 0) { throw "Uninstall exited with $($uninsProc.ExitCode)" }
            }
            'Start menu shortcut present with both task choices; desktop shortcut present only when requested.'
        }
    } else {
        Add-Result -Row 'INST-01..16' -Status 'SKIP' -Detail 'No -InstallerPath supplied'
    }

    if (-not (Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\vcruntime140.dll') -PathType Leaf)) {
        throw 'Guest lacks the Visual C++ x64 runtime. Supply the installer or provision the runtime in the guest.'
    }
    # Launch real core (attached to real Sandbox desktop).
    $coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
    $null = Wait-GuestCondition 'core IPC readiness' {
        if ($coreProc.HasExited) { throw "Core exited prematurely with code $($coreProc.ExitCode)" }
        Test-GuestCoreReady
    }

    # 2. START-21 / SET-04: startup Run registry value.
    Invoke-Check 'START-21/SET-04' {
        $val = (Get-Item -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').GetValue($runName)
        $expected = '"' + $coreExe + '"'
        if ($val -cne $expected) { throw "Expected HKCU Run\$runName to contain $expected, got: $val" }
        "HKCU Run\$runName = $val"
    }

    # 3. RUN-07: elevated launch warning in core log (Sandbox runs elevated).
    Invoke-Check 'RUN-07' {
        $logDir = Join-Path $dataDir 'logs'
        $started = $coreProc.StartTime.AddSeconds(-1)
        $logText = (Get-ChildItem -Path $logDir -Filter '*.txt' -ErrorAction SilentlyContinue |
            Where-Object { $_.LastWriteTime -ge $started } |
            ForEach-Object { Get-Content $_.FullName -Raw }) -join "`n"
        if ($logText -notmatch 'Process is running elevated') { throw 'No elevation warning for this guest core launch' }
        'Core logged elevation warning'
    }

    # 4. DESK-01/02/04/05 + WMF-03: apply WMF picture wallpaper and verify parenting under Progman/WorkerW.
    Invoke-Check 'DESK-01/02/04/05/WMF-03' {
        Invoke-GuestCli @('setwp', '--file', $fixtureDir)
        $attached = Wait-GuestCondition 'media-player window under Progman or WorkerW' {
            Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue |
                Where-Object { [SandboxWin32]::HasChildOwnedByPid([uint32]$_.Id) } | Select-Object -First 1
        }
        "Attached player PID=$($attached.Id) beneath desktop layer"
    }

    # 5. WMF-04: real desktop screenshot capture via CLI.
    Invoke-Check 'WMF-04' {
        # The player's timed RPC writes into the guest, then the harness copies the evidence.
        $shot = Join-Path (Split-Path -Parent $workPkg) 'wmf-desktop-shot.jpg'
        Invoke-GuestCli @('screenshot', '--file', $shot)
        if (-not (Test-Path -LiteralPath $shot -PathType Leaf)) { throw "Screenshot file not created: $shot" }
        $img = [Drawing.Bitmap]::FromFile($shot)
        try {
            $px = $img.GetPixel([int]($img.Width / 2), [int]($img.Height / 2))
            if ($px.G -lt 150 -or $px.R -gt 80) { throw "Unexpected center pixel RGB=($($px.R),$($px.G),$($px.B))" }
            Copy-Item -LiteralPath $shot -Destination $OutputDirectory
            "Captured $($img.Width)x$($img.Height) center RGB=($($px.R),$($px.G),$($px.B))"
        } finally {
            $img.Dispose()
        }
    }

    # 6. CLI-09: toggle Windows desktop icons off and back on.
    Invoke-Check 'CLI-09' {
        $lv = [SandboxWin32]::FindDesktopListView()
        if ($lv -eq [IntPtr]::Zero) { throw 'SysListView32 not found' }
        Invoke-GuestCli @('app', '--showIcons', 'false')
        $hidden = -not [SandboxWin32]::IsWindowVisible($lv)
        Invoke-GuestCli @('app', '--showIcons', 'true')
        $shown = [SandboxWin32]::IsWindowVisible($lv)
        if (-not $hidden -or -not $shown) { throw "Icon toggle failed: hidden=$hidden shown=$shown" }
        'Desktop icons hid and restored cleanly'
    }

    Invoke-Check 'DESK-12' {
        $player = Get-Process -Name 'Lively.Player.Media' -ErrorAction Stop |
            Where-Object { [SandboxWin32]::HasChildOwnedByPid([uint32]$_.Id) } | Select-Object -First 1
        if (-not $player) { throw 'The fixture is not attached' }
        $shell = [SandboxWin32]::FindWindowByClass('Shell_TrayWnd')
        [uint32]$shellPid = 0
        $null = [SandboxWin32]::GetWindowThreadProcessId($shell, [ref]$shellPid)
        $window = [SandboxWin32]::FindWindowByClass('LivelyRust.Core.MessageWindow')
        [uint32]$owner = 0
        $null = [SandboxWin32]::GetWindowThreadProcessId($window, [ref]$owner)
        if (-not $shellPid -or $owner -ne $coreProc.Id) { throw 'Shell or staged core window missing' }
        $message = [SandboxWin32]::RegisterWindowMessage('TaskbarCreated')
        $reply = [IntPtr]::Zero
        if (-not $message -or [SandboxWin32]::SendMessageTimeout($window, $message, [IntPtr]::Zero, [IntPtr]::Zero, 2, 5000, [ref]$reply) -eq [IntPtr]::Zero) {
            throw 'The staged core window did not acknowledge TaskbarCreated'
        }
        if (-not (Test-GuestCoreReady)) { throw 'The staged core did not answer after TaskbarCreated' }
        [uint32]$currentShellPid = 0
        $null = [SandboxWin32]::GetWindowThreadProcessId([SandboxWin32]::FindWindowByClass('Shell_TrayWnd'), [ref]$currentShellPid)
        if ($currentShellPid -ne $shellPid) { throw 'Explorer restarted during the same-shell test' }
        if ($player.HasExited -or -not [SandboxWin32]::HasChildOwnedByPid([uint32]$player.Id)) {
            throw 'TaskbarCreated restarted the player with the same Explorer PID'
        }
        "Explorer PID=$shellPid and player PID=$($player.Id) survived TaskbarCreated"
    }

    # 7. DESK-11: Explorer restart recovery.
    Invoke-Check 'DESK-11' {
        if (-not (Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue)) {
            throw 'The fixture was not playing before restarting Explorer'
        }
        $explorer = @(Get-Process -Name 'explorer')
        $oldIds = $explorer.Id
        $explorer | Stop-Process -Force
        if (-not (Get-Process -Name 'explorer' -ErrorAction SilentlyContinue)) {
            Start-Process 'explorer.exe'
        }
        $newExplorer = Wait-GuestCondition 'restarted Explorer' {
            Get-Process -Name 'explorer' -ErrorAction SilentlyContinue |
                Where-Object { $_.Id -notin $oldIds } | Select-Object -First 1
        }
        $media = Wait-GuestCondition 'reattached media player after Explorer restart' {
            Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue |
                Where-Object { [SandboxWin32]::HasChildOwnedByPid([uint32]$_.Id) } | Select-Object -First 1
        }
        "Explorer PID=$($newExplorer.Id), attached player PID=$($media.Id)"
    }

    # 8. WDOG-06: kill core abruptly and verify watchdog cleans up the player.
    Invoke-Check 'WDOG-06' {
        if (-not (Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue)) {
            # The preceding Explorer check can leave the desktop layer unavailable.
            # Start a new core so watchdog cleanup has an independent fixture.
            Invoke-GuestCli @('app', '--shutdown', 'true')
            if (-not $coreProc.WaitForExit(10000)) { throw 'Core did not exit before the watchdog fixture' }
            $script:coreProc = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
            $null = Wait-GuestCondition 'watchdog fixture core readiness' { Test-GuestCoreReady }
            Invoke-GuestCli @('setwp', '--file', $fixtureDir)
        }
        $null = Wait-GuestCondition 'a running media player and watchdog before killing the core' {
            (Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue) -and
                (Get-Process -Name 'Lively.Watchdog' -ErrorAction SilentlyContinue)
        }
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
        if (-not $coreProc.HasExited) {
            Invoke-GuestCli @('app', '--shutdown', 'true')
            if (-not $coreProc.WaitForExit(10000)) { throw 'Original guest core did not exit' }
        }
        $core2 = Start-Process -FilePath $coreExe -WorkingDirectory $workPkg -PassThru
        $null = Wait-GuestCondition 'restarted core IPC readiness' {
            if ($core2.HasExited) { throw "Restarted core exited with code $($core2.ExitCode)" }
            Test-GuestCoreReady
        }
        Invoke-GuestCli @('setwp', '--file', $fixtureDir)
        $null = Wait-GuestCondition 'media player before orderly shutdown' {
            Get-Process -Name 'Lively.Player.Media' -ErrorAction SilentlyContinue
        }
        Invoke-GuestCli @('app', '--shutdown', 'true')
        if (-not $core2.WaitForExit(10000)) {
            Stop-Process -Id $core2.Id -Force -ErrorAction SilentlyContinue
            throw 'Core did not exit within 10s after app --shutdown true'
        }
        if ($core2.ExitCode -ne 0) { throw "Core exited with code $($core2.ExitCode)" }
        $null = Wait-GuestCondition 'media player and watchdog exit after orderly shutdown' {
            -not (Get-Process -Name 'Lively.Player.Media','Lively.Watchdog' -ErrorAction SilentlyContinue)
        } -Seconds 10
        "Orderly shutdown exit code=$($core2.ExitCode)"
    }

} catch {
    Add-Result -Row 'FATAL' -Status 'FAIL' -Detail $_.Exception.Message
} finally {
    $guestProfile = Get-Variable -Name dataDir -ValueOnly -ErrorAction SilentlyContinue
    if ($guestProfile) {
        Get-ChildItem -LiteralPath (Join-Path $guestProfile 'logs') -Filter '*.txt' -File -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 4 |
            ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $OutputDirectory "core-$($_.Name)") -ErrorAction SilentlyContinue }
    }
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
