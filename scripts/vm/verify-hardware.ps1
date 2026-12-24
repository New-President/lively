<#
.SYNOPSIS
Checks PAUSE-07, AUD-06, SET-82 and AV-03 with virtual hardware on Windows 10.
.DESCRIPTION
Run from the clean VM snapshot with run-guest.ps1. The guest enables test signing,
reboots once and installs the sample drivers. Reverting the snapshot removes them.
Inputs: lively_installer.exe, sandbox_rpc.exe (with set-visualizer-device), virtual-hardware.zip.
The optional webview-offline.exe is handled by Install-Candidate.
#>
param([Parameter(Mandatory)][string]$InputDirectory, [Parameter(Mandatory)][string]$OutputDirectory, [string[]]$Only = @())

. (Join-Path $PSScriptRoot 'guest-common.ps1')
if ($env:COMPUTERNAME -ne 'LIVELYTEST' -or (Get-CimInstance Win32_ComputerSystem).Manufacturer -notlike 'VMware*') {
    throw 'Run this only inside the disposable VMware test guest.'
}
if (Restart-Elevated $PSCommandPath $InputDirectory $OutputDirectory $Only) { return }
$rows = 'PAUSE-07', 'AUD-06', 'SET-82', 'AV-03'
$script:Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
if ($script:Only | Where-Object { $_ -notin $rows }) { throw 'Unknown hardware row in -Only' }
$selected = @($rows | Where-Object { -not $script:Only.Count -or $_ -in $script:Only })
$script:Core = $script:Cli = ''
$script:Rpc = Join-Path $InputDirectory 'sandbox_rpc.exe'
$script:Data = Join-Path $env:TEMP ('Lively-Hardware-' + [Guid]::NewGuid().ToString('N'))
$script:Library = Join-Path $script:Data 'Library'
$env:LIVELY_DATA_DIR = $script:Data
$script:Listener = $null

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public static class Hardware {
    [StructLayout(LayoutKind.Sequential)]
    public struct Power {
        public byte AC, Flag, Percent, Saver;
        public uint SecondsLeft, FullSeconds;
        public override string ToString() { return String.Format("AC={0} flag=0x{1:X2} charge={2}%", AC, Flag, Percent); }
    }
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetSystemPowerStatus(out Power status);
    [DllImport("cfgmgr32.dll", CharSet=CharSet.Unicode)] static extern uint CM_Get_Device_Interface_List_SizeW(out uint size, ref Guid id, string node, uint flags);
    [DllImport("cfgmgr32.dll", CharSet=CharSet.Unicode)] static extern uint CM_Get_Device_Interface_ListW(ref Guid id, string node, [Out] char[] path, uint size, uint flags);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern SafeFileHandle CreateFileW(string path, uint access, uint share, IntPtr security, uint creation, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool DeviceIoControl(SafeFileHandle file, uint code, int[] input, int bytes, IntPtr output, int outputBytes, out uint used, IntPtr overlapped);

    public static Power ReadPower() {
        Power status;
        if (!GetSystemPowerStatus(out status)) throw new Win32Exception();
        return status;
    }
    public static string BatteryPath() {
        Guid id = new Guid("DAD1F940-CDD0-461F-B23F-C2C663D6E9EB");
        uint size;
        uint result = CM_Get_Device_Interface_List_SizeW(out size, ref id, null, 0);
        if (result != 0) throw new Exception("SimBatt interface list size: CONFIGRET " + result);
        if (size <= 1) return null;
        char[] paths = new char[size];
        result = CM_Get_Device_Interface_ListW(ref id, null, paths, size, 0);
        if (result == 26) return null; // CR_BUFFER_SMALL, retry enumeration.
        if (result != 0) throw new Exception("SimBatt interface list: CONFIGRET " + result);
        return new string(paths).Split('\0')[0];
    }
    public static void SetPower(string path, bool ac) {
        using (SafeFileHandle h = CreateFileW(path, 0x40000000, 3, IntPtr.Zero, 3, 0, IntPtr.Zero)) {
            if (h.IsInvalid) throw new Win32Exception();
            uint used;
            // IOCTL_SIMBATT_SET_STATUS, with BATTERY_STATUS (state, capacity, voltage, rate).
            uint ioctl = (0x29u << 16) | (2u << 14) | (0x800u << 2);
            int[] status = { ac ? 1 : 2, 80, 12000, ac ? 0 : -5 };
            if (!DeviceIoControl(h, ioctl, status, 16, IntPtr.Zero, 0, out used, IntPtr.Zero))
                throw new Win32Exception();
        }
    }

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDeviceEnumerator {
        void EnumAudioEndpoints(int flow, int states, out IntPtr collection);
        void GetDefaultAudioEndpoint(int flow, int role, out IDevice device);
    }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDevice {
        void Activate(ref Guid id, int context, IntPtr parameters, out IntPtr result);
        void OpenPropertyStore(int access, out IntPtr store);
        void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
    }
    // Windows 10 PolicyConfig. Only SetDefaultEndpoint is called.
    [ComImport, Guid("F8679F50-850A-41CF-9C72-430F290290C8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPolicyConfig {
        void GetMixFormat(); void GetDeviceFormat(); void ResetDeviceFormat(); void SetDeviceFormat();
        void GetProcessingPeriod(); void SetProcessingPeriod(); void GetShareMode(); void SetShareMode();
        void GetPropertyValue(); void SetPropertyValue();
        void SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role);
    }
    public static string DefaultOutput() {
        var e = (IDeviceEnumerator)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")));
        try {
            IDevice d;
            e.GetDefaultAudioEndpoint(0, 1, out d); // eRender, eMultimedia
            try { string id; d.GetId(out id); return id; }
            finally { Marshal.ReleaseComObject(d); }
        } finally { Marshal.ReleaseComObject(e); }
    }
    public static void SetDefaultOutput(string id) {
        var policy = (IPolicyConfig)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("870AF99C-171D-4F9E-AF0D-E63DF40C2BC9")));
        try { policy.SetDefaultEndpoint(id, 1); }
        finally { Marshal.ReleaseComObject(policy); }
    }

    [StructLayout(LayoutKind.Sequential, Pack=2)]
    struct WaveFormat { public ushort Tag, Channels; public uint Rate, ByteRate; public ushort Align, Bits, Extra; }
    [StructLayout(LayoutKind.Sequential)]
    struct WaveHeader {
        public IntPtr Data;
        public uint Length, Recorded;
        public IntPtr User;
        public uint Flags, Loops;
        public IntPtr Next, Reserved;
    }
    [DllImport("winmm.dll")] static extern uint waveOutGetNumDevs();
    [DllImport("winmm.dll")] static extern uint waveOutMessage(IntPtr device, uint message, IntPtr arg1, IntPtr arg2);
    [DllImport("winmm.dll")] static extern uint waveOutOpen(out IntPtr wave, uint device, ref WaveFormat format, IntPtr callback, IntPtr instance, uint flags);
    [DllImport("winmm.dll")] static extern uint waveOutPrepareHeader(IntPtr wave, IntPtr header, int size);
    [DllImport("winmm.dll")] static extern uint waveOutWrite(IntPtr wave, IntPtr header, int size);
    [DllImport("winmm.dll")] static extern uint waveOutReset(IntPtr wave);
    [DllImport("winmm.dll")] static extern uint waveOutUnprepareHeader(IntPtr wave, IntPtr header, int size);
    [DllImport("winmm.dll")] static extern uint waveOutClose(IntPtr wave);

    public static Dictionary<string, uint> Outputs() {
        var outputs = new Dictionary<string, uint>(StringComparer.OrdinalIgnoreCase);
        IntPtr size = Marshal.AllocHGlobal(IntPtr.Size);
        try {
            uint count = waveOutGetNumDevs();
            for (uint i = 0; i < count; ++i) {
                IntPtr device = (IntPtr)i;
                Marshal.WriteIntPtr(size, IntPtr.Zero);
                // DRV_QUERYFUNCTIONINSTANCEIDSIZE and DRV_QUERYFUNCTIONINSTANCEID.
                if (waveOutMessage(device, 0x812, size, IntPtr.Zero) != 0) continue;
                int bytes = Marshal.ReadInt32(size);
                if (bytes <= 2) continue;
                IntPtr text = Marshal.AllocHGlobal(bytes);
                try {
                    if (waveOutMessage(device, 0x811, text, (IntPtr)bytes) == 0)
                        outputs[Marshal.PtrToStringUni(text)] = i;
                } finally { Marshal.FreeHGlobal(text); }
            }
        } finally { Marshal.FreeHGlobal(size); }
        return outputs;
    }
    public sealed class Tone : IDisposable {
        IntPtr wave, data, header;
        bool prepared;
        readonly int headerSize = Marshal.SizeOf(typeof(WaveHeader));
        static void Check(string step, uint result) {
            if (result != 0) throw new Exception(step + " failed: MMRESULT " + result);
        }
        public Tone(string id, int hz) {
            uint endpoint = Outputs()[id];
            const int rate = 48000;
            var fmt = new WaveFormat { Tag=1, Channels=2, Rate=rate, ByteRate=rate*4, Align=4, Bits=16 };
            // Open the endpoint by ID and loop a one-second stereo tone.
            Check("waveOutOpen for " + id, waveOutOpen(out wave, endpoint, ref fmt, IntPtr.Zero, IntPtr.Zero, 0));
            try {
                var samples = new short[rate * 2];
                for (int i = 0; i < rate; ++i)
                    samples[2*i] = samples[2*i+1] = (short)(3000 * Math.Sin(2 * Math.PI * hz * i / rate));
                data = Marshal.AllocHGlobal(samples.Length * 2);
                Marshal.Copy(samples, 0, data, samples.Length);
                header = Marshal.AllocHGlobal(headerSize);
                var h = new WaveHeader { Data=data, Length=(uint)(samples.Length*2) };
                Marshal.StructureToPtr(h, header, false);
                Check("waveOutPrepareHeader", waveOutPrepareHeader(wave, header, headerSize));
                prepared = true;
                h = (WaveHeader)Marshal.PtrToStructure(header, typeof(WaveHeader));
                h.Flags |= 4 | 8; // WHDR_BEGINLOOP | WHDR_ENDLOOP
                h.Loops = UInt32.MaxValue;
                Marshal.StructureToPtr(h, header, false);
                Check("waveOutWrite", waveOutWrite(wave, header, headerSize));
            } catch { Dispose(); throw; }
        }
        public void Dispose() {
            if (wave == IntPtr.Zero) return;
            Check("waveOutReset", waveOutReset(wave));
            if (prepared) Check("waveOutUnprepareHeader", waveOutUnprepareHeader(wave, header, headerSize));
            Check("waveOutClose", waveOutClose(wave));
            wave = IntPtr.Zero;
            Marshal.FreeHGlobal(header);
            Marshal.FreeHGlobal(data);
        }
    }
}
'@

