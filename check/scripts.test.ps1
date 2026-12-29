$ErrorActionPreference = 'Stop'
$here = Split-Path $PSScriptRoot -Parent
$me = (Get-Process -Id $PID).Path
$windows = $env:OS -eq 'Windows_NT'
$python = if ($env:TEST_PYTHON) { $env:TEST_PYTHON } else { 'python' }
$t = Join-Path ([IO.Path]::GetTempPath()) ("pr scripts " + [char]0xEB + [char]0xDC + " $PID")
$local = Join-Path $t 'local'
$www = Join-Path $t 'www'
New-Item -ItemType Directory -Force -Path $local, $www | Out-Null
$base = Join-Path $local 'petrunner'
$into = Join-Path $base '0.2.0'
$speech = Join-Path (Join-Path $local 'netrunner') 'speech'
$ears = 'sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8'
$light = 'sherpa-onnx-supertonic-3-tts-int8-2026-05-11'

$pack = Join-Path $t 'pack.py'
@'
import io, os, sys, tarfile, zipfile
www, ears, light = sys.argv[1:]
with zipfile.ZipFile(os.path.join(www, "she.zip"), "w") as z:
    z.writestr("petrunner.exe", "she")
    z.writestr("pictures", os.urandom(200000))
for name, inside, key in (("ears", ears, "tokens.txt"), ("light", light, "voice.bin")):
    with tarfile.open(os.path.join(www, name), "w:bz2") as a:
        data = os.urandom(100000)
        info = tarfile.TarInfo(inside + "/" + key)
        info.size = len(data)
        a.addfile(info, io.BytesIO(data))
'@ | Set-Content -LiteralPath $pack -Encoding ASCII
$serve = Join-Path $t 'serve.py'
@'
import http.server, sys, pathlib, time
www = pathlib.Path(sys.argv[1])
winner = pathlib.Path(sys.argv[2])
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass
    def do_GET(self):
        with open(sys.argv[3], "a") as asked:
            print(self.path, file=asked)
        _, how, name = self.path.split("/")
        if how == "race":
            winner.mkdir(parents=True)
            (winner / "petrunner.exe").write_text("winner")
        if how == "missing":
            return self.send_error(404)
        body = (www / name).read_bytes()
        self.send_response(200)
        if how != "short":
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body if how in ("whole", "race") else body[: len(body) // 2])
        if how == "stall":
            self.wfile.flush()
            time.sleep(60)
s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
s.daemon_threads = True
print(s.server_address[1], flush=True)
s.serve_forever()
'@ | Set-Content -LiteralPath $serve -Encoding ASCII
& $python -I $pack $www $ears $light
if ($LASTEXITCODE -ne 0) { throw 'no test archives' }
$portFile = Join-Path $t 'port'
$asked = Join-Path $t 'asked'
$server = Start-Process $python -ArgumentList '-I', "`"$serve`"", "`"$www`"", "`"$into`"", "`"$asked`"" -RedirectStandardOutput $portFile -PassThru

function Fail($what) { throw "FAIL: $what" }
function Sum($name) { (Get-FileHash -LiteralPath (Join-Path $www $name) -Algorithm SHA256).Hash.ToLower() }
function Made($source, $set) {
  if ($env:TEST_CURL -and -not $set.ContainsKey('curl')) { $set.curl = "'$($env:TEST_CURL)'" }
  if ($env:TEST_TAR) { $set.tar = "'$($env:TEST_TAR)'" }
  $lines = foreach ($line in Get-Content -LiteralPath (Join-Path $here $source)) {
    foreach ($k in $set.Keys) { if ($line -cmatch "^\`$$k = ") { $line = "`$$k = $($set[$k])" } }
    $line
  }
  $lines | Set-Content -LiteralPath (Join-Path $t 'made.ps1') -Encoding ASCII
}
function Run([string[]]$words, $typed = '') {
  $before = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  $out = $typed | & $me -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $t 'made.ps1') @words 2>&1 | Out-String
  $ErrorActionPreference = $before
  @{ code = $LASTEXITCODE; out = $out }
}
function Files { @(Get-ChildItem -LiteralPath $local -Recurse -Force | Where-Object { -not $_.PSIsContainer }) }
function Leftovers { @(Get-ChildItem -LiteralPath $local -Recurse -Force -Filter '.new.*') }
function Reset { if (Test-Path -LiteralPath $local) { Remove-Item -LiteralPath $local -Recurse -Force }; New-Item -ItemType Directory -Path $local | Out-Null; Set-Content -LiteralPath $asked -Value $null }
function Asked { @(Get-Content -LiteralPath $asked -ErrorAction SilentlyContinue | Where-Object { $_ -match '^/' }) }

