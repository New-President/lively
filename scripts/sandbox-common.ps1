<#
.SYNOPSIS
Shared helpers for Windows Sandbox host runner and guest verification scripts.
#>

function Get-LivelyFileSha256 {
    param([Parameter(Mandatory)][string]$Path)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $fs = [System.IO.File]::OpenRead($Path)
        try {
            $bytes = $sha.ComputeHash($fs)
        } finally {
            $fs.Dispose()
        }
    } finally {
        $sha.Dispose()
    }
    return ([System.BitConverter]::ToString($bytes) -replace '-', '').ToLowerInvariant()
}

function Get-LivelyCandidateHashes {
    param(
        [Parameter(Mandatory)][string]$PackageDirectory,
        [string]$InstallerPath,
        [string]$RpcToolPath
    )
    $hashes = [ordered]@{}
    $binaries = @(
        'Lively.exe',
        'Lively.UI.exe',
        'Livelycu.exe',
        'Lively.Watchdog.exe',
        'Lively.Player.Media.exe',
        'Lively.Player.Web.exe'
    )
    foreach ($name in $binaries) {
        $p = Join-Path $PackageDirectory $name
        if (Test-Path -LiteralPath $p -PathType Leaf) {
            $hashes[$name] = Get-LivelyFileSha256 -Path $p
        }
    }
    if ($InstallerPath -and (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) {
        $hashes['installer'] = Get-LivelyFileSha256 -Path $InstallerPath
    }
    if ($RpcToolPath -and (Test-Path -LiteralPath $RpcToolPath -PathType Leaf)) {
        $hashes['sandbox_rpc'] = Get-LivelyFileSha256 -Path $RpcToolPath
    }
    return $hashes
}

function Write-LivelySandboxCompletion {
    param(
        [Parameter(Mandatory)][string]$OutputDirectory,
        [Parameter(Mandatory)][object]$Summary
    )
    $resultsPath = Join-Path $OutputDirectory 'results.json'
    $doneMarker  = Join-Path $OutputDirectory 'DONE.marker'
    ($Summary | ConvertTo-Json -Depth 6) | Set-Content -LiteralPath $resultsPath -Encoding UTF8
    Set-Content -LiteralPath $doneMarker -Value ([DateTimeOffset]::UtcNow.ToString('o')) -Encoding ascii
}

function Get-LivelyUiaNodes {
    param([Parameter(Mandatory)][IntPtr]$Hwnd)
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($Hwnd)
    if ($null -eq $root) { return @() }
    $nodes = $root.FindAll(
        [System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition
    )
    $out = [Collections.Generic.List[object]]::new()
    for ($i = 0; $i -lt $nodes.Count; $i++) {
        $el = $nodes.Item($i)
        try {
            $name = [string]$el.Current.Name
            $ct   = $el.Current.ControlType.ProgrammaticName
            $rect = $el.Current.BoundingRectangle
            $out.Add([pscustomobject]@{
                Element     = $el
                Name        = $name.Trim()
                ControlType = $ct
                Rect        = $rect
            })
        } catch {}
    }
    return @($out)
}

function Get-LivelyUiaTexts {
    param([Parameter(Mandatory)][IntPtr]$Hwnd)
    return @(Get-LivelyUiaNodes -Hwnd $Hwnd | Where-Object { -not [string]::IsNullOrWhiteSpace($_.Name) } | ForEach-Object { $_.Name })
}