function Invoke-HardwareTool {
    param([string]$Program, [string[]]$Words, [string]$Log, [int]$Seconds = 45)
    $stdout = Join-Path $OutputDirectory "$Log.out"
    $stderr = Join-Path $OutputDirectory "$Log.err"
    $argsLine = ($Words | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $start = @{
        FilePath = $Program; ArgumentList = $argsLine; PassThru = $true; WindowStyle = 'Hidden'
        RedirectStandardOutput = $stdout; RedirectStandardError = $stderr
    }
    $process = Start-Process @start
    $null = $process.Handle # without this Windows PowerShell never learns the exit code
    try {
        if (-not $process.WaitForExit($Seconds * 1000)) {
            $process.Kill()
            throw "$Log timed out after $Seconds seconds"
        }
        if ($process.ExitCode -ne 0) {
            throw "$Log exited with $($process.ExitCode): $(Get-Content -LiteralPath $stdout, $stderr -Raw)"
        }
    } finally { $process.Dispose() }
}
function Install-TestDevice {
    param([string]$Name, [string]$Id)
    Invoke-HardwareTool (Join-Path $package 'devcon.exe') @('install', (Join-Path $package "$Name\$Name.inf"), $Id) "install-$Name"
}
function Set-PowerSource {
    param([bool]$Ac, [string]$Step)
    [Hardware]::SetPower($battery, $Ac)
    try {
        $status = Wait-Cond "GetSystemPowerStatus to show AC=$([int]$Ac) and a battery ($Step)" {
            $s = [Hardware]::ReadPower()
            if ($s.AC -eq [int]$Ac -and $s.Flag -ne 255 -and -not ($s.Flag -band 128)) { $s }
        } -Seconds 20
        "$Step $status" | Tee-Object -FilePath (Join-Path $OutputDirectory 'power-status.log') -Append | Write-Host
    } catch { throw "$($_.Exception.Message). Last system state: $([Hardware]::ReadPower())" }
}
function Set-DefaultOutput {
    param([string]$Id)
    if ([Hardware]::DefaultOutput() -ne $Id) { [Hardware]::SetDefaultOutput($Id) }
    $null = Wait-Cond "the multimedia default output $Id" { [Hardware]::DefaultOutput() -eq $Id } -Seconds 10
    "Default render endpoint $Id" | Tee-Object -FilePath (Join-Path $OutputDirectory 'audio-default.log') -Append | Write-Host
}
function Set-VisualizerDevice {
    param([string]$Id)
    $words = @('set-visualizer-device')
    if ($Id) { $words += $Id }
    Invoke-HardwareTool $script:Rpc $words "set-$script:ProbeRow-visualizer-$(@(Get-Events).Count)"
    $null = Wait-Cond "VisualizerAudioDeviceId to be saved as '$Id'" {
        $saved = Get-Content -LiteralPath (Join-Path $script:Data 'Settings.json') -Raw | ConvertFrom-Json
        $saved.VisualizerAudioDeviceId -ceq $Id
    } -Seconds 10
}

function Start-Probe {
    param([string]$Row, [hashtable]$Settings)
    $script:ProbeRow = $Row
    $script:ProbeCore = Start-Lively $Settings
    $dir = New-PageWallpaper $Row '#203050'
    $info = Join-Path $dir 'LivelyInfo.json'
    $metadata = Get-Content -LiteralPath $info -Raw | ConvertFrom-Json
    $metadata.Arguments = if ($Row -eq 'PAUSE-07') { '--pause-event true' } else { '--audio true' }
    [IO.File]::WriteAllText($info, ($metadata | ConvertTo-Json))
    $script:ProbeRun = [Guid]::NewGuid().ToString('N')
    [IO.File]::WriteAllText((Join-Path $dir 'index.html'), @"
<!doctype html><meta charset="utf-8"><body style="margin:0;background:#203050"><script>
const instance = Math.random().toString(36).slice(2);
let sequence = 0;
function send(message) {
    const request = new XMLHttpRequest();
    request.open('GET', 'http://127.0.0.1:$script:Port/' + instance + '/' + ++sequence + '?' +
        encodeURIComponent('$script:ProbeRun ' + instance + ' ' + message), false);
    request.send();
}
let lastFrame = 0, lastAudio = 0, ticks = 0;
function frame(now) {
    if (now - lastFrame >= 400) {
        lastFrame = now;
        document.body.style.background = ticks % 2 ? '#203050' : '#405060';
        send('frame ' + ++ticks);
    }
    requestAnimationFrame(frame);
}
function livelyWallpaperPlaybackChanged(value) {
    send('paused ' + JSON.parse(value).IsPaused);
}
function livelyAudioListener(bins) {
    const now = performance.now();
    if (now - lastAudio < 250) return;
    lastAudio = now;
    if (!Array.isArray(bins) || bins.length !== 128 || !bins.every(Number.isFinite)) {
        send('bad spectrum');
        return;
    }
    let strongest = bins.indexOf(Math.max(...bins));
    let outside = Math.max(...bins.filter((_, index) => Math.abs(index - strongest) > 2));
    send('audio ' + strongest + ' ' + bins[strongest].toFixed(4) + ' ' + outside.toFixed(4));
}
send('loaded');
requestAnimationFrame(frame);
</script>
"@)
    Invoke-HardwareTool $script:Cli @('setwp', '--file', $dir) "set-$Row"
    $script:ProbeInstance = Wait-Cond "wallpaper $Row to load and render" {
        $loaded = @(Get-Events | Where-Object { $_ -like "$script:ProbeRun * loaded" })[-1]
        if ($loaded) {
            $instance = ($loaded -split ' ')[1]
            if (@(Get-Events | Where-Object { $_ -like "$script:ProbeRun $instance frame *" }).Count -ge 2) { $instance }
        }
    } -Seconds 45
    Write-Host "$Row started in core $($script:ProbeCore.Id) with page $script:ProbeRun $script:ProbeInstance"
}
function Get-ProbeEvents {
    param([int]$After)
    if ($script:ProbeCore.HasExited) { throw "The Lively core exited with $($script:ProbeCore.ExitCode)" }
    $events = @(Get-Events)
    $latest = @($events | Where-Object { $_ -like "$script:ProbeRun * loaded" })[-1]
    if ($latest -ne "$script:ProbeRun $script:ProbeInstance loaded") {
        throw 'The wallpaper document reloaded during the check'
    }
    $events | Select-Object -Skip $After | Where-Object { $_ -like "$script:ProbeRun $script:ProbeInstance *" } |
        ForEach-Object { ($_ -split ' ', 3)[2] }
}
function Wait-Tone {
    param([int]$Expected, [int]$After, [string]$Default, [string]$Step)
    try {
        $frames = Wait-Cond "three fresh spectra for $Step (bin $Expected)" {
            $reports = @(Get-ProbeEvents $After | Where-Object { $_ -like 'audio *' -or $_ -eq 'bad spectrum' } | Select-Object -Last 3)
            if ($reports.Count -lt 3) { return }
            foreach ($report in $reports) {
                if ($report -eq 'bad spectrum') { throw 'livelyAudioListener received an invalid spectrum' }
                $null, $bin, $peak, $outside = $report -split ' '
                if ([Math]::Abs([int]$bin - $Expected) -gt 2 -or [double]$peak -lt 0.03 -or [double]$outside -gt [double]$peak / 2) { return }
            }
            if ([Hardware]::DefaultOutput() -ne $Default) { throw "The Windows default changed while checking $Step" }
            $reports -join '; '
        } -Seconds 25
        Write-Host "$Step - $frames"
        return $frames
    } catch {
        $tail = @(Get-Events | Where-Object { $_ -like "$script:ProbeRun *" } | Select-Object -Last 8)
        throw "$($_.Exception.Message). Latest reports: $($tail -join '; ')"
    }
}

$rebootPending = $false
$resume = Join-Path $InputDirectory 'resume.txt'
$a = $null
$toneA = $toneB = $null
try {
    $admin = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $admin.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'The guest needs an elevated session to install the test drivers' }
    $archive = Join-Path $InputDirectory 'virtual-hardware.zip'
    if (-not (Test-Path -LiteralPath $archive)) { throw 'Missing virtual-hardware.zip' }
    $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToUniversalTime().Ticks
    if (-not (Test-Path -LiteralPath $resume)) {
        Invoke-HardwareTool "$env:windir\System32\bcdedit.exe" @('/set', '{current}', 'testsigning', 'on') 'enable-test-signing'
        # Now and then Windows crashes while it starts in this VM. It must try again and not offer repairs.
        Invoke-HardwareTool "$env:windir\System32\bcdedit.exe" @('/set', '{current}', 'recoveryenabled', 'no') 'no-repairs'
        Invoke-HardwareTool "$env:windir\System32\bcdedit.exe" @('/set', '{current}', 'bootstatuspolicy', 'ignoreallfailures') 'ignore-failed-starts'
        Set-Content -LiteralPath $resume -Value $boot -Encoding ASCII
        Request-Host 'reboot'
        Invoke-HardwareTool "$env:windir\System32\shutdown.exe" @('/r', '/t', '5', '/f') 'restart-guest'
        $rebootPending = $true
        $null = Wait-Cond 'the guest to reboot after enabling test signing' { $false } -Seconds 90
    }
    if ([long](Get-Content -LiteralPath $resume -Raw) -eq $boot) { throw 'The guest boot time did not change after enabling test signing' }
    Remove-Item -LiteralPath $resume
    $package = Join-Path $env:TEMP ('Hardware-Package-' + [Guid]::NewGuid().ToString('N'))
    Expand-Archive -LiteralPath $archive -DestinationPath $package
    $cert = Join-Path $package 'lively-vm-hardware.cer'
    $null = Import-Certificate -FilePath (Join-Path $package 'lively-vm-authority.cer') -CertStoreLocation 'Cert:\LocalMachine\Root'
    $null = Import-Certificate -FilePath $cert -CertStoreLocation 'Cert:\LocalMachine\TrustedPublisher'
    $signer = ([Security.Cryptography.X509Certificates.X509Certificate2]::new($cert)).Thumbprint
    foreach ($name in 'simbatt', 'SimpleAudioSample') {
        foreach ($ext in 'sys', 'cat') {
            $sig = Get-AuthenticodeSignature -LiteralPath (Join-Path $package "$name\$name.$ext")
            if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Thumbprint -ne $signer) {
                throw "The guest does not trust the signed $name.$ext file: $($sig.StatusMessage)"
            }
        }
    }
    Install-Candidate $InputDirectory
    $null = New-Item -ItemType Directory -Path "$script:Library\wallpapers" -Force
    Start-EventServer

    Invoke-Check 'PAUSE-07' {
        if (-not [Hardware]::BatteryPath()) { Install-TestDevice 'simbatt' 'Root\LivelySimBatt' }
        $battery = Wait-Cond 'the SimBatt device interface' { [Hardware]::BatteryPath() } -Seconds 30
        try {
            Set-PowerSource $true 'baseline'
            Start-Probe 'PAUSE-07' @{ BatteryPause = 0; PowerSaveModePause = 1 }
            if (Get-ProbeEvents 0 | Where-Object { $_ -eq 'paused true' }) { throw 'The wallpaper paused before going to battery' }
            $after = @(Get-Events).Count
            Set-PowerSource $false 'battery'
            $null = Wait-Cond 'livelyWallpaperPlaybackChanged to report IsPaused=true on battery' {
                (Get-ProbeEvents $after) -contains 'paused true'
            } -Seconds 20
            $frames = @(Get-ProbeEvents 0 | Where-Object { $_ -like 'frame *' }).Count
            Start-Sleep -Seconds 3
            if ([Hardware]::ReadPower().AC -ne 0 -or $frames -ne @(Get-ProbeEvents 0 | Where-Object { $_ -like 'frame *' }).Count) {
                throw 'The wallpaper kept rendering or Windows left battery power during the paused interval'
            }
            $after = @(Get-Events).Count
            Set-PowerSource $true 'AC restored'
            $null = Wait-Cond 'the same wallpaper to report IsPaused=false and render again on AC' {
                $events = @(Get-ProbeEvents $after)
                [Hardware]::ReadPower().AC -eq 1 -and ($events -contains 'paused false') -and @($events -like 'frame *').Count -ge 2
            } -Seconds 20
            'GetSystemPowerStatus AC 1 -> 0 -> 1. The same wallpaper paused, rendered no new frames for 3 seconds and resumed.'
        } finally { [Hardware]::SetPower($battery, $true) }
    }

    $audioError = $null
    if (@($selected | Where-Object { $_ -ne 'PAUSE-07' }).Count) {
        try {
            $a = Wait-Cond 'the original default render endpoint and its waveOut device' {
                try {
                    $id = [Hardware]::DefaultOutput()
                    if ([Hardware]::Outputs().ContainsKey($id)) { $id }
                } catch { Write-Verbose $_ }
            } -Seconds 30
            $before = [Hardware]::Outputs()
            Install-TestDevice 'SimpleAudioSample' 'Root\SimpleAudioSample'
            $b = Wait-Cond 'one new waveOut render endpoint from Simple Audio Sample' {
                $added = @([Hardware]::Outputs().Keys | Where-Object { -not $before.ContainsKey($_) })
                if ($added.Count -gt 1) { throw "Unexpected new render endpoints: $added" }
                if ($added.Count -eq 1) { $added[0] }
            } -Seconds 40
            Write-Host "Tone A is 500 Hz on $a. Tone B is 1500 Hz on $b."
            $toneA = [Hardware+Tone]::new($a, 500)
            $toneB = [Hardware+Tone]::new($b, 1500)
        } catch { $audioError = $_.Exception.Message }
    }

    # The capture transforms 50 ms of interleaved samples, so each bin spans 20 Hz.
    Invoke-Check 'AUD-06' {
        if ($audioError) { throw $audioError }
        Set-DefaultOutput $a
        Start-Probe 'AUD-06' @{ VisualizerAudioDeviceId = $b }
        $explicit = Wait-Tone 75 0 $a 'saved B while Windows defaults to A'
        Set-VisualizerDevice ''
        $fallback = Wait-Tone 25 (@(Get-Events).Count) $a 'empty setting with Windows default A'
        "Saved B produced $explicit. Empty selected default A and produced $fallback."
    }
    Invoke-Check 'SET-82' {
        if ($audioError) { throw $audioError }
        Set-DefaultOutput $a
        Start-Probe 'SET-82' @{ VisualizerAudioDeviceId = '' }
        $null = Wait-Tone 25 0 $a 'default A before saving an explicit endpoint'
        Set-VisualizerDevice $b
        $selectedB = Wait-Tone 75 (@(Get-Events).Count) $a 'RPC selected B while Windows defaults to A'
        Set-DefaultOutput $b
        Set-VisualizerDevice $a
        $selectedA = Wait-Tone 25 (@(Get-Events).Count) $b 'RPC selected A while Windows defaults to B'
        "The settings RPC saved B then A. The same page received $selectedB then $selectedA."
    }
    Invoke-Check 'AV-03' {
        if ($audioError) { throw $audioError }
        Set-DefaultOutput $a
        Start-Probe 'AV-03' @{ VisualizerAudioDeviceId = '' }
        $first = Wait-Tone 25 0 $a 'default A before the Windows switch'
        Set-DefaultOutput $b
        $second = Wait-Tone 75 (@(Get-Events).Count) $b 'default B after the Windows switch'
        Set-DefaultOutput $a
        $again = Wait-Tone 25 (@(Get-Events).Count) $a 'default A after switching back'
        "Windows changed its multimedia output A -> B -> A. The running page received $first, then $second, then $again."
    }
} catch {
    foreach ($row in $selected | Where-Object { $_ -notin @($script:Results | ForEach-Object { $_.row }) }) {
        $script:Results.Add([ordered]@{ row = $row; status = 'FAIL'; detail = "$($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" })
    }
    Write-Host $_
} finally {
    if (-not $rebootPending -or $script:Results.Count) {
        if ($script:Core) { Stop-Lively }
        foreach ($tone in $toneB, $toneA) {
            if ($tone) { try { $tone.Dispose() } catch { Write-Host $_ } }
        }
        if ($a) { try { Set-DefaultOutput $a } catch { Write-Host $_ } }
        if ($script:Listener) {
            $script:Listener.Close()
            Get-Events | Set-Content -LiteralPath (Join-Path $OutputDirectory 'events.log') -Encoding UTF8
        }
        $logs = Join-Path $script:Data 'logs'
        if (Test-Path -LiteralPath $logs) { Copy-Item -LiteralPath $logs -Destination $OutputDirectory -Recurse -Force }
        if ($script:Results | Where-Object status -eq 'FAIL') {
            Get-Content -LiteralPath "$env:windir\inf\setupapi.dev.log" -Tail 200 -ErrorAction SilentlyContinue |
                Set-Content -LiteralPath (Join-Path $OutputDirectory 'setupapi-tail.log')
            # Kernel-PnP and the driver frameworks say here why a driver did not start.
            Get-WinEvent -LogName System -MaxEvents 200 -ErrorAction SilentlyContinue |
                Format-List TimeCreated, ProviderName, Id, Message | Out-File -LiteralPath (Join-Path $OutputDirectory 'system-events.log') -Width 400
        }
        Write-GuestResults
    }
}
