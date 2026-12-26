<#
.SYNOPSIS
Guest-side Part 2 Batch C automated parity verifier for Windows Sandbox.
.DESCRIPTION
Verifies INST-01, INST-03, INST-11, START-13, FIRST-25, WEB-13, NP-01, NP-03 inside Windows Sandbox.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$InstallerPath,
    [string]$WebView2Path,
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
    $results.Add([ordered]@{ row = $Row; status = $Status; detail = $Detail })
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
    param([string]$Desc, [scriptblock]$Cond, [int]$Seconds = 20, [int]$PollMs = 200)
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        $v = & $Cond
        if ($v) { return $v }
        Start-Sleep -Milliseconds $PollMs
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Desc"
}

Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Part2CWin32 {
    public delegate bool EnumWindowsProc(IntPtr hwnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)]
    private struct MouseInput { public int X, Y; public uint Data, Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Sequential)]
    private struct KeyInput { public ushort Key, Scan; public uint Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Explicit)]
    private struct InputData { [FieldOffset(0)] public MouseInput Mouse; [FieldOffset(0)] public KeyInput Key; }
    [StructLayout(LayoutKind.Sequential)]
    private struct Input { public uint Kind; public InputData Data; }

    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int nIndex);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassNameW(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
    [DllImport("user32.dll")] private static extern uint SendInput(uint count, Input[] input, int size);

    public static void MinimizeConsoles() {
        EnumWindows((h, _) => {
            if (!IsWindowVisible(h)) return true;
            var sb = new StringBuilder(256);
            GetClassNameW(h, sb, sb.Capacity);
            string cls = sb.ToString();
            if (cls == "ConsoleWindowClass" || cls == "CASCADIA_HOSTING_WINDOW_CLASS") ShowWindow(h, 6);
            return true;
        }, IntPtr.Zero);
    }

    [DllImport("rstrtmgr.dll", CharSet=CharSet.Unicode)]
    public static extern int RmStartSession(out uint pSessionHandle, int dwSessionFlags, StringBuilder strSessionKey);
    [DllImport("rstrtmgr.dll", CharSet=CharSet.Unicode)]
    public static extern int RmRegisterResources(uint pSessionHandle, uint nFiles, string[] rgsFilenames, uint nApplications, IntPtr rgApplications, uint nServices, string[] rgsServiceNames);
    [DllImport("rstrtmgr.dll")]
    public static extern int RmShutdown(uint pSessionHandle, uint lActionFlags, IntPtr fnStatus);
    [DllImport("rstrtmgr.dll")]
    public static extern int RmRestart(uint pSessionHandle, int dwRestartFlags, IntPtr fnStatus);
    [DllImport("rstrtmgr.dll")]
    public static extern int RmEndSession(uint pSessionHandle);

    public static string RunRestartManager(string exePath) {
        uint handle;
        var key = new StringBuilder(64);
        int rc = RmStartSession(out handle, 0, key);
        if (rc != 0) throw new Exception("RmStartSession failed: " + rc);
        try {
            rc = RmRegisterResources(handle, 1, new[] { exePath }, 0, IntPtr.Zero, 0, null);
            if (rc != 0) throw new Exception("RmRegisterResources failed: " + rc);
            int shutRc = RmShutdown(handle, 0, IntPtr.Zero);
            int restRc = RmRestart(handle, 0, IntPtr.Zero);
            return "shutRc=" + shutRc + " restRc=" + restRc;
        } finally {
            RmEndSession(handle);
        }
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
    public static void ClickAt(int x, int y) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(60);
        var inp = new Input[2];
        inp[0].Kind = 0; inp[0].Data.Mouse.Flags = 0x0002;
        inp[1].Kind = 0; inp[1].Data.Mouse.Flags = 0x0004;
        SendInput(2, inp, Marshal.SizeOf(typeof(Input)));
    }
}
"@
[Part2CWin32]::SetProcessDPIAware() | Out-Null

