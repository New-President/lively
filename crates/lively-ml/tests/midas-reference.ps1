param(
    [Parameter(Mandatory)][string]$Model,
    [Parameter(Mandatory)][string]$Libraries,
    [Parameter(Mandatory)][string]$Fixtures
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$assemblies = @('Magick.NET.Core.dll', 'Magick.NET-Q8-AnyCPU.dll', 'Microsoft.ML.OnnxRuntime.dll') |
    ForEach-Object { Join-Path $Libraries $_ }
foreach ($assembly in $assemblies) {
    $null = [Reflection.Assembly]::LoadFrom($assembly)
}
$references = @((Get-ChildItem -LiteralPath (Join-Path $PSHOME 'ref') -Filter '*.dll').FullName) + $assemblies
$sourceDirectory = Join-Path $PSScriptRoot '../../../src/Lively/Lively.ML/DepthEstimate'
$source = @((Get-ChildItem -LiteralPath $sourceDirectory -Filter '*.cs').FullName)
# Reproduce the implicit System import from the upstream SDK project.
$globalUsing = Join-Path $Fixtures 'GlobalUsings.cs'
[IO.File]::WriteAllText($globalUsing, 'global using System;')
Add-Type -Path ($source + $globalUsing) -ReferencedAssemblies $references -CompilerOptions '/nowarn:1701'

$estimator = [Lively.ML.DepthEstimate.MiDaS]::new()
try {
    $estimator.LoadModel($Model)
    foreach ($fixture in Get-ChildItem -LiteralPath $Fixtures -Filter 'fixture-*.png') {
        $map = $estimator.Run($fixture.FullName)
        $bytes = [byte[]]::new($map.Depth.Length * 4)
        [Buffer]::BlockCopy($map.Depth, 0, $bytes, 0, $bytes.Length)
        [IO.File]::WriteAllBytes((Join-Path $Fixtures ($fixture.BaseName + '.upstream.f32')), $bytes)
    }
} finally {
    $estimator.Dispose()
}
