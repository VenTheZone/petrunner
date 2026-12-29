$ErrorActionPreference = 'Stop'
$zip = (Resolve-Path $args[0]).Path
$t = Join-Path $env:RUNNER_TEMP 'install'
if (Test-Path -LiteralPath $t) { Remove-Item -LiteralPath $t -Recurse -Force }
$env:LOCALAPPDATA = (New-Item -ItemType Directory -Force -Path (Join-Path $t 'local')).FullName
$server = Start-Process python -ArgumentList '-I', '-u', '-m', 'http.server', '8765', '--bind', '127.0.0.1', '--directory', "`"$(Split-Path $zip)`"" -PassThru
try {
  $sum = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower()
  $made = Join-Path $t 'get.ps1'
  (Get-Content -LiteralPath (Join-Path $PSScriptRoot '..\plugins\claude\get.ps1')) -replace '^\$url = .*', "`$url = 'http://127.0.0.1:8765/$(Split-Path $zip -Leaf)'" -replace '^\$sha256 = .*', "`$sha256 = '$sum'" |
    Set-Content -LiteralPath $made -Encoding ASCII
  Start-Sleep 2
  & powershell -NoProfile -ExecutionPolicy Bypass -File $made install
  if ($LASTEXITCODE -ne 0) { throw 'FAIL: install' }
  $her = & powershell -NoProfile -ExecutionPolicy Bypass -File $made find
  if ($LASTEXITCODE -ne 0) { throw 'FAIL: find' }
  $about = & $her about | Out-String
  if ($LASTEXITCODE -ne 0 -or -not $about.Trim()) { throw 'FAIL: the installed one does not start' }
  "installed and started: $her"
} finally {
  Stop-Process -Id $server.Id -Force
}
