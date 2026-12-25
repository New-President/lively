<#
.SYNOPSIS
Runs one check script inside the disposable test VM and brings its results back.
.DESCRIPTION
Reverts the VM to its snapshot, starts it, copies the input files, runs the script in the guest's
desktop session, copies the results out and stops the VM. The host's desktop and apps are not used.
While the script runs, it can ask the host for what no program in the guest can do: unlock the
session, sign in, resume after a guest reboot, or take a picture of the lock screen
(Request-Host in guest-common.ps1).
.EXAMPLE
pwsh -File scripts/vm/run-guest.ps1 -Vmx D:\vm\win10\win10.vmx -Script verify-win10.ps1 -Files lively_installer.exe,sandbox_rpc.exe,sample.mp4 -OutputDirectory .runs/win10
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Vmx,
    [Parameter(Mandatory)][string]$Script,
    [Parameter(Mandatory)][string[]]$Files,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string[]]$Only = @(),
    [string]$Snapshot = 'clean',
    [switch]$KeepRunning,
    # Run again in a VM left on by -KeepRunning; only the scripts are copied.
    [switch]$Reuse,
    # How many displays the virtual graphics card offers; 0 keeps what the VM has.
    [int]$Displays = 0,
    [int]$Minutes = 45,
    [string]$VMware = "$env:ProgramFiles\VMware\VMware Workstation"
)
$ErrorActionPreference = 'Stop'
$vmrun = Join-Path $VMware 'vmrun.exe'
$Vmx = (Resolve-Path -LiteralPath $Vmx).Path
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath (Join-Path $OutputDirectory 'results.json')) { throw "$OutputDirectory already has results" }
$null = New-Item -ItemType Directory -Path $OutputDirectory -Force
$Files = @($Files | ForEach-Object { $_ -split ',' } | ForEach-Object { (Resolve-Path -LiteralPath $_).Path })
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })

