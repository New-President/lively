#requires -Version 7.0
# Read-only comparison with the exact pre-optimization PowerShell probes.
# Build hardware_startup in target-lively-sysinfo before running this script.
$ErrorActionPreference = 'Stop'
$crateRoot = Split-Path $PSScriptRoot -Parent
$repoRoot = Split-Path (Split-Path $crateRoot -Parent) -Parent
$nativeProbe = Join-Path $repoRoot 'target-lively-sysinfo/debug/examples/hardware_startup.exe'
$legacyShell = Join-Path $env:SystemRoot 'System32/WindowsPowerShell/v1.0/powershell.exe'
if (-not (Test-Path -LiteralPath $nativeProbe)) {
    throw "Build hardware_startup first: $nativeProbe"
}

$namesScript = '(Get-CimInstance Win32_Processor | Select-Object -First 1).Name; (Get-CimInstance Win32_VideoController | Select-Object -First 1).Name'
$networkScript = "([System.Diagnostics.PerformanceCounterCategory]::new('Network Interface')).GetInstanceNames() | Select-Object -First 1"
$routeScript = @'
$r=Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object @{Expression={$_.RouteMetric + (Get-NetIPInterface -InterfaceIndex $_.InterfaceIndex -AddressFamily IPv4).InterfaceMetric}} | Select-Object -First 1; (Get-NetAdapter -InterfaceIndex $r.InterfaceIndex).InterfaceDescription -replace '\(', '[' -replace '\)', ']' -replace '/', '_'
'@
$names = @(& $legacyShell -NoProfile -NonInteractive -Command $namesScript)
if ($LASTEXITCODE -ne 0) { throw 'Legacy CPU/GPU query failed' }
$firstNetwork = & $legacyShell -NoProfile -NonInteractive -Command $networkScript
if ($LASTEXITCODE -ne 0) { throw 'Legacy network query failed' }
$defaultRoute = & $legacyShell -NoProfile -NonInteractive -Command $routeScript
if ($LASTEXITCODE -ne 0) { throw 'Legacy route query failed' }
$nativeLines = @(& $nativeProbe)
if ($LASTEXITCODE -ne 0) { throw 'Native startup/lifecycle probe failed' }
$rows = @($nativeLines | Where-Object { $_.StartsWith('{') } | ConvertFrom-Json)
if ($rows.Count -ne 2) { throw "Expected two native samples, got $($rows.Count)" }
foreach ($row in $rows) {
    if ($row.sample.NameCpu -cne $names[0].Trim()) { throw 'CPU name/order differs' }
    if ($row.sample.NameGpu -cne $names[1].Trim()) { throw 'GPU name/order differs' }
    $expected = if ($row.selection -eq 'UpstreamFirst') { $firstNetwork } else { $defaultRoute }
    if ($row.sample.NameNetCard -cne $expected.Trim()) { throw "Network differs: $($row.selection)" }
}
[pscustomobject]@{
    reference_cpu = $names[0].Trim()
    reference_gpu = $names[1].Trim()
    reference_upstream_network = $firstNetwork.Trim()
    reference_default_route = $defaultRoute.Trim()
    native = $rows
    lifecycle = @($nativeLines | Where-Object { -not $_.StartsWith('{') })
    exact_name_comparisons_passed = 6
} | ConvertTo-Json -Depth 5
