[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('upstream','rewrite')][string]$App,
    [Parameter(Mandatory)][int]$Index,
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][string]$WebViewInstaller,
    [int]$Seconds = 15,
    [int]$Repeats = 3,
    [int]$Settle = 10,
    [switch]$Smoke
)
$ErrorActionPreference = 'Stop'
$work = 'C:\LivelyBench'
$out = Join-Path $work 'out'
# The script installs and removes Lively. Only a throw-away computer may run it.
$rented = $env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted'
if (($env:USERNAME -ne 'WDAGUtilityAccount' -and !$rented) -or $PSScriptRoot -ne "$work\inputs" -or
    !(Test-Path -LiteralPath $out -PathType Container)) { throw 'Run through sandbox-bench-run.ps1 inside Windows Sandbox, or through bench-on-ci.ps1.' }
. "$PSScriptRoot\sandbox-common.ps1"
$install = "$work\App"
$data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$settingsPath = Join-Path $data 'Settings.json'
$corePath = Join-Path $install 'Lively.exe'
$video = Join-Path $PSScriptRoot 'loop.mp4'
$web = Join-Path $PSScriptRoot 'index.html'
$clock = [Diagnostics.Stopwatch]::StartNew()
$report = [ordered]@{
    schema = 2; app = $App; index = $Index; smoke = [bool]$Smoke; error = $null
    startUtc = [DateTimeOffset]::UtcNow.ToString('o')
    fingerprints = [ordered]@{}; environment = [ordered]@{}; sizes = [ordered]@{}
    times = [ordered]@{ command = @(); ready = @(); visible = @(); library = @(); set = @(); switch = @(); import = @() }
    proof = [ordered]@{}; states = [ordered]@{}
}
# mpv, or the rewrite's own player once it plays the video.
$videoPlayers = 'mpv','Lively.PlayerMpv','Lively.Player.Media'
$interfaces = 'Lively.UI','Lively.UI.WinUI','Lively.UI.Wpf'
$core = $null
$job = $null

