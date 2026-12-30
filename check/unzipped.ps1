$ErrorActionPreference = 'Stop'
$zip = (Resolve-Path $args[0]).Path
$pictures = (New-Item -ItemType Directory -Force -Path $args[1]).FullName
$here = $PSScriptRoot
$t = Join-Path $env:RUNNER_TEMP ("unzipped " + [char]0xEB)
if (Test-Path -LiteralPath $t) { Remove-Item -LiteralPath $t -Recurse -Force }
$app = Join-Path $t 'app'
Expand-Archive -LiteralPath $zip -DestinationPath $app
$env:LOCALAPPDATA = (New-Item -ItemType Directory -Force -Path (Join-Path $t 'local')).FullName
$env:APPDATA = (New-Item -ItemType Directory -Force -Path (Join-Path $t 'roaming')).FullName
$her = Join-Path $app 'petrunner.exe'
function Fail($what) { throw "FAIL: $what" }

Add-Type -Name K -Namespace W -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string c, string t); [DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr h);'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Picture($name) {
  $screen = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $bitmap = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
  $g = [System.Drawing.Graphics]::FromImage($bitmap)
  $g.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
  $bitmap.Save((Join-Path $pictures "$name.png"))
  $g.Dispose(); $bitmap.Dispose()
}
function Wait-For($what, [scriptblock]$look) {
  for ($i = 0; $i -lt 200; $i++) { if (& $look) { return }; Start-Sleep -Milliseconds 200 }
  Picture 'failed'
  Fail "waited for $what"
}
function Window($class, $title) { $h = [W.K]::FindWindow($class, $title); $h -ne [IntPtr]::Zero -and [W.K]::IsWindowVisible($h) }
$clicker = Join-Path $t 'click.ps1'
@'
$k = Add-Type -PassThru -Name C -Namespace W -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool FreeConsole();'
[void]$k::FreeConsole()
Start-Process -FilePath $args[0]
'@ | Set-Content -LiteralPath $clicker -Encoding Unicode
function Click($exe) { (Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$clicker`"", "`"$exe`"" -PassThru).WaitForExit() }
function Setting { Get-Process petrunner-window -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } }
function Say { $out = & $her @args | Out-String; if ($LASTEXITCODE -ne 0) { Fail "petrunner ${args}: $out" }; $out }

try {
  $about = Say about
  if (-not $about.Trim()) { Fail 'about says nothing' }
  'about: ok'

  & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $app 'get-voices.ps1') --yes
  if ($LASTEXITCODE -ne 0) { Fail 'get-voices.ps1' }
  & python -I (Join-Path $here 'voice.py') (Join-Path $app 'nr-voice.exe') (Join-Path $env:LOCALAPPDATA 'netrunner\speech') (Join-Path $t 'light.f32')
  if ($LASTEXITCODE -ne 0) { Fail 'nr-voice with the real models' }
  'voices: ok'

  Click $her
  Wait-For 'her window after a double click' { Window 'Petrunner' 'Petrunner' }
  Start-Sleep 3
  Picture 'her'
  'double click: she is there'
  Wait-For 'Setup on the first start' { Setting }
  Start-Sleep 5
  Picture 'setup'
  $mark = Join-Path $env:APPDATA 'petrunner\setup'
  if (-not (Test-Path -LiteralPath $mark)) { Fail 'the first start is not remembered' }
  Get-Process petrunner-window | Stop-Process -Force
  Wait-For 'Setup to close' { -not (Get-Process petrunner-window -ErrorAction SilentlyContinue) }
  Say quit | Out-Null
  Wait-For 'her to go' { -not (Get-Process petrunner -ErrorAction SilentlyContinue) }
  Click $her
  Wait-For 'her window on the second start' { Window 'Petrunner' 'Petrunner' }
  Start-Sleep 5
  if (Get-Process petrunner-window -ErrorAction SilentlyContinue) { Fail 'Setup came back on the second start' }
  'Setup: once, on the first start'
  Say voice on | Out-Null
  $first = '' | & $her link pi | Out-String
  if (-not $first.Contains('"want"')) { Fail "link: $first" }
  'link: ok'
  Say settings | Out-Null
  Wait-For 'the settings window' { Setting }
  Start-Sleep 5
  Picture 'settings'
  'settings window: ok'
  Get-Process petrunner-window -ErrorAction SilentlyContinue | Stop-Process -Force
  Say quit | Out-Null
  Wait-For 'her to go' { -not (Get-Process petrunner -ErrorAction SilentlyContinue) }

  $bad = Join-Path $t 'bad'
  Set-Content -LiteralPath $bad -Value x
  $good = $env:LOCALAPPDATA
  $env:LOCALAPPDATA = $bad
  Click $her
  $env:LOCALAPPDATA = $good
  Wait-For 'the message box' { Window '#32770' 'Petrunner' }
  Picture 'message-box'
  'message box: ok'
} finally {
  Get-Process petrunner, petrunner-window, nr-voice -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($t) } | Stop-Process -Force
}
'NOT TRIED: a real graphics card, a loudspeaker, a microphone, several monitors, SmartScreen, Windows 11 itself, a person using it'
