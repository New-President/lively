<#
.SYNOPSIS
Takes the pictures for the README of the real app on Windows 11.
.DESCRIPTION
Runs inside Windows Sandbox only (see run-sandbox-tests.ps1). The staged package needs one more
folder, 'packs', with the archives that scripts/build-wallpaper-packs.py makes. Puts every official
wallpaper on the desktop once, then opens the interface over some of them. The pictures show the
whole screen; the place of the window is in windows.json, so that it can be cut out.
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
$script:Windows = [ordered]@{}
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.IO.Compression.FileSystem
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Photo {
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int g, bool p);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
"@

function Get-Ui {
    foreach ($p in @(Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue)) {
        $w = @([Guest]::TopLevel($p.Id, $null) | Where-Object { [Guest]::IsWindowVisible($_) -and ([Guest]::RectOf($_).Right - [Guest]::RectOf($_).Left) -gt 300 }) | Select-Object -First 1
        if ($w) { return $w }
    }
}
function Open-Ui {
    param([int]$X = 170, [int]$Y = 24, [int]$Width = 1180, [int]$Height = 690)
    Invoke-Cli @('app', '--showApp', 'true')
    $w = Wait-Cond 'the interface' { Get-Ui } -Seconds 60
    $null = [Photo]::MoveWindow($w, $X, $Y, $Width, $Height, $true)
    $null = [Photo]::SetForegroundWindow($w)
    $null = Wait-Cond 'the interface to answer' { @(Get-LivelyUiaNodes -Hwnd $w).Count -gt 5 } -Seconds 30
    Start-Sleep -Seconds 3 # the pictures of the cards
}
function Click-Button {
    param([string]$Name)
    $n = Wait-Cond "'$Name' in the interface" {
        Get-LivelyUiaNodes -Hwnd (Get-Ui) | Where-Object { $_.Name -like $Name -and $_.ControlType -eq 'ControlType.Button' -and $_.Rect.Width -gt 0 } | Select-Object -First 1
    } -Seconds 20 -PollMs 400
    [Guest]::ClickAt([int]($n.Rect.X + $n.Rect.Width / 2), [int]($n.Rect.Y + $n.Rect.Height / 2))
    Start-Sleep -Milliseconds 700
}
# The pointer waits where it shows no tip and marks no card.
function Save-Photo {
    param([string]$Name)
    [Guest]::MoveTo(4, 300); Start-Sleep -Milliseconds 1500
    $w = Get-Ui
    if ($w) { $r = [Guest]::RectOf($w); $script:Windows[$Name] = @($r.Left, $r.Top, $r.Right, $r.Bottom) }
    Save-Screen $Name
}
# The desktop above the taskbar and Windows' notice, some seconds of it, for a moving picture.
function Save-Frames {
    param([string]$Name, [int]$Count = 30)
    $size = [Drawing.Size]::new(1520, 736); $frames = @(); $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($i in 1..$Count) {
        $bmp = [Drawing.Bitmap]::new($size.Width, $size.Height); $g = [Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen(0, 0, 0, 0, $size); $g.Dispose(); $frames += $bmp
        $wait = $i * 80 - $clock.ElapsedMilliseconds; if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
    }
    Write-Host "$Name`: $Count frames in $($clock.ElapsedMilliseconds) ms"
    $i = 0; foreach ($bmp in $frames) { $bmp.Save((Join-Path $script:OutputDirectory ('frame-{0}-{1:d2}.png' -f $Name, $i++))); $bmp.Dispose() }
}
function Set-Wallpaper {
    param([string]$Title)
    $dir = $script:Titles[$Title]
    if (-not $dir) { throw "No wallpaper is called '$Title': $($script:Titles.Keys -join ', ')" }
    # A new Windows reads WebView2 for the first time here, which can outlast the start limit.
    try { Invoke-Cli @('setwp', '--file', $dir) } catch { Write-Host "first try: $_"; Invoke-Cli @('setwp', '--file', $dir) }
    Start-Sleep -Seconds 8
}

try {
    # The image of the Sandbox holds a WebView2 runtime that is not registered.
    $runtime = @(Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe")[0]
    if (-not $runtime) { throw 'The guest has no WebView2 runtime' }
    $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = $runtime.DirectoryName
    $push = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications'
    if (-not (Test-Path $push)) { $null = New-Item $push }
    Set-ItemProperty $push ToastEnabled 0 -Type DWord
    $wallpapers = Join-Path $script:Library 'wallpapers'
    $null = New-Item -ItemType Directory -Path $wallpapers -Force
    foreach ($zip in @(Get-ChildItem "$PackageDirectory\bundle\wallpapers\*.zip") + @(Get-ChildItem "$PackageDirectory\packs\*.zip")) {
        [IO.Compression.ZipFile]::ExtractToDirectory($zip.FullName, $wallpapers)
    }
    $script:Titles = @{}
    foreach ($info in Get-ChildItem "$wallpapers\*\LivelyInfo.json") {
        $script:Titles[(Get-Content -LiteralPath $info.FullName -Raw -Encoding UTF8 | ConvertFrom-Json).Title] = $info.DirectoryName
    }
    $dark = @{ ApplicationTheme = 2; ControlPanelOpened = $true; AudioVolumeGlobal = 0 }

    $null = Start-Lively $dark
    Invoke-Cli @('app', '--showIcons', 'false')
    foreach ($title in @($script:Titles.Keys | Sort-Object)) {
        Invoke-Check "desktop-$title" {
            $name = $title -replace '[^A-Za-z0-9]+', '-'
            Set-Wallpaper $title
            # The pointer stirs the fluid.
            if ($title -eq 'Fluids') { foreach ($i in 0..240) { [Guest]::MoveTo([int](760 + 620 * [Math]::Sin($i / 13)), [int](370 + 300 * [Math]::Sin($i / 7.3))); Start-Sleep -Milliseconds 12 } }
            else { Save-Frames $name }
            Save-Photo "desktop-$name"; 'taken'
        }
    }
    foreach ($title in 'Parallax.js', 'Rain') {
        Invoke-Check "over-$title" { Set-Wallpaper $title; Open-Ui -X 250 -Y 60 -Width 1020 -Height 620; Save-Photo ('library-over-' + ($title -replace '[^A-Za-z0-9]+', '-')); 'taken' }
    }
    Invoke-Check 'customise' { Set-Wallpaper 'Matrix Rain Customizable'; Open-Ui; Click-Button 'Customise: Matrix*'; Start-Sleep -Seconds 1; Save-Photo 'customise'; 'taken' }
    Invoke-Cli @('app', '--showApp', 'false'); Start-Sleep -Seconds 2
    Invoke-Check 'control-panel' { Open-Ui; Click-Button 'Library'; Click-Button 'Control Panel*'; Save-Photo 'control-panel'; 'taken' }
    Invoke-Cli @('app', '--showApp', 'false'); Start-Sleep -Seconds 2
    foreach ($page in 'General', 'Performance', 'Wallpaper', 'Screensaver', 'System') {
        Invoke-Check "settings-$page" { Open-Ui; if ($page -eq 'General') { Click-Button 'Settings*' }; Click-Button $page; Save-Photo "settings-$($page.ToLowerInvariant())"; 'taken' }
    }

    $light = $dark.Clone(); $light.ApplicationTheme = 1
    Invoke-Check 'light' {
        $null = Start-Lively $light
        Set-Wallpaper 'Rain'; Open-Ui -X 250 -Y 60 -Width 1020 -Height 620; Save-Photo 'library-light'; Open-Ui
        Click-Button 'Settings*'; Save-Photo 'settings-light'; 'taken'
    }
    # As after the first start: three wallpapers are there, the others are offered.
    Invoke-Check 'offers' {
        Stop-Lively
        Remove-Item -LiteralPath $wallpapers -Recurse -Force
        [IO.Compression.ZipFile]::ExtractToDirectory("$PackageDirectory\bundle\wallpapers\0.zip", $wallpapers)
        $first = $dark.Clone(); $first.WallpaperBundleVersion = 0
        $null = Start-Lively $first
        Open-Ui; Save-Photo 'library-offers'; 'taken'
    }
} catch {
    Save-Screen 'fatal'
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    Stop-Lively
    $script:Windows | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $OutputDirectory 'windows.json') -Encoding UTF8
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    Write-LivelySandboxCompletion -OutputDirectory $OutputDirectory -Summary ([ordered]@{
        completed_at     = [DateTimeOffset]::UtcNow.ToString('o')
        candidate_hashes = (Get-LivelyCandidateHashes -PackageDirectory $PackageDirectory)
        results          = @($script:Results)
    })
    Stop-Transcript | Out-Null
}