function Wait-Value([string]$For, [scriptblock]$Probe, [int]$Timeout = 35, [int]$Interval = 100) {
    $deadline = $clock.Elapsed.TotalSeconds + $Timeout
    do {
        $value = & $Probe
        if ($value) { return $value }
        Start-Sleep -Milliseconds $Interval
    } while ($clock.Elapsed.TotalSeconds -lt $deadline)
    throw "Timed out waiting for $For"
}
function Run-Installer([string]$Path, [string]$Arguments, [string]$Name) {
    Write-Host "Installing $Name"
    $local = Join-Path $work (Split-Path -Leaf $Path)
    Copy-Item -LiteralPath $Path -Destination $local
    $p = Start-Process -FilePath $local -ArgumentList $Arguments -PassThru -WindowStyle Hidden
    if (!$p.WaitForExit(240000)) { throw "$Name installer timed out" }
    if ($p.ExitCode -ne 0) { throw "$Name installer exit code $($p.ExitCode)" }
}
function Folder-Bytes([string]$Path) {
    if (!(Test-Path -LiteralPath $Path)) { return 0L }
    [long](Get-ChildItem -LiteralPath $Path -Recurse -File -Force | Measure-Object -Property Length -Sum).Sum
}
function Find-WebViewRuntime {
    $root = "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application"
    # An update of Windows can leave the version before beside the current one. Take the newest.
    @(Get-ChildItem -Path "$root\*\msedgewebview2.exe" -File -ErrorAction SilentlyContinue |
        Sort-Object { [version]$_.Directory.Name } -Descending | Select-Object -First 1)
}
function Launch-Cli([string]$Arguments) {
    Start-Process -FilePath $corePath -ArgumentList $Arguments -WorkingDirectory $install -PassThru -WindowStyle Hidden
}
function Invoke-Cli([string]$Arguments) {
    $p = Launch-Cli $Arguments
    if (!$p.WaitForExit(15000)) { throw "CLI timed out: $Arguments" }
    if ($p.ExitCode -ne 0) { throw "CLI exited with code $($p.ExitCode): $Arguments" }
}
function Start-Core {
    $start = $clock.Elapsed.TotalSeconds
    if ($script:job) { $script:job.Dispose() }
    $script:job = [BenchJob]::new()
    $script:core = $script:job.Start($corePath,$install)
    $pipe = if ($App -eq 'upstream') {
        'Grpc_LIVELY:DESKTOPWALLPAPERSYSTEM' + [Environment]::UserName
    } else {
        $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        "Grpc_LIVELY-RS:${sid}:$($core.SessionId)"
    }
    try {
        $null = Wait-Value 'core IPC readiness' {
            if ($core.HasExited) { throw "Core exited with code $($core.ExitCode)" }
            $client = [IO.Pipes.NamedPipeClientStream]::new('.', $pipe, [IO.Pipes.PipeDirection]::InOut)
            try { $client.Connect(5); $true } catch [TimeoutException] { $false } finally { $client.Dispose() }
        } -Timeout 100 -Interval 5
    } catch {
        cmd.exe /c dir '\\.\pipe\' | Select-String -Pattern 'lively' | ForEach-Object { Write-Host $_ }
        throw
    }
    $ready = $clock.Elapsed.TotalSeconds - $start
    Invoke-Cli 'app'
    $ready
}
function Stop-Core {
    if ($core -and !$core.HasExited) {
        Invoke-Cli 'app --shutdown true'
        if (!$core.WaitForExit(15000)) { throw 'Core did not shut down' }
    }
}
function Write-Settings($Settings) {
    $Settings | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $settingsPath -Encoding UTF8
}
function New-Wallpaper([string]$Folder, [string]$Title, [string]$Source, [int]$Type, [string]$Arguments) {
    $null = New-Item -ItemType Directory -Path $Folder
    $file = Split-Path -Leaf $Source
    Copy-Item -LiteralPath $Source -Destination $Folder
    # A real thumbnail lets library readiness exercise its normal card path.
    Copy-Item -LiteralPath "$work\thumbnail.png" -Destination $Folder
    @{ AppVersion = '2.2.1.0'; Title = $Title; Type = $Type; FileName = $file
       Thumbnail = 'thumbnail.png'; Preview = 'thumbnail.png'; Arguments = $Arguments; IsAbsolutePath = $false
       Desc = $Title; Author = 'Benchmark'; License = ''; Contact = ''
    } | ConvertTo-Json | Set-Content -LiteralPath "$Folder\LivelyInfo.json" -Encoding UTF8
}
function Screen-Shot([string]$Name) {
    $image = [BenchScreen]::Capture(0, 0, $screen.Width, $screen.Height)
    try { $image.Save((Join-Path $out $Name), [Drawing.Imaging.ImageFormat]::Png) } finally { $image.Dispose() }
}
function Web-Report {
    $values = [BenchScreen]::Counters($screen.Width,$screen.Height)
    if ($values) {
        [pscustomobject]@{ frames = $values[0]; systemUpdates = $values[1]
            width = $values[2]; height = $values[3]; ms = $values[4] }
    }
}
function Web-Frame {
    $sample = Web-Report
    if ($sample) { return $sample.frames }
    0
}
# Everything the app has written for this user, without the benchmark's own wallpapers.
function App-Data {
    $total = Folder-Bytes $data
    foreach ($place in Get-ChildItem -LiteralPath $env:TEMP -Directory -Filter '*Lively*' -ErrorAction SilentlyContinue) {
        $total += Folder-Bytes $place.FullName
    }
    if ($webDir) { $total -= $fixtureBytes }
    $total
}
function UI-Window {
    foreach ($proc in @(Get-Process -Name $interfaces -ErrorAction SilentlyContinue)) {
        $window = [BenchScreen]::VisibleWindow([uint32]$proc.Id)
        if ($window -ne [IntPtr]::Zero) { return $window }
    }
}
function Library-Visible([IntPtr]$Window) {
    try {
        $element = [Windows.Automation.AutomationElement]::FromHandle($Window)
        foreach ($title in @('Bench A Animation','Bench B Video')) {
            $match = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $title)
            $card = $element.FindFirst([Windows.Automation.TreeScope]::Descendants, $match)
            if (!$card -or $card.Current.IsOffscreen) { return $false }
        }
        $true
    } catch { $false }
}
function Import-Visible([string]$Path) {
    foreach ($file in Get-ChildItem -LiteralPath "$library\SaveData\wptmp" -Filter LivelyInfo.json -Recurse -ErrorAction SilentlyContinue) {
        try {
            $item = Get-Content -LiteralPath $file.FullName -Raw | ConvertFrom-Json
            if ($item.FileName -eq $Path -or $item.FileName -eq (Split-Path -Leaf $Path)) {
                $thumbnail = if ([IO.Path]::IsPathRooted($item.Thumbnail)) { $item.Thumbnail }
                             else { Join-Path $file.DirectoryName $item.Thumbnail }
                $mediaCopy = Join-Path $file.DirectoryName (Split-Path -Leaf $Path)
                if (!(Test-Path -LiteralPath $thumbnail -PathType Leaf) -or !(Test-Path -LiteralPath $mediaCopy -PathType Leaf)) { continue }
                if ((Get-Item -LiteralPath $mediaCopy).Length -ne (Get-Item -LiteralPath $Path).Length) { continue }
                return $file.Directory.Name
            }
        } catch { }
    }
}

