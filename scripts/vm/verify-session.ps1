<#
.SYNOPSIS
Taskbar themes, locking and unlocking, tray and displays on Windows 10 (rows of docs/PARITY.md).
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). Installs the candidate, then observes the
installed app from outside: screen pixels, windows, processes and what the players report.
Each row starts the app itself, so any row can run alone with -Only.
Inputs: lively_installer.exe, sandbox_rpc.exe, sample.mp4.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Rpc = Join-Path $InputDirectory 'sandbox_rpc.exe'
$script:Core = $script:Cli = ''
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Session {
    [DllImport("wtsapi32.dll", CharSet = CharSet.Unicode)] static extern bool WTSQuerySessionInformationW(IntPtr s, int id, int info, out IntPtr data, out int size);
    [DllImport("wtsapi32.dll")] static extern void WTSFreeMemory(IntPtr p);
    [DllImport("user32.dll")] public static extern bool LockWorkStation();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    /// WTSSessionInfoEx, SessionFlags: 0 is locked.
    public static bool Locked() {
        IntPtr p; int n;
        if (!WTSQuerySessionInformationW(IntPtr.Zero, -1, 25, out p, out n)) throw new Exception("WTSQuerySessionInformation failed");
        try { return Marshal.ReadInt32(p, 16) == 0; } finally { WTSFreeMemory(p); }
    }
    /// When Windows last told the programs of this session that it is unlocked, which is later than the flag above.
    public static DateTime Told = DateTime.MinValue;
    public static void Listen() {
        var t = new System.Threading.Thread(() => Microsoft.Win32.SystemEvents.SessionSwitch += (o, e) => { if (e.Reason == Microsoft.Win32.SessionSwitchReason.SessionUnlock) Told = DateTime.Now; });
        t.SetApartmentState(System.Threading.ApartmentState.MTA); t.Start(); t.Join();
    }
}
"@

