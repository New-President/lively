<#
.SYNOPSIS
Desktop, taskbar, input and screensaver checks on a classic Windows 10 desktop with two displays.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). Installs the candidate, then observes the
installed app from outside: window parents and rectangles, screen pixels, and what pages report.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Rpc = Join-Path $InputDirectory 'sandbox_rpc.exe'
$script:Core = $script:Cli = ''

# An empty spot in the middle of each taskbar, primary first.
function Get-TaskbarSpots {
    $bars = @([Guest]::FindWindowW('Shell_TrayWnd', $null)) + @([Guest]::TopLevel(0, 'Shell_SecondaryTrayWnd'))
    foreach ($bar in $bars) {
        $r = [Guest]::RectOf($bar)
        [pscustomobject]@{ Window = $bar; X = [int]($r.Left + ($r.Right - $r.Left) * 0.62); Y = [int](($r.Top + $r.Bottom) / 2) }
    }
}
function Wait-TaskbarColor {
    param([string]$Desc, [int[]]$Color, $Spots, [int]$Seconds = 5, [int]$Tolerance = 14)
    try {
        $null = Wait-Cond $Desc {
            foreach ($s in $Spots) { if (-not (Test-Near (Get-Color $s.X $s.Y) $Color $Tolerance)) { return $false } }
            return $true
        } -Seconds $Seconds -PollMs 100
    } catch {
        throw "$Desc`: expected $($Color -join ','), saw $(($Spots | ForEach-Object { (Get-Color $_.X $_.Y) -join ',' }) -join ' and ')"
    }
}
function Get-Wallpapers {
    $holder = $null
    $worker = [Guest]::WallpaperWorker([ref]$holder)
    if ($worker -eq [IntPtr]::Zero) { return @() }
    return @([Guest]::ForeignChildren($worker) | Where-Object { [Guest]::IsWindowVisible($_) })
}
function Set-Page {
    param([string]$Directory, [int]$Monitor = 0)
    $name = Split-Path -Leaf $Directory
    $before = @(Get-Events | Where-Object { $_ -like "$name loaded*" }).Count
    $words = @('setwp', '--file', $Directory)
    if ($Monitor) { $words += @('--monitor', "$Monitor") }
    Invoke-Cli $words
    $null = Wait-Cond "$name to load" { @(Get-Events | Where-Object { $_ -like "$name loaded*" }).Count -gt $before } -Seconds 40
}
$sorted = { "$($_.Left)|$($_.Top)|$($_.Right)|$($_.Bottom)" }
function Compare-Rects {
    param($Windows, $Expected, [string]$What)
    $seen = @($Windows | ForEach-Object { [Guest]::RectOf($_) })
    $text = "$What`: windows [$($seen -join '; ')], expected [$($Expected -join '; ')]"
    if ((@($seen | ForEach-Object $sorted | Sort-Object) -join ' ') -ne (@($Expected | ForEach-Object $sorted | Sort-Object) -join ' ')) { throw $text }
    return $text
}

