<#
.SYNOPSIS
INST-13 and SCR2-09 on a clean Windows 10 with nothing preinstalled.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). The screensaver stub runs first, before
Setup can bring any runtime. Then Setup runs silently and one wallpaper of each type is applied.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Core = $script:Cli = ''
$work = Join-Path $env:TEMP 'samples'
$null = New-Item -ItemType Directory -Path $work -Force

try {
    Invoke-Check 'SCR2-09' {
        $system = "$env:SystemRoot\System32"
        $scr = "$system\Lively.scr"
        # VMware Tools brings the VC++ runtime: out of the way for this check.
        Start-Process cmd.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList "/c copy /y $InputDirectory\Lively.scr $scr & for %f in ($system\vcruntime140*.dll $system\msvcp140*.dll) do ren %f %~nxf.off"
        try {
        if (Get-Item "$system\vcruntime140*.dll", "$system\msvcp140*.dll" -ErrorAction SilentlyContinue) { throw 'This Windows still has the VC++ runtime' }
        $size = (Get-Item $scr).Length
        if ($size -gt 32KB) { throw "The stub is $size bytes" }
        foreach ($arguments in '/p 1', '/c', '/s') {
            Start-Stub $scr $arguments
        }
        } finally {
            Start-Process cmd.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList "/c for %f in ($system\*140*.dll.off) do ren %f %~nf"
        }
        "$size bytes, alone in System32 without the VC++ runtime: /p, /c and /s all ended normally"
    }
    Invoke-Check 'INST-13' {
        $setup = Start-Process -FilePath (Join-Path $InputDirectory 'lively_installer.exe') -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH' -PassThru -Wait
        if ($setup.ExitCode -ne 0) { throw "Setup exited with $($setup.ExitCode)" }
        $app = Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall' |
            ForEach-Object { $_.GetValue('Inno Setup: App Path') } | Where-Object { $_ -and (Test-Path (Join-Path $_ 'Lively.exe')) } | Select-Object -First 1
        if (-not $app) { throw 'Setup left no installed app' }
        $script:Core = Join-Path $app 'Lively.exe'
        $script:Cli = Join-Path $app 'Livelycu.exe'
        Stop-Lively
        $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
        Start-EventServer

        # One sample per type, each with its own colour.
        foreach ($sample in @('picture.png', 200, 30, 30), @('animation.gif', 30, 160, 40)) {
            $bmp = [Drawing.Bitmap]::new(640, 400)
            $g = [Drawing.Graphics]::FromImage($bmp)
            $g.Clear([Drawing.Color]::FromArgb($sample[1], $sample[2], $sample[3]))
            $g.Dispose()
            $format = if ($sample[0] -like '*.gif') { [Drawing.Imaging.ImageFormat]::Gif } else { [Drawing.Imaging.ImageFormat]::Png }
            $bmp.Save((Join-Path $work $sample[0]), $format)
            $bmp.Dispose()
        }
        Add-Type -OutputAssembly (Join-Path $work 'program.exe') -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @'
using System.Windows.Forms; using System.Drawing;
static class P { [System.STAThread] static void Main() { Application.Run(new Form { Text = "Program sample", BackColor = Color.FromArgb(200, 160, 20), FormBorderStyle = FormBorderStyle.None, WindowState = FormWindowState.Maximized }); } }
'@
        $web = New-PageWallpaper 'web' 'rgb(40,60,200)'
        $null = Start-Lively
        $x = [Guest]::GetSystemMetrics(0) - 120
        $lines = foreach ($sample in @(
                @('web page', $web, @(40, 60, 200)), @('picture', "$work\picture.png", @(200, 30, 30)),
                @('animated gif', "$work\animation.gif", @(30, 160, 40)), @('program', "$work\program.exe", @(200, 160, 20)),
                @('video', (Join-Path $InputDirectory 'sample.mp4'), $null))) {
            $before = Get-Color $x 200
            Invoke-Cli @('setwp', '--file', $sample[1])
            $seen = Wait-Cond "the $($sample[0]) on the desktop" {
                $c = Get-Color $x 200
                if ($sample[2]) { if (Test-Near $c $sample[2]) { return $c -join ',' } }
                elseif ((Get-Process -Name mpv, 'Lively.Player.Media' -ErrorAction SilentlyContinue) -and -not (Test-Near $c $before)) { return $c -join ',' }
            } -Seconds 45
            Save-Screen "type-$($sample[0] -replace ' ', '-')"
            "$($sample[0]) ($seen)"
        }
        "Silent Setup on Windows $((Get-CimInstance Win32_OperatingSystem).Version), then on the desktop: $($lines -join ', ')"
    }
} finally {
    Stop-Lively
    Get-Process -Name program -ErrorAction SilentlyContinue | Stop-Process -Force
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    Write-GuestResults
}