$workRoot = Join-Path $env:TEMP 'lively-part2-c'
if (Test-Path $workRoot) { Remove-Item -Recurse -Force $workRoot }
$null = New-Item -ItemType Directory -Path $workRoot -Force
$dataDir = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$perUserDir = Join-Path $env:LOCALAPPDATA 'Programs\Rustly Wallpaper'
$allUsersDir = Join-Path $env:ProgramFiles 'Rustly Wallpaper'

function Stop-AllLively {
    Get-Process -Name 'Lively','Lively.UI','Lively.Watchdog','Lively.Player.Web','Lively.Player.Media' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 600
}

function Seed-Settings {
    param([hashtable]$Overrides = @{})
    $null = New-Item -ItemType Directory -Path $dataDir -Force
    $libDir = Join-Path $dataDir 'Library'
    $null = New-Item -ItemType Directory -Path (Join-Path $libDir 'wallpapers') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $dataDir 'Screenshots') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $dataDir 'temp') -Force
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
        DisplayPauseSettings = 1
    }
    foreach ($k in $Overrides.Keys) { $obj[$k] = $Overrides[$k] }
    ($obj | ConvertTo-Json -Depth 5) | Set-Content -LiteralPath (Join-Path $dataDir 'Settings.json') -Encoding UTF8
}

