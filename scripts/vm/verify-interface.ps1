<#
.SYNOPSIS
The interface on Windows 10: UI-09, UI-10, UI-32, UI-36, UI-62, THEME-02, THEME-15, PROP-28, PROP-29.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1; UI-32 needs -Displays 3). Installs the
candidate, then uses the installed interface as a person does: real clicks and keys at the places
that UI Automation gives, and the colours on the screen.
Inputs: lively_installer.exe, sandbox_rpc.exe.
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
Add-Type -AssemblyName System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Face {
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int g, bool p);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongW")] public static extern int StyleOf(IntPtr h, int index);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint k, out byte a, out uint f);
}
"@
$personal = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'

function Get-Ui {
    foreach ($p in @(Get-Process -Name 'Lively.UI' -ErrorAction SilentlyContinue)) {
        $w = @([Guest]::TopLevel($p.Id, $null) | Where-Object { [Guest]::IsWindowVisible($_) -and ([Guest]::RectOf($_).Right - [Guest]::RectOf($_).Left) -gt 300 }) | Select-Object -First 1
        if ($w) { return $w }
    }
}
function Open-Ui {
    Invoke-Cli @('app', '--showApp', 'true')
    $w = Wait-Cond 'the interface' { Get-Ui } -Seconds 60
    $null = [Face]::MoveWindow($w, 40, 20, 1120, 720, $true)
    $null = [Face]::SetForegroundWindow($w)
    $null = Wait-Cond 'the interface to answer' { @(Get-LivelyUiaNodes -Hwnd $w).Count -gt 5 } -Seconds 30
    Start-Sleep -Seconds 1
    return $w
}
function Close-Ui { Invoke-Cli @('app', '--showApp', 'false'); $null = Wait-Cond 'the interface to close' { -not (Get-Ui) } -Seconds 20 }
# A visible element of the interface by name (wildcards) and, if given, control type.
function Find-Node {
    param([string]$Name, [string]$Type = '*', [int]$Seconds = 20)
    Wait-Cond "'$Name' in the interface" {
        $ui = Get-Process Lively.UI -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $ui) { return }
        foreach ($w in @([Guest]::TopLevel($ui.Id, $null) | Where-Object { [Guest]::IsWindowVisible($_) })) {
            $n = Get-LivelyUiaNodes -Hwnd $w | Where-Object { $_.Name -like $Name -and $_.ControlType -like "ControlType.$Type" -and $_.Rect.Width -gt 0 } | Select-Object -First 1
            if ($n) { return $n }
        }
    } -Seconds $Seconds -PollMs 400
}
function Test-Node { param([string]$Name, [string]$Type = '*') try { $null = Find-Node $Name $Type 1; $true } catch { $false } }
function Click-Node { param($Node) [Guest]::ClickAt([int]($Node.Rect.X + $Node.Rect.Width / 2), [int]($Node.Rect.Y + $Node.Rect.Height / 2)); Start-Sleep -Milliseconds 700 }
# The settings pages are behind the settings button, the others are always in the top bar.
function Open-Page {
    param([string]$Name)
    if ($Name -eq 'General') { Click-Node (Find-Node 'Settings*' 'Button') }
    Click-Node (Find-Node $Name 'Button')
}
function Save-Nodes { param([string]$Name) Get-LivelyUiaNodes -Hwnd (Get-Ui) | ForEach-Object { "$($_.ControlType)`t$($_.Name)`t$($_.Element.Current.HelpText)`t$($_.Rect)" } | Set-Content -Encoding UTF8 (Join-Path $OutputDirectory "nodes-$Name.txt"); Save-Screen $Name }
function Get-Settings { Get-Content -LiteralPath (Join-Path $script:Data 'Settings.json') -Raw | ConvertFrom-Json }
function Set-Theme { param([int]$Value) $ErrorActionPreference = 'Continue'; $out = & $script:Rpc set-theme $Value 2>&1; if ($LASTEXITCODE) { throw "set-theme failed: $out" } }
function Set-WindowsMode { param([int]$Light) Set-ItemProperty $personal AppsUseLightTheme $Light; $null = [Guest]::SendSettingChange('ImmersiveColorSet') }
function New-Picture {
    param([string]$Path, [int]$R, [int]$G, [int]$B)
    $bmp = [Drawing.Bitmap]::new(640, 400); $g2 = [Drawing.Graphics]::FromImage($bmp); $g2.Clear([Drawing.Color]::FromArgb($R, $G, $B)); $g2.Dispose(); $bmp.Save($Path); $bmp.Dispose()
}
# A looping two-colour GIF, a tenth of a second each, written byte by byte: .NET cannot make one.
function New-Gif {
    param([string]$Path)
    $w = 120; $h = 80; $b = [Collections.Generic.List[byte]]::new()
    $b.AddRange([Text.Encoding]::ASCII.GetBytes('GIF89a')); $b.AddRange([byte[]]($w, 0, $h, 0, 0xF6, 0, 0))
    $b.AddRange([byte[]](220, 20, 20, 20, 200, 60)); $b.AddRange([byte[]]::new(3 * 126))
    $b.AddRange([byte[]](0x21, 0xFF, 11)); $b.AddRange([Text.Encoding]::ASCII.GetBytes('NETSCAPE2.0')); $b.AddRange([byte[]](3, 1, 0, 0, 0))
    foreach ($color in 0, 1) {
        $b.AddRange([byte[]](0x21, 0xF9, 4, 0, 10, 0, 0, 0, 0x2C, 0, 0, 0, 0, $w, 0, $h, 0, 0, 7))
        # Codes of 8 bits: clear the table before it grows, 120 pixels at a time.
        foreach ($row in 1..$h) { $b.Add(121); $b.Add(0x80); $b.AddRange([byte[]](@($color) * 120)) }
        $b.AddRange([byte[]](1, 0x81, 0))
    }
    $b.Add(0x3B); [IO.File]::WriteAllBytes($Path, $b.ToArray())
}

