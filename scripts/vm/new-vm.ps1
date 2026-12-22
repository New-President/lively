<#
.SYNOPSIS
Creates a disposable Windows 10 test VM in VMware Workstation, unattended, with a "clean" snapshot.
.DESCRIPTION
Needs a Windows 10 Enterprise Evaluation ISO from Microsoft. The guest account is tester / tester.
Setup, VMware Tools and the shutdown before the snapshot run without input (about 20 minutes).
Two displays are configured; the guest starts with one.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Iso,
    [Parameter(Mandatory)][string]$Directory,
    [int]$MemoryMB = 4096,
    [string]$VMware = "$env:ProgramFiles\VMware\VMware Workstation"
)
$ErrorActionPreference = 'Stop'
$Iso = (Resolve-Path -LiteralPath $Iso).Path
$Directory = [IO.Path]::GetFullPath($Directory)
$name = Split-Path -Leaf $Directory
$vmx = Join-Path $Directory "$name.vmx"
if (Test-Path -LiteralPath $vmx) { throw "$vmx already exists" }
$null = New-Item -ItemType Directory -Path $Directory -Force

$answers = Join-Path $Directory 'answers'
$null = New-Item -ItemType Directory -Path $answers -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Autounattend.xml') -Destination $answers
& "$VMware\mkisofs.exe" -quiet -J -r -o "$Directory\answers.iso" $answers
if ($LASTEXITCODE -ne 0) { throw 'mkisofs failed' }
& "$VMware\vmware-vdiskmanager.exe" -c -s 48GB -a lsisas1068 -t 0 "$Directory\$name.vmdk"
if ($LASTEXITCODE -ne 0) { throw 'vmware-vdiskmanager failed' }

@"
.encoding = "UTF-8"
config.version = "8"
virtualHW.version = "19"
displayName = "$name"
guestOS = "windows9-64"
numvcpus = "4"
cpuid.coresPerSocket = "4"
memsize = "$MemoryMB"
pciBridge0.present = "TRUE"
pciBridge4.present = "TRUE"
pciBridge4.virtualDev = "pcieRootPort"
pciBridge4.functions = "8"
scsi0.present = "TRUE"
scsi0.virtualDev = "lsisas1068"
scsi0:0.present = "TRUE"
scsi0:0.fileName = "$name.vmdk"
sata0.present = "TRUE"
sata0:0.present = "TRUE"
sata0:0.deviceType = "cdrom-image"
sata0:0.fileName = "$Iso"
sata0:1.present = "TRUE"
sata0:1.deviceType = "cdrom-image"
sata0:1.fileName = "answers.iso"
sata0:2.present = "TRUE"
sata0:2.deviceType = "cdrom-image"
sata0:2.fileName = "$VMware\windows.iso"
ethernet0.present = "TRUE"
ethernet0.virtualDev = "e1000e"
ethernet0.connectionType = "nat"
sound.present = "TRUE"
sound.virtualDev = "hdaudio"
sound.autoDetect = "TRUE"
usb.present = "TRUE"
usb_xhci.present = "TRUE"
svga.autodetect = "FALSE"
svga.numDisplays = "2"
svga.maxWidth = "5120"
svga.maxHeight = "2160"
svga.vramSize = "134217728"
mks.enable3d = "TRUE"
tools.syncTime = "TRUE"
bios.bootOrder = "hdd,cdrom"
"@ | Set-Content -LiteralPath $vmx -Encoding utf8NoBOM

& "$VMware\vmrun.exe" -T ws start $vmx nogui
if ($LASTEXITCODE -ne 0) { throw 'vmrun start failed' }
Write-Host 'Installing Windows. The guest shuts down when it is ready.'
$deadline = [DateTime]::UtcNow.AddMinutes(90)
while ((& "$VMware\vmrun.exe" list) -contains $vmx) {
    if ([DateTime]::UtcNow -gt $deadline) { throw "Setup did not finish; look at the VM: $vmx" }
    Start-Sleep -Seconds 30
}
# The media are not needed again and would tie the VM to these files.
(Get-Content -LiteralPath $vmx) -replace '^(sata0:[012]\.present) = "TRUE"', '$1 = "FALSE"' | Set-Content -LiteralPath $vmx -Encoding utf8NoBOM
& "$VMware\vmrun.exe" -T ws snapshot $vmx clean
if ($LASTEXITCODE -ne 0) { throw 'snapshot failed' }
Write-Host "Ready: $vmx, snapshot 'clean'"