# A program that a script starts stays behind the active window. Windows lets a script change that
# while Alt is down.
function Test-Activated {
    param([IntPtr]$Window)
    if ([Guest]::GetForegroundWindow() -eq $Window) { return $true }
    [Guest]::Press(0x12, $false, $false)
    try { $null = [Session]::SetForegroundWindow($Window) } finally { [Guest]::Press(0x12, $false, $true) }
    return [Guest]::GetForegroundWindow() -eq $Window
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
function Set-Everywhere {
    param([string]$Directory)
    foreach ($m in 1..([Guest]::GetSystemMetrics(80))) { Set-Page $Directory $m }
}
function Lock-Session {
    if (-not [Session]::LockWorkStation()) { throw 'LockWorkStation failed' }
    $null = Wait-Cond 'the session to be locked' { [Session]::Locked() } -Seconds 10 -PollMs 50
}
function Unlock-Session {
    Request-Host 'unlock'
    $null = Wait-Cond 'the session to be unlocked' { -not [Session]::Locked() } -Seconds 20 -PollMs 20
}
# The free part of each taskbar, primary first: 160 pixels in one row, and the same columns just above it.
function Get-Bars {
    foreach ($bar in @([Guest]::FindWindowW('Shell_TrayWnd', $null)) + @([Guest]::TopLevel(0, 'Shell_SecondaryTrayWnd'))) {
        $r = [Guest]::RectOf($bar)
        [pscustomobject]@{ Window = $bar; X = [int]($r.Left + ($r.Right - $r.Left) * 0.58); Y = [int](($r.Top + $r.Bottom) / 2); Above = $r.Top - 6 }
    }
}
# Read from a picture of the whole screen: of a small area Windows blurs only what lies inside it, so that a
# strip of 160x1 pixels has other colours than the acrylic a user sees (range 57 instead of 11, TASK-09).
function Get-Row {
    param([int]$X, [int]$Y, [int]$Width = 160)
    $left = [Guest]::GetSystemMetrics(76); $top = [Guest]::GetSystemMetrics(77)
    $bmp = Get-Screen $left $top ([Guest]::GetSystemMetrics(78)) ([Guest]::GetSystemMetrics(79))
    $row = @(foreach ($i in 0..($Width - 1)) { $p = $bmp.GetPixel($X - $left + $i, $Y - $top); , @([int]$p.R, [int]$p.G, [int]$p.B) })
    $bmp.Dispose()
    return , $row
}
function Measure-Row {
    param($Row)
    $sum = 0, 0, 0; $steps = 0.0; $low = 255; $high = 0
    for ($i = 0; $i -lt $Row.Count; $i++) {
        foreach ($c in 0..2) { $sum[$c] += $Row[$i][$c] }
        $g = $Row[$i][1]; if ($g -lt $low) { $low = $g }; if ($g -gt $high) { $high = $g }
        if ($i) { $steps += [Math]::Abs($g - $Row[$i - 1][1]) }
    }
    [pscustomobject]@{
        Average = @($sum | ForEach-Object { [int]($_ / $Row.Count) }); Contrast = [Math]::Round($steps / ($Row.Count - 1), 2); Range = $high - $low
        Text = "$(($sum | ForEach-Object { [int]($_ / $Row.Count) }) -join ',') contrast $([Math]::Round($steps / ($Row.Count - 1), 2)) range $($high - $low)"
    }
}
# The accent is applied by a timer of half a second and fades in.
function Start-Theme {
    param([int]$Theme)
    if (-not (Get-Process -Name Lively -ErrorAction SilentlyContinue)) { $null = Start-Lively }
    Set-Number 'taskbar' $Theme
}
function Get-BarMeasures { @(Get-Bars | ForEach-Object { [pscustomobject]@{ Bar = Measure-Row (Get-Row $_.X $_.Y); Above = Measure-Row (Get-Row $_.X $_.Above) } }) }
function Show-Bars { param([string]$Name, $Measures) Write-Host "$Name`: $(($Measures | ForEach-Object { "bar $($_.Bar.Text), above $($_.Above.Text)" }) -join ' | ')" }

try {
    Install-Candidate $InputDirectory
    Stop-Lively
    Set-Displays '0 0 1280 800', '1280 0 1024 768'
    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
    Start-EventServer
    $fine = New-PageWallpaper 'fine' 'repeating-linear-gradient(90deg,#000 0 8px,#fff 8px 16px);height:100vh'
    $wide = New-PageWallpaper 'wide' 'repeating-linear-gradient(90deg,#000 0 40px,#fff 40px 80px);height:100vh'
    $grey = New-PageWallpaper 'grey' 'rgb(128,128,128)'
    # Mostly one colour, with stripes behind the taskbar: the tint cannot be mistaken for what is behind.
    $foot = 'repeating-linear-gradient(90deg,#000 0 40px,#fff 40px 80px) bottom/100% 120px no-repeat, {0};height:100vh'
    $orange = New-PageWallpaper 'orange' ($foot -f 'rgb(230,120,20)')
    $blue = New-PageWallpaper 'blue' ($foot -f 'rgb(20,60,220)')

    $clip = Join-Path $env:TEMP 'clip.avi'
    New-Clip $clip
    # A killed app leaves its last theme on the taskbar. Switching one on and off puts it back to normal.
    Start-Theme 1; Start-Sleep -Seconds 2; Start-Theme 0; Start-Sleep -Seconds 2

    # What the taskbar shows for a theme on a page, on both displays.
    function Get-Look {
        param([string]$Page, [int]$Theme)
        Start-Theme 0
        Set-Everywhere $Page
        Start-Theme $Theme
        Start-Sleep -Milliseconds 2200
        # The new colour fades in, slowly on a busy PC: measure when nothing changes any more.
        $last = ''; $same = 0; $until = [DateTime]::Now.AddSeconds(15)
        while ($same -lt 3) {
            $m = @(Get-BarMeasures); $now = ($m | ForEach-Object { $_.Bar.Text }) -join '|'
            if ($now -eq $last) { $same++ } else { $same = 0; $last = $now }
            if ([DateTime]::Now -gt $until) { throw "The taskbar does not come to rest: $now" }
            Start-Sleep -Milliseconds 250
        }
        Show-Bars "theme $Theme on $(Split-Path -Leaf $Page)" $m
        Save-Screen "taskbar-$Theme-$(Split-Path -Leaf $Page)"
        foreach ($b in @(Get-Bars)) { "$Theme $(Split-Path -Leaf $Page) $([Guest]::RectOf($b.Window)) at $($b.X),$($b.Y): $((Get-Row $b.X $b.Y | ForEach-Object { $_ -join ',' }) -join ' ')" | Add-Content (Join-Path $OutputDirectory 'taskbar-rows.txt') }
        foreach ($one in $m) { if ($Page -ne $grey -and $one.Above.Range -lt 200) { throw "The page shows no stripes above the taskbar: $($one.Above.Text)" } }
        return , $m
    }
    [Session]::Listen()
    Invoke-Check 'TASK-04' {
        $plain = Get-Look $fine 0
        if ($plain[0].Bar.Contrast -gt 25) { throw "The normal taskbar already shows the page: $($plain[0].Bar.Text)" }
        $null = Get-Look $fine 1
        $worst = 0
        foreach ($b in @(Get-Bars)) {
            $bar = Get-Row $b.X $b.Y; $above = Get-Row $b.X $b.Above
            foreach ($i in 0..($bar.Count - 1)) { foreach ($c in 0..2) { $worst = [Math]::Max($worst, [Math]::Abs($bar[$i][$c] - $above[$i][$c])) } }
        }
        if ($worst -gt 3) { throw "A pixel of a clear taskbar differs by $worst from the wallpaper" }
        "On both taskbars 160 pixels show the striped wallpaper unchanged (largest difference $worst of 255); without a theme the stripes have contrast $($plain[0].Bar.Contrast)"
    }
    Invoke-Check 'TASK-05' {
        $plain = Get-Look $fine 0
        $blur = Get-Look $fine 2
        foreach ($m in $blur) {
            if ($m.Bar.Contrast -gt $m.Above.Contrast * 0.3) { throw "Not softened: $($m.Bar.Text) below $($m.Above.Text)" }
            if (-not (Test-Near $m.Bar.Average $m.Above.Average 14)) { throw "Tinted: $($m.Bar.Text) below $($m.Above.Text)" }
        }
        if (Test-Near $blur[0].Bar.Average $plain[0].Bar.Average 14) { throw "Looks like the normal taskbar: $($plain[0].Bar.Text)" }
        "The stripes go from contrast $($blur[0].Above.Contrast) to $($blur[0].Bar.Contrast) and $($blur[1].Bar.Contrast) with the same average colour ($($blur[0].Bar.Average -join ',')); normal is $($plain[0].Bar.Average -join ',')"
    }
    Invoke-Check 'TASK-06' {
        $blur = Get-Look $wide 2
        $fluent = Get-Look $wide 3
        $flatBlur = Get-Look $grey 2
        $flatFluent = Get-Look $grey 3
        foreach ($i in 0..($fluent.Count - 1)) {
            # Acrylic is a far wider blur than Blur, with a fine noise that plain blur does not have.
            if ($fluent[$i].Bar.Range -ge $blur[$i].Bar.Range * 0.6) { throw "Acrylic keeps the stripes: $($fluent[$i].Bar.Text), Blur $($blur[$i].Bar.Text)" }
            if ($flatFluent[$i].Bar.Contrast -le $flatBlur[$i].Bar.Contrast) { throw "No acrylic noise: $($flatFluent[$i].Bar.Text), Blur $($flatBlur[$i].Bar.Text)" }
        }
        "Wide stripes: range $($blur[0].Bar.Range) with Blur, $($fluent[0].Bar.Range) with Fluent; on plain grey Fluent has the noise of acrylic (contrast $($flatFluent[0].Bar.Contrast), Blur $($flatBlur[0].Bar.Contrast)), average $($flatFluent[0].Bar.Average -join ',')"
    }
    # The average of the page, as the core computes it from its picture: 120 of the primary display's 800 rows are half white.
    function Get-PageAverage { param([int[]]$Rgb) return , @($Rgb | ForEach-Object { [int](($_ * 680 + 127.5 * 120) / 800) }) }
    Invoke-Check 'TASK-08' {
        $text = foreach ($p in @($orange, @(230, 120, 20)), @($blue, @(20, 60, 220))) {
            $null = Get-Look $p[0] 5
            $average = Get-PageAverage $p[1]
            foreach ($b in @(Get-Bars)) {
                $bar = Get-Row $b.X $b.Y; $above = Get-Row $b.X $b.Above
                foreach ($i in 0..($bar.Count - 1)) {
                    $want = @(0..2 | ForEach-Object { [int]($average[$_] * 200 / 255 + $above[$i][$_] * 55 / 255) })
                    if (-not (Test-Near $bar[$i] $want 10)) { throw "Pixel $i is $($bar[$i] -join ','), expected $($want -join ',') (average $($average -join ','), behind $($above[$i] -join ','))" }
                }
            }
            "average $($average -join ',')"
        }
        "Every pixel of both taskbars is the wallpaper's average at alpha 200 over what is behind: $($text -join '; ')"
    }
    Invoke-Check 'TASK-09' {
        $text = foreach ($p in @($orange, @(230, 120, 20)), @($blue, @(20, 60, 220))) {
            $solid = Get-Look $p[0] 5
            $tinted = Get-Look $p[0] 6
            # Kept as proof of the note at Get-Row: the same pixels, taken as a strip.
            $strips = foreach ($b in @(Get-Bars)) {
                $bmp = Get-Screen $b.X $b.Y 160 1
                (Measure-Row @(foreach ($i in 0..159) { $q = $bmp.GetPixel($i, 0); , @([int]$q.R, [int]$q.G, [int]$q.B) })).Text; $bmp.Dispose()
            }
            Write-Host "the same as strips of 160x1: $($strips -join ' | ')"
            $clean = Get-Look $p[0] 3
            $average = Get-PageAverage $p[1]
            foreach ($i in 0..($tinted.Count - 1)) {
                if ($tinted[$i].Bar.Range -ge $solid[$i].Bar.Range) { throw "Not acrylic: $($tinted[$i].Bar.Text), Wallpaper $($solid[$i].Bar.Text)" }
                $far = @(0..2 | ForEach-Object { [Math]::Abs($clean[$i].Bar.Average[$_] - $average[$_]) } | Measure-Object -Sum).Sum
                $near = @(0..2 | ForEach-Object { [Math]::Abs($tinted[$i].Bar.Average[$_] - $average[$_]) } | Measure-Object -Sum).Sum
                if ($near -gt $far * 0.75) { throw "Not tinted with $($average -join ','): $($tinted[$i].Bar.Text), Fluent $($clean[$i].Bar.Text)" }
            }
            "average $($average -join ','): $($tinted[0].Bar.Average -join ',') range $($tinted[0].Bar.Range), Fluent without tint $($clean[0].Bar.Average -join ','), Wallpaper range $($solid[0].Bar.Range)"
        }
        $text -join '; '
    }

    Invoke-Check 'TASK-13' {
        $null = Start-Lively
        $before = Get-Look $orange 5
        Lock-Session
        Start-Sleep -Seconds 2
        Request-Host 'picture lock-screen'
        Unlock-Session
        # The reset gives the taskbar its normal look until the next tick puts the theme back.
        $b = @(Get-Bars)[0]; $seen = [Collections.Generic.List[string]]::new()
        $watch = [Diagnostics.Stopwatch]::StartNew()
        while ($watch.ElapsedMilliseconds -lt 4000) {
            $c = (Get-Color $b.X $b.Y 2) -join ','
            if (-not $seen.Count -or ($seen[$seen.Count - 1] -split ' ')[1] -ne $c) { $seen.Add("$($watch.ElapsedMilliseconds)ms $c") }
        }
        $seen | Set-Content -LiteralPath (Join-Path $OutputDirectory 'taskbar-after-unlock.txt')
        $after = @(Get-BarMeasures)
        Save-Screen 'taskbar-after-unlock'
        foreach ($i in 0..($after.Count - 1)) { if (-not (Test-Near $after[$i].Bar.Average $before[$i].Bar.Average 6)) { throw "Was $($before[$i].Bar.Text), is $($after[$i].Bar.Text)" } }
        "After unlocking both taskbars show the theme as before ($($after[0].Bar.Average -join ',')); colours seen on the way: $($seen -join '; ')"
    }
    # The core waits for Windows to report a change, and looks every ten seconds without one. A pause that
    # comes sooner was reported, also for a program that runs as administrator. The page tells by itself:
    # any command to the core would make it look at once.
    Invoke-Check 'PAUSE-01' {
        $page = New-PageWallpaper 'pauses' 'rgb(40,90,60)'
        $info = Get-Content -LiteralPath (Join-Path $page 'LivelyInfo.json') -Raw | ConvertFrom-Json
        $info.Arguments = '--pause-event true'
        [IO.File]::WriteAllText((Join-Path $page 'LivelyInfo.json'), ($info | ConvertTo-Json))
        Add-Content -LiteralPath (Join-Path $page 'index.html') -Encoding UTF8 -Value '<script>function livelyWallpaperPlaybackChanged(v) { send("paused " + JSON.parse(v).IsPaused); }</script>'
        $null = Start-Lively @{ AppFullscreenPause = 0; ProcessMonitorAlgorithm = 0 }
        Clear-Events
        Invoke-Cli @('setwp', '--file', $page)
        $null = Wait-Cond 'the page' { (Get-Events) -like 'pauses loaded*' } -Seconds 40
        try { $text = foreach ($kind in 'ordinary', 'administrator') {
            foreach ($round in 1..3) {
                Start-Sleep -Seconds 4
                Clear-Events
                $start = @{ FilePath = 'notepad.exe'; WindowStyle = 'Maximized'; PassThru = $true }
                if ($kind -eq 'administrator') { $start.Verb = 'RunAs' }
                $note = Start-Process @start
                $window = Wait-Cond 'the window' { @([Guest]::TopLevel($note.Id, 'Notepad') | Where-Object { [Guest]::IsWindowVisible($_) })[0] } -Seconds 15 -PollMs 20
                $null = Wait-Cond "the $kind window to be active" { Test-Activated $window } -Seconds 10 -PollMs 20
                $clock = [Diagnostics.Stopwatch]::StartNew()
                $null = Wait-Cond "the pause behind the $kind window" { (Get-Events) -contains 'pauses paused true' } -Seconds 15 -PollMs 20
                $paused = $clock.ElapsedMilliseconds
                Start-Sleep -Seconds 4
                if ((Get-Events) -contains 'pauses paused false') { throw "Plays on behind the $kind window" }
                Clear-Events
                if ($kind -eq 'ordinary') { Stop-Process -Id $note.Id -Force }
                else { Start-Process cmd.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList "/c taskkill /f /pid $($note.Id)" }
                $clock.Restart()
                $null = Wait-Cond "the page to go on after the $kind window" { (Get-Events) -contains 'pauses paused false' } -Seconds 15 -PollMs 20
                "$kind $paused/$($clock.ElapsedMilliseconds)"
                if ([Math]::Max($paused, $clock.ElapsedMilliseconds) -gt 2500) { throw "Too slow with the $kind window: $paused ms to pause, $($clock.ElapsedMilliseconds) ms to go on" }
            }
        } } finally {
            # A window left open would pause the wallpapers of the next checks.
            if (Get-Process notepad -ErrorAction SilentlyContinue) { Start-Process cmd.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList '/c taskkill /f /im notepad.exe' }
        }
        "Milliseconds until the page paused behind a maximised window and went on without it: $($text -join ', ')"
    }
    Invoke-Check 'PAUSE-04' {
        $null = Start-Lively
        Invoke-Cli @('setwp', '--file', $clip)
        $null = Wait-Cond 'the video to play' { (Get-Process Lively.Player.Media -ErrorAction SilentlyContinue) -and (Test-Playing) } -Seconds 40
        Start-Sleep -Seconds 2
        if (-not (Test-Playing)) { throw 'Paused although the session is not locked' }
        Lock-Session
        $null = Wait-Cond 'the player to pause' { -not (Test-Playing) } -Seconds 8
        $first = Get-Frame; Start-Sleep -Seconds 2
        if ($first -ne (Get-Frame)) { throw 'The video ran on while the session was locked' }
        Unlock-Session
        $null = Wait-Cond 'the player to go on' { Test-Playing } -Seconds 8
        'The pictures of the player changed before, stayed the same for 2 s while locked, and changed again after unlocking'
    }
    Invoke-Check 'DESK-15' {
        $null = Start-Lively @{ IsRestartAfterLockscreen = $false }
        Invoke-Cli @('setwp', '--file', $clip)
        $null = Wait-Cond 'the player' { Get-Process Lively.Player.Media -ErrorAction SilentlyContinue } -Seconds 40
        # Three times, because one slow start on a busy computer proves nothing.
        $delays = foreach ($round in 1..3) {
            # The core restarts a crashed player three times, after 1, 2 and 4 s. Then it is really gone.
            $kills = 0; $until = [DateTime]::Now.AddSeconds(50); $quiet = [Diagnostics.Stopwatch]::StartNew()
            while ($quiet.Elapsed.TotalSeconds -lt 9) {
                $now = @(Get-Process Lively.Player.Media -ErrorAction SilentlyContinue)
                if ($now) { Start-Sleep -Milliseconds 700; $now | Stop-Process -Force -ErrorAction SilentlyContinue; $kills++; $quiet.Restart() }
                if ([DateTime]::Now -gt $until) { throw "The player still came back after $kills kills" }
                Start-Sleep -Milliseconds 100
            }
            Lock-Session
            Start-Sleep -Seconds 3
            if (Get-Process Lively.Player.Media -ErrorAction SilentlyContinue) { throw 'The player came back while the session was locked' }
            [Session]::Told = [DateTime]::MinValue
            Unlock-Session
            $open = [DateTime]::Now
            $new = Wait-Cond 'the player to come back' { @(Get-Process Lively.Player.Media -ErrorAction SilentlyContinue)[0] } -Seconds 30 -PollMs 30
            $start = $new.StartTime
            $told = Wait-Cond 'the message about unlocking' { if ([Session]::Told -ne [DateTime]::MinValue) { [Session]::Told } } -Seconds 10
            Write-Host "DESK-15 round $round`: ended $kills times, open $($open.ToString('HH:mm:ss.fff')), told $($told.ToString('HH:mm:ss.fff')), player $($start.ToString('HH:mm:ss.fff'))"
            $null = Wait-Cond 'the video to play' { try { Test-Playing } catch { $false } } -Seconds 20
            [Math]::Round(($start - $told).TotalSeconds, 2)
        }
        if (@($delays | Where-Object { $_ -lt 0.6 -or $_ -gt 4 }).Count) { throw "It came back $($delays -join ', ') s after Windows reported the unlocking" }
        "Three times the player stayed away for 9 s before and 3 s during the lock, and came back $($delays -join ', ') s after Windows reported the unlocking"
    }
    # Stops the screensaver as a user does: by moving the mouse.
    function Invoke-Saver {
        param([int]$Seconds)
        Invoke-Cli @('screensaver', '--show', 'true')
        $null = Wait-Cond 'the screensaver' { @([Guest]::TopLevel(0, 'LivelyRust.Screensaver.Cover')).Count } -Seconds 20 -PollMs 50
        Start-Sleep -Seconds $Seconds
        [Guest]::ClickAt(400, 300)
        $null = Wait-Cond 'the screensaver to end' { -not @([Guest]::TopLevel(0, 'LivelyRust.Screensaver.Cover')).Count } -Seconds 15 -PollMs 50
        Start-Sleep -Seconds 2
        $locked = [Session]::Locked()
        if ($locked) { Unlock-Session; Start-Sleep -Seconds 1 }
        return $locked
    }
    Invoke-Check 'SCR-21' {
        $null = Start-Lively @{ ScreensaverLockOnResume = $true }
        Set-Page $orange
        if (Invoke-Saver 2) { throw 'Locked after 2 s, within the grace period of 5 s' }
        if (-not (Invoke-Saver 7)) { throw 'Not locked after 7 s' }
        Stop-Lively
        $null = Start-Lively @{ ScreensaverLockOnResume = $true; ScreensaverGracePeriod = 10 }
        Set-Page $orange
        if (Invoke-Saver 7) { throw 'Locked after 7 s with a grace period of 10 s' }
        'Default grace period: ending the screensaver after 2 s left the session open, after 7 s locked it. With 10 s, ending after 7 s left it open'
    }
    Invoke-Check 'SET-64' {
        # A profile without the setting gets the default, false.
        $null = Start-Lively
        Set-Page $orange
        Set-Number 'taskbar' 0
        $saved = (Get-Content -LiteralPath (Join-Path $script:Data 'Settings.json') -Raw | ConvertFrom-Json).ScreensaverLockOnResume
        if ($saved -ne $false) { throw "The default is $saved" }
        if (Invoke-Saver 7) { throw 'Locked although the setting is off' }
        Stop-Lively
        $null = Start-Lively @{ ScreensaverLockOnResume = $true }
        Set-Page $orange
        if (-not (Invoke-Saver 7)) { throw 'Not locked although the setting is on' }
        'Off by default: ending the screensaver after 7 s leaves the session open. With the setting on, the same locks it'
    }
} catch {
    Save-Screen 'fatal'
    Write-Host "[FATAL] $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    $script:Results.Add([ordered]@{ row = 'FATAL'; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
} finally {
    if ([Session]::Locked()) { Unlock-Session }
    Stop-Lively
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    if ($script:Events) { Get-Events | Set-Content -LiteralPath (Join-Path $OutputDirectory 'events.log') -Encoding UTF8 }
    Write-GuestResults
}
