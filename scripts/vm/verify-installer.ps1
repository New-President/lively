<#
.SYNOPSIS
INST-05 and INST-15: upgrade from the original and from an earlier rewrite, and uninstall while the app runs.
.DESCRIPTION
Runs inside the disposable VM only (see run-guest.ps1). Needs lively_installer.exe and upstream.exe
(the original's 2.2.1.0 installer). With webview-offline.exe among the inputs Setup downloads nothing.
With previous.exe, the installer of the last release, the upgrade from that is checked too.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())
. (Join-Path $PSScriptRoot 'guest-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST') { throw 'Run this only inside the test VM.' }
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$script:Data = Join-Path $env:LOCALAPPDATA 'Lively Wallpaper'
$script:Library = Join-Path $script:Data 'Library'
$script:Core = $script:Cli = ''
# Two closing braces, as both Setups write it: the scripts' AppId is {{...}}, and Inno halves only the opening ones.
$name = '{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}}_is1'
$views = [ordered]@{
    user      = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
    machine   = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
    machine32 = "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\$name"
}
function Get-Installed { return @($views.Keys | Where-Object { Test-Path -LiteralPath $views[$_] }) }
# The uninstaller that Windows' list of apps starts. Its number may be 001: the original's uninstaller
# reports its end a moment before it deletes its own unins000 files.
function Get-Uninstaller([string]$View) { return (Get-ItemProperty -LiteralPath $views[$View]).UninstallString.Trim('"') }
function Get-AppFolder([string]$View) { return (Get-ItemProperty -LiteralPath $views[$View]).'Inno Setup: App Path' }
function Invoke-Setup {
    param([string]$File, [string]$Mode = '/CURRENTUSER')
    $start = @{ FilePath = (Join-Path $InputDirectory $File); PassThru = $true; Wait = $true
        ArgumentList = "$Mode /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOAUTOLAUNCH /LOG=`"$OutputDirectory\$([IO.Path]::GetFileNameWithoutExtension($File))-$((Get-Date).Ticks).log`"" }
    if ($Mode -eq '/ALLUSERS') { $start.Verb = 'RunAs' }
    $setup = Start-Process @start
    if ($setup.ExitCode -ne 0) { throw "$File $Mode exited with $($setup.ExitCode)" }
    Stop-Lively
}
# The app folder holds what the package's own list names, and nothing older.
function Assert-RewriteOnly {
    if (((Get-Installed) -join ',') -ne 'user') { throw "Installed entries: $((Get-Installed) -join ',')" }
    $app = (Get-AppFolder 'user').TrimEnd('\')
    $listed = @((Get-Content -Raw -LiteralPath (Join-Path $app 'package.json') | ConvertFrom-Json).files | ForEach-Object { $_.path.Replace('/', '\') })
    $present = @(Get-ChildItem -LiteralPath $app -Recurse -File | ForEach-Object { $_.FullName.Substring($app.Length + 1) })
    $own = [IO.Path]::GetFileNameWithoutExtension((Get-Uninstaller 'user'))
    if ("$own.exe" -notin $present -or "$own.dat" -notin $present) { throw "The registered uninstaller $own is not there" }
    # Any other uninstaller is one of the original's.
    $extra = @($present | Where-Object { $_ -notin $listed -and $_ -notlike "$own.*" -and $_ -ne 'package.json' })
    $missing = @($listed | Where-Object { $_ -notin $present })
    if ($extra.Count -or $missing.Count) { throw "Left over: $($extra -join ', '); missing: $($missing -join ', ')" }
    # One entry in the Start menu: an upgrade leaves none under the old name.
    $script:Links = @(Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs", "$env:ProgramData\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter '*.lnk' | Where-Object Name -Match '^(Lively|Rustly)' | ForEach-Object Name)
    if ($script:Links.Count -ne 1) { throw "Start menu: $($script:Links -join ', ')" }
    $script:Core = Join-Path $app 'Lively.exe'
    $script:Cli = Join-Path $app 'Livelycu.exe'
    return $present.Count
}
function Start-Installed {
    $core = Start-Process -FilePath $script:Core -PassThru
    $null = Wait-Cond 'the core' {
        if ($core.HasExited) { throw "Lively.exe exited with $($core.ExitCode)" }
        $ErrorActionPreference = 'Continue'
        $null = & $script:Cli app 2>&1
        return ($LASTEXITCODE -eq 0)
    } -Seconds 60
    return $core
}
function Get-Setting([string]$Key) { return (Get-Content -Raw -LiteralPath (Join-Path $script:Data 'Settings.json') | ConvertFrom-Json).$Key }
# The user's wallpaper, the setting and every folder of the old library are still there and usable.
function Assert-UserData {
    if ((Get-Setting 'AudioVolumeGlobal') -ne 37) { throw "AudioVolumeGlobal is $(Get-Setting 'AudioVolumeGlobal'), not 37" }
    $now = Get-FileHash -LiteralPath (Join-Path $script:Mine 'index.html')
    if ($now.Hash -ne $script:MineHash) { throw 'The user wallpaper changed' }
    $lost = @($script:Folders | Where-Object { -not (Test-Path -LiteralPath (Join-Path "$script:Library\wallpapers" $_)) })
    if ($lost.Count) { throw "Lost wallpapers: $($lost -join ', ')" }
}
function Assert-Usable {
    $core = Start-Installed
    Clear-Events
    Invoke-Cli @('setwp', '--file', $script:Mine)
    $null = Wait-Cond 'the user wallpaper' { @(Get-Events) -match '^mine loaded' } -Seconds 60
    Assert-UserData
    return $core
}

try {
    Install-WebViewOffline $InputDirectory
    Start-EventServer
    Invoke-Check 'INST-05' {
        Invoke-Setup 'upstream.exe'
        $app = Get-AppFolder 'user'
        # The original's own first start writes its settings and unpacks its library.
        $old = Start-Process -FilePath (Join-Path $app 'Lively.exe') -PassThru
        $null = Wait-Cond "the original's library" {
            (Test-Path "$script:Data\Settings.json") -and @(Get-ChildItem "$script:Library\wallpapers" -Directory -ErrorAction SilentlyContinue).Count -ge 5
        } -Seconds 120
        Start-Sleep -Seconds 5
        Save-Screen 'original'
        Stop-Lively
        $script:Mine = New-PageWallpaper 'mine' 'rgb(40,60,200)'
        $script:MineHash = (Get-FileHash -LiteralPath (Join-Path $script:Mine 'index.html')).Hash
        $settings = Get-Content -Raw -LiteralPath "$script:Data\Settings.json" | ConvertFrom-Json
        if ($settings.AudioVolumeGlobal -eq 37) { throw 'The original already uses 37' }
        $settings.AudioVolumeGlobal = 37
        $settings.IsFirstRun = $false
        [IO.File]::WriteAllText("$script:Data\Settings.json", ($settings | ConvertTo-Json -Depth 10))
        $script:Folders = @(Get-ChildItem "$script:Library\wallpapers" -Directory | ForEach-Object Name)
        $before = @(Get-ChildItem -LiteralPath $app -Recurse -File).Count

        Invoke-Setup 'lively_installer.exe'
        $files = Assert-RewriteOnly
        Assert-UserData
        $null = Assert-Usable
        Save-Screen 'upgraded'
        Stop-Lively
        $lines = @("per user: $before files of the original replaced by $files, $($script:Folders.Count) wallpapers and the volume kept, the user's wallpaper shown")

        Invoke-Setup 'lively_installer.exe'
        $null = Assert-RewriteOnly
        Assert-UserData
        $lines += 'over itself: the same'

        if (Test-Path -LiteralPath (Join-Path $InputDirectory 'previous.exe')) {
            $new = (Get-Item -LiteralPath $script:Core).VersionInfo.ProductVersion
            Start-Process -FilePath (Get-Uninstaller 'user') -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait
            Invoke-Setup 'previous.exe'
            $null = Assert-RewriteOnly
            $previous = (Get-Item -LiteralPath $script:Core).VersionInfo.ProductVersion
            if ($previous -eq $new) { throw "previous.exe is $previous too" }
            $null = Assert-Usable
            Stop-Lively # Setup waits for the app to close, as it does when it updates itself
            Invoke-Setup 'lively_installer.exe'
            $null = Assert-RewriteOnly
            $now = (Get-Item -LiteralPath $script:Core).VersionInfo.ProductVersion
            if ($now -ne $new) { throw "Still $now after the upgrade to $new" }
            if ($script:Links[0] -ne 'Rustly Wallpaper.lnk') { throw "Start menu: $($script:Links[0])" }
            $null = Assert-Usable
            Stop-Lively
            $lines += "from $previous to ${now}: the same"
        }

        Start-Process -FilePath (Get-Uninstaller 'user') -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait
        Invoke-Setup 'upstream.exe' '/ALLUSERS'
        if (((Get-Installed) -join ',') -notmatch '^machine') { throw "The original is not installed for all users: $((Get-Installed) -join ',')" }
        $kind = (Get-Installed) -join ','
        Invoke-Setup 'lively_installer.exe'
        $null = Assert-RewriteOnly
        Assert-UserData
        $lines += "for all users ($kind): the same"

        # The 32-bit registry view: an old 32-bit installer wrote its entry there.
        Start-Process -FilePath (Get-Uninstaller 'user') -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait
        $stub = Join-Path $env:TEMP 'old32.exe'
        Add-Type -OutputAssembly $stub -OutputType ConsoleApplication -TypeDefinition @'
static class P { static int Main(string[] a) { System.IO.File.WriteAllText(System.IO.Path.Combine(System.IO.Path.GetTempPath(), "old32.txt"), string.Join(" ", a)); return 0; } }
'@
        Start-Process reg.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList "add `"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name`" /reg:32 /v UninstallString /d $stub /f"
        Invoke-Setup 'lively_installer.exe'
        $arguments = Get-Content -Raw -LiteralPath (Join-Path $env:TEMP 'old32.txt')
        if ($arguments -notmatch '/VERYSILENT' -or $arguments -notmatch '/SUPPRESSMSGBOXES') { throw "The 32-bit entry was called with '$arguments'" }
        Start-Process reg.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList "delete `"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name`" /reg:32 /f"
        $null = Assert-RewriteOnly
        ($lines + '32-bit entry: its uninstaller ran silently') -join '; '
    }
    Invoke-Check 'INST-15' {
        if ((Get-Installed) -notcontains 'user') { Invoke-Setup 'lively_installer.exe' }
        $files = Assert-RewriteOnly
        if (-not (Test-Path "$script:Library\wallpapers\mine")) {
            $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
            $script:Mine = New-PageWallpaper 'mine' 'rgb(40,60,200)'
        }
        $core = Start-Installed
        Clear-Events
        Invoke-Cli @('setwp', '--file', $script:Mine)
        $null = Wait-Cond 'the wallpaper' { @(Get-Events) -match '^mine loaded' } -Seconds 60
        $app = Get-AppFolder 'user'
        $uninstall = Start-Process -FilePath (Get-Uninstaller 'user') -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru -Wait
        if ($uninstall.ExitCode -ne 0) { throw "The uninstaller exited with $($uninstall.ExitCode)" }
        if (-not $core.HasExited) { throw 'The core still runs' }
        $null = Wait-Cond 'the players to end' { (Get-Players).Count -eq 0 } -Seconds 20
        $left = { @(Get-ChildItem -LiteralPath $app -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object FullName) }
        try { $null = Wait-Cond 'an empty app folder' { -not @(& $left).Count } -Seconds 20 } catch { throw "Files are left in the app folder: $((& $left) -join ', ')" }
        if (@(Get-Installed).Count) { throw "Still registered: $((Get-Installed) -join ',')" }
        if ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').PSObject.Properties.Name -contains 'Lively') { throw 'The startup entry is still there' }
        if (-not (Test-Path (Join-Path $script:Mine 'index.html')) -or -not (Test-Path "$script:Data\Settings.json")) { throw 'User data is gone' }
        "Uninstalled while a wallpaper was shown: core and players ended, $files files, the uninstall entry and the startup entry gone; wallpapers and settings kept"
    }
} finally {
    Stop-Lively
    $logs = Join-Path $script:Data 'logs'
    if (Test-Path $logs) { Copy-Item -Path $logs -Destination (Join-Path $OutputDirectory 'core_logs') -Recurse -Force }
    Write-GuestResults
}
