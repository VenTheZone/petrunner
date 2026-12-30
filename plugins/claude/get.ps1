$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
try { [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false } catch {}

$version = '0.3.0'
$url = "https://github.com/VenTheZone/petrunner/releases/download/v$version/petrunner-$version-x86_64-windows.zip"
$sha256 = '80bfd87f011e9d0d7404dca3c6d9c4cd84ac3f74d0c58dc1e003d7339f961b00'
$size = 'about 37 MB'
$licences = 'Code MIT. Pictures CC BY-NC-SA 4.0, non-commercial. Fan-made, not from DeepSeek.'
$curl = "$env:SystemRoot\System32\curl.exe"
$tar = "$env:SystemRoot\System32\tar.exe"

function Die($why) { [Console]::Error.WriteLine($why); exit 1 }
if (-not $env:LOCALAPPDATA -or -not [IO.Path]::IsPathRooted($env:LOCALAPPDATA)) { Die 'LOCALAPPDATA names no folder. Nothing was installed.' }
$base = Join-Path $env:LOCALAPPDATA 'petrunner'
$into = Join-Path $base $version
function Find-Her {
  foreach ($at in 'local', $version) {
    $program = Join-Path (Join-Path $base $at) 'petrunner.exe'
    if (Test-Path -LiteralPath $program -PathType Leaf) { return $program }
  }
}

switch -CaseSensitive ("$args") {
  'find' {
    $program = Find-Her
    if (-not $program) { exit 1 }
    [Console]::WriteLine($program)
  }
  'info' {
    if (-not $sha256) { [Console]::WriteLine("No download is published yet. Build Petrunner yourself and copy the programs into $(Join-Path $base 'local') (see the plugin's README)."); exit 3 }
    [Console]::WriteLine("Petrunner $version for Windows 11 (x86-64), $size, from $url into $into. $licences")
  }
  'install' {
    if (-not $sha256) { Die 'No download is published yet.' }
    if (Find-Her) { exit 0 }
    New-Item -ItemType Directory -Force -Path $base | Out-Null
    Get-ChildItem -LiteralPath $base -Directory -Force -Filter '.new.*' | Where-Object { $_.LastWriteTime -lt (Get-Date).AddMinutes(-60) } | Remove-Item -Recurse -Force
    $new = Join-Path $base ('.new.' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $new | Out-Null
    try {
      Push-Location -LiteralPath $new
      $scheme = ([uri]$url).Scheme
      & $curl -fsL --proto "=$scheme" --proto-redir "=$scheme" --max-filesize 100000000 --max-time 540 -o archive $url
      if ($LASTEXITCODE -ne 0) { Die 'The download failed. Nothing was installed.' }
      if ((Get-FileHash -LiteralPath (Join-Path $new 'archive') -Algorithm SHA256).Hash -ne $sha256) { Die 'The download has the wrong SHA-256. Nothing was installed.' }
      New-Item -ItemType Directory -Path program | Out-Null
      & $tar -xf archive -C program
      $program = Join-Path $new 'program'
      if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath (Join-Path $program 'petrunner.exe') -PathType Leaf)) { Die 'The archive holds no program. Nothing was installed.' }
      try { [IO.Directory]::Move($program, $into) } catch { if (-not (Find-Her)) { Die "$into is in the way. Remove it and try again." } }
    } finally {
      Pop-Location
      Remove-Item -LiteralPath $new -Recurse -Force -ErrorAction SilentlyContinue
    }
  }
  default { Die 'usage: get.ps1 find|info|install' }
}
