#requires -Version 7.2
<#
.SYNOPSIS
Measures a process tree without controlling it.
.DESCRIPTION
CPU uses cumulative time and actual elapsed time. GPU counters share one query that stays open
for the whole run. Processes keep an open handle, so a reused PID is never confused with the
original. Children that start during the run are found at every sample and counted from their
birth. Without -AllowTreeChanges any change of identity still marks the run invalid (the whole-app
comparison needs that); with it the change is reported and every process seen is counted.
Memory, handles and threads are sampled at every tick, not only at the end.
Optional counters (GPU video memory, network, disk, energy meter) are queried only where the machine has them.
A counter error for another process's vanished GPU instance is a warning; only our own processes' invalid samples are errors.
#>
[CmdletBinding()]
param(
    [string]$Root = 'Lively',
    [int]$RootProcessId = 0,
    [ValidateRange(1,86400)][int]$Seconds = 120,
    [ValidateRange(1,86400)][int]$GpuSamples = 10,
    [Parameter(Mandatory)][string]$Out,
    [string]$Label = '',
    [switch]$EmitMarkers,
    [switch]$AllowTreeChanges
)
$ErrorActionPreference = 'Stop'
$cimProperties = 'ProcessId','ParentProcessId','Name','CreationDate','ReadTransferCount','WriteTransferCount','OtherTransferCount','HandleCount','ThreadCount'
function Get-Processes { @(Get-CimInstance Win32_Process -Property $cimProperties | Select-Object $cimProperties) }
function Get-Key($Item) { "$($Item.ProcessId):$($Item.CreationDate.ToUniversalTime().Ticks)" }
function Select-Tree($All) {
    $ids = [Collections.Generic.HashSet[uint32]]::new()
    $queue = [Collections.Generic.Queue[object]]::new()
    foreach ($item in $All) {
        if (($RootProcessId -gt 0 -and $item.ProcessId -eq $RootProcessId) -or ($RootProcessId -eq 0 -and $item.Name -eq "$Root.exe")) {
            if ($ids.Add($item.ProcessId)) { $queue.Enqueue($item) }
        }
    }
    while ($queue.Count) {
        $parent = $queue.Dequeue()
        foreach ($item in $All) {
            if ($item.ParentProcessId -eq $parent.ProcessId -and $item.CreationDate -ge $parent.CreationDate) {
                if ($ids.Add($item.ProcessId)) { $queue.Enqueue($item) }
            }
        }
    }
    @($All | Where-Object { $ids.Contains($_.ProcessId) })
}
function Get-Context($All) {
    $build = @($All | Where-Object { $_.Name -in @('cargo.exe','rustc.exe','cl.exe','link.exe') } | Select-Object ProcessId,Name)
    $lively = @($All | Where-Object { $_.Name -in @('Lively.exe','Lively.Player.WebView2.exe') -and -not $script:ownedIds.Contains([uint32]$_.ProcessId) } | Select-Object ProcessId,Name)
    [ordered]@{ concurrentBuildRunning = $build.Count -gt 0; concurrentLivelyRunning = $lively.Count -gt 0; buildProcesses = $build; livelyProcesses = $lively }
}
function Write-Marker([string]$Event,[double]$Elapsed) {
    if ($EmitMarkers) {
        [Console]::Out.WriteLine((@{ event=$Event; timestampUtc=[DateTimeOffset]::UtcNow.ToString('o'); seconds=$Elapsed } | ConvertTo-Json -Compress))
        [Console]::Out.Flush()
    }
}
function Get-GpuMean($Samples,[string]$ProcessKey) {
    if (-not $Samples.Count) { return $null }
    $sum=0.0
    foreach ($sample in $Samples) { if ($sample.ContainsKey($ProcessKey)) { $sum+=$sample[$ProcessKey] } }
    $sum/$Samples.Count
}
function Get-Max($Samples,[string]$ProcessKey) {
    if (-not $Samples.Count) { return $null }
    $max=0.0
    foreach ($sample in $Samples) { if ($sample.ContainsKey($ProcessKey) -and $sample[$ProcessKey] -gt $max) { $max=$sample[$ProcessKey] } }
    $max
}
function Export-Gpu($Samples) { @($Samples | ForEach-Object { $dict=@{}; foreach($key in $_.Keys) { $dict[[string]$key]=$_[$key] }; $dict }) }
function Add-To($Table,[string]$Key,[double]$Value) {
    if (-not $Table.ContainsKey($Key)) { $Table[$Key]=0.0 }
    $Table[$Key]+=$Value
}
function Get-ContextSwitches {
    $rows=@(Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Property IDProcess,ContextSwitchesPersec,Timestamp_Sys100NS)
    $byPid=@{}
    foreach ($row in $rows) { Add-To $byPid ([string]$row.IDProcess) ([double]$row.ContextSwitchesPersec) }
    @{ at=if($rows.Count){[double]$rows[0].Timestamp_Sys100NS/1e7}else{$null}; byPid=$byPid }
}
function Test-CounterSet([string]$Name,[switch]$NeedInstances) {
    $set=Get-Counter -ListSet $Name -ErrorAction SilentlyContinue
    if (-not $set) { return $false }
    if ($NeedInstances) { return @($set.PathsWithInstances).Count -gt 0 }
    $true
}

