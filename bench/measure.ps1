#requires -Version 7.2
<#
.SYNOPSIS
Measures a stable process tree without controlling it.
.DESCRIPTION
CPU uses cumulative time and actual elapsed time. GPU counters share one query.
Changed identities invalidate aggregates instead of silently dropping their cost.
#>
[CmdletBinding()]
param(
    [string]$Root = 'Lively',
    [int]$RootProcessId = 0,
    [ValidateRange(1,86400)][int]$Seconds = 120,
    [ValidateRange(1,86400)][int]$GpuSamples = 10,
    [Parameter(Mandatory)][string]$Out,
    [string]$Label = '',
    [switch]$EmitMarkers
)
$ErrorActionPreference = 'Stop'
function Get-Processes { @(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CreationDate) }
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
function Get-Identities($Tree) { @($Tree | ForEach-Object { "$($_.ProcessId):$($_.CreationDate.ToUniversalTime().Ticks)" } | Sort-Object) }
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
function Get-GpuMean($Samples,[int]$Id) {
    if (-not $Samples.Count) { return $null }
    $sum=0.0
    foreach ($sample in $Samples) { if ($sample.ContainsKey($Id)) { $sum+=$sample[$Id] } }
    $sum/$Samples.Count
}
function Export-Gpu($Samples) { @($Samples | ForEach-Object { $dict=@{}; foreach($key in $_.Keys) { $dict[[string]$key]=$_[$key] }; $dict }) }
$allBefore=Get-Processes
$tree=@(Select-Tree $allBefore)
if (-not $tree.Count) { throw "No matching root process (name=$Root, pid=$RootProcessId)." }
$identities=@(Get-Identities $tree)
$script:ownedIds=[Collections.Generic.HashSet[uint32]]::new()
$processes=@{}; $before=@{}; $after=@{}; $memory=@{}
$errors=[Collections.Generic.List[string]]::new()
$gpu=[Collections.Generic.List[object]]::new()
$gpu3d=[Collections.Generic.List[object]]::new()
$sampleTimes=[Collections.Generic.List[object]]::new()
$systemCpu=[Collections.Generic.List[double]]::new()
foreach ($item in $tree) {
    $idValue=[int]$item.ProcessId
    $null=$script:ownedIds.Add([uint32]$idValue)
    $process=Get-Process -Id $idValue
    $null=$process.Handle # Retain the original kernel process object across PID reuse.
    $processes[$idValue]=$process
}
$contextBefore=Get-Context $allBefore
$counters=@('\GPU Engine(*)\Utilization Percentage','\Processor(_Total)\% Processor Time')
$null=Get-Counter -Counter $counters -ErrorAction SilentlyContinue
$counterErrors=@()
try {
    foreach ($entry in $processes.GetEnumerator()) { $before[$entry.Key]=$entry.Value.TotalProcessorTime.TotalMilliseconds }
    $startedAt=[DateTimeOffset]::UtcNow
    $clock=[Diagnostics.Stopwatch]::StartNew()
    Write-Marker 'sample-start' 0
    $count=[math]::Min($GpuSamples,$Seconds)
    $interval=[math]::Max(1,[int][math]::Floor($Seconds/$count))
    # Keep one PDH query open; avoid sleep + query-initialization on every sample.
    Get-Counter -Counter $counters -SampleInterval $interval -MaxSamples $count -ErrorAction SilentlyContinue -ErrorVariable counterErrors | ForEach-Object {
        $perPid=@{}; $perPid3d=@{}
        foreach ($sample in $_.CounterSamples) {
            if ($sample.Status -ne 0 -or -not [double]::IsFinite($sample.CookedValue)) { continue }
            if ($sample.InstanceName -match '^pid_(\d+)_') {
                $key=[int]$Matches[1]
                if (-not $perPid.ContainsKey($key)) { $perPid[$key]=0.0 }
                $perPid[$key]+=$sample.CookedValue
                if ($sample.InstanceName -like '*engtype_3D*') {
                    if (-not $perPid3d.ContainsKey($key)) { $perPid3d[$key]=0.0 }
                    $perPid3d[$key]+=$sample.CookedValue
                }
            } elseif ($sample.Path -like '*\processor(_total)\% processor time') { $systemCpu.Add($sample.CookedValue) }
        }
        if ($perPid.Count) {
            $gpu.Add($perPid); $gpu3d.Add($perPid3d)
            $sampleTimes.Add([ordered]@{ timestampUtc=$_.Timestamp.ToUniversalTime().ToString('o'); elapsedSeconds=$clock.Elapsed.TotalSeconds })
        }
    }
    $remaining=$Seconds-$clock.Elapsed.TotalSeconds
    if ($remaining -gt 0) { Start-Sleep -Milliseconds ([int][math]::Ceiling($remaining*1000)) }
    foreach ($entry in $processes.GetEnumerator()) {
        try { $after[$entry.Key]=$entry.Value.TotalProcessorTime.TotalMilliseconds }
        catch { $errors.Add("CPU unavailable for original PID $($entry.Key): $($_.Exception.Message)") }
    }
    $clock.Stop(); $endedAt=[DateTimeOffset]::UtcNow
    Write-Marker 'sample-end' $clock.Elapsed.TotalSeconds
    $allAfter=Get-Processes
    $endIdentities=@(Get-Identities @(Select-Tree $allAfter))
    $treeChanged=($identities.Count -ne $endIdentities.Count) -or [bool](Compare-Object $identities $endIdentities)
    $perf=@(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Select-Object IDProcess,WorkingSetPrivate)
    foreach ($entry in $processes.GetEnumerator()) {
        try {
            if ($entry.Value.HasExited) { continue }
            $entry.Value.Refresh()
            $counter=@($perf | Where-Object { $_.IDProcess -eq $entry.Key })
            $memory[$entry.Key]=@{
                workingSetPrivate=if($counter.Count){[double]$counter[0].WorkingSetPrivate/1MB}else{$null}
                privateBytes=$entry.Value.PrivateMemorySize64/1MB
                peakWorkingSet=$entry.Value.PeakWorkingSet64/1MB
            }
        } catch { $errors.Add("Memory unavailable for PID $($entry.Key): $($_.Exception.Message)") }
    }
    $elapsed=$clock.Elapsed.TotalMilliseconds
    $rows=@(foreach ($item in $tree) {
        $idValue=[int]$item.ProcessId; $mem=$memory[$idValue]
        [pscustomobject]@{
            pid=$idValue; name=$item.Name; createdAt=$item.CreationDate.ToUniversalTime().ToString('o')
            cpuPercent=if($after.ContainsKey($idValue)){($after[$idValue]-$before[$idValue])/$elapsed/[Environment]::ProcessorCount*100}else{$null}
            privateMiB=if($mem){$mem.workingSetPrivate}else{$null}
            privateBytesMiB=if($mem){$mem.privateBytes}else{$null}
            peakWorkingSetMiB=if($mem){$mem.peakWorkingSet}else{$null}
            gpuPercentMean=Get-GpuMean $gpu $idValue
            gpu3dPercentMean=Get-GpuMean $gpu3d $idValue
        }
    })
    if ($treeChanged) { $errors.Add('Process identities changed; aggregate totals are invalid.') }
    if (@($rows | Where-Object { $null -eq $_.privateMiB }).Count) { $errors.Add('Private working set is unavailable for an original process.') }
    $valid=$errors.Count -eq 0
    $contextAfter=Get-Context $allAfter
    $result=[ordered]@{
        schemaVersion=2; valid=$valid; invalidReasons=$errors.ToArray()
        label=$Label; root=$Root; rootProcessId=$RootProcessId
        takenAt=$endedAt.ToString('o'); startedAt=$startedAt.ToString('o'); endedAt=$endedAt.ToString('o')
        requestedSeconds=$Seconds; seconds=$clock.Elapsed.TotalSeconds; logicalProcessors=[Environment]::ProcessorCount
        processes=$rows.Count; treeChanged=$treeChanged
        cpuPercent=if($valid){($rows|Measure-Object cpuPercent -Sum).Sum}else{$null}
        privateMiB=if($valid){($rows|Measure-Object privateMiB -Sum).Sum}else{$null}
        gpuPercentMean=if($gpu.Count){($rows|Measure-Object gpuPercentMean -Sum).Sum}else{$null}
        gpu3dPercentMean=if($gpu.Count){($rows|Measure-Object gpu3dPercentMean -Sum).Sum}else{$null}
        gpuAvailable=$gpu.Count -gt 0; gpuSamples=@(Export-Gpu $gpu); gpu3dSamples=@(Export-Gpu $gpu3d); gpuSampleTimes=$sampleTimes.ToArray()
        gpuMetric='sum of all GPU engines per process; may exceed 100; 3D reported separately'
        memoryMetric='end-of-run private working set; private bytes and peak total working set separately reported'
        systemCpuPercent=if($systemCpu.Count){($systemCpu|Measure-Object -Average).Average}else{$null}
        contextBefore=$contextBefore; contextAfter=$contextAfter
        concurrentBuildRunning=$contextBefore.concurrentBuildRunning -or $contextAfter.concurrentBuildRunning
        concurrentLivelyRunning=$contextBefore.concurrentLivelyRunning -or $contextAfter.concurrentLivelyRunning
        tracking='stable endpoint identities; transient children entirely between snapshots are not captured'
        counterErrors=@($counterErrors | ForEach-Object {$_.ToString()} | Select-Object -Unique)
        byProcess=@($rows|Sort-Object cpuPercent -Descending)
    }
    $result|ConvertTo-Json -Depth 8|Set-Content -LiteralPath $Out -Encoding utf8
    $result|ConvertTo-Json -Depth 8
} finally { foreach ($process in $processes.Values) { $process.Dispose() } }