Start-Transcript -LiteralPath "$out\guest.log" | Out-Null
try {
    Add-Type -AssemblyName System.Drawing,System.Windows.Forms,UIAutomationClient,UIAutomationTypes
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;

public static class BenchScreen {
    private delegate bool EnumProc(IntPtr window, IntPtr state);
    [StructLayout(LayoutKind.Sequential)] private struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32")] private static extern bool EnumWindows(EnumProc callback, IntPtr state);
    [DllImport("user32")] private static extern bool IsWindowVisible(IntPtr handle);
    [DllImport("user32")] private static extern bool IsIconic(IntPtr handle);
    [DllImport("user32")] private static extern bool ShowWindow(IntPtr handle, int command);
    [DllImport("user32", CharSet=CharSet.Unicode)] private static extern int GetWindowText(IntPtr handle, StringBuilder text, int size);
    [DllImport("user32", CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr handle, StringBuilder text, int size);
    [DllImport("user32")] private static extern bool GetWindowRect(IntPtr handle, out Rect rect);
    [DllImport("user32")] private static extern uint GetWindowThreadProcessId(IntPtr handle, out uint process);
    [DllImport("dwmapi")] private static extern int DwmGetWindowAttribute(IntPtr handle, int attribute, out int result, int size);
    [DllImport("user32")] public static extern bool SetProcessDPIAware();

    public static IntPtr VisibleWindow(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr window, IntPtr state) {
            uint owner; Rect rect; int cloaked;
            GetWindowThreadProcessId(window, out owner);
            if (owner != pid || !IsWindowVisible(window) || IsIconic(window) ||
                !GetWindowRect(window, out rect) || rect.Right - rect.Left < 200 || rect.Bottom - rect.Top < 160 ||
                (DwmGetWindowAttribute(window, 14, out cloaked, 4) == 0 && cloaked != 0)) return true;
            found = window;
            return false;
        }, IntPtr.Zero);
        return found;
    }
    public static Bitmap Capture(int x, int y, int width, int height) {
        Bitmap bitmap = new Bitmap(width, height);
        using (Graphics graphics = Graphics.FromImage(bitmap)) {
            graphics.CopyFromScreen(x, y, 0, 0, bitmap.Size);
        }
        return bitmap;
    }
    public static IntPtr BrowserConsole() {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr window, IntPtr state) {
            if (!IsWindowVisible(window) || IsIconic(window)) return true;
            StringBuilder text = new StringBuilder(512);
            GetClassName(window, text, text.Capacity);
            if (text.ToString() != "ConsoleWindowClass") return true;
            GetWindowText(window, text, text.Capacity);
            if (text.ToString().IndexOf("msedgewebview2.exe", StringComparison.OrdinalIgnoreCase) < 0) return true;
            found = window;
            return false;
        }, IntPtr.Zero);
        return found;
    }
    public static void Minimize(IntPtr handle) { ShowWindow(handle, 6); }
    // Any look at the screen takes one or two of its refreshes, whatever its size. So each check
    // takes one picture of the whole screen.
    public static int[] Counters(int width, int height) {
        using (Bitmap screen = Capture(0, 0, width, height)) return Counters(screen);
    }
    private static int[] Counters(Bitmap screen) {
        int width = screen.Width, height = screen.Height;
        return ReadCounters(screen, (int)(width * .60), (int)(height * .78)) ??
               ReadCounters(screen, width - 100, (int)(height * .86));
    }
    private static int[] ReadCounters(Bitmap screen, int x, int y) {
        Color mark = screen.GetPixel(x - 7, y + 4);
        if (mark.R < 215 || mark.G > 55 || mark.B < 200) return null;
        int[] counters = new int[5];
        for (int i = 0; i < 10; i++) {
            Color pixel = screen.GetPixel(x + 4 + i * 8, y + 4);
            int word = ((pixel.R + 8) / 17) | (((pixel.G + 8) / 17) << 4) | (((pixel.B + 8) / 17) << 8);
            counters[i / 2] |= word << ((i % 2) * 12);
        }
        if (counters[0] <= 0 || counters[2] != screen.Width || counters[3] != screen.Height) return null;
        return counters;
    }
    public static string Signature(int width, int height) {
        using (Bitmap image = Capture(width / 4, height / 4, width / 2, height / 2)) {
            return Sample(image, 0, 0, image.Width, image.Height);
        }
    }
    public static string SaveVideoEvidence(int width, int height, string file, string previous) {
        using (Bitmap image = Capture(0, 0, width, height)) {
            string signature = Sample(image, width / 4, height / 4, width / 2, height / 2);
            if (signature == previous) return null;
            image.Save(file, System.Drawing.Imaging.ImageFormat.Png);
            return signature;
        }
    }
    // The waits below return the time at which the clock's owner could first see the result. They
    // look again at once: a check in PowerShell takes many times longer than a look.
    [DllImport("winmm")] private static extern uint timeBeginPeriod(uint period);
    [DllImport("winmm")] private static extern uint timeEndPeriod(uint period);
    private static double Until(Stopwatch clock, double seconds, string what, Func<bool> done) {
        double limit = clock.Elapsed.TotalSeconds + seconds;
        timeBeginPeriod(1);
        try {
            while (true) {
                if (done()) return clock.Elapsed.TotalSeconds;
                if (clock.Elapsed.TotalSeconds > limit) throw new TimeoutException("Timed out waiting for " + what);
                Thread.Sleep(2);
            }
        } finally { timeEndPeriod(1); }
    }
    public static double WaitWeb(Stopwatch clock, double seconds, int width, int height) {
        return Until(clock, seconds, "first web frame on desktop", delegate { return Counters(width, height) != null; });
    }
    // The sample contains a moving multicolour test pattern. Discard a solid
    // swap-chain clear between window creation and the first decoded picture.
    public static double WaitVideo(Stopwatch clock, double seconds, int width, int height, string[] players, string idle, string web) {
        return Until(clock, seconds, "first visible video frame", delegate {
            string signature;
            using (Bitmap screen = Capture(0, 0, width, height)) {
                if (Counters(screen) != null) return false;
                signature = Sample(screen, width / 4, height / 4, width / 2, height / 2);
            }
            if (signature == idle || signature == web) return false;
            HashSet<string> colours = new HashSet<string>();
            for (int i = 0; i < signature.Length; i += 3) colours.Add(signature.Substring(i, 3));
            if (colours.Count < 5) return false;
            foreach (string name in players) if (Process.GetProcessesByName(name).Length > 0) return true;
            return false;
        });
    }
    // Sample 70 inner-screen points (7x10 grid avoiding edges, icons and taskbar) against the
    // expected solid-colour picture RGB. Returns matched point count out of 70.
    public static int PictureMatchCount(int width, int height, int r, int g, int b, int tolerance) {
        using (Bitmap screen = Capture(0, 0, width, height)) {
            int matched = 0;
            for (int row = 0; row < 7; row++) {
                int y = (int)(height * (0.14 + row * 0.11));
                for (int col = 0; col < 10; col++) {
                    int x = (int)(width * (0.16 + col * 0.075));
                    Color p = screen.GetPixel(x, y);
                    if (Math.Abs(p.R - r) <= tolerance && Math.Abs(p.G - g) <= tolerance && Math.Abs(p.B - b) <= tolerance) {
                        matched++;
                    }
                }
            }
            return matched;
        }
    }
    public static double WaitPicture(Stopwatch clock, double seconds, int width, int height, int r, int g, int b, int tolerance, int minMatches) {
        return Until(clock, seconds, "visible picture wallpaper on desktop", delegate {
            return PictureMatchCount(width, height, r, g, b, tolerance) >= minMatches;
        });
    }
    public static IntPtr Found;
    public static double WaitWindow(Stopwatch clock, double seconds, string[] programs) {
        Dictionary<uint, bool> known = new Dictionary<uint, bool>();
        return Until(clock, seconds, "visible interface window", delegate {
            Found = IntPtr.Zero;
            EnumWindows(delegate(IntPtr window, IntPtr state) {
                uint owner; bool wanted;
                if (!IsWindowVisible(window)) return true;
                GetWindowThreadProcessId(window, out owner);
                if (!known.TryGetValue(owner, out wanted)) {
                    try {
                        using (Process process = Process.GetProcessById((int)owner))
                            wanted = Array.IndexOf(programs, process.ProcessName) >= 0;
                    } catch (ArgumentException) { return true; }
                    known[owner] = wanted;
                }
                if (wanted) Found = VisibleWindow(owner);
                return Found == IntPtr.Zero;
            }, IntPtr.Zero);
            return Found != IntPtr.Zero;
        });
    }
    // Both cards have a picture of one colour, which no other part of either interface has.
    public static double WaitCards(Stopwatch clock, double seconds, IntPtr window, int width, int height, Color card) {
        return Until(clock, seconds, "both benchmark cards visible in the library", delegate {
            Rect rect;
            if (!GetWindowRect(window, out rect)) return false;
            int left = Math.Max(0, rect.Left), top = Math.Max(0, rect.Top);
            int right = Math.Min(width, rect.Right), bottom = Math.Min(height, rect.Bottom);
            if (right <= left || bottom <= top) return false;
            using (Bitmap image = Capture(left, top, right - left, bottom - top)) return Cards(image, card) >= 2;
        });
    }
    // The most separate stretches of the colour, each at least 100 pixels wide, in one row.
    public static int Cards(Bitmap image, Color card) {
        int most = 0;
        for (int y = 0; y < image.Height; y += 12) {
            int found = 0, length = 0;
            for (int x = 0; x < image.Width; x += 4) {
                Color pixel = image.GetPixel(x, y);
                if (Math.Abs(pixel.R - card.R) + Math.Abs(pixel.G - card.G) + Math.Abs(pixel.B - card.B) > 24) length = 0;
                else if (++length == 25) found++;
            }
            most = Math.Max(most, found);
        }
        return most;
    }
    private static string Text(string json, string name) {
        Match match = Regex.Match(json, "\"" + name + "\"\\s*:\\s*\"((?:[^\"\\\\]|\\\\.)*)\"");
        return match.Success ? Regex.Unescape(match.Groups[1].Value) : null;
    }
    // A package for the file: its description, its thumbnail and the whole copy of the file.
    public static double WaitImport(Stopwatch clock, double seconds, string folder, string source) {
        string name = Path.GetFileName(source);
        long size = new FileInfo(source).Length;
        return Until(clock, seconds, "import metadata and thumbnail", delegate {
            if (!Directory.Exists(folder)) return false;
            try {
                foreach (string file in Directory.GetFiles(folder, "LivelyInfo.json", SearchOption.AllDirectories)) {
                    string json = File.ReadAllText(file), found = Text(json, "FileName"), thumbnail = Text(json, "Thumbnail");
                    if (found == null || thumbnail == null || Path.GetFileName(found) != name) continue;
                    string package = Path.GetDirectoryName(file);
                    FileInfo copy = new FileInfo(Path.Combine(package, name));
                    if (File.Exists(Path.Combine(package, thumbnail)) && copy.Exists && copy.Length == size) return true;
                }
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
            return false;
        });
    }
    private static string Sample(Bitmap image, int left, int top, int width, int height) {
        StringBuilder sample = new StringBuilder();
        for (int x = 1; x < 9; x++) for (int y = 1; y < 5; y++) {
            Color pixel = image.GetPixel(left + width * x / 9, top + height * y / 5);
            sample.AppendFormat("{0:x1}{1:x1}{2:x1}", pixel.R / 16, pixel.G / 16, pixel.B / 16);
        }
        return sample.ToString();
    }
}
'@
    $null = [BenchScreen]::SetProcessDPIAware()
    $display = [Windows.Forms.Screen]::AllScreens
    if ($display.Count -ne 1 -or $display[0].Bounds.X -ne 0 -or $display[0].Bounds.Y -ne 0) { throw 'Expected one Sandbox display at origin' }
    $screen = $display[0].Bounds
    $report.environment.width = $screen.Width
    $report.environment.height = $screen.Height
    "$($screen.Width)x$($screen.Height)" | Set-Content -LiteralPath "$out\screen.txt" -Encoding ascii
    $report.environment.logicalProcessors = [Environment]::ProcessorCount
    $report.environment.osBuild = [Environment]::OSVersion.Version.ToString()
    $report.environment.seconds = $Seconds
    $report.environment.repeats = $Repeats
    foreach ($inputFile in @{ installer = $Installer; runtime = $WebViewInstaller; web = $web; video = $video }.GetEnumerator()) {
        $report.fingerprints[$inputFile.Key] = Get-LivelyFileSha256 $inputFile.Value
    }
    $report.sizes.installer = (Get-Item -LiteralPath $Installer).Length
    $runtime = @(Find-WebViewRuntime)
    if (!$runtime.Count) {
        Run-Installer $WebViewInstaller '/silent /install' 'WebView2 offline runtime'
        $runtime = @(Find-WebViewRuntime)
        $report.environment.webViewSource = 'offline installer'
    } else {
        $report.environment.webViewSource = 'Sandbox image'
    }
    if ($runtime.Count -ne 1) { throw 'The guest has no WebView2 runtime' }
    $report.environment.webViewVersion = $runtime[0].VersionInfo.FileVersion
    $report.environment.webViewBinary = Get-LivelyFileSha256 $runtime[0].FullName
    # The upstream loader cannot discover the runtime embedded in this image.
    # Pin both apps to the same executable through the WebView2 loader's override.
    $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $runtime[0].DirectoryName
    Write-Host "Using WebView2 $($report.environment.webViewVersion) from $($report.environment.webViewSource)"
    Run-Installer $Installer "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH /DIR=$install /LOG=$out\installer.log" $App
    if (Get-Process -Name Lively -ErrorAction SilentlyContinue) { throw 'Installer launched Lively unexpectedly' }
    if (!(Test-Path -LiteralPath $corePath)) { throw 'Installer did not provide Lively.exe' }
    # Both apps take commands through a second Lively.exe. The rewrite's Livelycu.exe can write to
    # a console, and opening one takes Windows longer than the whole command.
    $report.commandExecutable = Split-Path -Leaf $corePath
    $report.fingerprints.core = Get-LivelyFileSha256 $corePath
    if ($App -eq 'rewrite') {
        $staged = Get-LivelyCandidateHashes "$work\package"
        $installed = Get-LivelyCandidateHashes $install
        foreach ($key in $staged.Keys) {
            if ($staged[$key] -ne $installed[$key]) { throw "Installer and staged rewrite disagree on $key" }
        }
    } else {
        $info = (Get-Item -LiteralPath $corePath).VersionInfo
        $version = @($info.FileMajorPart, $info.FileMinorPart, $info.FileBuildPart, $info.FilePrivatePart) -join '.'
        if ($version -ne '2.2.1.0') { throw "Unexpected upstream version $version" }
    }
    $report.sizes.installed = Folder-Bytes $install
    $report.sizes.installedPlugins = Folder-Bytes "$install\plugins"
    . "$PSScriptRoot\sandbox-bench-guest-metrics.ps1"

    $null = New-Item -ItemType Directory -Path $data -Force
    # Presenting the version before makes both apps unpack what they carry, as after an update,
    # without the windows of a very first start.
    $config = @{ AppVersion = '2.2.0.0'; IsFirstRun = $false; Startup = $false; SysTrayIcon = $true; ControlPanelOpened = $false
        WallpaperDir = "$data\Library"; WallpaperArrangement = 0; DesktopAutoWallpaper = $false; InputForward = 0
        AppFocusPause = 1; AppFullscreenPause = 1; RemoteDesktopPause = 1; DisplayPauseSettings = 0
        BatteryPause = 1; PowerSaveModePause = 1; AudioVolumeGlobal = 0; VideoPlayer = 5; VideoPlayerHwAccel = $true
        PicturePlayer = 3; WebBrowser = 1; ApplicationTheme = 2 }
    Write-Settings $config
    '[]' | Set-Content -LiteralPath "$data\WallpaperLayout.json" -Encoding UTF8
    # The empty desktop. The host subtracts it from what it measures for the whole Sandbox.
    Write-Host 'Empty desktop'
    Start-Sleep -Seconds $Settle
    $report.baseline = @{ startUtc = [DateTime]::UtcNow.ToString('o') }
    Start-Sleep -Seconds $Seconds
    $report.baseline.endUtc = [DateTime]::UtcNow.ToString('o')
    Write-Host 'First core launch'
    $report.firstReady = Start-Core
    Start-Sleep -Seconds 5
    Stop-Core
    $report.sizes.firstRunData = App-Data
    $library = "$data\BenchLibrary"
    $settings = Get-Content -LiteralPath $settingsPath -Raw | ConvertFrom-Json
    $settings.WallpaperDir = $library
    $settings | Add-Member -NotePropertyName IsUpdatedNotify -NotePropertyValue $false -Force
    # Both libraries show the same tiles: the rewrite would add those of the wallpapers that it
    # offers to download.
    $packList = "$install\bundle\wallpapers\download.json"
    if (Test-Path -LiteralPath $packList) {
        $newest = ((Get-Content -LiteralPath $packList -Raw | ConvertFrom-Json).wallpapers.version | Measure-Object -Maximum).Maximum
        $settings | Add-Member -NotePropertyName WallpaperBundleVersion -NotePropertyValue ([int]$newest) -Force
    }
    Write-Settings $settings

    $wallpapers = "$library\wallpapers"
    $null = New-Item -ItemType Directory -Path $wallpapers
    $cardColor = [Drawing.Color]::FromArgb(29,115,147)
    $thumb = [Drawing.Bitmap]::new(160,90)
    $drawing = [Drawing.Graphics]::FromImage($thumb)
    try {
        $drawing.Clear($cardColor)
        $thumb.Save("$work\thumbnail.png",[Drawing.Imaging.ImageFormat]::Png)
    } finally { $drawing.Dispose(); $thumb.Dispose() }
    $webDir = "$wallpapers\animation"
    $videoDir = "$wallpapers\video"
    New-Wallpaper $webDir 'Bench A Animation' $web 1 '--system-information true'
    New-Wallpaper $videoDir 'Bench B Video' $video 7 ''
    $fixtureBytes = Folder-Bytes $wallpapers

    for ($r = 1; $r -le $Repeats; $r++) {
        Write-Host "Scenario $r/$Repeats"
        $report.times.ready += Start-Core
        $null = Wait-Value 'desktop without a wallpaper' { !(Web-Frame) -and !(Get-Process -Name $videoPlayers -ErrorAction SilentlyContinue) }
        $cards = @(Get-ChildItem -LiteralPath $wallpapers -Filter LivelyInfo.json -Recurse -File)
        if ($cards.Count -ne 2) { throw "Expected exactly two installed benchmark cards, found $($cards.Count)" }
        $report.proof.libraryCards = @('Bench A Animation','Bench B Video')
        $idlePixels = [BenchScreen]::Signature($screen.Width,$screen.Height)
        if ($r -eq 1) { $report.states.idle = Measure-BenchState 'idle' }

        # Each timed action starts with a command. A command that does nothing shows its share.
        $start = $clock.Elapsed.TotalSeconds
        Invoke-Cli 'app'
        $report.times.command += $clock.Elapsed.TotalSeconds - $start

        $start = $clock.Elapsed.TotalSeconds
        $command = Launch-Cli ('setwp --file "{0}"' -f $webDir)
        $report.times.set += [BenchScreen]::WaitWeb($clock, 120, $screen.Width, $screen.Height) - $start
        $initial = Wait-Value 'visible web counters with system-information callbacks' {
            $sample = Web-Report
            if ($sample -and $sample.systemUpdates -gt 0) { $sample }
        }
        $browserConsole = [BenchScreen]::BrowserConsole()
        if ($browserConsole -ne [IntPtr]::Zero) {
            if ($r -eq 1) { Screen-Shot 'browser-console.png' }
            [BenchScreen]::Minimize($browserConsole)
        }
        if ($r -eq 1) {
            $browsers = @(Get-Process -Name msedgewebview2 | ForEach-Object Path | Sort-Object -Unique)
            if ($runtime[0].FullName -notin $browsers) { throw "Wallpaper did not load the matched WebView2 runtime" }
            $report.states.web = Measure-BenchState 'web'
            $report.proof.web = @($initial, (Wait-Value 'visible web counters' { Web-Report }))
            Screen-Shot 'web.png'

            Write-Host 'Pausing web wallpaper'
            Invoke-Cli 'app --play false'
            # The rewrite must freeze the picture. Upstream freezes it by attaching a debugger to
            # the browser's GPU process; record whether that worked instead of failing the run.
            $frozen = $false
            $limit = $clock.Elapsed.TotalSeconds + 20
            do {
                $before = Web-Frame
                Start-Sleep -Seconds 1
                $frozen = $before -and $before -eq (Web-Frame)
            } until ($frozen -or $clock.Elapsed.TotalSeconds -ge $limit)
            Screen-Shot 'paused-a.png'
            $report.states.paused = Measure-BenchState 'paused'
            $after = Web-Frame
            Screen-Shot 'paused-b.png'
            if (!$after) { throw 'Paused wallpaper is not visible' }
            $frozen = $before -eq $after
            if (!$frozen -and $App -eq 'rewrite') { throw "Paused visible counter changed: $before to $after" }
            Invoke-Cli 'app --play true'
            $resumed = Wait-Value 'visible frame counter resumes' { $frame = Web-Frame; if ($frame -gt $after) { $frame } }
            $report.proof.paused = @{ frozen = $frozen; before = $before; after = $after; resumed = $resumed }
        }

        Write-Host 'Opening interface over playing wallpaper'
        $start = $clock.Elapsed.TotalSeconds
        $command = Launch-Cli 'app --showApp true'
        $report.times.visible += [BenchScreen]::WaitWindow($clock, 50, $interfaces) - $start
        $ui = [BenchScreen]::Found
        $report.times.library += [BenchScreen]::WaitCards($clock, 30, $ui, $screen.Width, $screen.Height, $cardColor) - $start
        # The coloured pictures are the cards of the benchmark: read their titles.
        $null = Wait-Value 'titles of both benchmark cards' { Library-Visible $ui } -Timeout 30 -Interval 50
        if ($r -eq 1) {
            Screen-Shot 'library.png'
            $uiBefore = Wait-Value 'web counters beside the interface' { Web-Report }
            $report.states.interface = Measure-BenchState 'interface'
            $report.proof.interface = @($uiBefore, (Wait-Value 'web counters still updating beside the interface' { Web-Report }))
        }
        Invoke-Cli 'app --showApp false'
        $null = Wait-Value 'closed interface' { !(UI-Window) }

        Write-Host 'Switching to video'
        $webPixels = [BenchScreen]::Signature($screen.Width,$screen.Height)
        $start = $clock.Elapsed.TotalSeconds
        $command = Launch-Cli ('setwp --file "{0}"' -f $videoDir)
        $report.times.switch += [BenchScreen]::WaitVideo($clock, 60, $screen.Width, $screen.Height,
            $videoPlayers, $idlePixels, $webPixels) - $start
        if ($r -eq 1) {
            Start-Sleep -Milliseconds 500
            $first = [BenchScreen]::SaveVideoEvidence($screen.Width,$screen.Height,"$out\video-a.png",'')
            $second = Wait-Value 'video motion' {
                [BenchScreen]::SaveVideoEvidence($screen.Width,$screen.Height,"$out\video-b.png",$first)
            } -Interval 200
            $report.proof.video = @($first,$second)
            $report.states.video = Measure-BenchState 'video'

            Write-Host 'Pausing video wallpaper'
            Invoke-Cli 'app --play false'
            $limit = $clock.Elapsed.TotalSeconds + 20
            do {
                $before = [BenchScreen]::Signature($screen.Width,$screen.Height)
                Start-Sleep -Seconds 1
                $still = $before -eq [BenchScreen]::Signature($screen.Width,$screen.Height)
            } until ($still -or $clock.Elapsed.TotalSeconds -ge $limit)
            $report.states.pausedVideo = Measure-BenchState 'pausedVideo'
            $still = $before -eq [BenchScreen]::Signature($screen.Width,$screen.Height)
            if (!$still -and $App -eq 'rewrite') { throw 'Paused video kept moving' }
            Invoke-Cli 'app --play true'
            $null = Wait-Value 'video moves again' { $before -ne [BenchScreen]::Signature($screen.Width,$screen.Height) }
            $report.proof.pausedVideo = @{ frozen = $still }
        }

        Write-Host 'Importing standalone media'
        $source = "$work\import-$r.png"
        Copy-Item -LiteralPath "$work\thumbnail.png" -Destination $source
        $start = $clock.Elapsed.TotalSeconds
        $command = Launch-Cli ('setwp --file "{0}"' -f $source)
        $report.times.import += [BenchScreen]::WaitImport($clock, 30, "$library\SaveData\wptmp", $source) - $start
        $imported = Wait-Value 'valid import' { Import-Visible $source }
        $report.proof["import$r"] = $imported
        if ($r -eq 1) {
            Write-Host 'Waiting for picture wallpaper on desktop'
            $null = [BenchScreen]::WaitPicture($clock, 20, $screen.Width, $screen.Height, 29, 115, 147, 12, 60)
            $beforeMatches = [BenchScreen]::PictureMatchCount($screen.Width, $screen.Height, 29, 115, 147, 12)
            Write-Host 'Measuring picture wallpaper'
            $report.states.picture = Measure-BenchState 'picture'
            $afterMatches = [BenchScreen]::PictureMatchCount($screen.Width, $screen.Height, 29, 115, 147, 12)
            Screen-Shot 'picture.png'
            $report.proof.picture = @{
                beforeMatches = $beforeMatches
                afterMatches = $afterMatches
                totalSamples = 70
                targetRgb = @(29, 115, 147)
            }
            if ($afterMatches -lt 60) {
                throw "Picture wallpaper disappeared during measurement ($afterMatches/70 matched)"
            }
        }
        Invoke-Cli 'closewp --monitor -1'
        Stop-Core
    }
    $report.sizes.scenarioData = App-Data
} catch {
    $report.error = $_.ToString() + "`n" + $_.ScriptStackTrace
    Write-Host $report.error
    if ($screen) {
        try {
            Screen-Shot 'failure.png'
            $lastWebSample = Web-Report
            if ($lastWebSample) { $report.proof.lastVisibleWebCounters = $lastWebSample }
            $window = UI-Window
            if ($window) { Get-LivelyUiaTexts -Hwnd $window | Set-Content -LiteralPath "$out\failure-ui.txt" -Encoding UTF8 }
        } catch { Write-Host "Failure capture: $_" }
    }
} finally {
    if ($core -and !$core.HasExited) {
        try { Stop-Core } catch { Write-Host $_ }
    }
    if ($job) { $job.Dispose() }
    if (Test-Path -LiteralPath "$data\logs") {
        Copy-Item -LiteralPath "$data\logs" -Destination "$out\logs" -Recurse -ErrorAction Continue
    }
    $report.endUtc = [DateTimeOffset]::UtcNow.ToString('o')
    $report | ConvertTo-Json -Depth 15 | Set-Content -LiteralPath "$out\results.json" -Encoding UTF8
    Stop-Transcript | Out-Null
    Set-Content -LiteralPath "$out\DONE.marker" -Value $report.endUtc -Encoding ascii
}