$saved = $env:LOCALAPPDATA
try {
  for ($i = 0; $i -lt 100 -and -not (Get-Content -LiteralPath $portFile -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
  $url = "http://127.0.0.1:$(Get-Content -LiteralPath $portFile)"
  $env:LOCALAPPDATA = $local
  $zeros = '0' * 64

  function Get-Made($how, $sum) { Made 'plugins/claude/get.ps1' @{ url = "'$url/$how/she.zip'"; sha256 = "'$sum'" } }
  function Refused($how, $sum, $what, $said) {
    Reset
    Get-Made $how $sum
    $r = Run 'install'
    if ($r.code -eq 0) { Fail "${what}: installed" }
    if (-not $r.out.Contains($said)) { Fail "${what}: said $($r.out)" }
    if ((Files) -or (Leftovers) -or (Test-Path -LiteralPath $into)) { Fail "${what}: left something behind" }
  }
  Refused whole '' 'empty sum' 'No download is published'
  $r = Run 'info'
  if ($r.code -ne 3) { Fail "empty sum: offered: $($r.out)" }
  if (Asked) { Fail 'empty sum: asked the server' }
  Refused whole $zeros 'wrong sum' 'wrong SHA-256'
  Refused cut (Sum she.zip) 'cut download' 'download failed'
  Refused short (Sum she.zip) 'cut download without a length' 'wrong SHA-256'
  Refused missing (Sum she.zip) 'no such file' 'download failed'

  Reset
  Get-Made whole (Sum she.zip)
  $r = Run 'find'
  if ($r.code -ne 1) { Fail "nothing there, and found: $($r.out)" }
  $r = Run 'info'
  if ($r.code -ne 0 -or -not $r.out.Contains("$url/whole")) { Fail "info does not name the address: $($r.out)" }
  if (Test-Path -LiteralPath $into) { Fail 'info installed' }
  $r = Run 'install'
  if ($r.code -ne 0 -or (Get-Content -LiteralPath (Join-Path $into 'petrunner.exe')) -ne 'she') { Fail "right sum: not installed: $($r.out)" }
  if (@(Get-ChildItem -LiteralPath $base -Force).Count -ne 1) { Fail 'right sum: left something beside it' }
  $r = Run 'find'
  if ($r.code -ne 0 -or -not $r.out.Trim().EndsWith('petrunner.exe') -or -not $r.out.Contains([string][char]0xEB)) { Fail "right sum: not found: $($r.out)" }
  Set-Content -LiteralPath $asked -Value $null
  $r = Run 'install'
  if ($r.code -ne 0 -or (Asked)) { Fail 'already there: complains or downloads' }

  Reset
  Get-Made race (Sum she.zip)
  $r = Run 'install'
  if ($r.code -ne 0 -or @(Get-ChildItem -LiteralPath $base -Force).Count -ne 1) { Fail "another install got there first: $($r.out)" }

  Reset
  $old = New-Item -ItemType Directory -Force -Path (Join-Path $base '.new.old')
  New-Item -ItemType Directory -Force -Path (Join-Path $base '.new.young') | Out-Null
  $old.LastWriteTime = (Get-Date).AddHours(-2)
  Get-Made whole (Sum she.zip)
  $r = Run 'install'
  if ($r.code -ne 0) { Fail "beside a leftover: $($r.out)" }
  if ((Test-Path -LiteralPath $old) -or -not (Test-Path -LiteralPath (Join-Path $base '.new.young'))) { Fail 'the old leftover stays, or an install under way was removed' }

  Reset
  New-Item -ItemType Directory -Force -Path (Join-Path $base 'local') | Out-Null
  Set-Content -LiteralPath (Join-Path (Join-Path $base 'local') 'petrunner.exe') -Value mine
  Get-Made whole (Sum she.zip)
  $r = Run 'install'
  if ($r.code -ne 0 -or (Asked) -or (Test-Path -LiteralPath $into)) { Fail 'own build: downloaded all the same' }

  $stand = Join-Path $t 'curl.ps1'
  Set-Content -LiteralPath $stand -Value "`"`$args`" | Set-Content -LiteralPath '$(Join-Path $t curled)'; exit 1" -Encoding Unicode
  Reset
  Made 'plugins/claude/get.ps1' @{ sha256 = "'$zeros'"; curl = "'$($stand)'" }
  $r = Run 'install'
  $curled = Get-Content -LiteralPath (Join-Path $t 'curled')
  if ($r.code -eq 0 -or $curled -notmatch '--proto =https --proto-redir =https --max-filesize .* https://github\.com/') { Fail "curl may leave https or fill the disk: $curled" }
  'get.ps1: ok'

  function Voices-Made($how, $earsSum, $more = @{}) {
    $set = @{ ears_url = "'$url/$how/ears'"; ears_sha = "'$earsSum'"; light_url = "'$url/whole/light'"; light_sha = "'$(Sum light)'" }
    foreach ($k in $more.Keys) { $set[$k] = $more[$k] }
    Made 'get-voices.ps1' $set
  }
  function Voices-Refused($said, [string[]]$words) {
    $r = Run $words
    if ($r.code -eq 0) { Fail "${said}: said it worked: $($r.out)" }
    if (-not $r.out.Contains($said)) { Fail "${said}: said $($r.out)" }
    if ((Files) -or (Leftovers)) { Fail "${said}: left something" }
  }
  Reset
  Voices-Made whole (Sum ears)
  Voices-Refused 'Nothing was loaded' @('voice4')
  $r = Run @('voice4') 'y'
  foreach ($said in 'Voice 4 is on Linux only so far.', 'Parakeet', 'CC BY 4.0', 'OpenRAIL-M', 'rules of use', 'Not asked without a terminal') {
    if (-not $r.out.Contains($said)) { Fail "what it loads is not said, or a pipe was taken for a yes: $($r.out)" }
  }
  if ($r.code -eq 0 -or (Asked)) { Fail 'asked the server without a yes' }
  Reset
  Voices-Made whole $zeros
  Voices-Refused 'wrong SHA-256' @('--yes')
  Reset
  Voices-Made cut (Sum ears)
  Voices-Refused 'download of Parakeet failed' @('--yes')
  Reset
  Voices-Made whole (Sum ears) @{ ears_mb = '@(1, 900000000000)' }
  Voices-Refused 'Not enough disk space' @('--yes')
  if (Asked) { Fail 'too little disk space: asked the server' }

  Reset
  Voices-Made stall (Sum ears)
  if ($windows) {
    $ctrl = Join-Path $t 'ctrlc.ps1'
    @'
$k = Add-Type -PassThru -Name K -Namespace W -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool FreeConsole(); [DllImport("kernel32.dll")] public static extern bool AttachConsole(uint p); [DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(System.IntPtr h, bool add); [DllImport("kernel32.dll")] public static extern bool GenerateConsoleCtrlEvent(uint e, uint g);'
[void]$k::FreeConsole()
if (-not $k::AttachConsole([uint32]$args[0])) { exit 2 }
[void]$k::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
if (-not $k::GenerateConsoleCtrlEvent(0, 0)) { exit 2 }
Start-Sleep -Milliseconds 500
'@ | Set-Content -LiteralPath $ctrl -Encoding ASCII
    $p = Start-Process $me -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $t made.ps1)`"", '--yes' -PassThru
    for ($i = 0; $i -lt 100 -and -not (Test-Path (Join-Path $speech '.new.*\archive')); $i++) { Start-Sleep -Milliseconds 100 }
    if ($i -eq 100) { Fail 'interrupted: no download seen' }
    $c = Start-Process $me -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$ctrl`"", $p.Id -PassThru -Wait
    if ($c.ExitCode -eq 2) { 'NOT TRIED: an interrupted download (no Ctrl+C could be sent here)'; $p.Kill() }
    else {
      if (-not $p.WaitForExit(20000)) { $p.Kill(); Fail 'interrupted: did not end' }
      if ((Files) -or (Leftovers)) { Fail "interrupted: left something: $(Files) $(Leftovers)" }
    }
    $p.WaitForExit()
  } else { 'NOT TRIED: an interrupted download (needs a Windows console)' }

  Reset
  New-Item -ItemType Directory -Force -Path (Join-Path $speech $ears), (Join-Path $speech $light) | Out-Null
  Set-Content -LiteralPath (Join-Path (Join-Path $speech $ears) 'mine') -Value mine
  Voices-Made whole (Sum ears)
  $r = Run @('--yes')
  if ($r.code -ne 0 -or -not $r.out.Contains('Nothing to load') -or @(Files).Count -ne 1 -or (Asked)) { Fail "existing folders were changed or asked for: $($r.out)" }

  Reset
  Voices-Made whole (Sum ears)
  $r = Run @('--yes')
  if ($r.code -ne 0 -or -not (Test-Path -LiteralPath (Join-Path (Join-Path $speech $ears) 'tokens.txt')) -or -not (Test-Path -LiteralPath (Join-Path (Join-Path $speech $light) 'voice.bin')) -or (Leftovers)) { Fail "right sum: $($r.out)" }

  Reset
  Made 'get-voices.ps1' @{ curl = "'$stand'" }
  $r = Run @('--yes')
  $curled = Get-Content -LiteralPath (Join-Path $t 'curled')
  if ($r.code -eq 0 -or $curled -notmatch '--proto =https --proto-redir =https --max-filesize .* https://github\.com/') { Fail "curl may leave https: $curled" }
  'get-voices.ps1: ok'
} finally {
  $env:LOCALAPPDATA = $saved
  Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
  $server.WaitForExit()
  Remove-Item -LiteralPath $t -Recurse -Force -ErrorAction SilentlyContinue
}
