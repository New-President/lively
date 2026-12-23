<#
.SYNOPSIS
The packaged (MSIX) app on Windows 10 22H2: PKG-02, WEB-26, PKG-05, PKG-03, PKG-08, SCR2-08.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). The test certificate is trusted in the VM
alone. The original app is packed under the same identity first, so that the candidate has a real
older package with data to upgrade.
Inputs: lively.msix, lively-test.cer, lively-test.pfx, upstream.exe, webview-offline.exe,
Livelycu.exe, Lively.scr, AppxManifest.xml, sdk.zip (makeappx and signtool with their files).
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
. (Join-Path $PSScriptRoot 'sandbox-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$family = '12030rocksdanister.LivelyWallpaper_97hta09mmv6hy'
$packageData = Join-Path $env:LOCALAPPDATA "Packages\$family\LocalCache\Local\Lively Wallpaper"
$script:Data = $packageData
$script:Library = Join-Path $packageData 'Library'
$script:Cli = Join-Path $InputDirectory 'Livelycu.exe'
$script:Core = ''
$work = 'C:\msix'
$null = New-Item -ItemType Directory -Path $work -Force

function Invoke-Admin {
    param([string]$What, [string]$Code)
    $file = Join-Path $work 'admin.ps1'
    $log = Join-Path $script:OutputDirectory "admin-$What.log"
    "`$ErrorActionPreference = 'Stop'; try { & { $Code } *> '$log'; exit 0 } catch { `$_ | Out-String | Add-Content '$log'; exit 1 }" | Set-Content -LiteralPath $file -Encoding UTF8
    $p = Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -PassThru -Wait -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $file"
    if ($p.ExitCode -ne 0) { throw "$What failed: $(Get-Content -LiteralPath $log -Raw)" }
}
function Start-Package {
    Start-Process explorer.exe "shell:AppsFolder\$family!App"
    $null = Wait-Cond 'the packaged app' {
        $core = Get-Process -Name Lively -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($core) { $script:Core = $core.Path; $true }
    } -Seconds 60
}
function Wait-Core {
    $null = Wait-Cond 'the core to answer' {
        $ErrorActionPreference = 'Continue'
        $null = & $script:Cli app 2>&1
        $LASTEXITCODE -eq 0
    } -Seconds 60
}
function Get-Ui {
    foreach ($p in @(Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue)) {
        $w = @([Guest]::TopLevel($p.Id, $null) | Where-Object { [Guest]::IsWindowVisible($_) -and ([Guest]::RectOf($_).Right - [Guest]::RectOf($_).Left) -gt 300 }) | Select-Object -First 1
        if ($w) { return $w }
    }
}
# The card of a wallpaper. Only visible cards exist, so search for it first.
function Find-Card([IntPtr]$Ui, [string]$Title) {
    Add-Type -AssemblyName System.Windows.Forms
    $box = Wait-Cond 'the search box' { Get-LivelyUiaNodes -Hwnd $Ui | Where-Object { $_.Name -like 'Search*' -and $_.ControlType -eq 'ControlType.Edit' } | Select-Object -First 1 } -Seconds 30
    [Guest]::ClickAt([int]($box.Rect.X + $box.Rect.Width / 2), [int]($box.Rect.Y + $box.Rect.Height / 2))
    [Windows.Forms.SendKeys]::SendWait('^a' + $Title)
    Wait-Cond "the card '$Title'" { Get-LivelyUiaNodes -Hwnd $Ui | Where-Object { $_.Name -eq $Title -and $_.ControlType -eq 'ControlType.ListItem' -and $_.Rect.Width -gt 0 } | Select-Object -First 1 } -Seconds 30 -PollMs 1000
}
# The files Windows says it shows as desktop pictures, asked from outside the package. The registry's
# TranscodedImageCache does not change when a picture is set for one display.
Add-Type -TypeDefinition @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
[ComImport, Guid("C2CF3110-460E-4fc1-B9D0-8A1C0C9CC4BD")] class PictureClass { }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B")]
interface IPicture {
    void Set([MarshalAs(UnmanagedType.LPWStr)] string monitor, [MarshalAs(UnmanagedType.LPWStr)] string path);
    [return: MarshalAs(UnmanagedType.LPWStr)] string Get([MarshalAs(UnmanagedType.LPWStr)] string monitor);
    [return: MarshalAs(UnmanagedType.LPWStr)] string Monitor(uint index);
    uint Count();
}
public static class Picture {
    public static string[] All() {
        var p = (IPicture)new PictureClass(); var l = new List<string>();
        for (uint i = 0; i < p.Count(); i++) l.Add(p.Get(p.Monitor(i)));
        return l.ToArray();
    }
}
"@
function Get-DesktopSource { [string]@([Picture]::All())[0] }
# Every path ending in a given name that a process holds in its memory. The player gets its wallpaper
# over a pipe, not on the command line.
Add-Type -TypeDefinition @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Memory {
    [StructLayout(LayoutKind.Sequential)] struct Area { public IntPtr Base, Allocation; public uint First, Pad; public IntPtr Size; public uint State, Protect, Type, Pad2; }
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint a, bool i, int p);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr VirtualQueryEx(IntPtr p, IntPtr a, out Area m, IntPtr n);
    [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr p, IntPtr a, byte[] b, IntPtr n, out IntPtr r);
    static void Scan(byte[] b, int n, byte[] want, int step, HashSet<string> found) {
        for (int i = 0; (i = Array.IndexOf(b, want[0], i, n - i)) >= 0 && i + want.Length <= n; i++) {
            int k = 1; while (k < want.Length && b[i + k] == want[k]) k++;
            if (k < want.Length) continue;
            int from = i; var text = new StringBuilder();
            while (from >= step && i - from < 400 * step && b[from - step] >= 32 && b[from - step] < 127 && b[from - step] != 34 && (step == 1 || b[from - 1] == 0)) from -= step;
            for (int j = from; j < i + want.Length; j += step) text.Append((char)b[j]);
            found.Add(text.ToString().Replace("\\\\", "\\"));
        }
    }
    public static string[] Paths(int pid, string tail) {
        IntPtr p = OpenProcess(0x410, false, pid); if (p == IntPtr.Zero) throw new Exception("OpenProcess " + Marshal.GetLastWin32Error());
        var found = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var wants = new[] { tail, tail.Replace("\\", "\\\\") };
        try {
            Area m; long a = 0;
            while (VirtualQueryEx(p, (IntPtr)a, out m, (IntPtr)Marshal.SizeOf(typeof(Area))) != IntPtr.Zero) {
                long size = (long)m.Size;
                if (m.State == 0x1000 && m.Type == 0x20000 && (m.Protect & 0x101) == 0 && size < 268435456) {
                    var b = new byte[size]; IntPtr r;
                    if (ReadProcessMemory(p, m.Base, b, m.Size, out r)) foreach (var w in wants) { Scan(b, (int)r, Encoding.ASCII.GetBytes(w), 1, found); Scan(b, (int)r, Encoding.Unicode.GetBytes(w), 2, found); }
                }
                a = (long)m.Base + size; if (a <= 0 || a >= 0x7fffffff0000) break;
            }
        } finally { CloseHandle(p); }
        var l = new List<string>(found); l.Sort(); return l.ToArray();
    }
}
"@
function Get-CommandLines([string]$Name) {
    @(Get-CimInstance Win32_Process -Filter "Name='$Name'" | ForEach-Object CommandLine | Where-Object { $_ })
}