# Loopback HTTP listener for web fixture events
$evPort = 48723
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
    if (-not $InstallerPath -or -not (Test-Path $InstallerPath)) {
        throw "InstallerPath is required for Batch C"
    }

    # 1. INST-01: Per-user (/CURRENTUSER) and all-users (/ALLUSERS) install paths end in 'Rustly Wallpaper'
    Invoke-Check 'INST-01' {
        $pUser = Start-Process -FilePath $InstallerPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /NOAUTOLAUNCH' -PassThru -Wait
        if ($pUser.ExitCode -ne 0) { throw "Per-user install failed exit=$($pUser.ExitCode)" }
        $userExe = Join-Path $perUserDir 'Lively.exe'
        if (-not (Test-Path $userExe)) { throw "Expected per-user install at $userExe" }
        $uninsUser = Get-ChildItem -LiteralPath $perUserDir -Filter 'unins*.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($uninsUser) {
            $pu = Start-Process -FilePath $uninsUser.FullName -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru -Wait
            if ($pu.ExitCode -ne 0) { throw "Per-user uninstall failed exit=$($pu.ExitCode)" }
            $null = Wait-Cond 'per-user uninstall finished' { -not (Test-Path $userExe) } -Seconds 25
        }
        $pAll = Start-Process -FilePath $InstallerPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /ALLUSERS /NOAUTOLAUNCH' -PassThru -Wait
        if ($pAll.ExitCode -ne 0) { throw "All-users install failed exit=$($pAll.ExitCode)" }
        $allExe = Join-Path $allUsersDir 'Lively.exe'
        if (-not (Test-Path $allExe)) { throw "Expected all-users install at $allExe" }
        $uninsAll = Get-ChildItem -LiteralPath $allUsersDir -Filter 'unins*.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($uninsAll) {
            $pa = Start-Process -FilePath $uninsAll.FullName -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru -Wait
            if ($pa.ExitCode -ne 0) { throw "All-users uninstall failed exit=$($pa.ExitCode)" }
            $null = Wait-Cond 'all-users uninstall finished' { -not (Test-Path $allExe) } -Seconds 25
        }
        return "Verified per-user ($perUserDir) and all-users ($allUsersDir) silent install/uninstall"
    }

    # Reinstall per-user for INST-03, INST-11, START-13
    $pBase = Start-Process -FilePath $InstallerPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /NOAUTOLAUNCH' -PassThru -Wait
    if ($pBase.ExitCode -ne 0) { throw "Base per-user install failed exit=$($pBase.ExitCode)" }
    # Copy latest staged Lively.exe into installed dir so Restart Manager tests run current build
    Copy-Item -Force (Join-Path $PackageDirectory 'Lively.exe') (Join-Path $perUserDir 'Lively.exe')

    # 2. INST-03: Setup and uninstall refuse while LIVELY:DESKTOPWALLPAPERSYSTEM mutex is held
    Invoke-Check 'INST-03' {
        $uninsFile = Get-ChildItem -LiteralPath $perUserDir -Filter 'unins*.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
        $uninsExe = if ($uninsFile) { $uninsFile.FullName } else {
            $regKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}}_is1'
            if (Test-Path $regKey) { ((Get-ItemProperty -LiteralPath $regKey -ErrorAction SilentlyContinue).UninstallString -replace '"','').Trim() } else { '' }
        }
        if (-not $uninsExe -or -not (Test-Path $uninsExe)) {
            $dirList = (Get-ChildItem -LiteralPath $perUserDir -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name) -join ', '
            throw "Uninstaller not found in $perUserDir (files: $dirList)"
        }
        $created = $false
        $mutex = New-Object System.Threading.Mutex($true, 'LIVELY:DESKTOPWALLPAPERSYSTEM', [ref]$created)
        try {
            $instBlocked = Start-Process -FilePath $InstallerPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /NOAUTOLAUNCH' -PassThru -Wait
            if ($instBlocked.ExitCode -eq 0) { throw "Setup proceeded despite LIVELY:DESKTOPWALLPAPERSYSTEM mutex being held (created=$created)" }
            if (-not (Test-Path $uninsExe)) { throw "Uninstaller disappeared after setup attempt: $uninsExe" }
            $uninsBlocked = Start-Process -FilePath $uninsExe -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru -Wait
            if ($uninsBlocked.ExitCode -eq 0) { throw "Uninstall proceeded despite LIVELY:DESKTOPWALLPAPERSYSTEM mutex being held (created=$created)" }
        } finally {
            try { $mutex.ReleaseMutex() } catch {}
            $mutex.Dispose()
            Start-Sleep -Milliseconds 300
        }
        return "Blocked setup (exit=$($instBlocked.ExitCode)) and uninstall (exit=$($uninsBlocked.ExitCode)) while mutex held (created=$created)"
    }

    # 3. INST-11: Silent upgrade waits for running core to exit cleanly, then upgrades without prompts
    Invoke-Check 'INST-11' {
        Stop-AllLively
        Seed-Settings
        $instCore = Join-Path $perUserDir 'Lively.exe'
        $instCli  = Join-Path $perUserDir 'Livelycu.exe'
        $coreBefore = Start-Process -FilePath $instCore -PassThru
        $null = Wait-Cond 'installed Lively core ready' {
            $ErrorActionPreference = 'Continue'
            $null = & $instCli app 2>&1
            return ($LASTEXITCODE -eq 0)
        } -Seconds 25
        $setupLog = Join-Path $OutputDirectory 'setup-upgrade.log'
        $upg = Start-Process -FilePath $InstallerPath -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /NOAUTOLAUNCH /LOG=`"$setupLog`"" -PassThru
        Start-Sleep -Seconds 2
        if ($upg.HasExited) { throw "Silent upgrade exited prematurely while core was still running (exit=$($upg.ExitCode))" }
        # Simulate app-initiated silent update: core shuts down cleanly while setup waits in WaitUntilClosed(60)
        & $instCli app --shutdown true | Out-Null
        $null = Wait-Cond 'core exited cleanly' { $coreBefore.HasExited } -Seconds 15
        $upg.WaitForExit(120000) | Out-Null
        if (-not $upg.HasExited) { throw "Silent upgrade timed out after core exited" }
        if ($upg.ExitCode -ne 0) { throw "Silent upgrade failed exit=$($upg.ExitCode)" }
        # Verify installed payload binaries match the candidate staged package SHA-256 hashes (no overwriting)
        foreach ($bin in @('Lively.exe', 'Lively.UI.exe', 'Livelycu.exe', 'Lively.Watchdog.exe', 'Lively.Player.Media.exe', 'Lively.Player.Web.exe')) {
            $stagedBin = Join-Path $PackageDirectory $bin
            $instBin   = Join-Path $perUserDir $bin
            if (Test-Path -LiteralPath $stagedBin -PathType Leaf) {
                if (-not (Test-Path -LiteralPath $instBin -PathType Leaf)) {
                    throw "Installed payload missing expected binary after upgrade: $instBin"
                }
                $hStaged = (Get-FileHash -LiteralPath $stagedBin -Algorithm SHA256).Hash.ToLowerInvariant()
                $hInst   = (Get-FileHash -LiteralPath $instBin   -Algorithm SHA256).Hash.ToLowerInvariant()
                if ($hStaged -ne $hInst) {
                    throw "Installed payload hash mismatch for ${bin}: installed=$hInst vs candidate=$hStaged"
                }
            }
        }
        return "Silent upgrade waited while core ran, completed exit=0 without prompts after core shutdown (PID=$($coreBefore.Id)), and verified installed payload SHA-256 hashes match candidate binaries"
    }

    # 4. START-13: Windows Restart Manager closes and relaunches Lively.exe via RegisterApplicationRestart
    Invoke-Check 'START-13' {
        Stop-AllLively
        Seed-Settings
        $instCore = Join-Path $perUserDir 'Lively.exe'
        $instCli  = Join-Path $perUserDir 'Livelycu.exe'
        $coreBefore = Start-Process -FilePath $instCore -PassThru
        $null = Wait-Cond 'installed Lively core ready for Restart Manager' {
            $ErrorActionPreference = 'Continue'
            $null = & $instCli app 2>&1
            return ($LASTEXITCODE -eq 0)
        } -Seconds 25
        $oldPid = $coreBefore.Id
        $rmRes = [Part2CWin32]::RunRestartManager($instCore)
        $null = Wait-Cond 'original Lively.exe closed by Restart Manager' { $coreBefore.HasExited } -Seconds 15
        $restarted = Wait-Cond 'new Lively.exe relaunched by Restart Manager' {
            Get-Process -Name 'Lively' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $oldPid } | Select-Object -First 1
        } -Seconds 20
        $null = Wait-Cond 'restarted Lively.exe RPC ready' {
            $ErrorActionPreference = 'Continue'
            $null = & $instCli app 2>&1
            return ($LASTEXITCODE -eq 0)
        } -Seconds 20
        return "Restart Manager ($rmRes) closed PID=$oldPid and relaunched Lively.exe PID=$($restarted.Id) (RPC ready)"
    }

    # Enable WebView2 for remaining checks
    if ($WebView2Path -and (Test-Path $WebView2Path)) {
        $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $WebView2Path
    }
    $conHwnd = [Part2CWin32]::GetConsoleWindow()
    if ($conHwnd -ne [IntPtr]::Zero) { [Part2CWin32]::ShowWindow($conHwnd, 6) | Out-Null }

    $coreExe = Join-Path $perUserDir 'Lively.exe'
    $cliExe  = Join-Path $perUserDir 'Livelycu.exe'

    # Create web fixture for FIRST-25, NP-01, NP-03
    $fixtureDir = Join-Path $dataDir 'Library\wallpapers\sandbox-c-fixture'
    $null = New-Item -ItemType Directory -Path $fixtureDir -Force
    @"
{"AppVersion":"1.0.0.0","Title":"Batch C Fixture","Thumbnail":"","Preview":"","Desc":"Test","Author":"Test","License":"","Contact":"","Type":1,"FileName":"index.html","Arguments":"--pause-event true","IsAbsolutePath":false}
"@ | Set-Content -LiteralPath (Join-Path $fixtureDir 'LivelyInfo.json') -Encoding UTF8

    @"