try {
    Install-Candidate $InputDirectory
    Stop-Lively
    Set-Displays '0 0 1280 800'
    Start-EventServer

    Invoke-Check 'UI-62' {
        # As after a first installation: no data at all.
        Remove-Item -LiteralPath $script:Data -Recurse -Force -ErrorAction SilentlyContinue
        $taskbar = [Guest]::FindWindowW('Shell_TrayWnd', $null)
        $points = [Collections.Generic.List[object]]::new(); $shape = $null; $behind = $null
        $clock = [Diagnostics.Stopwatch]::StartNew(); $gone = 0
        $behind = Get-Color 640 300 2
        $core = Start-Process -FilePath $script:Core -PassThru
        while ($clock.Elapsed.TotalSeconds -lt 60) {
            $w = [Guest]::FindWindowW('STATIC', 'SplashWindow')
            if ($w -eq [IntPtr]::Zero -or -not [Guest]::IsWindowVisible($w)) { if ($shape) { $gone = $clock.Elapsed.TotalSeconds; break }; continue }
            $r = [Guest]::RectOf($w)
            if (-not $shape) { $shape = [pscustomobject]@{ Rect = $r; Style = [Face]::StyleOf($w, -20); Pid = [Guest]::PidOf($w) } }
            $strip = Get-Screen $r.Left ($r.Bottom - 26) 300 1; $green = @(0..299 | Where-Object { $p = $strip.GetPixel($_, 0); $p.G -gt 140 -and $p.R -lt 60 -and $p.B -lt 90 }); $strip.Dispose()
            $points.Add([pscustomobject]@{ T = [Math]::Round($clock.Elapsed.TotalSeconds, 3); Color = (Get-Color ($r.Left + 150) ($r.Top + 60) 2) -join ','; Bar = $(if ($green.Count) { $green[0] } else { -1 }) })
            if ($points.Count -eq 4) { Save-Screen 'splash' }
        }
        $points | Export-Csv -NoTypeInformation (Join-Path $OutputDirectory 'splash.csv')
        if (-not $shape) { throw 'No splash window appeared' }
        if ($shape.Pid -ne $core.Id) { throw 'The splash is not a window of the core' }
        $r = $shape.Rect
        if (($r.Right - $r.Left) -ne 300 -or ($r.Bottom - $r.Top) -ne 300) { throw "The splash is $r" }
        if (-not ($shape.Style -band 0x8)) { throw 'Not topmost' }
        # A tool window has no taskbar button.
        if (-not ($shape.Style -band 0x80) -or ($shape.Style -band 0x40000)) { throw "It has a taskbar button (style $('{0:X}' -f $shape.Style))" }
        $bars = @($points | Where-Object Bar -GE 0 | ForEach-Object Bar | Sort-Object -Unique)
        if ($bars.Count -lt 3) { throw "The busy bar does not move: $($bars -join ', ')" }
        $full = $points[0].Color
        $fading = @($points | Where-Object { -not (Test-Near ($_.Color -split ',') ($full -split ',') 4) })
        if (-not $fading.Count) { throw 'It did not fade out' }
        $out = [Math]::Round($gone - $fading[0].T, 2)
        $text = "300x300 at $r, topmost, no taskbar button, busy bar at $($bars.Count) places, full picture from the first look on, fade-out about $out s"
        # The original starts it with SplashWindow(0, 500): no fade-in, 500 ms fade-out.
        if ($out -lt 0.3 -or $out -gt 0.75) { throw $text }
        $text
    }

    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
    foreach ($d in @(Get-ChildItem "$script:Library\wallpapers" -Directory)) { Remove-Item $d.FullName -Recurse -Force }
    $red = New-PageWallpaper 'red' 'rgb(200,30,30)'
    $blue = New-PageWallpaper 'blue' 'rgb(40,60,200)'
    # The display map shows the thumbnails.
    foreach ($one in @($red, 200, 30, 30), @($blue, 40, 60, 200)) {
        New-Picture (Join-Path $one[0] 'thumb.png') $one[1] $one[2] $one[3]
        $path = Join-Path $one[0] 'LivelyInfo.json'; $info = Get-Content $path -Raw | ConvertFrom-Json; $info.Thumbnail = 'thumb.png'
        [IO.File]::WriteAllText($path, ($info | ConvertTo-Json))
    }

    Invoke-Check 'UI-10' {
        Stop-Lively
        $null = Start-Lively @{ ControlPanelOpened = $false }
        $null = Open-Ui
        if (Test-Node 'Control Panel' 'Group') { throw 'The tip is there before a wallpaper was set' }
        Click-Node (Find-Node 'red' 'ListItem')
        $tip = Find-Node 'Control Panel' 'Group' 30
        $button = Find-Node 'Control Panel*' 'Button'
        Save-Nodes 'tip'
        $middle = $button.Rect.X + $button.Rect.Width / 2
        if ($tip.Rect.Y -lt $button.Rect.Bottom -or $tip.Rect.Y - $button.Rect.Bottom -gt 20 -or $middle -lt $tip.Rect.X -or $middle -gt $tip.Rect.Right) { throw "The tip at $($tip.Rect) does not point at the button at $($button.Rect)" }
        if (-not (Get-Settings).ControlPanelOpened) { throw 'It was not remembered' }
        Close-Ui
        $null = Open-Ui
        Click-Node (Find-Node 'blue' 'ListItem')
        Start-Sleep -Seconds 4
        if (Test-Node 'Control Panel' 'Group') { throw 'The tip came again' }
        Stop-Lively
        "After the first wallpaper the tip stood right below the Control Panel button ($($tip.Rect) under $($button.Rect)); not before, and not again in a new window with another wallpaper"
    }

    # How far the button's picture rises: the highest row above it that changes. The badge is further right.
    function Watch-Button {
        param($Rect, [scriptblock]$Do)
        $x = [int]$Rect.X + 6; $y = [int]$Rect.Y + 5; $rest = Get-Screen $x $y 20 7
        & $Do
        $clock = [Diagnostics.Stopwatch]::StartNew(); $best = 0; $time = 0; $first = 0
        while ($clock.ElapsedMilliseconds -lt 9000) {
            $now = Get-Screen $x $y 20 7; $moved = 0
            foreach ($row in 0..6) { $p = $now.GetPixel(10, $row); $q = $rest.GetPixel(10, $row); if ([Math]::Abs($p.R - $q.R) + [Math]::Abs($p.G - $q.G) + [Math]::Abs($p.B - $q.B) -gt 6) { $moved = 7 - $row; break } }
            $now.Dispose()
            if ($moved -gt $best) { $best = $moved }
            if ($moved) { if (-not $first) { $first = $clock.ElapsedMilliseconds }; $time = $clock.ElapsedMilliseconds - $first }
            elseif ($first -and $clock.ElapsedMilliseconds - $first - $time -gt 600) { break }
        }
        return [pscustomobject]@{ Pixels = $best; Milliseconds = $time }
    }
    Invoke-Check 'UI-09' {
        Set-Displays '0 0 1280 800', '1280 0 1024 768'
        Stop-Lively
        $null = Start-Lively @{ ControlPanelOpened = $true }
        $null = Open-Ui
        $text = [Collections.Generic.List[string]]::new()
        $wrong = [Collections.Generic.List[string]]::new()
        $none = Find-Node 'Control Panel' 'Button'
        [Guest]::SetCursorPos(900, 780) | Out-Null
        function Test-Step {
            param([string]$What, [int]$Count, [scriptblock]$Do)
            $button = Find-Node 'Control Panel*' 'Button'
            $moved = Watch-Button $button.Rect $Do
            $name = if ($Count) { "Control Panel, $Count Active Wallpaper(s)" } else { 'Control Panel' }
            $null = Find-Node $name 'Button' 15
            # One bounce lasts 0.7 s, of which the highest 0.5 s are seen here.
            if ($moved.Pixels -lt 3 -or $moved.Milliseconds -gt 750) { $wrong.Add("$What`: the button moved $($moved.Pixels) pixels for $($moved.Milliseconds) ms, expected one bounce") }
            $text.Add("$What`: count $Count, moved $($moved.Pixels) px for $($moved.Milliseconds) ms")
        }
        Test-Step 'first display' 1 { Invoke-Cli @('setwp', '--file', $red, '--monitor', '1') }
        Test-Step 'second display' 2 { Invoke-Cli @('setwp', '--file', $blue, '--monitor', '2') }
        # The tooltip, over the resting pointer.
        $button = Find-Node 'Control Panel*' 'Button'
        [Guest]::SetCursorPos([int]($button.Rect.X + 30), [int]($button.Rect.Y + 12)) | Out-Null; Start-Sleep -Milliseconds 300
        [Guest]::SetCursorPos([int]($button.Rect.X + 32), [int]($button.Rect.Y + 14)) | Out-Null; Start-Sleep -Seconds 2
        Save-Nodes 'badge-tooltip'
        $tip = Test-Node "Control Panel`n2 Active Wallpaper(s)" 'Text'
        [Guest]::SetCursorPos(900, 780) | Out-Null; Start-Sleep -Seconds 1
        if (-not $tip) { $wrong.Add('no tooltip "2 Active Wallpaper(s)"') }
        Test-Step 'closing one' 1 { Invoke-Cli @('closewp', '--monitor', '2') }
        Test-Step 'closing the last' 0 { Invoke-Cli @('closewp', '--monitor', '-1') }
        Invoke-Cli @('app', '--layout', 'span'); Start-Sleep -Seconds 1
        Test-Step 'span' 1 { Invoke-Cli @('setwp', '--file', $red) }
        Invoke-Cli @('closewp', '--monitor', '-1'); Start-Sleep -Seconds 2
        Invoke-Cli @('app', '--layout', 'duplicate'); Start-Sleep -Seconds 1
        # As in the original (MainWindow.xaml.cs:87): one bounce, not one for each copy.
        Test-Step 'the first one in duplicate' 2 { Invoke-Cli @('setwp', '--file', $red) }
        Test-Step 'another one in duplicate' 2 { Invoke-Cli @('setwp', '--file', $blue) }
        Save-Nodes 'badge-duplicate'
        if ($wrong.Count) { throw "$($wrong -join '; '). All steps: $($text -join '; ')" }
        $text -join '; '
    }

    Invoke-Check 'UI-32' {
        # One display above and one to the left of the primary one.
        Set-Displays '0 0 1280 800', '1280 0 1024 768', '2304 0 800 600'
        $screens = @([Guest]::Displays() | Where-Object { -not $_.Primary })
        $moved = [Guest]::MoveDisplays(@($screens[0].Name, $screens[1].Name), @(-1024, 200), @(40, -600)); if ($moved) { throw $moved }
        Start-Sleep -Seconds 3
        $monitors = @([Guest]::Monitors())
        if ($monitors.Count -ne 3 -or -not @($monitors | Where-Object Left -LT 0).Count -or -not @($monitors | Where-Object Top -LT 0).Count) { throw "Displays: $($monitors -join '; ')" }
        Stop-Lively
        $null = Start-Lively @{ ControlPanelOpened = $true }
        foreach ($m in @(1, $red), @(2, $blue), @(3, $red)) { Invoke-Cli @('setwp', '--file', $m[1], '--monitor', "$($m[0])"); Start-Sleep -Seconds 3 }
        $null = Open-Ui
        Open-Page 'Control Panel*'
        Start-Sleep -Seconds 2
        Save-Nodes 'display-map'
        $tiles = @(Get-LivelyUiaNodes -Hwnd (Get-Ui) | Where-Object { $_.Name -match '^[123]$' -and $_.ControlType -match 'Button|CheckBox' -and $_.Rect.Width -gt 20 } | Select-Object -First 3)
        if ($tiles.Count -ne 3) { throw "$($tiles.Count) displays are drawn" }
        $box = @{ Left = ($tiles.Rect.X | Measure-Object -Minimum).Minimum; Top = ($tiles.Rect.Y | Measure-Object -Minimum).Minimum; Right = ($tiles.Rect.Right | Measure-Object -Maximum).Maximum }
        $all = @{ Left = ($monitors.Left | Measure-Object -Minimum).Minimum; Top = ($monitors.Top | Measure-Object -Minimum).Minimum; Right = ($monitors.Right | Measure-Object -Maximum).Maximum }
        $scale = ($box.Right - $box.Left) / ($all.Right - $all.Left)
        $used = @{}; $text = [Collections.Generic.List[string]]::new()
        foreach ($tile in $tiles) {
            # The display whose place and size this tile has, within three pixels.
            $match = @($monitors | Where-Object {
                [Math]::Abs($tile.Rect.X - $box.Left - ($_.Left - $all.Left) * $scale) -le 3 -and [Math]::Abs($tile.Rect.Y - $box.Top - ($_.Top - $all.Top) * $scale) -le 3 -and
                [Math]::Abs($tile.Rect.Width - ($_.Right - $_.Left) * $scale) -le 3 -and [Math]::Abs($tile.Rect.Height - ($_.Bottom - $_.Top) * $scale) -le 3 })
            if ($match.Count -ne 1) { throw "Tile $($tile.Name) at $($tile.Rect) fits no display ($($monitors -join '; '))" }
            $used["$($match[0])"] = 1
            # Away from the map: the tooltip of the last tile covers its neighbours.
            [Guest]::MoveTo(900, 780); Start-Sleep -Seconds 1
            $color = Get-Color ([int]($tile.Rect.X + $tile.Rect.Width / 2)) ([int]($tile.Rect.Y + $tile.Rect.Height / 2)) 4
            if (-not ((Test-Near $color @(200, 30, 30) 30) -or (Test-Near $color @(40, 60, 200) 30))) { throw "Tile $($tile.Name) shows $($color -join ','), not its wallpaper" }
            # The pin at the lower left is white on the picture, on the primary display only.
            $pin = Get-Screen ([int]$tile.Rect.X + 5) ([int]$tile.Rect.Bottom - 19) 14 14; $light = 0
            foreach ($x in 0..13) { foreach ($y in 0..13) { $p = $pin.GetPixel($x, $y); if ($p.R -gt 180 -and $p.G -gt 180 -and $p.B -gt 180) { $light++ } } }
            $primary = $match[0].Left -eq 0 -and $match[0].Top -eq 0
            if (($light -gt 8) -ne $primary) { throw "Tile $($tile.Name) for $($match[0]): $light white pixels where the pin is, primary $primary" }
            [Guest]::SetCursorPos([int]($tile.Rect.X + $tile.Rect.Width / 2), [int]($tile.Rect.Y + $tile.Rect.Height / 2)) | Out-Null; Start-Sleep -Milliseconds 300
            [Guest]::SetCursorPos([int]($tile.Rect.X + $tile.Rect.Width / 2 + 2), [int]($tile.Rect.Y + $tile.Rect.Height / 2)) | Out-Null; Start-Sleep -Seconds 2
            Save-Nodes "display-tooltip-$($tile.Name)"
            $size = "$($match[0].Right - $match[0].Left)x$($match[0].Bottom - $match[0].Top)"
            $tip = @(Get-LivelyUiaNodes -Hwnd (Get-Ui) | Where-Object { $_.Name -like "*$size*" -and $_.Name -like '*DISPLAY*' })[0]
            if (-not $tip) { throw "No tooltip with $size over tile $($tile.Name)" }
            $text.Add("$($tile.Name) = $($match[0])$(if ($primary) { ' (pin)' }), tooltip '$($tip.Name -replace '\s+', ' ')'")
        }
        if ($used.Count -ne 3) { throw 'Two tiles stand for the same display' }
        $text -join '; '
    }

    Invoke-Check 'UI-36' {
        Set-Displays '0 0 1280 800'
        Stop-Lively
        $dir = New-PageWallpaper 'animated' 'rgb(90,90,90)'
        New-Gif (Join-Path $dir 'preview.gif'); New-Picture (Join-Path $dir 'thumb.png') 60 60 160
        $info = Get-Content (Join-Path $dir 'LivelyInfo.json') -Raw | ConvertFrom-Json; $info.Preview = 'preview.gif'; $info.Thumbnail = 'thumb.png'
        [IO.File]::WriteAllText((Join-Path $dir 'LivelyInfo.json'), ($info | ConvertTo-Json))
        $null = Start-Lively @{ ControlPanelOpened = $true; UIMode = 0 }
        $null = Open-Ui
        # Colours in the middle of the card's picture while the pointer rests on it.
        function Get-CardColors {
            Open-Page 'Library'
            $card = Find-Node 'animated' 'ListItem'
            [Guest]::SetCursorPos(900, 780) | Out-Null; Start-Sleep -Milliseconds 800
            $x = [int]($card.Rect.X + 60); $y = [int]($card.Rect.Y + 70)
            $still = (Get-Color $x $y 2) -join ','
            [Guest]::SetCursorPos($x - 20, $y + 20) | Out-Null; Start-Sleep -Milliseconds 100; [Guest]::SetCursorPos($x - 22, $y + 22) | Out-Null
            $seen = @{}; $until = [DateTime]::Now.AddSeconds(4)
            while ([DateTime]::Now -lt $until) { $seen[(Get-Color $x $y 2) -join ','] = 1; Start-Sleep -Milliseconds 30 }
            return [pscustomobject]@{ Still = $still; Seen = @($seen.Keys) }
        }
        $on = Get-CardColors
        Save-Nodes 'card-animated'
        # The two pictures of the animation; the still one is blue.
        if (@($on.Seen | Where-Object { $_ -ne $on.Still }).Count -lt 2) { throw "With animations the hovered card shows only $($on.Seen -join ' ')" }
        Open-Page 'General'
        Save-Nodes 'general'
        Click-Node (Find-Node 'User interface*' '[BC]*' 5)
        $null = Wait-Cond 'UIMode lite to be saved' { (Get-Settings).UIMode -eq 1 } -Seconds 10
        $off = Get-CardColors
        Save-Nodes 'card-still'
        if (@($off.Seen).Count -ne 1 -or $off.Seen[0] -ne $off.Still) { throw "With animations off the hovered card shows $($off.Seen -join ' ')" }
        "Hovered card with animations: $($on.Seen.Count) colours; after switching them off in General (UIMode 1 saved) only $($off.Still)"
    }

    # The most common colour of the page's free part.
    function Get-PageColor {
        $r = [Guest]::RectOf((Get-Ui)); $bmp = Get-Screen ($r.Left + 20) ($r.Bottom - 90) 160 60; $count = @{}
        for ($x = 0; $x -lt 160; $x += 4) { for ($y = 0; $y -lt 60; $y += 4) { $p = $bmp.GetPixel($x, $y); $k = "$($p.R),$($p.G),$($p.B)"; $count[$k] = 1 + $count[$k] } }
        $bmp.Dispose(); $top = $count.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1
        return [pscustomobject]@{ Color = [int[]]($top.Key -split ','); Kinds = $count.Count }
    }
    Invoke-Check 'THEME-02' {
        Set-Displays '0 0 1280 800'
        Stop-Lively
        Set-WindowsMode 1
        $null = Start-Lively @{ ControlPanelOpened = $true; ApplicationTheme = 1 }
        $null = Open-Ui
        $text = foreach ($case in @('Light, Windows light', 1, 1, $true), @('Light, Windows dark', 1, 0, $true), @('Dark, Windows dark', 2, 0, $false), @('Dark, Windows light', 2, 1, $false), @('System, Windows light', 0, 1, $true), @('System, Windows dark', 0, 0, $false), @('System, Windows light again', 0, 1, $true)) {
            Set-WindowsMode $case[2]; Set-Theme $case[1]
            # As in the original, another theme of the app restarts the interface.
            try { $null = Wait-Cond 'the palette' { if (-not (Get-Ui)) { return $false }; $script:Seen = (Get-PageColor).Color; Test-Near $script:Seen $(if ($case[3]) { 250, 250, 250 } else { 28, 28, 28 }) 6 } -Seconds 30 }
            catch { Save-Screen 'palette-wrong'; throw "$($case[0]): the page is $($script:Seen -join ',')" }
            Save-Screen "palette-$($case[0] -replace '\W+', '-')"
            "$($case[0]) $($script:Seen -join ',')"
        }
        "The open window's page colour: $($text -join '; ')"
    }
    # Default is the plain material; a custom picture is that material mixed with the picture.
    function Get-Backdrop {
        param([int]$Theme, [int]$Background, [string]$Picture)
        Stop-Lively
        $null = Start-Lively @{ ControlPanelOpened = $true; ApplicationTheme = $Theme; ApplicationThemeBackground = $Background; ApplicationThemeBackgroundPath = $Picture }
        $null = Open-Ui; Start-Sleep -Seconds 2
        $seen = Get-PageColor
        Save-Screen "backdrop-$Theme-$(if ($Picture) { [IO.Path]::GetFileNameWithoutExtension($Picture) } else { 'default' })"
        return $seen
    }
    # A theme of the user is a folder with a picture and its description, as the interface makes it.
    function New-Theme {
        param([string]$Name, [int]$R, [int]$G, [int]$B)
        $folder = Join-Path $script:Data "themes\$Name"
        $null = New-Item -ItemType Directory -Path $folder -Force
        New-Picture (Join-Path $folder "$Name.png") $R $G $B
        [IO.File]::WriteAllText((Join-Path $folder 'theme.json'), (@{ Name = $Name; Description = ''; File = "$Name.png"; Preview = "$Name.png"; Type = 0 } | ConvertTo-Json))
        return $folder
    }
    $bright = New-Theme 'bright' 250 220 40; $dark = New-Theme 'dark' 10 30 90
    # Mica itself needs Windows 11: sandbox-verify-win11.ps1 checks THEME-14 there.
    Invoke-Check 'PLAIN-BACKDROP' {
        $light = Get-Backdrop 1 0 ''; $black = Get-Backdrop 2 0 ''
        if ($light.Kinds -ne 1 -or $black.Kinds -ne 1) { throw "The page is not plain: $($light.Kinds) and $($black.Kinds) colours" }
        if (([Collections.Generic.HashSet[int]]$light.Color).Count -gt 2 -or $light.Color[0] -lt 220 -or $black.Color[0] -gt 60) { throw "Light $($light.Color -join ','), dark $($black.Color -join ',')" }
        "Without a theme the page is plain: light $($light.Color -join ','), dark $($black.Color -join ',')"
    }
    Invoke-Check 'THEME-15' {
        $text = foreach ($theme in 1, 2) {
            $plain = (Get-Backdrop $theme 0 '').Color
            foreach ($p in @($bright, @(250, 220, 40)), @($dark, @(10, 30, 90))) {
                $seen = (Get-Backdrop $theme 3 $p[0]).Color
                # The overlay lets the picture through: between the plain page and the picture, on the same line.
                $part = @(0..2 | ForEach-Object { $d = $p[1][$_] - $plain[$_]; if ([Math]::Abs($d) -gt 40) { ($seen[$_] - $plain[$_]) / $d } })
                $low = ($part | Measure-Object -Minimum).Minimum; $high = ($part | Measure-Object -Maximum).Maximum
                if ($low -lt 0.1 -or $high -gt 0.6 -or $high - $low -gt 0.08) { throw "Theme $theme with $([IO.Path]::GetFileName($p[0])): plain $($plain -join ','), now $($seen -join ',')" }
                # Contrast of the title, whose pixels are the farthest from the page.
                $title = Find-Node 'Library' 'Button'
                $light = { param($c) $v = @($c | ForEach-Object { $s = $_ / 255; if ($s -le 0.04045) { $s / 12.92 } else { [Math]::Pow(($s + 0.055) / 1.055, 2.4) } }); 0.2126 * $v[0] + 0.7152 * $v[1] + 0.0722 * $v[2] }
                $bmp = Get-Screen ([int]$title.Rect.X) ([int]$title.Rect.Y) 100 ([int]$title.Rect.Height); $back = & $light $seen; $best = 0
                for ($x = 0; $x -lt 100; $x++) { for ($y = 0; $y -lt $bmp.Height; $y++) { $q = $bmp.GetPixel($x, $y); $l = & $light @($q.R, $q.G, $q.B); $ratio = ([Math]::Max($l, $back) + 0.05) / ([Math]::Min($l, $back) + 0.05); if ($ratio -gt $best) { $best = $ratio } } }
                $bmp.Dispose()
                if ($best -lt 4.5) { throw "Theme $theme with $([IO.Path]::GetFileName($p[0])): contrast of the text only $([Math]::Round($best, 1))" }
                "$(if ($theme -eq 1) { 'light' } else { 'dark' }) with $([IO.Path]::GetFileName($p[0])): $($seen -join ',') ($([int]($low * 100)) % picture), text contrast $([Math]::Round($best, 1)):1"
            }
        }
        $text -join '; '
    }

    function Open-ColorControl {
        Set-Displays '0 0 1280 800'
        Stop-Lively
        $script:Page = New-PageWallpaper 'colorful' 'rgb(90,90,90)'
        [IO.File]::WriteAllText((Join-Path $script:Page 'LivelyProperties.json'), '{"tint":{"text":"Tint","type":"color","value":"#336699"}}')
        Add-Content -LiteralPath (Join-Path $script:Page 'index.html') -Value '<script>function livelyPropertyListener(n,v){send("property "+n+" "+v);if(n=="tint")document.body.style.background=v}</script>'
        Remove-Item "$script:Library\SaveData" -Recurse -Force -ErrorAction SilentlyContinue
        $null = Start-Lively @{ ControlPanelOpened = $true }
        Invoke-Cli @('setwp', '--file', $script:Page)
        $null = Wait-Cond 'the page to get its colour' { @(Get-Events | Where-Object { $_ -like 'colorful property tint*' }).Count } -Seconds 40
        $null = Open-Ui
        Open-Page 'Control Panel*'
        Click-Node (Find-Node 'Customise' 'Button')
        $null = Find-Node 'Color* RGB' 'Button'
        Clear-Events
    }
    function Get-LastTint { (@(Get-Events | Where-Object { $_ -like 'colorful property tint*' })[-1] -split ' ')[-1] }
    Invoke-Check 'PROP-28' {
        Open-ColorControl
        Click-Node (Find-Node 'Color Tint' 'Button')
        Save-Nodes 'colour-picker'
        $field = Find-Node 'Tint' 'Slider'; $hue = Find-Node 'Color' 'Slider'; $hex = Find-Node 'Hex' 'Edit'
        $sliders = @(foreach ($w in [Guest]::TopLevel(@(Get-Process Lively.UI)[0].Id, $null)) { if ([Guest]::IsWindowVisible($w)) { Get-LivelyUiaNodes -Hwnd $w | Where-Object { $_.ControlType -eq 'ControlType.Slider' -and $_.Rect.Width -gt 0 } } })
        if (@($sliders | Where-Object { $_.Name -match 'alpha|opacity' }).Count) { throw 'There is an alpha control' }
        # Top right corner of the field: the full colour. Then the hue at two thirds: blue.
        [Guest]::ClickAt([int]($field.Rect.Right - 2), [int]($field.Rect.Y + 1)); Start-Sleep -Seconds 1; $full = Get-LastTint
        [Guest]::ClickAt([int]($hue.Rect.X + 8 + ($hue.Rect.Width - 16) * 0.6667), [int]($hue.Rect.Y + 8)); Start-Sleep -Seconds 1; $turned = Get-LastTint
        [Guest]::ClickAt([int]($hex.Rect.X + 30), [int]($hex.Rect.Y + $hex.Rect.Height / 2)); [Windows.Forms.SendKeys]::SendWait('^a{#}11AA33{ENTER}'); Start-Sleep -Seconds 1; $typed = Get-LastTint
        $shown = Get-Color 1240 300
        if ($full -notmatch '^#0[0-3]' -or $turned -notmatch '^#0[0-4]0[0-4]F[A-F]$' -or $typed -ne '#11AA33' -or -not (Test-Near $shown @(17, 170, 51))) { throw "Field gave $full, hue $turned, hex $typed, the wallpaper shows $($shown -join ',')" }
        $edits = @(foreach ($w in [Guest]::TopLevel(@(Get-Process Lively.UI)[0].Id, $null)) { if ([Guest]::IsWindowVisible($w)) { Get-LivelyUiaNodes -Hwnd $w | Where-Object { $_.ControlType -match 'Edit|Spinner' -and $_.Rect.Width -gt 0 } } })
        $works = "The field gave $full, the hue slider $turned and the hex input $typed, each at once on the wallpaper; no alpha control"
        if ($edits.Count -lt 4) { throw "No channel inputs (only: $(($edits.Name | Sort-Object -Unique) -join ', ')). The rest works: $works" }
        $works
    }
    Invoke-Check 'PROP-29' {
        Open-ColorControl
        # Wide enough for the card to stand beside the other program, not over it.
        Set-Displays '0 0 1600 900'
        # Another program: one colour, and it writes down every click and key it gets.
        $log = Join-Path $env:TEMP 'other-app.log'; Set-Content $log ''
        $other = Join-Path $env:TEMP 'other-app.ps1'
        Set-Content $other "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; `$f = [Windows.Forms.Form]@{ Text = 'Other app'; FormBorderStyle = 'None'; StartPosition = 'Manual'; Left = 1170; Top = 300; Width = 60; Height = 300; TopMost = `$true; KeyPreview = `$true; BackColor = [Drawing.Color]::FromArgb(12, 200, 100) }; foreach (`$e in 'MouseDown', 'MouseUp') { `$f.`"Add_`$e`"({ Add-Content '$log' `"mouse `$(`$_.Button)`" }) }; `$f.Add_KeyDown({ Add-Content '$log' 'key' }); [Windows.Forms.Application]::Run(`$f)"
        $process = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $other"
        try {
            $null = Wait-Cond 'the other program' { Test-Near (Get-Color 1200 400) @(12, 200, 100) 2 } -Seconds 20
            $text = foreach ($way in 'right', 'key', 'left') {
                Clear-Events
                Click-Node (Find-Node 'Color* RGB' 'Button')
                [Guest]::MoveTo(1200, 420); Start-Sleep -Milliseconds 200; [Guest]::MoveTo(1204, 424); Start-Sleep -Milliseconds 700
                $main = Get-Ui
                $card = @([Guest]::TopLevel(@(Get-Process Lively.UI)[0].Id, $null) | Where-Object { [Guest]::IsWindowVisible($_) -and $_ -ne $main -and [Guest]::RectOf($_).Right - [Guest]::RectOf($_).Left -gt 20 })
                if ($card.Count -ne 1) { throw "$way`: $($card.Count) eye-dropper windows: $(($card | ForEach-Object { "$([Guest]::ClassOf($_)) $([Guest]::RectOf($_))" }) -join '; ')" }
                # The card stands beside the pointer; its swatch has the colour under the pointer.
                $r = [Guest]::RectOf($card[0]); $words = "card at $r"
                if ($r.Left -lt 1204 -or $r.Left -gt 1254 -or $r.Top -lt 424 -or $r.Top -gt 474) { throw "$way`: $words, the pointer at 1204,424" }
                $swatch = Get-Color ($r.Left + 24) ($r.Top + 30) 4
                if (-not (Test-Near $swatch @(12, 200, 100) 2)) { throw "$way`: the swatch is $($swatch -join ',')" }
                Save-Screen "eyedropper-$way"
                if ($way -eq 'right') { [Guest]::RightClickAt(1204, 424) } elseif ($way -eq 'left') { [Guest]::ClickAt(1204, 424) } else { [Guest]::Press(0x41, $false, $false); [Guest]::Press(0x41, $false, $true) }
                Start-Sleep -Seconds 2
                $still = [Guest]::IsWindowVisible($card[0])
                if ($still) { throw "$way`: the eye-dropper is still there" }
                $tint = @(Get-Events | Where-Object { $_ -like 'colorful property tint*' })
                if ($way -eq 'left' -and (Get-LastTint) -ne '#0CC864') { throw "A left click gave '$($tint -join ', ')', expected #0CC864" }
                if ($way -ne 'left' -and $tint.Count) { throw "Cancelling with $way changed the colour: $($tint -join ', ')" }
                # Only clicks are held back, as in the original: its hook handles the mouse alone.
                $got = @(Get-Content $log | Where-Object { $_ -like 'mouse*' })
                if ($got.Count) { throw "$way reached the other program: $($got -join ', ')" }
                "$way ($words)"
            }
            # The program does log a click when no eye-dropper is open.
            [Guest]::ClickAt(1204, 424)
            $null = Wait-Cond 'the click in the log of the other program' { @(Get-Content $log) -contains 'mouse Left' } -Seconds 20
            Start-Sleep -Milliseconds 500
            $got = @(Get-Content $log | Where-Object { $_ -like 'mouse*' })
            if ($got.Count -ne 2) { throw "One click without an eye-dropper gave the other program: $($got -join ', ')" }
        } finally { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
        "Right click and a key cancelled, a left click gave #0CC864; the other program got none of the clicks. The text rgb(r, g, b) is in the pictures eyedropper-*. $($text -join '; ')"
    }
} catch {
    Save-Screen 'fatal'
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    Stop-Lively
    Set-ItemProperty $personal AppsUseLightTheme 1
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    if ($script:Events) { Get-Events | Set-Content -LiteralPath (Join-Path $OutputDirectory 'events.log') -Encoding UTF8 }
    Write-GuestResults
}
