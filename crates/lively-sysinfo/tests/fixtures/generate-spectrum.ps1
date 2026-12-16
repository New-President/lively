# Writes the spectra upstream computes for three fixed capture buffers, one line per buffer:
# 128 numbers separated by spaces.
# Run with PowerShell 7 on COPIES of Lively.Common.Services.dll, Lively.Common.dll, Lively.Models.dll,
# NAudio.Core.dll, NAudio.Wasapi.dll and MathNet.Numerics.dll from Lively 2.2.1.0:
#   pwsh -File generate-spectrum.ps1 <folder with the copies> <output .txt>
# The constructor is skipped: it registers for audio device notifications, and no device is needed.
param($s, $out)
foreach ($name in 'NAudio.Core', 'NAudio.Wasapi', 'MathNet.Numerics', 'Lively.Common', 'Lively.Models') {
  $null = [Reflection.Assembly]::LoadFrom("$s\$name.dll")
}
$assembly = [Reflection.Assembly]::LoadFrom("$s\Lively.Common.Services.dll")
$type = $assembly.GetType('Lively.Common.Services.NAudioVisualizerService', $true)
$service = [Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($type)
$flags = [Reflection.BindingFlags]'NonPublic,Instance'
$type.GetField('maxSample', $flags).SetValue($service, 128)
$smooth = $type.GetField('smooth', $flags)
$smooth.SetValue($service, [Activator]::CreateInstance($smooth.FieldType))
$script:last = $null
$service.add_AudioDataAvailable([EventHandler[double[]]] { param($sender, $data) $script:last = $data })
$process = $type.GetMethod('ProcessAudioData', $flags)

# The same samples as `capture_buffer` in ../spectrum.rs: 4096 floats, the size of the whole buffer.
$lines = foreach ($frame in 1..3) {
  $samples = [single[]]::new(4096)
  for ($i = 0; $i -lt $samples.Length; $i++) { $samples[$i] = ((($i * 17 * $frame + $i * $i) % 31) - 15) / 16 }
  $bytes = [byte[]]::new($samples.Length * 4)
  [Buffer]::BlockCopy($samples, 0, $bytes, 0, $bytes.Length)
  $script:last = $null
  $null = $process.Invoke($service, @($null, [NAudio.Wave.WaveInEventArgs]::new($bytes, $bytes.Length)))
  if ($null -eq $script:last) { throw "upstream produced no spectrum for buffer $frame" }
  ($script:last | ForEach-Object { $_.ToString('R', [Globalization.CultureInfo]::InvariantCulture) }) -join ' '
}
[IO.File]::WriteAllText($out, ($lines -join "`n") + "`n")
