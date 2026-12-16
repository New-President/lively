# Keep one implementation of process identity, CPU/GPU timing and noise context.
param(
  [string]$Root='lively-player-web',
  [int]$RootProcessId=0,
  [int]$Seconds=45,
  [int]$GpuSamples=6,
  [Parameter(Mandatory)][string]$Out,
  [string]$Label='',
  [switch]$EmitMarkers
)
$ErrorActionPreference='Stop'
$base=Join-Path $PSScriptRoot '../../bench/measure.ps1'
$arguments=@{Root=$Root;Seconds=$Seconds;GpuSamples=$GpuSamples;Out=$Out;Label=$Label}
if($RootProcessId){$arguments.RootProcessId=$RootProcessId}
if($EmitMarkers){$arguments.EmitMarkers=$true}
& $base @arguments | Out-Null

