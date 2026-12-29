$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$sherpa = 'https://github.com/k2-fsa/sherpa-onnx/releases/download'
$ears = 'sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8'
$light = 'sherpa-onnx-supertonic-3-tts-int8-2026-05-11'
$ears_url = "$sherpa/asr-models/$ears.tar.bz2"
$ears_sha = '32138e576b4f074155bb3c51f3a7c242c741948b5fce2c6e670cfbf43ccd4775'
$light_url = "$sherpa/tts-models/$light.tar.bz2"
$light_sha = '82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427'
$ears_mb = @(483, 662)
$light_mb = @(129, 146)
$curl = "$env:SystemRoot\System32\curl.exe"
$tar = "$env:SystemRoot\System32\tar.exe"

function Die($why) { [Console]::Error.WriteLine($why); exit 1 }
$yes = $false
foreach ($arg in $args) {
  if ($arg -ceq '--yes') { $yes = $true }
  elseif ($arg -ceq 'voice4') { [Console]::WriteLine('Voice 4 is on Linux only so far.') }
  else { Die 'usage: get-voices.ps1 [--yes]' }
}
if (-not $env:LOCALAPPDATA -or -not [IO.Path]::IsPathRooted($env:LOCALAPPDATA)) { Die 'LOCALAPPDATA names no folder. Nothing was loaded.' }
$speech = Join-Path (Join-Path $env:LOCALAPPDATA 'netrunner') 'speech'

$load = @()
foreach ($one in 'ears', 'light') {
  $dir = Join-Path $speech (Get-Variable $one -ValueOnly)
  if (Get-Item -LiteralPath $dir -Force -ErrorAction SilentlyContinue) { [Console]::WriteLine("Already there, left as it is: $dir") } else { $load += $one }
}
if (-not $load) { [Console]::WriteLine('Nothing to load.'); exit 0 }

[Console]::WriteLine('This loads:')
$download = 0; $disk = 0; $largest = 0
foreach ($one in $load) {
  $mb = Get-Variable "${one}_mb" -ValueOnly
  $download += $mb[0]; $disk += $mb[1]; $largest = [Math]::Max($largest, $mb[0])
  $size = "$($mb[0]) MB to download, $($mb[1]) MB on disk"
  $url = Get-Variable "${one}_url" -ValueOnly
  $dir = Join-Path $speech (Get-Variable $one -ValueOnly)
  if ($one -eq 'ears') { [Console]::WriteLine("`n- Parakeet v2, with which she hears you. $size.`n  By NVIDIA, licence CC BY 4.0. From $url`n  into $dir") }
  else { [Console]::WriteLine("`n- Supertonic 3, the voice Light. $size.`n  By Supertone, licence OpenRAIL-M: it has rules of use, which hold for you too`n  (https://huggingface.co/Supertone/supertonic-3). From $url`n  into $dir") }
}
[Console]::WriteLine("`nTogether $download MB to download, $disk MB on disk.")

foreach ($tool in $curl, $tar) { if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { Die "$tool is not there. Nothing was loaded." } }
$at = $speech
while (-not (Test-Path -LiteralPath $at)) { $at = Split-Path $at -Parent }
$free = [Math]::Floor((Get-Item -LiteralPath $at -Force).PSDrive.Free / 1000000)
if ($free -lt $disk + $largest) { Die "Not enough disk space in ${at}: $($disk + $largest) MB needed, $free MB free. Nothing was loaded." }

if (-not $yes) {
  if ([Console]::IsInputRedirected) { Die 'Not asked without a terminal. Nothing was loaded. With --yes it loads without asking.' }
  [Console]::Write('Load them? [y/N] ')
  $answer = [Console]::ReadLine()
  if ($answer -notmatch '^(y|yes)$') { [Console]::WriteLine('Nothing was loaded.'); exit 0 }
}

New-Item -ItemType Directory -Force -Path $speech | Out-Null
foreach ($one in $load) {
  if ($one -eq 'ears') { $name = 'Parakeet'; $key = 'tokens.txt' } else { $name = 'Light'; $key = 'voice.bin' }
  $inside = Get-Variable $one -ValueOnly
  $url = Get-Variable "${one}_url" -ValueOnly
  $sha = Get-Variable "${one}_sha" -ValueOnly
  $mb = Get-Variable "${one}_mb" -ValueOnly
  $dir = Join-Path $speech $inside
  $new = Join-Path $speech ('.new.' + [guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Path $new | Out-Null
  try {
    Push-Location -LiteralPath $new
    [Console]::WriteLine("Loading $name ...")
    $scheme = ([uri]$url).Scheme
    & $curl -fL --progress-bar --proto "=$scheme" --proto-redir "=$scheme" --max-filesize (($mb[0] + 50) * 1000000) --speed-limit 1000 --speed-time 120 -o archive $url
    if ($LASTEXITCODE -ne 0) { Die "The download of $name failed. It was not installed." }
    if ((Get-FileHash -LiteralPath (Join-Path $new 'archive') -Algorithm SHA256).Hash -ne $sha) { Die "The download of $name has the wrong SHA-256. It was not installed." }
    New-Item -ItemType Directory -Path files | Out-Null
    & $tar -xf archive -C files
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath (Join-Path (Join-Path (Join-Path $new 'files') $inside) $key) -PathType Leaf)) { Die "$name could not be unpacked. It was not installed." }
    try { [IO.Directory]::Move((Join-Path (Join-Path $new 'files') $inside), $dir) } catch { if (-not (Test-Path -LiteralPath $dir)) { Die "$name could not be put into $dir." } }
  } finally {
    Pop-Location
    Remove-Item -LiteralPath $new -Recurse -Force -ErrorAction SilentlyContinue
  }
}
[Console]::WriteLine('Done. Switch her voice on in her settings window, or: petrunner voice on')
