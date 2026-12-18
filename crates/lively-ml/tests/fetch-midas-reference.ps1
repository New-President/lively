#requires -Version 7.2
<#
.SYNOPSIS
Downloads the pinned upstream MiDaS reference files for Windows x64.
.EXAMPLE
./fetch-midas-reference.ps1 -Destination ./midas-reference
#>
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Destination)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Set-StrictMode -Version Latest

$modelUrl = 'https://github.com/lively-community/lively-ml-models/releases/download/v1.0.0.0/model.onnx'
$packages = @(
    @{
        Name = 'microsoft.ml.onnxruntime'
        Version = '1.23.2'
        Entries = @('runtimes/win-x64/native/onnxruntime.dll')
    }
    @{
        Name = 'microsoft.ml.onnxruntime.managed'
        Version = '1.23.2'
        Entries = @('lib/net8.0/Microsoft.ML.OnnxRuntime.dll')
    }
    @{
        Name = 'magick.net-q8-anycpu'
        Version = '14.9.1'
        Entries = @('lib/net8.0/Magick.NET-Q8-AnyCPU.dll', 'runtimes/win-x64/native/Magick.Native-Q8-x64.dll')
    }
    @{
        Name = 'magick.net.core'
        Version = '14.9.1'
        Entries = @('lib/net8.0/Magick.NET.Core.dll')
    }
    @{
        Name = 'system.numerics.tensors'
        Version = '9.0.0'
        Entries = @('lib/net8.0/System.Numerics.Tensors.dll')
    }
)
$hashes = [ordered]@{
    'model.onnx' = '2D8C6CB8F415229DAF1EB041024208E2608C9F98E17C81CC7C6ECB449C56FD58'
    'onnxruntime.dll' = 'DEC964AB1EE36CC9B0AE247D13B376627992FC57DEC0454354017AB8FD84F1EA'
    'Microsoft.ML.OnnxRuntime.dll' = '4C6985DF4AA2F810BA8A2B37C3C791E619D8FE126954A6BD28CFFD3F4ADEBA95'
    'Magick.NET-Q8-AnyCPU.dll' = 'FE8A29EA392862F6ED80E1C979C16A57B5DCF920CECB8CFDF8E4B98A208E8539'
    'Magick.Native-Q8-x64.dll' = '0812FC3E953BB23301F211BC150964D7270764FCB975F7FB5B75438B626DF20F'
    'Magick.NET.Core.dll' = '073D4F89F602A89D20F3E793C70361AEC20CF314525087D6687A56CFDCFB4F24'
    'System.Numerics.Tensors.dll' = '0E59EB423D5A7D82998A0537653565D05033B07C606D59ED0756C2FF028343DA'
}

$destinationPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
foreach ($file in $hashes.Keys) {
    $path = Join-Path $destinationPath $file
    if (Test-Path -LiteralPath $path) {
        throw "Destination already contains $path. Choose a fresh folder."
    }
}

$staging = Join-Path ([IO.Path]::GetTempPath()) ('lively-midas-fetch-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $staging
try {
    Invoke-WebRequest -Uri $modelUrl -OutFile (Join-Path $staging 'model.onnx')
    foreach ($package in $packages) {
        $name = $package.Name
        $version = $package.Version
        $archive = Join-Path $staging "$name.$version.nupkg"
        Invoke-WebRequest -Uri "https://api.nuget.org/v3-flatcontainer/$name/$version/$name.$version.nupkg" -OutFile $archive
        $zip = [IO.Compression.ZipFile]::OpenRead($archive)
        try {
            foreach ($entryName in $package.Entries) {
                $entry = $zip.GetEntry($entryName)
                if ($null -eq $entry) { throw "Missing $entryName in $name $version." }
                $file = Join-Path $staging $entry.Name
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $file)
            }
        } finally {
            $zip.Dispose()
        }
        Remove-Item -LiteralPath $archive
    }

    foreach ($file in $hashes.Keys) {
        $actual = (Get-FileHash -LiteralPath (Join-Path $staging $file) -Algorithm SHA256).Hash
        if ($actual -ne $hashes[$file]) {
            throw "SHA-256 mismatch for $file. Expected $($hashes[$file]), got $actual."
        }
    }
    $null = [IO.Directory]::CreateDirectory($destinationPath)
    foreach ($file in $hashes.Keys) {
        [IO.File]::Copy((Join-Path $staging $file), (Join-Path $destinationPath $file))
    }
    Write-Output "Verified $($hashes.Count) MiDaS reference files in $destinationPath"
} finally {
    Get-ChildItem -LiteralPath $staging -File | Remove-Item -Force
    [IO.Directory]::Delete($staging)
}