$script:ownedIds=[Collections.Generic.HashSet[uint32]]::new()
$processes=[ordered]@{}   # key -> open Process object (keeps the original kernel object across PID reuse)
$info=@{}                 # key -> name, pid, creation
$before=@{}; $after=@{}; $cpuStart=@{}; $cpuSeconds=@{}; $memory=@{}; $ioBefore=@{}; $ioAfter=@{}
$acc=@{}                  # key -> per-tick accumulators
$exited=[Collections.Generic.List[string]]::new()
$spawned=[Collections.Generic.List[string]]::new()
$errors=[Collections.Generic.List[string]]::new()
$gpu=[Collections.Generic.List[object]]::new()
$gpu3d=[Collections.Generic.List[object]]::new()
$gpuMax=[Collections.Generic.List[object]]::new()
$gpuMemory=[Collections.Generic.List[object]]::new()
$sampleTimes=[Collections.Generic.List[object]]::new()
$systemCpu=[Collections.Generic.List[double]]::new()
$network=[Collections.Generic.List[double]]::new()
$disk=[Collections.Generic.List[double]]::new()
$power=@{}   # Energy Meter instance -> list of milliwatt readings
$invalidOwn=0; $invalidOther=0
$treeTotals=[Collections.Generic.List[object]]::new()

