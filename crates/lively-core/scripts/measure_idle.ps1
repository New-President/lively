[CmdletBinding()]
param([string]$Executable='', [int]$Seconds=10)
$ErrorActionPreference='Stop'
$repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../..'))
if (-not $Executable) {$Executable=Join-Path $repo 'target-lively-core/checkpoint/Lively.exe'}
$Executable=(Resolve-Path -LiteralPath $Executable).Path
$temporaryRoot=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$idleDataRoot=Join-Path $temporaryRoot ('LivelyRust.Idle.'+[Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($idleDataRoot)|Out-Null
$pipe='\\.\pipe\LivelyRust.Idle.'+[Guid]::NewGuid().ToString('N')
$start=[Diagnostics.ProcessStartInfo]::new($Executable)
$start.UseShellExecute=$false;$start.CreateNoWindow=$true
$start.RedirectStandardOutput=$true;$start.RedirectStandardError=$true
foreach($argument in @('--no-desktop','--data-dir',$idleDataRoot,'--ipc-pipe',$pipe)) {$start.ArgumentList.Add($argument)}
$core=[Diagnostics.Process]::Start($start)
$out=Join-Path $repo ('bench/results/core-empty-idle-debug-provisional-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.json')
try {
    $pipeLeaf=$pipe.Substring('\\.\pipe\'.Length)
    $probe=[IO.Pipes.NamedPipeClientStream]::new('.', $pipeLeaf, [IO.Pipes.PipeDirection]::InOut)
    try {$probe.Connect(10000)}finally{$probe.Dispose()}
    Start-Sleep -Milliseconds 1000
    if($core.HasExited){throw ('core startup failed: '+$core.StandardError.ReadToEnd())}
    & (Join-Path $repo 'bench/measure.ps1') -RootProcessId $core.Id -Seconds $Seconds -GpuSamples 1 -Out $out -Label 'EMPTY core; debug build; no wallpapers; provisional busy-machine sample'
    [ordered]@{provisional=$true;scope='empty-core-only';build='debug';noDesktop=$true;isolatedDataDirectory=$true;executable=$Executable;sha256=(Get-FileHash -LiteralPath $Executable -Algorithm SHA256).Hash;measurement=$out} | ConvertTo-Json | Set-Content -LiteralPath ($out+'.meta.json')
    Write-Output $out
}finally{
    if(-not $core.HasExited){
        $stop=[Diagnostics.ProcessStartInfo]::new($Executable);$stop.UseShellExecute=$false;$stop.CreateNoWindow=$true
        foreach($argument in @('--no-desktop','--data-dir',$idleDataRoot,'--ipc-pipe',$pipe,'app','--shutdown','true')){$stop.ArgumentList.Add($argument)}
        $forward=[Diagnostics.Process]::Start($stop)
        try {if(-not $forward.WaitForExit(10000)){$forward.Kill()}}finally{$forward.Dispose()}
        if(-not $core.WaitForExit(10000)){$core.Kill();$core.WaitForExit()}
    }
    $core.Dispose()
    $resolved=(Resolve-Path -LiteralPath $idleDataRoot).Path
    if([IO.Path]::GetDirectoryName($resolved).Equals($temporaryRoot,[StringComparison]::OrdinalIgnoreCase) -and [IO.Path]::GetFileName($resolved).StartsWith('LivelyRust.Idle.')) {Remove-Item -LiteralPath $resolved -Recurse -Force}
    else {throw "Temporary profile containment check failed: $resolved"}
}

