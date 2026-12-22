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
function Get-CommandLines([string]$Name) {
    @(Get-CimInstance Win32_Process -Filter "Name='$Name'" | ForEach-Object CommandLine | Where-Object { $_ })
}

try {
    Invoke-Admin 'trust' "certutil -addstore TrustedPeople '$InputDirectory\lively-test.cer'; New-Item 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -Force | Out-Null; Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' AllowAllTrustedApps 1"
    $webview = "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application"
    if (-not (Test-Path "$webview\*\msedgewebview2.exe")) {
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
        $null = Wait-Cond "the user's wallpaper in the library" { (Get-LivelyUiaTexts -Hwnd $ui) -contains 'mine' } -Seconds 60 -PollMs 1000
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
        $color = Get-Color ([Guest]::GetSystemMetrics(0) - 120) 200
        if (-not (Test-Near $color @(40, 60, 200))) { throw "The desktop shows $color" }
        $real = "$packageData\Library\wallpapers\web\index.html"
        $log = Get-ChildItem "$packageData\logs\*.txt" | Sort-Object LastWriteTime | Select-Object -Last 1
        $lines = Get-CommandLines 'Lively.Player.Web.exe'
        $urls = @(Get-CommandLines 'msedgewebview2.exe') + $lines
        $urls | Set-Content -LiteralPath (Join-Path $script:OutputDirectory 'web-command-lines.txt')
        if (-not ($lines -like "*$real*")) { throw "The player got: $lines (log $($log.Name))" }
        "Asked for the wallpaper under $env:LOCALAPPDATA\Lively Wallpaper, the player was started with $real and it is on the desktop"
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
        $before = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
        Start-Package
        Wait-Core
        Invoke-Cli @('setwp', '--file', "$env:LOCALAPPDATA\Lively Wallpaper\Library\wallpapers\mine")
        $picture = Wait-Cond 'a new desktop picture' {
            $now = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
            if ($now -and $now -ne $before) { $now }
        } -Seconds 60
        if ($picture -notlike "$packageData\*" -and $picture -notlike "*\Microsoft\Windows\Themes\*") { throw "Explorer was given $picture" }
        $source = Get-ChildItem "$packageData" -Recurse -Filter 'wallpaper-capture-*.jpg' -ErrorAction SilentlyContinue | Select-Object -Last 1
        if ($picture -like "$packageData\*" -and -not (Test-Path -LiteralPath $picture)) { throw "$picture does not exist outside the package" }
        $shown = [Drawing.Bitmap]::FromFile($(if (Test-Path -LiteralPath $picture) { $picture } else { $source.FullName }))
        $p = $shown.GetPixel([int]($shown.Width / 2), [int]($shown.Height / 2)); $shown.Dispose()
        if (-not (Test-Near @($p.R, $p.G, $p.B) @(10, 120, 90))) { throw "The picture is $p" }
        "Explorer uses $picture, which shows the wallpaper"
    }

    Invoke-Check 'PKG-08' {
        if (-not (Get-Process -Name Lively -ErrorAction SilentlyContinue)) { Start-Package; Wait-Core }
        $shell = New-Object -ComObject Shell.Application
        foreach ($w in @($shell.Windows())) { $w.Quit() }
        Invoke-Cli @('app', '--showApp', 'true')
        $ui = Wait-Cond 'the interface' { Get-Ui } -Seconds 60
        $card = Wait-Cond 'the card' { Get-LivelyUiaNodes -Hwnd $ui | Where-Object Name -eq 'mine' | Select-Object -First 1 } -Seconds 60 -PollMs 1000
        [Guest]::RightClickAt([int]($card.Rect.X + $card.Rect.Width / 2), [int]($card.Rect.Y + $card.Rect.Height / 2))
        $item = Wait-Cond 'the menu' {
            foreach ($p in @(Get-Process -Name 'Lively.UI')) {
                foreach ($w in [Guest]::TopLevel($p.Id, $null)) {
                    Get-LivelyUiaNodes -Hwnd $w | Where-Object { $_.Name -eq 'Open file location' -and $_.Rect.Width -gt 0 } | Select-Object -First 1
                }
            }
        } -Seconds 10
        Save-Screen 'library-menu'
        $item = @($item)[0]
        [Guest]::ClickAt([int]($item.Rect.X + $item.Rect.Width / 2), [int]($item.Rect.Y + $item.Rect.Height / 2))
        $folder = Wait-Cond 'an Explorer window' {
            foreach ($w in @($shell.Windows())) { try { $w.Document.Folder.Self.Path } catch {} }
        } -Seconds 20
        Save-Screen 'explorer'
        if (@($folder)[0] -notlike "$packageData\Library\wallpapers*") { throw "Explorer shows $folder" }
        "Explorer opened $folder"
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
            Start-Process -FilePath $scr -ArgumentList $mode -Wait
            Start-Sleep -Seconds 6
            if (Get-Process -Name Lively -ErrorAction SilentlyContinue) { throw "'$mode' started the app although it was not running" }
        }
        Start-Package
        Wait-Core
        if (Get-Ui) { Invoke-Cli @('app', '--showApp', 'false'); $null = Wait-Cond 'the interface to close' { -not (Get-Ui) } }
        $id = (Get-Process -Name Lively).Id
        Start-Process -FilePath $scr -ArgumentList '/c' -Wait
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
