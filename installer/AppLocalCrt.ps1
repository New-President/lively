# The Windows 10 UCRT is an OS component. These DLLs come from the MSVC redist tree.
$vcCrtPattern = '(?:vcruntime140\w*|msvcp140\w*|concrt140|vccorlib140)\.dll'

function Get-CrtImports([string]$Dumpbin, [string]$File) {
    # /DEPENDENTS lists both regular and delay-load DLL imports.
    $lines = & $dumpbin /nologo /dependents $File
    if ($LASTEXITCODE -ne 0) { throw "dumpbin failed for $File (exit $LASTEXITCODE)." }
    foreach ($line in $lines) {
        if ($line -match "^\s*($vcCrtPattern)\s*$") { $Matches[1].ToLowerInvariant() }
    }
}

# Files have an absolute Source and a package-relative Destination (Windows separators).
function Get-AppLocalCrtFiles($Files) {
    $vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (-not (Test-Path -LiteralPath $vswhere -PathType Leaf)) { throw 'Visual Studio Build Tools with the x64 C++ toolset are required to stage a release.' }
    $vc = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath |
        Select-Object -First 1
    if (-not $vc) { throw 'The Visual Studio x64 C++ toolset was not found.' }
    $toolset = Get-ChildItem -Path (Join-Path $vc 'VC/Tools/MSVC/*/bin/Hostx64/x64/dumpbin.exe') -File |
        Sort-Object { [version]$_.Directory.Parent.Parent.Parent.Name } -Descending | Select-Object -First 1
    if (-not $toolset) { throw 'dumpbin.exe was not found in the Visual Studio x64 C++ toolset.' }
    $dumpbin = $toolset.FullName

    $required = @{}
    foreach ($file in $Files) {
        if ([IO.Path]::GetExtension($file.Destination) -notin '.exe', '.dll', '.scr') { continue }
        $imports = @(Get-CrtImports $dumpbin $file.Source)
        if (-not $imports.Count) { continue }
        $directory = [IO.Path]::GetDirectoryName($file.Destination)
        $directories = if ($file.Destination -match '^(.*?)(plugins\\(?:mpv|vlc)|libvlc\\win-x64)\\') {
            $base = $Matches[1].TrimEnd('\')
            $player = $Matches[1] + $Matches[2]
            $player
            # A VLC plug-in may be loaded by VLC or the media host.
            if ($player -notmatch '\\mpv$') { $base }
        } else {
            $directory
        }
        foreach ($dir in $directories) {
            if (-not $required.ContainsKey($dir)) { $required[$dir] = [Collections.Generic.HashSet[string]]::new() }
            $required[$dir].UnionWith([string[]]$imports)
        }
    }
    if (-not $required.Count) { return }

    $redistributable = Get-ChildItem -Path (Join-Path $vc 'VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT') -Directory |
        Sort-Object { [version]$_.Parent.Parent.Name } -Descending | Select-Object -First 1
    if (-not $redistributable) { throw 'The Microsoft x64 app-local CRT redistributable directory was not found.' }
    $dependencies = @{}
    foreach ($directory in ($required.Keys | Sort-Object)) {
        $names = $required[$directory]
        $pending = [Collections.Generic.Queue[string]]::new([string[]]@($names))
        while ($pending.Count) {
            $name = $pending.Dequeue()
            $source = Join-Path $redistributable.FullName $name
            if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
                throw "The Microsoft x64 app-local CRT does not contain $name."
            }
            if (-not $dependencies.ContainsKey($name)) { $dependencies[$name] = @(Get-CrtImports $dumpbin $source) }
            foreach ($dependency in $dependencies[$name]) {
                if ($names.Add($dependency)) { $pending.Enqueue($dependency) }
            }
            [pscustomobject]@{
                Source = $source
                Destination = [IO.Path]::Combine($directory, $name)
            }
        }
    }
}
