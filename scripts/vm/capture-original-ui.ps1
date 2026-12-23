<#
.SYNOPSIS
Pictures and measurements of the original Lively's interface on Windows 10, in the dark and the light theme.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). Installs the original alone and works its
interface with the mouse. For each view it saves <theme>-<name>.png and <theme>-<name>.txt. The text
is the UI Automation tree: type, name, class, id and rectangle, counted in pixels from the upper left
corner of the picture. Nothing is signed in to, bought, shared or deleted.
Inputs: upstream.exe, webview-offline.exe. Two displays.
.EXAMPLE
pwsh -File scripts/vm/run-guest.ps1 -Vmx D:\vm\win10\win10.vmx -Script capture-original-ui.ps1 -Files upstream.exe,webview-offline.exe -Displays 2 -OutputDirectory .runs/original-ui
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Core = ''
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public struct Area { public int Left, Top, Right, Bottom; public override string ToString() { return Left + "," + Top + " " + (Right - Left) + "x" + (Bottom - Top); } }
public static class Shot {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [StructLayout(LayoutKind.Sequential)] struct IconId { public int Size; public IntPtr Window; public uint Id; public Guid Item; }
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref IconId i, out Area r);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, uint a, out Area r, int n);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Area r);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int g, uint f);
    /// What is seen of a window, without the invisible border Windows keeps for resizing.
    public static Area Seen(IntPtr h) { Area r; if (DwmGetWindowAttribute(h, 9, out r, 16) != 0) GetWindowRect(h, out r); return r; }
    public static Area Outer(IntPtr h) { Area r; GetWindowRect(h, out r); return r; }
    /// The tray icon of a process: Windows is asked for each of its windows and the first numbers.
    public static Area TrayIcon(uint pid) {
        var found = new Area();
        EnumWindows((h, x) => {
            uint p; GetWindowThreadProcessId(h, out p); if (p != pid) return true;
            for (uint id = 0; id < 12; id++) {
                var i = new IconId { Size = Marshal.SizeOf(typeof(IconId)), Window = h, Id = id }; Area r;
                if (Shell_NotifyIconGetRect(ref i, out r) == 0 && r.Right > r.Left) { found = r; return false; }
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@

# The whole tree in one question, so that it is one moment and does not take minutes.
$cache = [Windows.Automation.CacheRequest]::new()
$cache.TreeScope = 'Subtree'; $cache.TreeFilter = [Windows.Automation.Automation]::RawViewCondition
foreach ($p in 'Name', 'ControlType', 'BoundingRectangle', 'ClassName', 'AutomationId', 'IsEnabled', 'IsOffscreen') { $cache.Add([Windows.Automation.AutomationElement]::"${p}Property") }
$cache.Add([Windows.Automation.ScrollPatternIdentifiers]::Pattern)
function Get-Nodes {
    param([IntPtr[]]$Window)
    $list = [Collections.Generic.List[object]]::new()
    function Add-Node { param($Element, [int]$Depth)
        $c = $Element.Cached
        $list.Add([pscustomobject]@{ Depth = $Depth; Type = ($c.ControlType.ProgrammaticName -replace '^ControlType\.', ''); Name = "$($c.Name)"; Class = "$($c.ClassName)"; Id = "$($c.AutomationId)"; Rect = $c.BoundingRectangle; Enabled = $c.IsEnabled; Hidden = $c.IsOffscreen; Element = $Element })
        foreach ($child in $Element.CachedChildren) { Add-Node $child ($Depth + 1) }
    }
    foreach ($w in $Window) { try { Add-Node ([Windows.Automation.AutomationElement]::FromHandle($w).GetUpdatedCache($cache)) 0 } catch { Write-Host "  tree of $w`: $($_.Exception.Message)" } }
    return , $list.ToArray()
}
function Get-UiProcess { @(Get-Process 'Lively.UI.WinUI' -ErrorAction SilentlyContinue)[0] }
# The main window first, then menus and tips that are windows of their own.
function Get-UiWindows {
    $p = Get-UiProcess; if (-not $p) { return @() }
    $all = @([Guest]::TopLevel($p.Id, $null) | Where-Object { [Guest]::IsWindowVisible($_) } | Where-Object { $r = [Shot]::Outer($_); $r.Right - $r.Left -gt 4 -and $r.Bottom - $r.Top -gt 4 })
    return @($all | Sort-Object { $r = [Shot]::Outer($_); - (($r.Right - $r.Left) * ($r.Bottom - $r.Top)) })
}
function Get-UiNodes { return , (Get-Nodes @(Get-UiWindows)) }
function Test-Shown { param($Node) -not $Node.Rect.IsEmpty -and $Node.Rect.Width -gt 2 -and $Node.Rect.Height -gt 2 -and -not $Node.Hidden }
# The first shown node that fits, within some seconds.
function Find-Node {
    param([string]$What, [scriptblock]$Where, [int]$Seconds = 12)
    try { return Wait-Cond $What { @((Get-UiNodes) | Where-Object { (Test-Shown $_) -and (& $Where $_) })[0] } -Seconds $Seconds -PollMs 300 }
    catch { throw "Not found: $What" }
}
function Click-Node { param($Node, [switch]$Right)
    $x = [int]($Node.Rect.X + $Node.Rect.Width / 2); $y = [int]($Node.Rect.Y + $Node.Rect.Height / 2)
    if ($Right) { [Guest]::RightClickAt($x, $y) } else { [Guest]::ClickAt($x, $y) }
}
# Where the pointer changes nothing: outside every window of the app.
function Move-Away { [Guest]::MoveTo(1500, 20) }
function Press-Escape { [Guest]::Press(0x1B, $false, $false); [Guest]::Press(0x1B, $false, $true); Start-Sleep -Milliseconds 500 }

# Pictures until three in a row are the same, at most some seconds: animations and downloads have ended.
function Get-Settled {
    param([scriptblock]$Region, [int]$Seconds = 5)
    $until = [DateTime]::UtcNow.AddSeconds($Seconds); $last = ''; $same = 0
    while ($true) {
        $r = & $Region; $bmp = Get-Screen $r.Left $r.Top ($r.Right - $r.Left) ($r.Bottom - $r.Top)
        $m = [IO.MemoryStream]::new(); $bmp.Save($m, [Drawing.Imaging.ImageFormat]::Bmp); $sha = [Security.Cryptography.SHA1]::Create()
        $now = [BitConverter]::ToString($sha.ComputeHash($m.ToArray())); $m.Dispose(); $sha.Dispose()
        if ($now -eq $last) { $same++ } else { $same = 0; $last = $now }
        if ($same -ge 2 -or [DateTime]::UtcNow -gt $until) { return [pscustomobject]@{ Picture = $bmp; Area = $r; Still = $same -ge 2 } }
        $bmp.Dispose(); Start-Sleep -Milliseconds 250
    }
}
function Write-View {
    param([string]$Name, $Shot, [object[]]$Nodes, [string]$Head)
    $Shot.Picture.Save((Join-Path $OutputDirectory "$Name.png")); $a = $Shot.Area
    $lines = [Collections.Generic.List[string]]::new()
    $lines.Add("$Name`: picture $($Shot.Picture.Width)x$($Shot.Picture.Height), taken at $($a.Left),$($a.Top) of the screen$(if (-not $Shot.Still) { '; something still moved' })"); $lines.Add($Head)
    $lines.Add('type | name | class | id | left,top width x height from the upper left corner of the picture'); $lines.Add('')
    foreach ($n in $Nodes) {
        $r = $n.Rect; $place = if ($r.IsEmpty) { 'no place' } else { "$([Math]::Round($r.X - $a.Left, 1)),$([Math]::Round($r.Y - $a.Top, 1)) $([Math]::Round($r.Width, 1))x$([Math]::Round($r.Height, 1))" }
        $label = $n.Name -replace '\s+', ' '
        $lines.Add("$('  ' * $n.Depth)$($n.Type) | $label | $($n.Class) | $($n.Id) | $place$(if (-not $n.Enabled) { ' disabled' })$(if ($n.Hidden) { ' offscreen' })")
    }
    [IO.File]::WriteAllLines((Join-Path $OutputDirectory "$Name.txt"), $lines, [Text.UTF8Encoding]::new($false))
    $size = "$($Shot.Picture.Width)x$($Shot.Picture.Height), $($Nodes.Count) nodes$(if (-not $Shot.Still) { ', something still moved' })"
    $Shot.Picture.Dispose(); return $size
}
# The window, and what hangs out of it, as a menu can.
function Save-Ui {
    param([string]$Name, [int]$Seconds = 5)
    $region = {
        $all = @(Get-UiWindows); if (-not $all.Count) { throw 'The interface is closed' }
        $r = [Shot]::Seen($all[0])
        foreach ($w in $all | Select-Object -Skip 1) { $o = [Shot]::Seen($w); $r.Left = [Math]::Min($r.Left, $o.Left); $r.Top = [Math]::Min($r.Top, $o.Top); $r.Right = [Math]::Max($r.Right, $o.Right); $r.Bottom = [Math]::Max($r.Bottom, $o.Bottom) }
        $r
    }
    $shot = Get-Settled $region $Seconds
    $main = @(Get-UiWindows)[0]
    Write-View "$theme-$Name" $shot (Get-UiNodes) "window seen $([Shot]::Seen($main)), with its invisible border $([Shot]::Outer($main)), $([Shot]::GetDpiForWindow($main)) dpi"
}

function Stop-Original {
    Get-Process -Name 'Lively*', 'mpv' -ErrorAction SilentlyContinue | Where-Object ProcessName -NotLike 'lively_installer*' | Stop-Process -Force -ErrorAction SilentlyContinue
    [Guest]::RefreshDesktop(); Start-Sleep -Seconds 1
}
function Start-Original {
    param([int]$Theme, [bool]$RememberDisplay = $true)
    Stop-Original
    $file = Join-Path $script:Data 'Settings.json'
    $s = Get-Content -Raw -LiteralPath $file | ConvertFrom-Json
    $s.ApplicationTheme = $Theme; $s.IsFirstRun = $false; $s.ControlPanelOpened = $true; $s.IsUpdated = $false; $s.IsUpdatedNotify = $false; $s.RememberSelectedScreen = $RememberDisplay; $s.Startup = $false; $s.AppFullscreenPause = 1
    [IO.File]::WriteAllText($file, ($s | ConvertTo-Json -Depth 10))
    $null = Start-Process -FilePath $script:Core
    $null = Wait-Cond "the original's core" { @([Guest]::TopLevel(@(Get-Process Lively -ErrorAction SilentlyContinue | ForEach-Object Id)[0], $null)).Count -gt 0 } -Seconds 40
    Start-Sleep -Seconds 5
    Open-Ui
}
# A second start asks the running one to show its window.
function Open-Ui {
    foreach ($try in 1..3) {
        $null = Start-Process -FilePath $script:Core
        try { $null = Wait-Cond 'the interface' { @(Get-UiWindows).Count } -Seconds 25; break } catch { if ($try -eq 3) { throw } }
    }
    Move-Away
    $null = Find-Node 'a tile of the library' { param($n) $n.Class -eq 'GridViewItem' } 60
    $main = @(Get-UiWindows)[0]
    # Only its place changes; the size is the one it opens with.
    $null = [Shot]::SetWindowPos($main, [IntPtr]::Zero, 60, 30, 0, 0, 0x5); $null = [Shot]::SetForegroundWindow($main)
    Start-Sleep -Seconds 2
}
# Whatever is open is closed again, and the library is shown.
function Reset-Ui {
    if (-not @(Get-UiWindows).Count) { Open-Ui; return }
    # Closes a menu and a dialog; without one it does nothing.
    Press-Escape; Press-Escape
    Move-Away
    $back = @((Get-UiNodes) | Where-Object { (Test-Shown $_) -and $_.Id -eq 'NavigationViewBackButton' })[0]
    if ($back) { Click-Node $back } else { Click-Node (Find-Node 'Library in the top menu' { param($n) $n.Class -match 'NavigationViewItem' -and $n.Name -eq 'Library' }) }
    Move-Away; Start-Sleep -Milliseconds 700
}
function Get-Tiles { $edge = [Shot]::Seen(@(Get-UiWindows)[0]); @((Get-UiNodes) | Where-Object { (Test-Shown $_) -and $_.Class -eq 'GridViewItem' -and $_.Rect.Bottom -lt $edge.Bottom }) }
function Open-TileMenu {
    param([int]$Index = 0)
    Click-Node @(Get-Tiles)[$Index] -Right
    $null = Find-Node 'the menu of a tile' { param($n) $n.Type -eq 'MenuItem' -and $n.Name -eq 'Set as Wallpaper' }
}
function Click-MenuItem { param([string]$Name) Click-Node (Find-Node "$Name in the menu" { param($n) $n.Type -match 'MenuItem|Button' -and $n.Name -eq $Name }); Move-Away }
function Get-More { Find-Node 'the ... button' { param($n) $n.Id -eq 'MoreButton' } }
function Wait-Dialog { $null = Find-Node 'the dialog' { param($n) $n.Class -eq 'ContentDialog' -or $n.Type -match 'Window|Pane' -and $n.Id -eq 'Popup Window' -or $n.Id -match '^(PrimaryButton|SecondaryButton)$' }; Start-Sleep -Milliseconds 800 }
function Open-Settings {
    $more = Get-More
    # The gear has no name; it is the last button before "...".
    $gear = @((Get-UiNodes) | Where-Object { (Test-Shown $_) -and $_.Class -eq 'AppBarButton' -and $_.Rect.Right -le $more.Rect.X + 4 -and [Math]::Abs($_.Rect.Y - $more.Rect.Y) -lt 20 } | Sort-Object { $_.Rect.X })[-1]
    if (-not $gear) { throw 'Not found: the gear' }
    Click-Node $gear; Move-Away
    $null = Find-Node 'General in the settings menu' { param($n) $n.Class -match 'NavigationViewItem' -and $n.Name -eq 'General' }
}
# The page's own scroll area: the largest that can scroll.
function Set-Scroll {
    param([int]$Percent)
    $areas = @((Get-UiNodes) | Where-Object { Test-Shown $_ } | ForEach-Object {
            $pattern = $null
            if ($_.Element.TryGetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern, [ref]$pattern) -and $pattern.Current.VerticallyScrollable) { [pscustomobject]@{ Size = $_.Rect.Width * $_.Rect.Height; Pattern = $pattern } }
        } | Sort-Object Size -Descending)
    if (-not $areas.Count) { return $false }
    $areas[0].Pattern.SetScrollPercent(-1, $Percent); Start-Sleep -Milliseconds 700; return $true
}

try {
    Set-Displays '0 0 1920 1080'
    Stop-EdgeUpdate
    Install-WebViewOffline $InputDirectory
    # Every notification icon on the taskbar itself, for the tray menu.
    Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer' EnableAutoTray 0
    Stop-Process -Name explorer -Force
    $setup = Start-Process -FilePath (Join-Path $InputDirectory 'upstream.exe') -ArgumentList '/CURRENTUSER /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH' -PassThru -Wait
    if ($setup.ExitCode -ne 0) { throw "The original's Setup exited with $($setup.ExitCode)" }
    $app = Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall' | ForEach-Object { $_.GetValue('Inno Setup: App Path') } | Where-Object { $_ -and (Test-Path (Join-Path $_ 'Lively.exe')) } | Select-Object -First 1
    $script:Core = Join-Path $app 'Lively.exe'
    # Its first start writes the settings and unpacks its library.
    $null = Start-Process -FilePath $script:Core
    $null = Wait-Cond "the original's library" { (Test-Path "$script:Data\Settings.json") -and @(Get-ChildItem "$script:Data\Library\wallpapers" -Directory -ErrorAction SilentlyContinue).Count -ge 5 } -Seconds 120
    Start-Sleep -Seconds 8

    foreach ($theme in 'dark', 'light') {
        $number = if ($theme -eq 'dark') { 2 } else { 1 }
        Set-Displays '0 0 1920 1080'
        Start-Original $number
        # One view: open it, take it, and leave the library behind for the next, whatever happened.
        function Invoke-View { param([string]$Name, [scriptblock]$Body)
            Invoke-Check "$theme-$Name" $Body
            if ($script:Results.Count -and $script:Results[-1].row -eq "$theme-$Name") { try { Reset-Ui } catch { Write-Host "  going back: $($_.Exception.Message)"; try { Start-Original $number } catch { Write-Host "  new start: $($_.Exception.Message)" } } }
        }

        Invoke-View 'library' { Save-Ui 'library' }
        Invoke-View 'library-tile-hover' {
            $t = @(Get-Tiles)[0]; [Guest]::MoveTo([int]($t.Rect.X + $t.Rect.Width / 2), [int]($t.Rect.Y + $t.Rect.Height / 2)); Start-Sleep -Milliseconds 1200
            Save-Ui 'library-tile-hover'
        }
        Invoke-View 'library-tile-menu' { Open-TileMenu; Move-Away; Save-Ui 'library-tile-menu' }
        Invoke-View 'more-menu' { Click-Node (Get-More); Move-Away; $null = Find-Node 'Theme in the menu' { param($n) $n.Name -eq 'Theme' }; Save-Ui 'more-menu' }
        Invoke-View 'gallery' { Click-Node (Find-Node 'Gallery' { param($n) $n.Class -match 'NavigationViewItem' -and $n.Name -eq 'Gallery' }); Move-Away; Start-Sleep -Seconds 8; Save-Ui 'gallery' 15 }
        Invoke-View 'updates' { Click-Node (Find-Node 'Updates' { param($n) $n.Class -match 'NavigationViewItem' -and $n.Name -eq 'Updates' }); Move-Away; Start-Sleep -Seconds 3; Save-Ui 'updates' 8 }
        foreach ($page in 'General', 'Performance', 'Wallpaper', 'Screensaver', 'System') {
            Invoke-View "settings-$($page.ToLower())" {
                Open-Settings
                Click-Node (Find-Node "$page in the settings menu" { param($n) $n.Class -match 'NavigationViewItem' -and $n.Name -eq $page }); Move-Away; Start-Sleep -Seconds 1
                $null = Set-Scroll 0; Move-Away
                $top = Save-Ui "settings-$($page.ToLower())-top"
                if (Set-Scroll 100) { "top $top; bottom $(Save-Ui "settings-$($page.ToLower())-bottom")" } else { "$top; the whole page fits, there is nothing to scroll" }
            }
        }
        foreach ($entry in 'Theme', 'Help', 'About') {
            Invoke-View "dialog-$($entry.ToLower())" { Click-Node (Get-More); Click-MenuItem $entry; Wait-Dialog; Save-Ui "dialog-$($entry.ToLower())" 8 }
        }
        Invoke-View 'dialog-add-wallpaper' { Click-Node (Find-Node 'the + button' { param($n) $n.Class -eq 'AppBarButton' -and $n.Name -eq 'Add Wallpaper' }); Move-Away; Wait-Dialog; Save-Ui 'dialog-add-wallpaper' }
        foreach ($entry in @('About', 'tile-about'), @('Delete', 'tile-delete'), @('Share', 'tile-share')) {
            Invoke-View "dialog-$($entry[1])" { Open-TileMenu; Click-MenuItem $entry[0]; Wait-Dialog; Save-Ui "dialog-$($entry[1])" }
        }
        # A wallpaper that can be customised, so that the control panel has something to show.
        Invoke-View 'library-active' {
            $done = $false
            foreach ($i in 0..([Math]::Min(6, @(Get-Tiles).Count) - 1)) {
                Open-TileMenu $i
                $item = Find-Node 'Customise in the menu' { param($n) $n.Type -eq 'MenuItem' -and $n.Name -eq 'Customise' }
                if ($item.Enabled) { Click-MenuItem 'Set as Wallpaper'; $done = $true; break }
                Press-Escape
            }
            if (-not $done) { throw 'No tile in sight can be customised' }
            Start-Sleep -Seconds 12; "the wallpaper of tile $i is shown; $(Save-Ui 'library-active')"
        }
        function Open-Control { Click-Node (Find-Node 'the control panel button' { param($n) $n.Class -eq 'AppBarButton' -and $n.Name -like 'Active Wallpaper*' }); Move-Away; Wait-Dialog }
        # The page behind the dialog has the same names, so take the lowest one.
        function Get-Tab { param([string]$Name) $null = Find-Node "the tab $Name" { param($n) $n.Class -match 'NavigationViewItem' -and $n.Name -eq $Name }; @((Get-UiNodes) | Where-Object { (Test-Shown $_) -and $_.Class -match 'NavigationViewItem' -and $_.Name -eq $Name } | Sort-Object { $_.Rect.Y })[-1] }
        Invoke-View 'control-panel-wallpaper' { Open-Control; $null = Get-Tab 'Wallpaper'; Save-Ui 'control-panel-wallpaper' }
        Invoke-View 'control-panel-screensaver' { Open-Control; Click-Node (Get-Tab 'Screensaver'); Move-Away; Start-Sleep -Seconds 1; Save-Ui 'control-panel-screensaver' }
        Invoke-View 'control-panel-customise' {
            Open-Control; $tab = Get-Tab 'Wallpaper'
            # Two buttons without a name below the displays: customise, then close.
            $button = @((Get-UiNodes) | Where-Object { (Test-Shown $_) -and $_.Type -eq 'Button' -and $_.Class -eq 'Button' -and -not $_.Name -and $_.Rect.Y -gt $tab.Rect.Bottom } | Sort-Object { $_.Rect.X })[0]
            if (-not $button) { throw 'Not found: the button that customises' }
            if (-not $button.Enabled) { throw 'The button that customises is off' }
            Click-Node $button; Move-Away; Start-Sleep -Seconds 2; Save-Ui 'control-panel-customise'
        }
        Invoke-View 'tile-customise' {
            foreach ($i in 0..([Math]::Min(6, @(Get-Tiles).Count) - 1)) { Open-TileMenu $i; if ((Find-Node 'Customise in the menu' { param($n) $n.Type -eq 'MenuItem' -and $n.Name -eq 'Customise' }).Enabled) { break }; Press-Escape }
            Click-MenuItem 'Customise'; Wait-Dialog; Save-Ui 'tile-customise'
        }
        Invoke-View 'tray-menu' {
            $core = @(Get-Process Lively)[0].Id
            $icon = Wait-Cond 'the tray icon' { $r = [Shot]::TrayIcon($core); if ($r.Right -gt $r.Left) { $r } }
            [Guest]::RightClickAt([int](($icon.Left + $icon.Right) / 2), [int](($icon.Top + $icon.Bottom) / 2))
            $find = { @([Guest]::TopLevel($core, $null) | Where-Object { [Guest]::IsWindowVisible($_) -and [Guest]::ClassOf($_) -like 'WindowsForms*' } | Where-Object { $r = [Shot]::Outer($_); $r.Right - $r.Left -gt 60 -and $r.Bottom - $r.Top -gt 60 })[0] }
            $menu = Wait-Cond 'the tray menu' $find
            Move-Away; Start-Sleep -Milliseconds 500
            $shot = Get-Settled { [Shot]::Outer($menu) }
            Write-View "$theme-tray-menu" $shot (Get-Nodes @($menu)) "menu $([Shot]::Outer($menu)), icon $icon, $([Shot]::GetDpiForWindow($menu)) dpi"
            Press-Escape
        }
        # The question for the display comes only with two displays and without a remembered one.
        Invoke-View 'dialog-choose-display' {
            Set-Displays '0 0 1920 1080', '1920 0 1280 800'
            Start-Original $number $false
            Open-TileMenu; Click-MenuItem 'Set as Wallpaper'; Wait-Dialog; Save-Ui 'dialog-choose-display'
        }
        Invoke-View 'control-panel-two-displays' { Open-Control; Save-Ui 'control-panel-two-displays' }
    }
} catch {
    Save-Screen 'fatal'
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
    Write-Host "[FATAL] $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
} finally {
    Stop-Original
    if (Test-Path "$script:Data\logs") { Copy-Item "$script:Data\logs" (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    Write-GuestResults
}
