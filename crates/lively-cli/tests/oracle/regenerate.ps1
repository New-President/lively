# Rewrites the "result" of every line of a fixture with what CommandLineParser
# 2.9.1 does. Needs PowerShell 7 and CommandLine.dll (netstandard2.0) from the
# nuget.org package CommandLineParser 2.9.1; no .NET SDK.
#   pwsh -File regenerate.ps1 -Dll <path>\CommandLine.dll
# $env:LIVELY_ORIGINAL names a checkout of the branch old-lively.
param(
    [Parameter(Mandatory)][string]$Dll,
    [string]$Fixture = (Join-Path $PSScriptRoot '../fixtures/commandline-2.9.1.jsonl'),
    # Add the rendered help to every rejected line, not only where it already is.
    [switch]$AllText
)
$ErrorActionPreference = 'Stop'
$Dll = (Resolve-Path $Dll).Path
[void][Reflection.Assembly]::LoadFrom($Dll)
$refs = @($Dll) + (Get-ChildItem (Join-Path $PSHOME 'ref') -Filter *.dll | ForEach-Object FullName)
$args_cs = Join-Path $env:LIVELY_ORIGINAL 'src/Lively/Lively.Common/CommandlineArgs.cs'
Add-Type -Path (Join-Path $PSScriptRoot 'Oracle.cs'), (Resolve-Path $args_cs).Path -ReferencedAssemblies $refs -IgnoreWarnings
$out = [Collections.Generic.List[string]]::new()
foreach ($line in [IO.File]::ReadLines((Resolve-Path $Fixture).Path)) {
    $case = $line | ConvertFrom-Json -AsHashtable
    $argv = [string[]]@($case.args)
    $result = [Oracle]::Parse($argv)
    $keepText = $AllText -or ($case.result -and $case.result.ContainsKey('text'))
    if (-not $keepText) { $result = $result -replace ',"text":"(\\.|[^"\\])*"}$', '}' }
    $argsJson = ConvertTo-Json -InputObject $argv -Compress
    $out.Add("{`"args`":$argsJson,`"result`":$result}")
}
[IO.File]::WriteAllText((Resolve-Path $Fixture).Path, ($out -join "`n") + "`n")
