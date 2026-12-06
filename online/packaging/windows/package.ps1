# Builds OpenBoard Online for Windows (x64): an installer for one person (no administrator; Start
# menu entry, `ob` on the person's PATH, uninstall from Settings > Apps), a zip with the same two
# programs, and `ob` alone. Run on Windows with rustup, the Visual Studio C++ build tools and
# Inno Setup 6 (winget install JRSoftware.InnoSetup), from anywhere:
#
#   powershell -ExecutionPolicy Bypass -File online\packaging\windows\package.ps1
#
# It writes online\target\package\:
#   OpenBoard-Online-<version>-Windows-Setup.exe
#   OpenBoard-Online-<version>-Windows.zip
#   ob-<version>-windows.zip
$ErrorActionPreference = 'Stop'
$online = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $online

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw 'No version in Cargo.toml.' }
$fileVersion = $version -replace '[-+].*$', ''

Write-Host "== Building $version"
cargo build --locked --release -p ob-app --bin openboard-online -p ob-cli --bin ob
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }

$out = Join-Path $online 'target\package'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
$dist = Join-Path $out 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$built = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $online 'target' }
Copy-Item (Join-Path $built 'release\openboard-online.exe'), (Join-Path $built 'release\ob.exe') $dist

Write-Host '== Installer'
$iscc = (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source
foreach ($place in @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe")) {
    if (-not $iscc -and (Test-Path $place)) { $iscc = $place }
}
if (-not $iscc) { throw 'Inno Setup 6 is needed: winget install JRSoftware.InnoSetup' }
& $iscc /Q "/DAppVersion=$version" "/DFileVersion=$fileVersion" "/DDist=$dist" "/DOutputDir=$out" 'packaging\windows\openboard-online.iss'
if ($LASTEXITCODE -ne 0) { throw 'The installer did not build.' }

Write-Host '== Zips'
Compress-Archive -Path (Join-Path $dist 'openboard-online.exe'), (Join-Path $dist 'ob.exe') -DestinationPath (Join-Path $out "OpenBoard-Online-$version-Windows.zip")
Compress-Archive -Path (Join-Path $dist 'ob.exe') -DestinationPath (Join-Path $out "ob-$version-windows.zip")
Remove-Item -Recurse -Force $dist

Write-Host 'Done:'
Get-ChildItem $out | ForEach-Object { Write-Host ('  {0,8:N1} MB  {1}' -f ($_.Length / 1MB), $_.Name) }
