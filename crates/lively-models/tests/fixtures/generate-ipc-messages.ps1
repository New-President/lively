# Writes one fully populated JSON line per IpcMessage type, using upstream's own assemblies.
# Run with PowerShell 7 on COPIES of Lively.Models.dll and Newtonsoft.Json.dll from Lively 2.2.1.0:
#   pwsh -File generate-ipc-messages.ps1 <folder with the copies> <output .jsonl>
param($s,$out)
$null=[Reflection.Assembly]::LoadFrom("$s\Newtonsoft.Json.dll"); $m=[Reflection.Assembly]::LoadFrom("$s\Lively.Models.dll")
try { $types=$m.GetTypes() } catch [Reflection.ReflectionTypeLoadException] { $types=$_.Exception.Types | ? { $_ } }
$base=$types | ? Name -eq 'IpcMessage'
$script:n=1
function Fill($t) {
  $o=[Activator]::CreateInstance($t)
  foreach($p in $t.GetProperties()) {
    if(!$p.CanWrite -or !$p.GetSetMethod() -or ($p.Name -eq 'Type' -and $p.PropertyType.Name -eq 'MessageType')) { continue }
    $script:n++
    $pt=$p.PropertyType
    $v = if($pt -eq [string]){"text $($script:n) é"} elseif($pt -eq [bool]){$true} elseif($pt -eq [double]){$script:n+0.5} elseif($pt -eq [single]){[single]($script:n+0.5)} elseif($pt -eq [Collections.Generic.List[string]]){,([Collections.Generic.List[string]]@("a","b"))} elseif($pt.IsEnum){[Enum]::ToObject($pt,1)} elseif($pt.IsPrimitive){[Convert]::ChangeType($script:n,$pt)} elseif($pt.IsClass -and !$pt.IsArray -and $pt.Namespace -like 'Lively*'){Fill $pt} else {[Console]::Error.WriteLine("skipped $($t.Name).$($p.Name): $pt");$null}
    if($null -ne $v){$p.SetValue($o,$v)}
  }
  ,$o
}
$lines=foreach($t in ($types | ? { $base.IsAssignableFrom($_) -and !$_.IsAbstract -and $_ -ne $base } | sort Name)) { $o=Fill $t; [Newtonsoft.Json.JsonConvert]::SerializeObject($o) }
[IO.File]::WriteAllText($out, ($lines -join "`n")+"`n")