function Invoke-Vmrun {
    param([string[]]$Words, [switch]$AllowFailure)
    $out = & $vmrun -T ws -gu tester -gp tester @Words 2>&1
    if ($LASTEXITCODE -ne 0 -and -not $AllowFailure) { throw "vmrun $($Words[0]) failed: $out" }
    return $out
}
# One key opens the lock screen, then the password. The account and its password are the test VM's own.
function Send-SignIn {
    $vmcli = Join-Path $VMware 'vmcli.exe'
    foreach ($step in @(' ', 2), @('tester', 1), @("`n", 0)) {
        $out = & $vmcli $Vmx MKS sendKeySequence $step[0] 2>&1
        if ($LASTEXITCODE -ne 0) { throw "sendKeySequence failed: $out" }
        Start-Sleep -Seconds $step[1]
    }
}
$tool = 'C:\Program Files\VMware\VMware Tools\rpctool.exe'
$powershell = 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'
function Start-GuestScript {
    # Around a reboot Explorer can be listed while the user is not signed in yet; vmrun then starts nothing.
    $signedIn = [DateTime]::UtcNow.AddMinutes(3)
    while ($true) {
        try {
            $null = Invoke-Vmrun runProgramInGuest, $Vmx, '-noWait', '-activeWindow', '-interactive', $powershell, '-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', 'C:\in\run.ps1'
            return
        } catch {
            if ("$_" -notmatch 'must be logged in interactively' -or [DateTime]::UtcNow -gt $signedIn) { throw }
            Write-Host 'The guest user is not signed in yet'
            Start-Sleep -Seconds 5
        }
    }
}
# VMware notes the values of a blue screen in its log.
function Get-CrashCount {
    @(Select-String -LiteralPath (Join-Path (Split-Path $Vmx) 'vmware.log') -SimpleMatch 'Synthetic MSR[0x40000100]' -ErrorAction SilentlyContinue).Count
}
function Wait-GuestDesktop {
    param([string]$Failure, [int]$Crashes = [int]::MaxValue)
    $desktopDeadline = [DateTime]::UtcNow.AddMinutes(6)
    while (-not ((Invoke-Vmrun listProcessesInGuest, $Vmx -AllowFailure) -match 'explorer\.exe')) {
        $crashed = Get-CrashCount
        if ($crashed -ge $Crashes) { throw "$Failure`: $crashed blue screens" }
        if ([DateTime]::UtcNow -gt $desktopDeadline) { throw $Failure }
        Start-Sleep -Seconds 5
    }
    Start-Sleep -Seconds 15
}
try {
    if (-not $Reuse) {
        # The inputs go in as a CD: vmrun copies less than 1 MB/s.
        $inputs = Join-Path $OutputDirectory 'inputs'
        $null = New-Item -ItemType Directory -Path $inputs -Force
        Copy-Item -LiteralPath (@($Files) + @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter *.ps1).FullName + (Join-Path $PSScriptRoot '../sandbox-common.ps1')) -Destination $inputs
        & (Join-Path $VMware 'mkisofs.exe') -quiet -J -r -V INPUT -o "$OutputDirectory\inputs.iso" $inputs
        if ($LASTEXITCODE -ne 0) { throw 'mkisofs failed' }
        Remove-Item -LiteralPath $inputs -Recurse
        # Now and then Windows crashes while it starts in this VM. After two blue screens it offers
        # repairs and waits, so start again from the snapshot.
        for ($try = 1; $true; $try++) {
            $null = Invoke-Vmrun revertToSnapshot, $Vmx, $Snapshot
            $config = (Get-Content -LiteralPath $Vmx) -notmatch '^sata0:2\.'
            if ($Displays) { $config = @($config -notmatch '^svga\.numDisplays') + "svga.numDisplays = `"$Displays`"" }
            $config + 'sata0:2.present = "TRUE"', 'sata0:2.deviceType = "cdrom-image"', "sata0:2.fileName = `"$OutputDirectory\inputs.iso`"" | Set-Content -LiteralPath $Vmx -Encoding utf8NoBOM
            $null = Invoke-Vmrun start, $Vmx, nogui
            # Interactive programs need the desktop session, which exists once Explorer runs.
            try { Wait-GuestDesktop 'The guest did not reach its desktop' -Crashes 2; break }
            catch {
                if ($try -eq 3) { throw }
                Write-Host "$_. Starting it again."
                $null = Invoke-Vmrun stop, $Vmx, hard -AllowFailure
            }
        }
        foreach ($directory in 'C:\in', 'C:\out') { $null = Invoke-Vmrun createDirectoryInGuest, $Vmx, $directory -AllowFailure }
    } else {
        foreach ($name in $Script, 'guest-common.ps1') { $null = Invoke-Vmrun copyFileFromHostToGuest, $Vmx, (Join-Path $PSScriptRoot $name), "C:\in\$name" }
    }
    # A file, because vmrun does not keep quotes in arguments.
    $command = "& 'C:\in\$Script' -InputDirectory C:\in -OutputDirectory C:\out"
    if ($Only.Count) { $command += " -Only $($Only -join ',')" }
    $launcher = New-TemporaryFile
    Set-Content -LiteralPath $launcher -Value $(if ($Reuse) { 'if (-not (Test-Path C:\in\resume.txt)) { Remove-Item C:\out\* -Recurse -Force }' } else { 'if (-not (Test-Path C:\in\resume.txt)) { Copy-Item -Path ((Get-Volume -FileSystemLabel INPUT).DriveLetter + ":\*") -Destination C:\in; attrib -r C:\in\* }' }), "try { $command *>> C:\out\transcript.log } catch { `$_ | Out-String | Add-Content C:\out\transcript.log -Encoding Unicode; `$_.ScriptStackTrace | Add-Content C:\out\transcript.log -Encoding Unicode }", 'Compress-Archive -Path C:\out\* -DestinationPath C:\in\out.zip -Force', "& '$tool' 'info-set guestinfo.lively.request 0 done'", '[Environment]::Exit(0)'
    $null = Invoke-Vmrun copyFileFromHostToGuest, $Vmx, $launcher.FullName, 'C:\in\run.ps1'
    Remove-Item -LiteralPath $launcher
    foreach ($name in 'lively.request', 'lively.reply') { $null = Invoke-Vmrun writeVariable, $Vmx, guestVar, $name, '-' }
    Start-GuestScript
    # The guest writes "<number> <what> [<detail>]" and waits until the number comes back.
    $deadline = [DateTime]::UtcNow.AddMinutes($Minutes)
    $answered = '-'
    $rebooted = $false
    :guestRequests while ($true) {
        $request = "$(Invoke-Vmrun readVariable, $Vmx, guestVar, lively.request)".Trim()
        if ($request -eq '0 done') { break }
        if ($request -and $request -ne $answered) {
            $number, $what, $detail = $request -split ' ', 3
            Write-Host "guest asks: $what $detail"
            switch ($what) {
                'unlock' { Send-SignIn }
                'signin' {
                    # The guest signs out as soon as it has the answer; sign in when its desktop is gone.
                    $null = Invoke-Vmrun writeVariable, $Vmx, guestVar, lively.reply, $number
                    $gone = [DateTime]::UtcNow.AddMinutes(2)
                    while ((Invoke-Vmrun listProcessesInGuest, $Vmx -AllowFailure) -match 'explorer\.exe') {
                        if ([DateTime]::UtcNow -gt $gone) { throw 'The guest did not sign out' }
                        Start-Sleep -Seconds 2
                    }
                    Start-Sleep -Seconds 10
                    Send-SignIn
                }
                'reboot' {
                    if ($rebooted) { throw 'The guest requested a second reboot' }
                    $rebooted = $true
                    $known = Get-CrashCount
                    # The guest schedules shutdown after the reply and leaves resume.txt with its boot time.
                    $null = Invoke-Vmrun writeVariable, $Vmx, guestVar, lively.reply, $number
                    $gone = [DateTime]::UtcNow.AddMinutes(2)
                    while ((Invoke-Vmrun listProcessesInGuest, $Vmx -AllowFailure) -match 'explorer\.exe') {
                        if ("$(Invoke-Vmrun readVariable, $Vmx, guestVar, lively.request -AllowFailure)".Trim() -eq '0 done') { break guestRequests }
                        if ([DateTime]::UtcNow -gt $gone) { throw 'The guest did not leave its desktop for reboot' }
                        Start-Sleep -Seconds 2
                    }
                    # Windows can crash in this start too, and then stand still. The files it needs are on its disk.
                    for ($try = 1; $true; $try++) {
                        try { Wait-GuestDesktop 'The guest did not return to its desktop after reboot' -Crashes ($known + 1); break }
                        catch {
                            if ($try -eq 3 -or (Get-CrashCount) -le $known) { throw }
                            Write-Host "$_. Resetting it."
                            $known = Get-CrashCount
                            $null = Invoke-Vmrun reset, $Vmx, hard
                        }
                    }
                    $null = Invoke-Vmrun writeVariable, $Vmx, guestVar, lively.request, '-'
                    Start-GuestScript
                    $answered = '-'
                    continue guestRequests
                }
                'picture' { $null = Invoke-Vmrun captureScreen, $Vmx, (Join-Path $OutputDirectory "$detail.png") -AllowFailure }
                default { throw "The guest asks for '$request'" }
            }
            $null = Invoke-Vmrun writeVariable, $Vmx, guestVar, lively.reply, $number
            $answered = $request
        }
        if ([DateTime]::UtcNow -gt $deadline) { throw "The guest script did not finish in $Minutes minutes" }
        Start-Sleep -Seconds 1
    }
    $zip = Join-Path $OutputDirectory 'out.zip'
    $null = Invoke-Vmrun copyFileFromGuestToHost, $Vmx, 'C:\in\out.zip', $zip
    Expand-Archive -LiteralPath $zip -DestinationPath $OutputDirectory -Force
    Remove-Item -LiteralPath $zip
} finally {
    if (-not $KeepRunning) { $null = Invoke-Vmrun stop, $Vmx, hard -AllowFailure }
    if (-not $KeepRunning) { Remove-Item -LiteralPath "$OutputDirectory\inputs.iso" -ErrorAction SilentlyContinue }
}
$results = Join-Path $OutputDirectory 'results.json'
if (-not (Test-Path -LiteralPath $results)) { throw "The guest wrote no results; see $OutputDirectory\transcript.log" }
$report = Get-Content -LiteralPath $results -Raw | ConvertFrom-Json
Write-Host "Guest Windows $($report.os), core SHA-256 $($report.core_sha256)"
$report.results | Format-Table -Wrap row, status, detail
if ($report.results | Where-Object status -ne 'PASS') { exit 1 }