try {
    function Get-InstalledApp {
        Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall' |
            ForEach-Object { $_.GetValue('Inno Setup: App Path') } | Where-Object { $_ -and (Test-Path (Join-Path $_ 'Lively.exe')) } | Select-Object -First 1
    }
    $app = Get-InstalledApp
    if (-not $app) {
        $setup = Start-Process -FilePath (Join-Path $InputDirectory 'lively_installer.exe') -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH' -PassThru -Wait
        if ($setup.ExitCode -ne 0) { throw "Setup exited with $($setup.ExitCode)" }
        $app = Get-InstalledApp
    }
    if (-not $app) { throw 'Setup left no installed app' }
    $script:Core = Join-Path $app 'Lively.exe'
    $script:Cli = Join-Path $app 'Livelycu.exe'
    Stop-Lively

    # Two displays, the secondary one left of the primary.
    & "$env:ProgramFiles\VMware\VMware Tools\VMwareResolutionSet.exe" 0 2 ',' 0 0 1280 800 ',' 1280 0 1024 768 | Out-Null
    $null = Wait-Cond 'the second display' { [Guest]::GetSystemMetrics(80) -eq 2 } -Seconds 20
    $moved = [Guest]::MoveSecondary(-1024, 40)
    if ($moved) { throw $moved }
    $null = Wait-Cond 'negative coordinates' { [Guest]::GetSystemMetrics(76) -lt 0 }
    Start-Sleep -Seconds 3
    $monitors = @([Guest]::Monitors())
    $primary = $monitors | Where-Object { $_.Left -eq 0 -and $_.Top -eq 0 }
    $secondary = $monitors | Where-Object { $_.Left -lt 0 }
    Write-Host "Displays: $($monitors -join '; ')"

    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
    Start-EventServer
    $red = New-PageWallpaper 'red' 'rgb(200,30,30)'
    $green = New-PageWallpaper 'green' 'rgb(30,160,40)'
    $blue = New-PageWallpaper 'blue' 'rgb(40,60,200)'

    # Which `--monitor` number is the primary display.
    $script:Running = Start-Lively
    Set-Page $red 1
    $first = [Guest]::RectOf((Wait-Cond 'the wallpaper window' { Get-Wallpapers | Select-Object -First 1 }))
    $onPrimary = if ($first.Left -eq 0) { 1 } else { 2 }
    $onSecondary = 3 - $onPrimary

    Invoke-Check 'DESK-02' {
        $holder = $null
        $worker = [Guest]::WallpaperWorker([ref]$holder)
        $wallpaper = @(Get-Wallpapers)[0]
        $parent = [Guest]::ParentOf($wallpaper)
        if ($parent -ne $worker -or [Guest]::ClassOf($parent) -ne 'WorkerW') { throw "Parent is $([Guest]::ClassOf($parent)) $parent, expected WorkerW $worker" }
        $console = @([Guest]::TopLevel(0, 'ConsoleWindowClass') | Where-Object { [Guest]::IsWindowVisible($_) })
        if ($console.Count) { throw 'A console window is on the desktop' }
        "The wallpaper's parent is the WorkerW that follows the $holder holding SHELLDLL_DefView (Windows $([Environment]::OSVersion.Version))"
    }
    Invoke-Check 'DESK-21' {
        Set-Page $red $onPrimary
        Set-Page $blue $onSecondary
        $null = Wait-Cond 'two wallpapers' { @(Get-Wallpapers).Count -eq 2 }
        Start-Sleep -Milliseconds 500
        $text = Compare-Rects (Get-Wallpapers) $monitors 'per display'
        if (-not (Test-Near (Get-Color ($primary.Right - 60) 300) 200, 30, 30)) { throw 'The primary display does not show its wallpaper' }
        if (-not (Test-Near (Get-Color ($secondary.Left + 700) 300) 40, 60, 200)) { throw 'The secondary display does not show its wallpaper' }
        $text
    }
    Invoke-Check 'TRAY-06' {
        if (@(Get-Wallpapers).Count -ne 2) { throw 'Two wallpapers should be running' }
        $pids = @((Get-Players).Id)
        $shell = @([Guest]::TopLevel($script:Running.Id, 'LivelyRust.Shell.Window'))[0]
        [Guest]::SetCursorPos(500, 400) | Out-Null
        [Guest]::PostMessageW($shell, 0x8150, [IntPtr]1, [IntPtr]0x0205) | Out-Null
        $popup = Wait-Cond 'the tray menu' { $h = [Guest]::FindWindowW('#32768', $null); if ($h -ne [IntPtr]::Zero -and [Guest]::IsWindowVisible($h)) { $h } }
        $menu = [Guest]::SendMessageW($popup, 0x01E1, [IntPtr]::Zero, [IntPtr]::Zero)
        $item = 0..([Guest]::MenuCount($menu) - 1) | Where-Object { [Guest]::MenuText($menu, $_) -match '^Close wallpaper' } | Select-Object -First 1
        if ($null -eq $item) { throw "No close item in: $((0..([Guest]::MenuCount($menu) - 1) | ForEach-Object { [Guest]::MenuText($menu, $_) }) -join ' | ')" }
        $label = [Guest]::MenuText($menu, $item)
        $r = [Guest]::MenuRect($menu, $item)
        [Guest]::ClickAt([int](($r.Left + $r.Right) / 2), [int](($r.Top + $r.Bottom) / 2))
        $null = Wait-Cond 'every player to exit' { (Get-Players).Count -eq 0 }
        if (@(Get-Wallpapers).Count) { throw 'A wallpaper window is left' }
        "Clicking '$label' with wallpapers on two displays ended every player process ($($pids -join ', '))"
    }
    Invoke-Check 'DESK-22' {
        Invoke-Cli @('app', '--layout', 'span')
        Set-Page $green
        $null = Wait-Cond 'one wallpaper' { @(Get-Wallpapers).Count -eq 1 }
        Start-Sleep -Milliseconds 500
        $all = New-Object Rect
        $all.Left = [Guest]::GetSystemMetrics(76); $all.Top = [Guest]::GetSystemMetrics(77)
        $all.Right = $all.Left + [Guest]::GetSystemMetrics(78); $all.Bottom = $all.Top + [Guest]::GetSystemMetrics(79)
        Compare-Rects (Get-Wallpapers) @($all) 'span'
    }
    # The screensaver's wallpaper windows are top-level; black covers of the core lie below them.
    function Get-SaverWindows {
        foreach ($p in Get-Players) {
            [Guest]::TopLevel($p.Id, 'LivelyRustWeb') | Where-Object { [Guest]::IsWindowVisible($_) -and [Guest]::RectOf($_).Left -gt -2000 }
        }
    }
    function Assert-Saver {
        param([string]$Layout, [string]$Page, [int[]]$Color, $Expected)
        Invoke-Cli @('app', '--layout', $Layout)
        Set-Page $Page
        $null = Wait-Cond "the $Layout wallpaper" { @(Get-Wallpapers).Count -eq @($Expected).Count }
        Invoke-Cli @('screensaver', '--show', 'true')
        try {
            $null = Wait-Cond 'the screensaver' { @(Get-SaverWindows).Count -eq @($Expected).Count }
            $text = Compare-Rects (Get-SaverWindows) $Expected "screensaver $Layout"
            foreach ($spot in @(($primary.Right - 60), 300), @(($secondary.Left + 60), 300), @(($primary.Right - 60), ($primary.Bottom - 10))) {
                try { $null = Wait-Cond 'the picture' { $script:Seen = Get-Color $spot[0] $spot[1]; Test-Near $script:Seen $Color } -Seconds 15 }
                catch { throw "The screensaver shows $($script:Seen -join ',') at $($spot -join ',')" }
            }
            Save-Screen "screensaver-$Layout"
        } finally {
            Invoke-Cli @('screensaver', '--show', 'false')
            $null = Wait-Cond 'the screensaver to stop' { @([Guest]::TopLevel($script:Running.Id, 'LivelyRust.Screensaver.Cover')).Count -eq 0 -and @(Get-SaverWindows).Count -eq 0 }
        }
        $text
    }
    Invoke-Check 'SCR-12' {
        $all = New-Object Rect
        $all.Left = [Guest]::GetSystemMetrics(76); $all.Top = [Guest]::GetSystemMetrics(77)
        $all.Right = $all.Left + [Guest]::GetSystemMetrics(78); $all.Bottom = $all.Top + [Guest]::GetSystemMetrics(79)
        Assert-Saver 'span' $green (30, 160, 40) @($all)
    }
    Invoke-Check 'SCR-13' { Assert-Saver 'duplicate' $red (200, 30, 30) $monitors }
    Invoke-Check 'INP-06' {
        # A letter, and two keys whose names depend on the extended bit of lParam.
        function Send-Keys {
            [Guest]::Press(0x41, $false, $false); Start-Sleep -Milliseconds 60
            [Guest]::Press(0x41, $false, $false); Start-Sleep -Milliseconds 60
            [Guest]::Press(0x41, $false, $true); Start-Sleep -Milliseconds 60
            foreach ($vk in 0x27, 0x2D) {
                [Guest]::Press($vk, $true, $false); Start-Sleep -Milliseconds 60
                [Guest]::Press($vk, $true, $true); Start-Sleep -Milliseconds 60
            }
            Start-Sleep -Milliseconds 700
        }
        $keys = 'keydown KeyA', 'keydown KeyA repeat', 'keyup KeyA', 'keydown ArrowRight', 'keyup ArrowRight', 'keydown Insert', 'keyup Insert'
        function Assert-Keys {
            param([string]$Name, [string]$Other)
            Clear-Events
            Send-Keys
            $got = @(Get-Events | Where-Object { $_ -like "$Name key*" } | ForEach-Object { $_.Substring($Name.Length + 1) })
            if (($got -join ', ') -ne ($keys -join ', ')) { throw "$Name received [$($got -join ', ')], expected [$($keys -join ', ')]" }
            if ($Other -and @(Get-Events | Where-Object { $_ -like "$Other key*" }).Count) { throw "$Other received keys meant for $Name" }
        }
        Invoke-Cli @('app', '--layout', 'per')
        Set-Number 'input' 2
        Set-Page $red $onPrimary
        Set-Page $blue $onSecondary
        # One click gives the desktop the focus. No page has been clicked yet.
        $right = $primary.Right - 300; $left = $secondary.Left + 600
        [Guest]::ClickAt($right, 300)
        $null = Wait-Cond 'the desktop to have the focus' { [Guest]::ClassOf([Guest]::GetForegroundWindow()) -in 'WorkerW', 'Progman' } -Seconds 5
        foreach ($turn in 'red', 'blue', 'red') {
            [Guest]::SetCursorPos($(if ($turn -eq 'red') { $right } else { $left }), 300) | Out-Null
            Start-Sleep -Milliseconds 300
            Assert-Keys $turn $(if ($turn -eq 'red') { 'blue' } else { 'red' })
        }
        Invoke-Cli @('app', '--layout', 'span')
        Set-Page $green
        [Guest]::SetCursorPos($right, 300) | Out-Null
        Start-Sleep -Milliseconds 300
        Assert-Keys 'green' ''
        [Guest]::SetCursorPos($left, 300) | Out-Null
        Start-Sleep -Milliseconds 300
        Assert-Keys 'green' ''
        "Keys, repeats, releases and extended keys reached only the wallpaper under the cursor, and the span wallpaper from both displays: $($keys -join ', ')"
    }

    # Taskbar rows. The colours are read from the screen, so they show what a user sees.
    Stop-Lively
    Start-Sleep -Seconds 1
    $spots = @(Get-TaskbarSpots)
    $plain = Get-Color $spots[0].X $spots[0].Y
    Invoke-Check 'DESK-26' {
        if ($spots.Count -ne 2) { throw "$($spots.Count) taskbars found" }
        $script:Running = Start-Lively @{ SystemTaskbarTheme = 5 }
        Set-Page $blue $onSecondary
        Set-Page $red $onPrimary
        Wait-TaskbarColor 'the red accent' 200, 30, 30 $spots[0] -Seconds 10
        Save-Screen 'taskbar-red'
        Set-Page $green $onPrimary
        Wait-TaskbarColor 'the green accent' 30, 160, 40 $spots[0] -Seconds 10
        "The accent followed the primary wallpaper from red to green while the secondary stayed blue"
    }
    Invoke-Check 'TASK-11' {
        if (-not (Get-Process -Name Lively -ErrorAction SilentlyContinue)) { $null = Start-Lively @{ SystemTaskbarTheme = 5 } }
        # One colour on both displays, so both taskbars must show exactly it.
        Set-Page $green $onSecondary
        Set-Page $green $onPrimary
        Wait-TaskbarColor 'the accent on both taskbars' 30, 160, 40 $spots -Seconds 10
        foreach ($s in $spots) { [Guest]::Overpaint($s.Window, 4292870368) }
        $watch = [Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Milliseconds 40
        Wait-TaskbarColor 'the accent after another program painted both taskbars' 30, 160, 40 $spots -Seconds 3
        $again = $watch.ElapsedMilliseconds
        [Guest]::Press(0x5B, $true, $false); [Guest]::Press(0x5B, $true, $true)
        Start-Sleep -Milliseconds 1500
        [Guest]::Press(0x5B, $true, $false); [Guest]::Press(0x5B, $true, $true)
        Wait-TaskbarColor 'the accent after Start opened and closed' 30, 160, 40 $spots -Seconds 4
        "Both taskbars show the accent; it returned $again ms after another program had painted them, and after Start opened and closed"
    }
    Invoke-Check 'TASK-12' {
        if (Get-Process -Name Lively -ErrorAction SilentlyContinue) {
            # A killed app would leave its accent behind as the "normal" colour.
            Set-Number 'taskbar' 0
            Start-Sleep -Seconds 1
        }
        Stop-Lively
        $null = Start-Lively @{ SystemTaskbarTheme = 0 }
        Set-Page $red $onPrimary
        Set-Page $red $onSecondary
        Start-Sleep -Seconds 1
        $normal = Get-Color $spots[0].X $spots[0].Y
        if (Test-Near $normal 200, 30, 30) { throw 'The normal taskbar already has the accent colour' }
        Set-Number 'taskbar' 5
        Set-Page $red $onPrimary
        Wait-TaskbarColor 'the accent' 200, 30, 30 $spots -Seconds 10
        Set-Number 'taskbar' 0
        Wait-TaskbarColor 'the normal taskbars after None' $normal $spots
        Set-Number 'taskbar' 5
        Set-Page $red $onPrimary
        Wait-TaskbarColor 'the accent again' 200, 30, 30 $spots -Seconds 10
        Invoke-Cli @('app', '--shutdown', 'true')
        $null = Wait-Cond 'the core to quit' { -not (Get-Process -Name Lively -ErrorAction SilentlyContinue) }
        Wait-TaskbarColor 'the normal taskbars after quitting' $plain $spots
        "Both taskbars returned to $($normal -join ',') after None and to $($plain -join ',') after quitting"
    }
    Invoke-Check 'DESK-23' {
        Stop-Lively
        $points = @(($primary.Right - 100), 200), @(($primary.Right - 400), 500), @(($secondary.Left + 700), 300)
        $before = @($points | ForEach-Object { , (Get-Color $_[0] $_[1]) })
        $null = Start-Lively
        Invoke-Cli @('app', '--layout', 'span')
        Invoke-Cli @('setwp', '--file', (Join-Path $InputDirectory 'sample.mp4'))
        $null = Wait-Cond 'the video on the desktop' { @(Get-Wallpapers).Count -eq 1 -and -not (Test-Near (Get-Color $points[0][0] $points[0][1]) $before[0]) } -Seconds 40
        $player = @((Get-Players).ProcessName) -join ', '
        Save-Screen 'video'
        Invoke-Cli @('closewp', '--monitor', '-1')
        $null = Wait-Cond 'the player to exit' { (Get-Players).Count -eq 0 }
        $null = Wait-Cond 'the original desktop' {
            for ($i = 0; $i -lt $points.Count; $i++) { if (-not (Test-Near (Get-Color $points[$i][0] $points[$i][1]) $before[$i] 6)) { return $false } }
            return $true
        } -Seconds 5
        "After closing the video ($player) its player had exited and the user's own desktop showed again on both displays"
    }
} catch {
    Save-Screen 'fatal'
    Write-Host "[FATAL] $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    Stop-Lively
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    if ($script:Events) { Get-Events | Set-Content -LiteralPath (Join-Path $OutputDirectory 'events.log') -Encoding UTF8 }
    Write-GuestResults
}