function Add-Process($Item,[bool]$DuringRun) {
    $key=Get-Key $Item
    if ($processes.Contains($key)) { return $false }
    try {
        $process=Get-Process -Id ([int]$Item.ProcessId) -ErrorAction Stop
        $null=$process.Handle
        if ([math]::Abs(($process.StartTime.ToUniversalTime()-$Item.CreationDate.ToUniversalTime()).TotalSeconds) -gt 2) { return $false }
    } catch { return $false }
    $null=$script:ownedIds.Add([uint32]$Item.ProcessId)
    $processes[$key]=$process
    $info[$key]=@{ pid=[int]$Item.ProcessId; name=$Item.Name; created=$Item.CreationDate.ToUniversalTime().ToString('o'); duringRun=$DuringRun }
    $acc[$key]=@{ n=0; priv=0.0; privMax=0.0; ws=0.0; handles=0.0; threads=0.0 }
    $ioBefore[$key]=if($DuringRun){@(0,0,0)}else{@([double]$Item.ReadTransferCount,[double]$Item.WriteTransferCount,[double]$Item.OtherTransferCount)}
    if ($DuringRun) {
        # A new child contributes all of its CPU time to the full tree window.
        $before[$key]=0.0
        $cpuStart[$key]=0.0
    }
    $true
}
$counters=@('\GPU Engine(*)\Utilization Percentage','\Processor(_Total)\% Processor Time')
$optional=[ordered]@{}
if (Test-CounterSet 'GPU Process Memory') { $counters+='\GPU Process Memory(*)\Dedicated Usage'; $optional.gpuMemory=$true } else { $optional.gpuMemory=$false }
if (Test-CounterSet 'Network Interface') { $counters+='\Network Interface(*)\Bytes Total/sec'; $optional.network=$true } else { $optional.network=$false }
if (Test-CounterSet 'PhysicalDisk') { $counters+='\PhysicalDisk(_Total)\Disk Bytes/sec'; $optional.disk=$true } else { $optional.disk=$false }
$optional.power=$false
# Power Meter instances read zero on machines without a meter; the Energy Meter (RAPL on Intel) has real package power.
if (Test-CounterSet 'Energy Meter' -NeedInstances) { $counters+='\Energy Meter(*)\Power'; $optional.power=$true }
$null=Get-Counter -Counter $counters -ErrorAction SilentlyContinue
$counterErrors=@()
$wall=[Diagnostics.Stopwatch]::StartNew()
try {
    # Finish the optional probes and PDH warm-up before taking any baseline.
    $switchBefore=Get-ContextSwitches
    $switchBeforeAt=$wall.Elapsed.TotalSeconds
    $allBefore=Get-Processes
    $tree=@(Select-Tree $allBefore)
    if (-not $tree.Count) { throw "No matching root process (name=$Root, pid=$RootProcessId)." }
    $startKeys=@($tree | ForEach-Object { Get-Key $_ } | Sort-Object)
    foreach ($item in $tree) {
        if (-not (Add-Process $item $false)) { $errors.Add("Cannot open initial PID $($item.ProcessId).") }
    }
    $contextBefore=Get-Context $allBefore
    $startedAt=[DateTimeOffset]::UtcNow
    $clock=[Diagnostics.Stopwatch]::StartNew()
    foreach ($entry in $processes.GetEnumerator()) {
        try {
            $before[$entry.Key]=$entry.Value.TotalProcessorTime.TotalMilliseconds
            $cpuStart[$entry.Key]=$clock.Elapsed.TotalSeconds
        }
        catch { $errors.Add("Initial CPU time unavailable for PID $($info[$entry.Key].pid): $($_.Exception.Message)") }
    }
    Write-Marker 'sample-start' 0
    $count=[math]::Min($GpuSamples,$Seconds)
    $interval=[math]::Max(1,[int][math]::Floor($Seconds/$count))
    # One PDH query stays open: no sleep + query initialization per sample.
    Get-Counter -Counter $counters -SampleInterval $interval -MaxSamples $count -ErrorAction SilentlyContinue -ErrorVariable counterErrors | ForEach-Object {
        $perPid=@{}; $perPid3d=@{}; $perPidMax=@{}; $perPidMemory=@{}; $netTotal=0.0; $diskTotal=0.0
        $haveNet=$false; $haveDisk=$false
        foreach ($sample in $_.CounterSamples) {
            if ($sample.Status -ne 0 -or -not [double]::IsFinite($sample.CookedValue)) {
                # An instance of a process that ended mid-interval reads invalid; only our own processes matter.
                if ($sample.InstanceName -match '^pid_(\d+)_' -and $script:ownedIds.Contains([uint32]$Matches[1])) { $script:invalidOwn++ } else { $script:invalidOther++ }
                continue
            }
            $path=$sample.Path
            if ($path -like '*\gpu engine(*)\utilization percentage') {
                if ($sample.InstanceName -match '^pid_(\d+)_') {
                    $key=$Matches[1]
                    Add-To $perPid $key $sample.CookedValue
                    if ($sample.InstanceName -like '*engtype_3D*') { Add-To $perPid3d $key $sample.CookedValue }
                    if (-not $perPidMax.ContainsKey($key) -or $sample.CookedValue -gt $perPidMax[$key]) { $perPidMax[$key]=$sample.CookedValue }
                }
            } elseif ($path -like '*\gpu process memory(*)\dedicated usage') {
                if ($sample.InstanceName -match '^pid_(\d+)_') { Add-To $perPidMemory $Matches[1] $sample.CookedValue }
            } elseif ($path -like '*\processor(_total)\% processor time') { $systemCpu.Add($sample.CookedValue)
            } elseif ($path -like '*\network interface(*)\bytes total/sec') { $netTotal+=$sample.CookedValue; $haveNet=$true
            } elseif ($path -like '*\physicaldisk(_total)\disk bytes/sec') { $diskTotal+=$sample.CookedValue; $haveDisk=$true
            } elseif ($path -like '*\energy meter(*)\power') {
                if (-not $power.ContainsKey($sample.InstanceName)) { $power[$sample.InstanceName]=[Collections.Generic.List[double]]::new() }
                $power[$sample.InstanceName].Add($sample.CookedValue)
            }
        }
        if ($perPid.Count) {
            $gpu.Add($perPid); $gpu3d.Add($perPid3d); $gpuMax.Add($perPidMax); $gpuMemory.Add($perPidMemory)
            $sampleTimes.Add([ordered]@{ timestampUtc=$_.Timestamp.ToUniversalTime().ToString('o'); elapsedSeconds=$clock.Elapsed.TotalSeconds })
        }
        if ($haveNet) { $network.Add($netTotal) }
        if ($haveDisk) { $disk.Add($diskTotal) }
        # Children that start during the run are found now and counted from their birth.
        foreach ($item in (Select-Tree (Get-Processes))) {
            $key=Get-Key $item
            if (-not $processes.Contains($key) -and (Add-Process $item $true)) { $spawned.Add($key) }
        }
        $tick=@{ priv=0.0; ws=0.0; handles=0.0; threads=0.0; processes=0 }
        foreach ($entry in $processes.GetEnumerator()) {
            $process=$entry.Value
            try {
                if ($process.HasExited) { continue }
                $process.Refresh()
                $a=$acc[$entry.Key]
                $private=[double]$process.PrivateMemorySize64/1MB
                $a.n++; $a.priv+=$private; if ($private -gt $a.privMax) { $a.privMax=$private }
                $a.ws+=[double]$process.WorkingSet64/1MB; $a.handles+=$process.HandleCount; $a.threads+=$process.Threads.Count
                $tick.priv+=$private; $tick.ws+=[double]$process.WorkingSet64/1MB; $tick.handles+=$process.HandleCount; $tick.threads+=$process.Threads.Count; $tick.processes++
            } catch { }
        }
        $treeTotals.Add($tick)
    }
    $remaining=$Seconds-$clock.Elapsed.TotalSeconds
    if ($remaining -gt 0) { Start-Sleep -Milliseconds ([int][math]::Ceiling($remaining*1000)) }
    foreach ($entry in $processes.GetEnumerator()) {
        try {
            $after[$entry.Key]=$entry.Value.TotalProcessorTime.TotalMilliseconds
            if ($cpuStart.ContainsKey($entry.Key)) {
                $cpuSeconds[$entry.Key]=$clock.Elapsed.TotalSeconds-$cpuStart[$entry.Key]
            }
        }
        catch { $errors.Add("CPU unavailable for original PID $($info[$entry.Key].pid): $($_.Exception.Message)") }
    }
    $clock.Stop(); $endedAt=[DateTimeOffset]::UtcNow
    Write-Marker 'sample-end' $clock.Elapsed.TotalSeconds
    $allAfter=Get-Processes
    $switchAfter=Get-ContextSwitches
    $switchAfterAt=$wall.Elapsed.TotalSeconds
    $treeAfter=@(Select-Tree $allAfter)
    $endKeys=@($treeAfter | ForEach-Object { Get-Key $_ } | Sort-Object)
    foreach ($key in $processes.Keys) { if ($endKeys -notcontains $key) { $exited.Add($key) } }
    $treeChanged=($startKeys.Count -ne $endKeys.Count) -or [bool](Compare-Object $startKeys $endKeys) -or $spawned.Count -gt 0
    foreach ($item in $treeAfter) {
        $key=Get-Key $item
        $ioAfter[$key]=@([double]$item.ReadTransferCount,[double]$item.WriteTransferCount,[double]$item.OtherTransferCount)
    }
    $perf=@(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess,WorkingSetPrivate | Select-Object IDProcess,WorkingSetPrivate)
    foreach ($entry in $processes.GetEnumerator()) {
        try {
            if ($entry.Value.HasExited) { continue }
            $entry.Value.Refresh()
            $counter=@($perf | Where-Object { $_.IDProcess -eq $info[$entry.Key].pid })
            $memory[$entry.Key]=@{
                workingSetPrivate=if($counter.Count){[double]$counter[0].WorkingSetPrivate/1MB}else{$null}
                privateBytes=$entry.Value.PrivateMemorySize64/1MB
                peakWorkingSet=$entry.Value.PeakWorkingSet64/1MB
                handles=$entry.Value.HandleCount
                threads=$entry.Value.Threads.Count
            }
        } catch { $errors.Add("Memory unavailable for PID $($info[$entry.Key].pid): $($_.Exception.Message)") }
    }
    $switchSeconds=if($null -ne $switchAfter.at -and $null -ne $switchBefore.at -and $switchAfter.at -gt $switchBefore.at){$switchAfter.at-$switchBefore.at}else{$switchAfterAt-$switchBeforeAt}
    $ioSeconds=$switchSeconds
    $cores=[Environment]::ProcessorCount
    $rows=@(foreach ($key in $processes.Keys) {
        $item=$info[$key]; $mem=$memory[$key]; $a=$acc[$key]; $pidText=[string]$item.pid
        $io=if($ioAfter.ContainsKey($key)){ for($i=0;$i -lt 3;$i++){ $ioAfter[$key][$i]-$ioBefore[$key][$i] } }else{$null}
        $switches=if($item.duringRun){$switchAfter.byPid[$pidText]}elseif($switchAfter.byPid.ContainsKey($pidText) -and $switchBefore.byPid.ContainsKey($pidText)){$delta=$switchAfter.byPid[$pidText]-$switchBefore.byPid[$pidText]; if($delta -ge 0){$delta}else{$null}}else{$null}
        [pscustomobject]@{
            pid=$item.pid; name=$item.name; createdAt=$item.created
            startedDuringRun=$item.duringRun; exitedDuringRun=($exited -contains $key)
            cpuPercent=if($cpuSeconds[$key] -gt 0){($after[$key]-$before[$key])/($cpuSeconds[$key]*1000)/$cores*100}else{$null}
            privateMiB=if($mem){$mem.workingSetPrivate}else{$null}
            privateBytesMiB=if($mem){$mem.privateBytes}else{$null}
            peakWorkingSetMiB=if($mem){$mem.peakWorkingSet}else{$null}
            privateBytesMeanMiB=if($a.n){$a.priv/$a.n}else{$null}
            privateBytesMaxMiB=if($a.n){$a.privMax}else{$null}
            workingSetMeanMiB=if($a.n){$a.ws/$a.n}else{$null}
            handlesMean=if($a.n){$a.handles/$a.n}else{$null}
            threadsMean=if($a.n){$a.threads/$a.n}else{$null}
            ioReadBytes=if($io){$io[0]}else{$null}; ioWriteBytes=if($io){$io[1]}else{$null}; ioOtherBytes=if($io){$io[2]}else{$null}
            contextSwitchesPerSecond=if($null -ne $switches -and $ioSeconds -gt 0){$switches/$ioSeconds}else{$null}
            gpuPercentMean=Get-GpuMean $gpu $pidText
            gpu3dPercentMean=Get-GpuMean $gpu3d $pidText
            gpuMaxEnginePercentMean=Get-GpuMean $gpuMax $pidText
            gpuDedicatedMemoryMeanMiB=if($optional.gpuMemory -and $gpuMemory.Count){(Get-GpuMean $gpuMemory $pidText)/1MB}else{$null}
            gpuDedicatedMemoryMaxMiB=if($optional.gpuMemory -and $gpuMemory.Count){(Get-Max $gpuMemory $pidText)/1MB}else{$null}
        }
    })
    if ($treeChanged -and -not $AllowTreeChanges) { $errors.Add('Process identities changed; aggregate totals are invalid.') }
    if (-not $AllowTreeChanges -and @($rows | Where-Object { $null -eq $_.privateMiB }).Count) { $errors.Add('Private working set is unavailable for an original process.') }
    # Get-Counter reports an invalid sample as an error. Ours are errors; those of other processes are counted only.
    $allCounterErrors=@($counterErrors | ForEach-Object {$_.ToString()} | Select-Object -Unique)
    $realCounterErrors=@($allCounterErrors | Where-Object { $_ -notlike '*performance counter samples is not valid*' })
    if ($invalidOwn -gt 0) { $realCounterErrors += "$invalidOwn invalid counter samples for measured processes" }
    $energy=[ordered]@{}
    foreach ($entry in $power.GetEnumerator()) { $energy[$entry.Key]=($entry.Value|Measure-Object -Average).Average/1000.0 }  # milliwatts to watts
    $valid=$errors.Count -eq 0
    $contextAfter=Get-Context $allAfter
    function Sum-Of($Rows,[string]$Name) { $values=@($Rows | Where-Object { $null -ne $_.$Name } | ForEach-Object { $_.$Name }); if($values.Count){($values|Measure-Object -Sum).Sum}else{$null} }
    function Mean-Of($Values) { if($Values.Count){($Values|Measure-Object -Average).Average}else{$null} }
    $result=[ordered]@{
        schemaVersion=2; valid=$valid; invalidReasons=$errors.ToArray()
        label=$Label; root=$Root; rootProcessId=$RootProcessId
        takenAt=$endedAt.ToString('o'); startedAt=$startedAt.ToString('o'); endedAt=$endedAt.ToString('o')
        requestedSeconds=$Seconds; seconds=$clock.Elapsed.TotalSeconds; logicalProcessors=$cores
        processes=$rows.Count; treeChanged=$treeChanged; allowTreeChanges=[bool]$AllowTreeChanges
        spawnedDuringRun=$spawned.Count; exitedDuringRun=$exited.Count
        cpuPercent=if($valid){Sum-Of $rows 'cpuPercent'}else{$null}
        privateMiB=if($valid){Sum-Of $rows 'privateMiB'}else{$null}
        gpuPercentMean=if($gpu.Count){Sum-Of $rows 'gpuPercentMean'}else{$null}
        gpu3dPercentMean=if($gpu.Count){Sum-Of $rows 'gpu3dPercentMean'}else{$null}
        gpuMaxEnginePercentMean=if($gpu.Count){Sum-Of $rows 'gpuMaxEnginePercentMean'}else{$null}
        gpuDedicatedMemoryMeanMiB=if($optional.gpuMemory -and $gpuMemory.Count){Sum-Of $rows 'gpuDedicatedMemoryMeanMiB'}else{$null}
        privateBytesMeanMiB=Mean-Of @($treeTotals | ForEach-Object { $_.priv })
        privateBytesMaxMiB=if($treeTotals.Count){($treeTotals | ForEach-Object { $_.priv } | Measure-Object -Maximum).Maximum}else{$null}
        workingSetMeanMiB=Mean-Of @($treeTotals | ForEach-Object { $_.ws })
        handlesMean=Mean-Of @($treeTotals | ForEach-Object { $_.handles })
        threadsMean=Mean-Of @($treeTotals | ForEach-Object { $_.threads })
        processesMean=Mean-Of @($treeTotals | ForEach-Object { $_.processes })
        ioReadBytes=Sum-Of $rows 'ioReadBytes'; ioWriteBytes=Sum-Of $rows 'ioWriteBytes'; ioOtherBytes=Sum-Of $rows 'ioOtherBytes'
        contextSwitchesPerSecond=Sum-Of $rows 'contextSwitchesPerSecond'
        machineNetworkBytesPerSecondMean=Mean-Of $network
        machineDiskBytesPerSecondMean=Mean-Of $disk
        energyMeterWattsMean=$energy
        optionalCounters=$optional
        gpuAvailable=$gpu.Count -gt 0; gpuSamples=@(Export-Gpu $gpu); gpu3dSamples=@(Export-Gpu $gpu3d); gpuSampleTimes=$sampleTimes.ToArray()
        gpuMetric='sum of all GPU engines per process; may exceed 100; 3D and max-engine (Task Manager style) reported separately'
        memoryMetric='privateMiB: end-of-run private working set; private bytes, working set, handles and threads are also averaged over every sample tick'
        ioMetric='cumulative transfer counts from Win32_Process; network, disk and energy-meter counters are machine-wide, not per process; energy meter is RAPL package power in watts (counter is in milliwatts); context switches are summed from threads still alive at the end'
        systemCpuPercent=if($systemCpu.Count){($systemCpu|Measure-Object -Average).Average}else{$null}
        contextBefore=$contextBefore; contextAfter=$contextAfter
        concurrentBuildRunning=$contextBefore.concurrentBuildRunning -or $contextAfter.concurrentBuildRunning
        concurrentLivelyRunning=$contextBefore.concurrentLivelyRunning -or $contextAfter.concurrentLivelyRunning
        tracking='open handles on every process seen; children are looked up at each sample tick; a child that starts and exits between two ticks is not captured'
        counterErrors=$realCounterErrors
        counterWarnings=[ordered]@{ invalidSamplesOfOtherProcesses=$invalidOther; messages=@($allCounterErrors | Where-Object { $_ -like '*performance counter samples is not valid*' }) }
        byProcess=@($rows|Sort-Object cpuPercent -Descending)
    }
    $result|ConvertTo-Json -Depth 8|Set-Content -LiteralPath $Out -Encoding utf8
    $result|ConvertTo-Json -Depth 8
} finally { foreach ($process in $processes.Values) { $process.Dispose() } }