try {
    Invoke-Admin 'trust' "certutil -addstore TrustedPeople '$InputDirectory\lively-test.cer'; New-Item 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -Force | Out-Null; Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' AllowAllTrustedApps 1"
    $webview = "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application"
    if (-not (Test-Path "$webview\*\msedgewebview2.exe")) {
        Stop-EdgeUpdate
        Invoke-Admin 'webview' "`$p = Start-Process '$InputDirectory\webview-offline.exe' '/silent /install' -PassThru -Wait; `"exit `$(`$p.ExitCode)`""
        $null = Wait-Cond 'the WebView2 runtime' { Test-Path "$webview\*\msedgewebview2.exe" } -Seconds 240 -PollMs 1000
    }
    Start-EventServer

    Invoke-Check 'PKG-02' {
        # The original, laid out as in its own package: the core in Build, the interface above it.
        $p = Start-Process -FilePath "$InputDirectory\upstream.exe" -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH /DIR=$work\inno" -PassThru -Wait
        if ($p.ExitCode -ne 0) { throw "The original's Setup exited with $($p.ExitCode)" }
        $old = Join-Path $work 'old'
        $null = New-Item -ItemType Directory -Path "$old\Assets" -Force
        Copy-Item -LiteralPath "$work\inno" -Destination "$old\Build" -Recurse
        Get-ChildItem "$old\Build\plugins\UI" | Move-Item -Destination $old -Force -ErrorAction SilentlyContinue
        $p = Start-Process -FilePath "$work\inno\unins000.exe" -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru -Wait
        Remove-Item -Path "$env:LOCALAPPDATA\Lively Wallpaper" -Recurse -Force -ErrorAction SilentlyContinue
        [xml]$manifest = Get-Content -LiteralPath "$InputDirectory\AppxManifest.xml" -Raw
        $manifest.Package.Identity.Version = '2.2.1.0'
        $manifest.Save("$old\AppxManifest.xml")
        foreach ($name in 'StoreLogo', 'Square150x150Logo', 'Square44x44Logo', 'Wide310x150Logo', 'SmallTile', 'LargeTile', 'SplashScreen') {
            $bmp = [Drawing.Bitmap]::new(150, 150); $bmp.Save("$old\Assets\$name.png"); $bmp.Dispose()
        }
        Expand-Archive -LiteralPath "$InputDirectory\sdk.zip" -DestinationPath "$work\sdk" -Force
        $ErrorActionPreference = 'Continue'
        $log = & "$work\sdk\makeappx.exe" pack /o /nv /d $old /p "$work\old.msix" 2>&1
        if ($LASTEXITCODE -ne 0) { throw "makeappx: $($log | Select-Object -Last 5)" }
        $log = & "$work\sdk\signtool.exe" sign /fd SHA256 /f "$InputDirectory\lively-test.pfx" "$work\old.msix" 2>&1
        if ($LASTEXITCODE -ne 0) { throw "signtool: $log" }
        $ErrorActionPreference = 'Stop'

        Add-AppxPackage -Path "$work\old.msix"
        Start-Package
        $null = Wait-Cond "the original's settings" { Test-Path "$packageData\Settings.json" } -Seconds 90
        Start-Sleep -Seconds 10
        Save-Screen 'original-packaged'
        Stop-Lively
        Get-Process -Name 'Lively*' -ErrorAction SilentlyContinue | Stop-Process -Force
        # A user's own wallpaper and changed settings, in the original's own files.
        $settings = Get-Content -LiteralPath "$packageData\Settings.json" -Raw | ConvertFrom-Json
        $settings.AudioVolumeGlobal = 37
        $settings.IsFirstRun = $false
        $libraryBefore = [string]$settings.WallpaperDir
        $settings | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath "$packageData\Settings.json" -Encoding UTF8
        $null = New-PageWallpaper 'mine' 'rgb(10,120,90)'
        $hash = (Get-FileHash "$script:Library\wallpapers\mine\index.html").Hash

        Add-AppxPackage -Path "$InputDirectory\lively.msix"
        $package = @(Get-AppxPackage -Name '12030rocksdanister.LivelyWallpaper')
        if ($package.Count -ne 1 -or $package[0].PackageFamilyName -ne $family -or [version]$package[0].Version -lt [version]'3.0.0.0') {
            throw "Installed: $($package | ForEach-Object PackageFullName)"
        }
        [xml]$installed = Get-Content -LiteralPath (Join-Path $package[0].InstallLocation 'AppxManifest.xml') -Raw
        $minimum = @($installed.Package.Dependencies.TargetDeviceFamily | ForEach-Object MinVersion | Sort-Object -Unique)
        if ("$minimum" -ne '10.0.17763.0') { throw "Minimum version $minimum" }
        if ($installed.Package.Capabilities.Capability.Name -ne 'runFullTrust') { throw 'No full trust' }
        Start-Package
        Wait-Core
        $core = Get-Process -Name Lively
        if ($core.Path -ne (Join-Path $package[0].InstallLocation 'Build\Lively.exe')) { throw "Runs $($core.Path)" }
        Invoke-Cli @('app', '--showApp', 'true')
        $ui = Wait-Cond 'the interface' { Get-Ui } -Seconds 60
        $null = Find-Card $ui 'mine'
        Save-Screen 'upgraded-library'
        $after = Get-Content -LiteralPath "$packageData\Settings.json" -Raw | ConvertFrom-Json
        if ($after.AudioVolumeGlobal -ne 37) { throw "The volume became $($after.AudioVolumeGlobal)" }
        if ((Get-FileHash "$script:Library\wallpapers\mine\index.html").Hash -ne $hash) { throw 'The wallpaper file changed' }
        if (Test-Path "$env:LOCALAPPDATA\Lively Wallpaper\Settings.json") { throw 'A second data folder appeared outside the package' }
        "2.2.1.0 of the original upgraded in place to $($package[0].PackageFullName), minimum $minimum, full trust; library $libraryBefore, the user's wallpaper and volume 37 are still there"
    }

    # What a user has: a wallpaper stored under the path the app itself sees.
    Invoke-Check 'WEB-26' {
        if (-not (Get-Process -Name Lively -ErrorAction SilentlyContinue)) { Start-Package; Wait-Core }
        $null = New-PageWallpaper 'web' 'rgb(40,60,200)'
        Clear-Events
        Invoke-Cli @('setwp', '--file', "$env:LOCALAPPDATA\Lively Wallpaper\Library\wallpapers\web")
        $null = Wait-Cond 'the page to load' { Get-Events | Where-Object { $_ -like 'web loaded*' } } -Seconds 60
        # Left of the interface, which may be open, and below the icons.
        $null = Wait-Cond 'the page on the desktop' { Test-Near (Get-Color 40 400) @(40, 60, 200) }
        $real = "$packageData\Library\wallpapers\web"
        Get-CommandLines 'msedgewebview2.exe' | Set-Content -LiteralPath (Join-Path $script:OutputDirectory 'web-command-lines.txt')
        $player = @(Get-Process -Name 'Lively.Player.Web')
        if ($player.Count -ne 1) { throw "$($player.Count) web players" }
        $held = [Memory]::Paths($player[0].Id, '\Library\wallpapers\web')
        $held | Set-Content -LiteralPath (Join-Path $script:OutputDirectory 'web-player-paths.txt')
        $whole = @($held | Where-Object { $_ -match '^(\\\\\?\\)?[A-Z]:\\' })
        if (-not @($whole | Where-Object { $_ -like "*$real" }).Count) { throw "The player holds: $($held -join '; ')" }
        if (@($whole | Where-Object { $_ -notlike "*$real" }).Count) { throw "The player also holds an unresolved path: $($whole -join '; ')" }
        "Asked for the wallpaper under $env:LOCALAPPDATA\Lively Wallpaper; the player was handed $real only, and the page is on the desktop"
    }

    Invoke-Check 'PKG-05' {
        $folders = @(Get-CommandLines 'msedgewebview2.exe' | ForEach-Object { if ($_ -match '--user-data-dir="?([^"]+?)"?(?: --|$)') { $Matches[1] } } | Where-Object { $_ -like '*Lively*' } | Sort-Object -Unique)
        if (-not $folders.Count) { throw 'No WebView2 process of the app has a user-data folder' }
        foreach ($folder in $folders) {
            if (-not (Test-Path -LiteralPath $folder)) { throw "$folder does not exist outside the package" }
            if ($folder -notlike "*\Packages\$family\LocalCache\*") { throw "$folder is not below the package" }
        }
        "WebView2 uses $($folders -join ', ')"
    }

    Invoke-Check 'PKG-03' {
        # The desktop picture is read by Explorer, which is outside the package.
        Stop-Lively
        $settings = Get-Content -LiteralPath "$packageData\Settings.json" -Raw | ConvertFrom-Json
        $settings.DesktopAutoWallpaper = $true
        $settings | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath "$packageData\Settings.json" -Encoding UTF8
        Start-Package
        Wait-Core
        Invoke-Cli @('setwp', '--file', "$env:LOCALAPPDATA\Lively Wallpaper\Library\wallpapers\mine")
        # The start above also makes a picture, of the wallpaper it restores.
        try {
            $picture = Wait-Cond 'the desktop picture' {
                $now = Get-DesktopSource
                if ($now -notlike '*wallpaper-capture-*' -or -not (Test-Path -LiteralPath $now)) { $script:Seen = "$now"; return }
                $shown = [Drawing.Bitmap]::FromFile($now)
                $p = $shown.GetPixel([int]($shown.Width / 2), [int]($shown.Height / 2)); $shown.Dispose()
                $script:Seen = "$now $p"
                if (Test-Near @($p.R, $p.G, $p.B) @(10, 120, 90)) { $now }
            } -Seconds 60
        } catch { throw "$_; Explorer has: $script:Seen" }
        if ($picture -notlike "$packageData\*") { throw "Explorer was given $picture" }
        "Explorer was given $picture, which exists outside the package and shows the wallpaper"
    }

    Invoke-Check 'PKG-08' {
        if (-not (Get-Process -Name Lively -ErrorAction SilentlyContinue)) { Start-Package; Wait-Core }
        $shell = New-Object -ComObject Shell.Application
        foreach ($w in @($shell.Windows())) { $w.Quit() }
        Invoke-Cli @('app', '--showApp', 'true')
        $ui = Wait-Cond 'the interface' { Get-Ui } -Seconds 60
        $card = Find-Card $ui 'mine'
        [Guest]::RightClickAt([int]($card.Rect.X + $card.Rect.Width / 2), [int]($card.Rect.Y + $card.Rect.Height / 2))
        # A menu of Windows itself, not one that UI Automation finds in the window.
        $popup = Wait-Cond 'the menu' { $h = [Guest]::FindWindowW('#32768', $null); if ($h -ne [IntPtr]::Zero -and [Guest]::IsWindowVisible($h)) { $h } } -Seconds 15
        $menu = [Guest]::SendMessageW($popup, 0x1E1, [IntPtr]::Zero, [IntPtr]::Zero)
        $item = 0..([Guest]::MenuCount($menu) - 1) | Where-Object { [Guest]::MenuText($menu, $_) -like 'Open file location*' } | Select-Object -First 1
        if ($null -eq $item) { throw "No such item in: $((0..([Guest]::MenuCount($menu) - 1) | ForEach-Object { [Guest]::MenuText($menu, $_) }) -join ' | ')" }
        Save-Screen 'library-menu'
        $r = [Guest]::MenuRect($menu, $item)
        [Guest]::ClickAt([int](($r.Left + $r.Right) / 2), [int](($r.Top + $r.Bottom) / 2))
        $folder = Wait-Cond 'an Explorer window' {
            foreach ($w in @($shell.Windows())) { try { $w.Document.Folder.Self.Path } catch {} }
        } -Seconds 20
        Save-Screen 'explorer'
        if (@($folder)[0] -notlike "$packageData\Library\wallpapers*") { throw "Explorer shows $folder" }
        "Explorer opened $folder"
    }

    Invoke-Check 'PKG-06' {
        # Windows' own record of the package's startup task: 0 off, 1 switched off by the user, 2 on.
        $task = "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$family\AppStartup"
        function Get-Task { (Get-ItemProperty -LiteralPath $task -Name State -ErrorAction SilentlyContinue).State }
        [xml]$manifest = Get-Content -LiteralPath (Join-Path (Get-AppxPackage -Name '12030rocksdanister.LivelyWallpaper').InstallLocation 'AppxManifest.xml') -Raw
        $entry = $manifest.SelectSingleNode("//*[local-name()='StartupTask']")
        if ($entry.TaskId -ne 'AppStartup' -or $entry.Enabled -ne 'false') { throw "The manifest declares task '$($entry.TaskId)', enabled '$($entry.Enabled)'" }
        if (-not (Get-Process -Name Lively -ErrorAction SilentlyContinue)) { Start-Package; Wait-Core }
        $text = [Collections.Generic.List[string]]::new()
        Invoke-Cli @('app', '--startup', 'false'); Start-Sleep -Seconds 2
        if ((Get-Task) -eq 2) { throw 'The task stayed on after switching it off' }
        $text.Add("off: $(Get-Task)")
        Invoke-Cli @('app', '--startup', 'true')
        Start-Sleep -Seconds 2; Save-Screen 'startup-consent'
        try { $null = Wait-Cond 'Windows to switch the task on' { (Get-Task) -eq 2 } -Seconds 15 } catch { throw "$_; state $(Get-Task)" }
        $text.Add('asked for: 2')
        Invoke-Cli @('app', '--startup', 'false')
        $null = Wait-Cond 'the task to be off again' { (Get-Task) -ne 2 } -Seconds 15
        $text.Add("off again: $(Get-Task)")
        # What Windows' Startup Apps page writes when the user switches the task off there.
        Set-ItemProperty -LiteralPath $task -Name State -Value 1
        foreach ($once in 1, 2) {
            $ErrorActionPreference = 'Continue'; $null = & $script:Cli app --startup true 2>&1; $ErrorActionPreference = 'Stop'
            Start-Sleep -Seconds 4
            if ((Get-Task) -ne 1) { throw "The user's choice was overruled: state $(Get-Task)" }
            if ($once -eq 1) { Stop-Lively; Start-Package; Wait-Core }
        }
        $text.Add('switched off by the user, then asked for before and after a new start: still 1')
        $run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').PSObject.Properties | Where-Object { $_.Name -like 'Lively*' }
        if ($run) { throw "The package also wrote a Run entry: $($run.Name)" }
        Set-ItemProperty -LiteralPath $task -Name State -Value 0
        "AppStartup is declared disabled; $($text -join '; '); no Run entry"
    }

    Invoke-Check 'SCR2-08' {
        $scr = "$env:TEMP\Lively.scr"
        Copy-Item -LiteralPath "$InputDirectory\Lively.scr" -Destination $scr -Force
        $keys = foreach ($hive in 'HKCU:', 'HKLM:') { foreach ($node in 'SOFTWARE', 'SOFTWARE\WOW6432Node') {
            Get-ChildItem "$hive\$node\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match 'E3E43E1B|A68C1F48' }
        } }
        if ($keys) { throw "An installed copy is registered: $keys" }
        Stop-Lively
        foreach ($mode in '/s', '/c') {
            Start-Stub $scr $mode
            Start-Sleep -Seconds 6
            if (Get-Process -Name Lively -ErrorAction SilentlyContinue) { throw "'$mode' started the app although it was not running" }
        }
        Start-Package
        Wait-Core
        if (Get-Ui) { Invoke-Cli @('app', '--showApp', 'false'); $null = Wait-Cond 'the interface to close' { -not (Get-Ui) } }
        $id = (Get-Process -Name Lively).Id
        Start-Stub $scr '/c'
        $null = Wait-Cond 'the interface opened by the stub' { Get-Ui } -Seconds 60
        Start-Sleep -Seconds 2
        Save-Screen 'stub-configure'
        if ((Get-Process -Name Lively).Id -ne $id) { throw 'The running core was replaced' }
        "Not running: /s and /c start nothing. Running: /c activated $family!App and the running core opened its screensaver settings"
    }
} finally {
    Stop-Lively
    if (Test-Path "$packageData\logs") { Copy-Item "$packageData\logs" (Join-Path $OutputDirectory 'logs') -Recurse -ErrorAction SilentlyContinue }
    Write-GuestResults
}