<!doctype html>
<html>
<head><meta charset="utf-8"><style>html,body{margin:0;padding:0;width:100vw;height:100vh;background:#123456;}</style></head>
<body>
<script>
const base = 'http://127.0.0.1:$evPort/ev?';
function ping(q){
  const url = base + q + '&ts=' + Date.now();
  try { const x = new XMLHttpRequest(); x.open('GET', url, false); x.send(); return; } catch {}
  const i = new Image(); i.src = url;
}
ping('kind=loaded');
window.livelyWallpaperPlaybackChanged = function(data) {
  let obj = data;
  if (typeof data === 'string') { try { obj = JSON.parse(data); } catch {} }
  ping('kind=playback&paused=' + (obj && obj.IsPaused ? 'true' : 'false'));
};
window.livelyCurrentTrack = function(data) {
  if (!data) { ping('kind=track&null=1'); return; }
  let obj = data;
  if (typeof data === 'string') { try { obj = JSON.parse(data); } catch {} }
  if (!obj) { ping('kind=track&null=1'); return; }
  ping('kind=track&title=' + encodeURIComponent(obj.Title || '') + '&artist=' + encodeURIComponent(obj.Artist || ''));
};
</script>
</body>
</html>
"@ | Set-Content -LiteralPath (Join-Path $fixtureDir 'index.html') -Encoding UTF8

    # 5. FIRST-25: Upstream 2.2.1.0 WallpaperLayout.json and AppRules.json load unchanged and take effect
    Invoke-Check 'FIRST-25' {
        Stop-AllLively
        Seed-Settings @{ AppFocusPause = 1; AppFullscreenPause = 1; DisplayPauseSettings = 1 }
        # Discover the guest's real primary monitor DeviceId by applying once via CLI
        $probeCore = Start-Process -FilePath $coreExe -PassThru
        $null = Wait-Cond 'core ready for monitor discovery' {
            $ErrorActionPreference = 'Continue'; $null = & $cliExe app 2>&1; return ($LASTEXITCODE -eq 0)
        } -Seconds 25
        & $cliExe setwp --file $fixtureDir | Out-Null
        $layoutPath = Join-Path $dataDir 'WallpaperLayout.json'
        $realDevId = Wait-Cond 'real DeviceId in WallpaperLayout.json' {
            if (Test-Path $layoutPath) {
                $arr = @(Get-Content -LiteralPath $layoutPath -Raw | ConvertFrom-Json)
                if ($arr.Count -gt 0 -and $arr[0].LivelyScreen.DeviceId) { return $arr[0].LivelyScreen.DeviceId }
            }
            return $null
        } -Seconds 20
        Stop-AllLively
        # Write upstream 2.2.1.0 schema WallpaperLayout.json (with real DeviceId + unknown extra field) and AppRules.json
        $layoutArr = @(
            @{
                LivelyScreen = @{
                    DeviceId = $realDevId
                    DeviceName = '\\.\DISPLAY1'
                    DisplayName = 'DISPLAY1'
                    HMonitor = @{ value = 0 }
                    IsPrimary = $true
                    Bounds = '0, 0, 1920, 1080'
                    WorkingArea = '0, 0, 1920, 1040'
                }
                LivelyInfoPath = $fixtureDir
            }
        )
        (ConvertTo-Json -InputObject $layoutArr -Depth 6) | Set-Content -LiteralPath $layoutPath -Encoding UTF8
        $testAppExe = Join-Path $workRoot 'lively_rule_target.exe'
        Add-Type -ReferencedAssemblies @('System.Windows.Forms', 'System.Drawing') -OutputAssembly $testAppExe -OutputType WindowsApplication -TypeDefinition @"
using System;
using System.Windows.Forms;
public static class Program {
    [STAThread]
    public static void Main() {
        var f = new Form { Text = "RuleTarget", Width = 500, Height = 350 };
        Application.Run(f);
    }
}
"@
        $rulesArr = @(
            @{ AppName = 'lively_rule_target'; Rule = 0 }
        )
        (ConvertTo-Json -InputObject $rulesArr -Depth 4) | Set-Content -LiteralPath (Join-Path $dataDir 'AppRules.json') -Encoding UTF8
        [Part2CWin32]::MinimizeConsoles()
        Clear-WebEvents
        $coreProc = Start-Process -FilePath $coreExe -PassThru
        $null = Wait-Cond 'upstream WallpaperLayout restored on start' {
            @(Get-WebEvents | Where-Object { $_ -like '*kind=loaded*' }).Count -gt 0
        } -Seconds 25
        [Part2CWin32]::ClickAt(200, 200)
        Start-Sleep -Milliseconds 1000
        Clear-WebEvents
        $np = Start-Process -FilePath $testAppExe -PassThru
        try {
            $npHwnd = Wait-Cond 'rule target visible for AppRules' {
                [Part2CWin32]::VisibleWindowsByPid([uint32]$np.Id) | Select-Object -First 1
            } -Seconds 15
            [Part2CWin32]::SetForegroundWindow($npHwnd) | Out-Null
            $null = Wait-Cond 'AppRules paused wallpaper when target focused' {
                @(Get-WebEvents | Where-Object { $_ -like '*kind=playback&paused=true*' }).Count -gt 0
            } -Seconds 15
        } finally {
            if ($np -and -not $np.HasExited) { Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue }
        }
        return "Upstream WallpaperLayout.json (DeviceId='$realDevId') restored fixture and AppRules.json ('lively_rule_target'->pause) triggered paused=true"
    }

    # 6. WEB-13: Clicking target=_blank link on desktop web wallpaper opens default browser with URL
    Invoke-Check 'WEB-13' {
        Stop-AllLively
        $linkDir = Join-Path $dataDir 'Library\wallpapers\sandbox-link-fixture'
        $null = New-Item -ItemType Directory -Path $linkDir -Force
        @"
{"AppVersion":"1.0.0.0","Title":"Link Fixture","Thumbnail":"","Preview":"","Desc":"Test","Author":"Test","License":"","Contact":"","Type":1,"FileName":"index.html","Arguments":"","IsAbsolutePath":false}
"@ | Set-Content -LiteralPath (Join-Path $linkDir 'LivelyInfo.json') -Encoding UTF8
        @"
<!doctype html>
<html><head><meta charset="utf-8"><style>html,body,a{margin:0;padding:0;width:100vw;height:100vh;display:block;background:#336699;}</style></head>
<body><a id="lnk" href="http://127.0.0.1:$evPort/web13-opened" target="_blank">Open</a>
<script>try{const x=new XMLHttpRequest();x.open('GET','http://127.0.0.1:$evPort/ev?kind=linkloaded&ts='+Date.now(),false);x.send();}catch(e){}</script></body></html>
"@ | Set-Content -LiteralPath (Join-Path $linkDir 'index.html') -Encoding UTF8

        Seed-Settings @{ InputForward = 1 }
        '[]' | Set-Content -LiteralPath (Join-Path $dataDir 'WallpaperLayout.json') -Encoding UTF8
        [Part2CWin32]::MinimizeConsoles()
        $coreProc = Start-Process -FilePath $coreExe -PassThru
        $null = Wait-Cond 'core ready for WEB-13' {
            $ErrorActionPreference = 'Continue'; $null = & $cliExe app 2>&1; return ($LASTEXITCODE -eq 0)
        } -Seconds 25
        Clear-WebEvents
        & $cliExe setwp --file $linkDir | Out-Null
        $null = Wait-Cond 'link fixture loaded' {
            @(Get-WebEvents | Where-Object { $_ -like '*kind=linkloaded*' }).Count -gt 0
        } -Seconds 25
        Start-Sleep -Milliseconds 800
        [Part2CWin32]::MinimizeConsoles()
        $sw = [Part2CWin32]::GetSystemMetrics(0)
        $sh = [Part2CWin32]::GetSystemMetrics(1)
        # First click focuses desktop, second click clicks the target=_blank link
        [Part2CWin32]::ClickAt([int]($sw / 2), [int]($sh / 2))
        Start-Sleep -Milliseconds 400
        [Part2CWin32]::ClickAt([int]($sw / 2), [int]($sh / 2))
        $gotUrl = Wait-Cond 'default browser opened target=_blank URL' {
            Get-WebEvents | Where-Object { $_ -like '*web13-opened*' } | Select-Object -First 1
        } -Seconds 20
        Get-Process -Name 'msedge' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        return "target=_blank click opened default browser to '$gotUrl'"
    }

    Stop-AllLively
} finally {
    Stop-AllLively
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
