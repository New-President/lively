# Dot-sourced by the guest after its Sandbox identity check.
Add-Type -ReferencedAssemblies System.Xml,System.Xml.Linq,System.Core -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.Linq;
using System.Runtime.InteropServices;
using System.Xml;
using System.Xml.Linq;
using Microsoft.Win32.SafeHandles;

public sealed class BenchJob : SafeHandleZeroOrMinusOneIsInvalid {
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    private struct Startup {
        public int Size;
        public string Reserved, Desktop, Title;
        public int X, Y, Width, Height, Columns, Rows, Fill, Flags;
        public short Show, ReservedSize;
        public IntPtr ReservedBytes, Input, Output, Error;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct Child { public IntPtr Process, Thread; public int Pid, Tid; }
    [StructLayout(LayoutKind.Sequential)]
    public struct Accounting {
        public long User, Kernel, PeriodUser, PeriodKernel;
        public uint PageFaults, TotalProcesses, ActiveProcesses, TerminatedProcesses;
        public long CpuTicks { get { return User + Kernel; } }
    }
    [DllImport("kernel32", SetLastError=true)] private static extern IntPtr CreateJobObject(IntPtr security, string name);
    [DllImport("kernel32", SetLastError=true)] private static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32", SetLastError=true, CharSet=CharSet.Unicode)]
    private static extern bool CreateProcess(string image, string command, IntPtr processSecurity, IntPtr threadSecurity,
        bool inherit, uint flags, IntPtr environment, string directory, ref Startup startup, out Child child);
    [DllImport("kernel32", SetLastError=true)] private static extern bool AssignProcessToJobObject(BenchJob job, IntPtr process);
    [DllImport("kernel32", SetLastError=true)] private static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32", SetLastError=true)] private static extern bool TerminateProcess(IntPtr process, uint code);
    [DllImport("kernel32", SetLastError=true)]
    private static extern bool QueryInformationJobObject(BenchJob job, int type, out Accounting information, int size, IntPtr returned);
    [DllImport("kernel32", SetLastError=true)]
    private static extern bool QueryInformationJobObject(BenchJob job, int type, IntPtr information, int size, IntPtr returned);

    [DllImport("kernel32", SetLastError=true)] private static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    // Process times advance in steps of 15.6 ms. Cycles are exact, also for a process that has ended.
    public static long Cycles(Process process) {
        ulong cycles;
        if (!QueryProcessCycleTime(process.Handle, out cycles)) throw new Win32Exception();
        return (long)cycles;
    }

    public BenchJob() : base(true) {
        SetHandle(CreateJobObject(IntPtr.Zero, null));
        if (IsInvalid) throw new Win32Exception();
    }
    protected override bool ReleaseHandle() { return CloseHandle(handle); }
    public Process Start(string image, string directory) {
        Startup startup = new Startup { Size = Marshal.SizeOf(typeof(Startup)) };
        Child child;
        // No process can start a child before the root is in the job.
        if (!CreateProcess(image, null, IntPtr.Zero, IntPtr.Zero, false, 4, IntPtr.Zero, directory, ref startup, out child))
            throw new Win32Exception();
        try {
            if (!AssignProcessToJobObject(this, child.Process) || ResumeThread(child.Thread) == uint.MaxValue) {
                Win32Exception error = new Win32Exception();
                TerminateProcess(child.Process, 1);
                throw error;
            }
            return Process.GetProcessById(child.Pid);
        } finally {
            CloseHandle(child.Thread);
            CloseHandle(child.Process);
        }
    }
    public Accounting Read() {
        Accounting value;
        if (!QueryInformationJobObject(this, 1, out value, Marshal.SizeOf(typeof(Accounting)), IntPtr.Zero))
            throw new Win32Exception();
        return value;
    }
    public int[] Members() {
        int size = 8 + 64 * IntPtr.Size;
        while (true) {
            IntPtr memory = Marshal.AllocHGlobal(size);
            try {
                if (!QueryInformationJobObject(this, 3, memory, size, IntPtr.Zero)) {
                    int error = Marshal.GetLastWin32Error();
                    if (error != 234) throw new Win32Exception(error);
                    size *= 2;
                    continue;
                }
                int[] ids = new int[Marshal.ReadInt32(memory, 4)];
                for (int i = 0; i < ids.Length; i++)
                    ids[i] = Marshal.ReadIntPtr(memory, 8 + i * IntPtr.Size).ToInt32();
                return ids;
            } finally { Marshal.FreeHGlobal(memory); }
        }
    }
}

public static class BenchDiskTrace {
    private static XElement Child(XElement parent, string name) {
        return parent == null ? null : parent.Elements().FirstOrDefault(e => e.Name.LocalName == name);
    }
    private static long Field(XElement data, params string[] names) {
        if (data == null) return -1;
        XElement field = data.Elements().FirstOrDefault(element => names.Contains((string)element.Attribute("Name"),
            StringComparer.OrdinalIgnoreCase));
        long value;
        if (field == null) return -1;
        string text = field.Value.Trim();
        bool hex = text.StartsWith("0x", StringComparison.OrdinalIgnoreCase);
        return long.TryParse(hex ? text.Substring(2) : text, hex ? NumberStyles.HexNumber : NumberStyles.Integer,
            CultureInfo.InvariantCulture, out value) ? value : -1;
    }
    // Tracerpt of newer Windows versions cannot decode some kernel events (error 15005) and writes
    // their bytes instead. The fields read here lie at fixed offsets of the 64-bit layout.
    private static long Raw(XElement item, int offset) {
        string bytes = (string)Child(Child(item, "ProcessingErrorData"), "EventPayload");
        if (bytes == null || bytes.Length < (offset + 4) * 2) return -1;
        long value = 0;
        for (int i = 3; i >= 0; i--)
            value = value << 8 | byte.Parse(bytes.Substring((offset + i) * 2, 2), NumberStyles.HexNumber, CultureInfo.InvariantCulture);
        return value;
    }
    public static Dictionary<int, long[]> Read(string path, DateTime localBegin, DateTime localEnd, int[] processes) {
        var owned = new HashSet<int>(processes);
        var threadOwners = new Dictionary<long, long>();
        var totals = new Dictionary<int, long[]>();
        foreach (int pid in processes) totals.Add(pid, new long[2]);
        int diskEvents = 0, threadEvents = 0;
        using (var source = XmlReader.Create(path)) {
            while (source.Read()) {
                if (source.NodeType != XmlNodeType.Element || source.LocalName != "Event") continue;
                XElement item;
                using (var subtree = source.ReadSubtree()) item = XElement.Load(subtree);
                XElement rendering = Child(item, "RenderingInfo");
                string name = (string)Child(rendering, "EventName");
                string operation = (string)Child(rendering, "Opcode");
                XElement data = Child(item, "EventData");
                if (name == "Thread" && (operation == "Start" || operation == "DCStart")) {
                    long tid = data != null ? Field(data, "TThreadId", "ThreadId") : Raw(item, 4);
                    long pid = data != null ? Field(data, "ProcessId") : Raw(item, 0);
                    if (tid >= 0 && pid >= 0) {
                        threadOwners[tid] = pid;
                        threadEvents++;
                    }
                }
                if (name != "DiskIo" || (operation != "Read" && operation != "Write")) continue;
                long thread = data != null ? Field(data, "IssuingThreadId") : Raw(item, 48);
                long size = data != null ? Field(data, "TransferSize") : Raw(item, 8);
                if (thread < 0 || size < 0) throw new InvalidOperationException("DiskIo event lacks issuing TID or byte count.");
                diskEvents++;
                string time = (string)Child(Child(item, "System"), "TimeCreated").Attribute("SystemTime");
                // Tracerpt renders local wall time. Strip its historical offset formatting.
                DateTime timestamp = DateTime.ParseExact(time.Substring(0, 27), "yyyy-MM-dd'T'HH:mm:ss.fffffff",
                    CultureInfo.InvariantCulture);
                if (timestamp < localBegin || timestamp > localEnd) continue;
                long owner;
                if (threadOwners.TryGetValue(thread, out owner) && owned.Contains((int)owner))
                    totals[(int)owner][operation == "Read" ? 0 : 1] += size;
            }
        }
        if (threadEvents == 0 || diskEvents == 0)
            throw new InvalidOperationException("Tracerpt did not decode any DiskIo transfer or thread ownership events.");
        return totals;
    }
}
'@

function Get-BenchPerformance {
    Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property Name,IDProcess,WorkingSetPrivate,PrivateBytes,HandleCount,ThreadCount,PercentProcessorTime,IOReadBytesPersec,IOWriteBytesPersec |
        Where-Object { $_.IDProcess -gt 0 }
}
function Get-BenchSwitches {
    Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Property IDProcess,IDThread,ElapsedTime,ContextSwitchesPersec |
        Where-Object { $_.IDProcess -gt 0 -and $_.IDThread -gt 0 }
}
function Invoke-BenchTraceTool([string]$Tool, [string[]]$Arguments) {
    $ErrorActionPreference = 'Continue'
    $output = & $Tool @Arguments 2>&1
    @{ Code = $LASTEXITCODE; Output = ($output -join ' ') }
}
function Measure-BenchState([string]$State) {
    Write-Host "Measuring $State for $Seconds seconds"
    # Let the work that started this state finish, so that only the state itself is measured.
    Start-Sleep -Seconds $Settle
    $counterPaths = [ordered]@{
        gpuPercent = '\GPU Engine(*)\Utilization Percentage'
        dedicatedMiB = '\GPU Process Memory(*)\Dedicated Usage'
        sharedMiB = '\GPU Process Memory(*)\Shared Usage'
    }
    $unavailable = @{}
    foreach ($metric in @($counterPaths.Keys)) {
        try {
            $null = Get-Counter -Counter $counterPaths[$metric] -ErrorAction Stop
        } catch {
            $unavailable[$metric] = $_.Exception.Message
            $counterPaths.Remove($metric)
        }
    }
    $traceName = 'LivelyBenchNetwork'
    $etl = "$work\$State-network.etl"
    $log = Invoke-BenchTraceTool logman.exe @('start',$traceName,'-ets','-p','Microsoft-Windows-Kernel-Network',
        '0xffffffffffffffff','5','-o',$etl,'-bs','64','-nb','16','64')
    $networkTracing = $log.Code -eq 0
    if (!$networkTracing) { $unavailable.networkBytes = $log.Output }
    $diskTrace = "$work\$State-disk.etl"
    $kernelLogger = 'NT Kernel Logger'
    # Kernel process/thread rundown plus physical disk completion events.
    $diskLog = Invoke-BenchTraceTool logman.exe @('start',$kernelLogger,'-p','{9e814aad-3204-11d2-9a82-006008a86939}',
        '0x103','0','-o',$diskTrace,'-bs','64','-nb','16','64','-ets')
    $diskTracing = $diskLog.Code -eq 0
    $diskError = if (!$diskTracing) { $diskLog.Output }

    $rows = @{}
    $proc = @{}
    $cpuStart = @{}
    $cycleStart = @{}
    # Rate of the cycle counter, as Windows measured it at start.
    $cyclesPerSecond = 1e6 * (Get-ItemProperty 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0').'~MHz'
    $gpuOwned = @{}
    $gpuNonzero = @{}
    $switchLast = @{}
    $gpuCounts = @{}
    $gpuInvalid = @{}
    $ioLast = @{}
    $dwm = @()
    $threadSamples = 0
    foreach ($metric in $counterPaths.Keys) { $gpuCounts[$metric] = 0 }
    $count = 0
    $machine = @()
    $logIssues = [Collections.Generic.List[string]]::new()
    $paths = @('\Processor(_Total)\% Processor Time') + @($counterPaths.Values)
    try {
        foreach ($id in $script:job.Members()) {
            try {
                $process = [Diagnostics.Process]::GetProcessById($id)
                $null = $process.Handle
                $proc[$id] = $process
                $cpuStart[$id] = $process.TotalProcessorTime.Ticks
                $cycleStart[$id] = [BenchJob]::Cycles($process)
            } catch [ArgumentException] { }
        }
        $begin = [DateTime]::UtcNow
        $window = [Diagnostics.Stopwatch]::StartNew()
        $before = $script:job.Read()
        Get-Counter -Counter $paths -SampleInterval 1 -MaxSamples ($Seconds + 1) -ErrorAction SilentlyContinue -ErrorVariable logIssues | ForEach-Object {
            $ids = @($script:job.Members())
            foreach ($id in $ids) {
                if (!$proc.ContainsKey($id)) {
                    try {
                        $process = [Diagnostics.Process]::GetProcessById($id)
                        $null = $process.Handle
                        $proc[$id] = $process
                        $cpuStart[$id] = 0L
                        $cycleStart[$id] = 0L
                    } catch [ArgumentException] { continue }
                }
                if (!$rows.ContainsKey($id)) {
                    $rows[$id] = @{
                        pid = $id; name = $proc[$id].ProcessName + '.exe'
                        processes = 0; privateMiB = 0.0; commitMiB = 0.0; handles = 0.0; threads = 0.0
                        gpuPercent = 0.0; dedicatedMiB = 0.0; sharedMiB = 0.0
                        ioReadBytesPerSecond = 0.0; ioWriteBytesPerSecond = 0.0
                        contextSwitchesPerSecond = 0.0; networkBytes = 0L; cpuPercent = 0.0; cyclePercent = 0.0
                    }
                }
            }
            foreach ($sample in (Get-BenchPerformance)) {
                $id = [int]$sample.IDProcess
                if ($sample.Name -eq 'dwm') { $dwm += [long]$sample.PercentProcessorTime }
                if ($id -notin $ids -or !$rows.ContainsKey($id)) { continue }
                $row = $rows[$id]
                $row.processes++
                $row.privateMiB += $sample.WorkingSetPrivate / 1MB
                $row.commitMiB += $sample.PrivateBytes / 1MB
                $row.handles += $sample.HandleCount
                $row.threads += $sample.ThreadCount
                # Totals since the process started. Everything of a process that is new in this
                # window belongs to the window.
                $io = @([long]$sample.IOReadBytesPersec, [long]$sample.IOWriteBytesPersec)
                $previous = if ($ioLast.ContainsKey($id)) { $ioLast[$id] } elseif ($count) { @(0L,0L) } else { $io }
                $row.ioReadBytesPerSecond += [Math]::Max(0, $io[0] - $previous[0])
                $row.ioWriteBytesPerSecond += [Math]::Max(0, $io[1] - $previous[1])
                $ioLast[$id] = $io
            }
            # Listing every thread of the guest is slow. Both ends of the window give the same difference.
            foreach ($thread in $(if ($count -eq 0 -or $count -eq $Seconds) { Get-BenchSwitches })) {
                $id = [int]$thread.IDProcess
                if ($id -notin $ids -or !$rows.ContainsKey($id)) { continue }
                $threadSamples++
                $identity = "$id/$($thread.IDThread)/$($thread.ElapsedTime)"
                $switches = [long]$thread.ContextSwitchesPersec
                if ($switchLast.ContainsKey($identity)) {
                    $rows[$id].contextSwitchesPerSecond += [Math]::Max(0, $switches - $switchLast[$identity])
                }
                $switchLast[$identity] = $switches
            }
            $seen = @{}
            foreach ($counter in $_.CounterSamples) {
                $valid = $counter.Status -eq 0 -and ![Double]::IsNaN($counter.CookedValue) -and ![Double]::IsInfinity($counter.CookedValue)
                $path = $counter.Path
                if ($path -like '*\processor(_total)\% processor time') {
                    if ($valid) { $machine += $counter.CookedValue }
                    continue
                }
                if ($path -like '*\gpu engine(*)\utilization percentage') { $metric = 'gpuPercent' }
                elseif ($path -like '*\gpu process memory(*)\dedicated usage') { $metric = 'dedicatedMiB' }
                elseif ($path -like '*\gpu process memory(*)\shared usage') { $metric = 'sharedMiB' }
                else { continue }
                if ($valid) {
                    $seen[$metric] = $true
                    if ($counter.CookedValue -gt 0) { $gpuNonzero[$metric] = $true }
                }
                if ($counter.InstanceName -match '^pid_(\d+)_' -and [int]$Matches[1] -in $ids -and $rows.ContainsKey([int]$Matches[1])) {
                    if (!$valid) {
                        # An engine that a process has just begun to use has no first value to subtract.
                        if (!$gpuInvalid.ContainsKey($metric)) { $gpuInvalid[$metric] = @{ ticks = @{}; first = '' } }
                        $gpuInvalid[$metric].ticks[$count] = $true
                        $gpuInvalid[$metric].first = 'PDH status 0x{0:X8} for {1}' -f $counter.Status, $counter.InstanceName
                        continue
                    }
                    $gpuOwned[$metric] = $true
                    $value = $counter.CookedValue
                    if ($metric -ne 'gpuPercent') { $value /= 1MB }
                    $rows[[int]$Matches[1]][$metric] += $value
                }
            }
            foreach ($metric in $seen.Keys) { $gpuCounts[$metric]++ }
            $count++
        }
        $after = $script:job.Read()
        $elapsed = $window.Elapsed.TotalSeconds
        $end = [DateTime]::UtcNow
        if ($count -lt 2 -or $elapsed -lt $Seconds * 0.9) { throw "Only $count measurement snapshots in $elapsed seconds" }
        $cpuScale = 100.0 / (10000000 * $elapsed * [Environment]::ProcessorCount)
        $cpu = ($after.CpuTicks - $before.CpuTicks) * $cpuScale
        $cpuTicksByProcess = 0L
        foreach ($id in $rows.Keys) {
            $delta = $proc[$id].TotalProcessorTime.Ticks - $cpuStart[$id]
            $cpuTicksByProcess += $delta
            $rows[$id].cpuPercent = $delta * $cpuScale
            $rows[$id].cyclePercent = 100.0 * ([BenchJob]::Cycles($proc[$id]) - $cycleStart[$id]) /
                ($cyclesPerSecond * $elapsed * [Environment]::ProcessorCount)
        }
        $cpuRemainder = ($after.CpuTicks - $before.CpuTicks - $cpuTicksByProcess) * $cpuScale
    } finally {
        if ($diskTracing) {
            $diskLog = Invoke-BenchTraceTool logman.exe @('stop',$kernelLogger,'-ets')
            if ($diskLog.Code -ne 0) {
                $diskTracing = $false
                $diskError = $diskLog.Output
            }
        }
        if ($networkTracing) {
            $log = Invoke-BenchTraceTool logman.exe @('stop',$traceName,'-ets')
            if ($log.Code -ne 0) {
                $networkTracing = $false
                $unavailable.networkBytes = $log.Output
            }
        }
        foreach ($process in $proc.Values) { $process.Dispose() }
    }

    if ($networkTracing) {
        try {
            $reader = [Diagnostics.Eventing.Reader.EventLogReader]::new($etl, [Diagnostics.Eventing.Reader.PathType]::FilePath)
            try {
                while ($event = $reader.ReadEvent()) {
                    try {
                        if ($event.ProviderName -ne 'Microsoft-Windows-Kernel-Network' -or
                            $event.Id -notin @(10,11,26,27,42,43,58,59) -or
                            $event.TimeCreated.ToUniversalTime() -lt $begin -or $event.TimeCreated.ToUniversalTime() -gt $end) { continue }
                        $id = [int]$event.Properties[0].Value
                        if ($rows.ContainsKey($id)) { $rows[$id].networkBytes += [long]$event.Properties[1].Value }
                    } finally { $event.Dispose() }
                }
            } finally { $reader.Dispose() }
        } catch { $unavailable.networkBytes = $_.Exception.Message }
    }
    foreach ($metric in $counterPaths.Keys) {
        if (!$gpuCounts[$metric]) { $unavailable[$metric] = "No valid counter samples: $($counterPaths[$metric]); $($logIssues -join '; ')" }
        elseif ($gpuInvalid.ContainsKey($metric) -and $gpuInvalid[$metric].ticks.Count -gt [Math]::Max(1, $count * 0.1)) {
            $unavailable[$metric] = "$($gpuInvalid[$metric].ticks.Count) of $count samples invalid, last: $($gpuInvalid[$metric].first)"
        }
    }
    # A guest without its own GPU accounting reports 0 for everything. That is no measurement.
    foreach ($metric in $counterPaths.Keys) {
        if (!$unavailable.ContainsKey($metric) -and !($gpuNonzero[$metric] -and $gpuOwned[$metric])) {
            $unavailable[$metric] = if ($gpuNonzero[$metric]) { 'The guest lists no value for these processes.' }
                                    else { 'The guest reports 0 for every process.' }
        }
    }
    if (!$threadSamples) { $unavailable.contextSwitchesPerSecond = 'PerfProc_Thread returned no observations for the job members.' }
    if ($diskTracing) {
        try {
            $diskXml = "$work\$State-disk.xml"
            $diskSummary = "$out\$State-disk-trace.txt"
            $diskLog = Invoke-BenchTraceTool tracerpt.exe @($diskTrace,'-o',$diskXml,'-of','XML','-summary',$diskSummary,'-y')
            if ($diskLog.Code -ne 0) { throw $diskLog.Output }
            if ((Get-Content -LiteralPath $diskSummary -Raw) -notmatch 'Total Events\s+Lost\s+0\b') {
                throw 'Disk ETW summary did not confirm zero dropped events.'
            }
            $diskTotals = [BenchDiskTrace]::Read($diskXml,$begin.ToLocalTime(),$end.ToLocalTime(),[int[]]@($rows.Keys))
            foreach ($id in $rows.Keys) {
                $rows[$id].diskReadBytesPerSecond = $diskTotals[$id][0] / $elapsed
                $rows[$id].diskWriteBytesPerSecond = $diskTotals[$id][1] / $elapsed
            }
        } catch {
            $diskError = $_.Exception.Message
            if (Test-Path -LiteralPath $diskXml) {
                $lines = [IO.File]::ReadLines($diskXml) | Select-Object -First 4000
                [IO.File]::WriteAllLines("$out\$State-disk-sample.xml", [string[]]$lines)
            }
        }
    }
    if ($diskError) {
        $unavailable.diskReadBytesPerSecond = $diskError
        $unavailable.diskWriteBytesPerSecond = $diskError
    }
    $unavailable.powerWatts = 'Physical package power is unavailable inside Windows Sandbox.'
    foreach ($row in $rows.Values) {
        foreach ($field in @('processes','privateMiB','commitMiB','handles','threads')) { $row[$field] /= $count }
        foreach ($field in $counterPaths.Keys) {
            if ($gpuCounts[$field]) { $row[$field] /= $gpuCounts[$field] }
        }
        foreach ($field in @('contextSwitchesPerSecond','ioReadBytesPerSecond','ioWriteBytesPerSecond')) { $row[$field] /= $elapsed }
        foreach ($field in $unavailable.Keys) { $row[$field] = $null }
    }
    $gpuInvalidSamples = @{}
    foreach ($metric in $gpuInvalid.Keys) { $gpuInvalidSamples[$metric] = $gpuInvalid[$metric].ticks.Count }
    @{
        startUtc = $begin.ToString('o'); endUtc = $end.ToString('o')
        elapsed = $elapsed; samples = $count; cpuPercent = $cpu; cpuRemainder = $cpuRemainder
        jobNewProcesses = $after.TotalProcesses - $before.TotalProcesses
        jobStartProcesses = $before.ActiveProcesses; jobEndProcesses = $after.ActiveProcesses
        gpuInvalidSamples = $gpuInvalidSamples
        # The compositor works for the wallpaper too, but it is not part of the process tree.
        dwmCpuPercent = if ($dwm.Count -ge 2) { ($dwm[-1] - $dwm[0]) * $cpuScale } else { $null }
        guestCpuPercent = if ($machine.Count) { ($machine | Measure-Object -Average).Average } else { $null }
        unavailable = $unavailable; processes = @($rows.Values | Sort-Object pid)
    }
}
