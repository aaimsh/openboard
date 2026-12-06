# Checks what package.ps1 made, as someone installing it would find it: the installer installs for
# this person without an administrator, with a Start menu entry, `ob` on their PATH, the icon and
# version in the app; the app opens a window and stays open; the uninstaller takes it all away
# again, PATH entry included; the zips hold the programs. Run on Windows after package.ps1:
#
#   powershell -ExecutionPolicy Bypass -File online\packaging\windows\check.ps1
#
# SHOTS names a folder for a screenshot of the open app.
$ErrorActionPreference = 'Stop'
$online = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$version = (Select-String -Path (Join-Path $online 'Cargo.toml') -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$out = Join-Path $online 'target\package'
$setup = Join-Path $out "OpenBoard-Online-$version-Windows-Setup.exe"
$dir = Join-Path $env:LOCALAPPDATA 'Programs\OpenBoard Online'
$exe = Join-Path $dir 'openboard-online.exe'
$ob = Join-Path $dir 'ob.exe'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'OpenBoard Online.lnk'
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{AF236E6D-8E51-49A3-89B1-FDAA47A606D3}_is1'
$work = Join-Path ([IO.Path]::GetTempPath()) "ob-check-$PID"
New-Item -ItemType Directory -Force $work | Out-Null

function Check([bool] $ok, [string] $what) { if (-not $ok) { throw "FAILED: $what" } }
function Say([string] $what) { Write-Host "== $what" }
function UserPath { @([Environment]::GetEnvironmentVariable('Path', 'User') -split ';' | Where-Object { $_ }) }

Say 'The installer installs for this person, no administrator'
Check (Test-Path $setup) "no $setup (run package.ps1 first)"
$log = Join-Path $work 'install.log'
$p = Start-Process -FilePath $setup -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$log`"" -Wait -PassThru
Check ($p.ExitCode -eq 0) "setup exited with $($p.ExitCode); see $log"
Check (Test-Path $exe) "no $exe"
Check (Test-Path $ob) "no $ob"
Check (Test-Path $link) 'no Start menu entry'
$entry = Get-ItemProperty $uninstallKey
Check ($entry.DisplayName -eq 'OpenBoard Online') 'no entry in Settings > Apps'
Check ($entry.DisplayVersion -eq $version) "Settings > Apps shows version $($entry.DisplayVersion)"

Say 'The app has its icon and version'
$info = (Get-Item $exe).VersionInfo
Check ($info.ProductVersion -eq $version) "the app's version is $($info.ProductVersion)"
Check ($info.FileDescription -eq 'OpenBoard Online') "the app's description is $($info.FileDescription)"
Add-Type -Namespace ObCheck -Name Shell -MemberDefinition @'
[DllImport("shell32.dll", CharSet = CharSet.Unicode)]
public static extern uint ExtractIconExW(string file, int index, System.IntPtr[] large, System.IntPtr[] small, uint count);
'@
Check ([ObCheck.Shell]::ExtractIconExW($exe, -1, $null, $null, 0) -ge 1) 'the app has no icon'

Say 'ob is on the PATH of a new terminal'
Check ((UserPath) -contains $dir) "$dir is not on the PATH"
$env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
Check ((Get-Command ob).Source -eq $ob) "ob on the PATH is $((Get-Command ob).Source)"
Check ((& ob --version) -eq "ob $version") 'ob --version'
Check ((& ob help | Out-String) -match 'OpenBoard Online') 'ob help'

Say 'The app opens a window and stays open'
$app = Start-Process -FilePath $exe -PassThru
$deadline = (Get-Date).AddSeconds(30)
while ((Get-Date) -lt $deadline -and -not $app.HasExited) {
    $app.Refresh()
    if ($app.MainWindowHandle -ne [IntPtr]::Zero) { break }
    Start-Sleep -Milliseconds 500
}
Check (-not $app.HasExited) "the app stopped (exit $($app.ExitCode))"
Check ($app.MainWindowHandle -ne [IntPtr]::Zero) 'the app opened no window'
Start-Sleep -Seconds 8
Check (-not $app.HasExited) "the app stopped (exit $($app.ExitCode))"
if ($env:SHOTS) {
    New-Item -ItemType Directory -Force $env:SHOTS | Out-Null
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $shot = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    [System.Drawing.Graphics]::FromImage($shot).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $shot.Save((Join-Path $env:SHOTS 'windows-app.png'))
}
Stop-Process -Id $app.Id -Force
$app.WaitForExit(10000) | Out-Null

Say 'The uninstaller takes it all away, PATH entry included'
Start-Process -FilePath (Join-Path $dir 'unins000.exe') -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait
# The uninstaller runs on from a copy of itself: wait for it to finish.
$deadline = (Get-Date).AddSeconds(60)
while ((Get-Date) -lt $deadline -and ((Test-Path $exe) -or (Test-Path $uninstallKey))) { Start-Sleep -Milliseconds 500 }
Check (-not (Test-Path $exe)) 'the app is still there'
Check (-not (Test-Path $ob)) 'ob is still there'
Check (-not (Test-Path $link)) 'the Start menu entry is still there'
Check (-not (Test-Path $uninstallKey)) 'still in Settings > Apps'
Check (-not ((UserPath) -contains $dir)) "$dir is still on the PATH"

Say 'The zips hold the programs'
$zip = Join-Path $work 'app'
Expand-Archive (Join-Path $out "OpenBoard-Online-$version-Windows.zip") $zip
$names = ((Get-ChildItem $zip).Name | Sort-Object) -join ','
Check ($names -eq 'ob.exe,openboard-online.exe') "the app zip holds $names"
Check ((& (Join-Path $zip 'ob.exe') --version) -eq "ob $version") 'ob from the app zip'
$alone = Join-Path $work 'ob'
Expand-Archive (Join-Path $out "ob-$version-windows.zip") $alone
Check ((& (Join-Path $alone 'ob.exe') --version) -eq "ob $version") 'ob alone'

Remove-Item -Recurse -Force $work
Write-Host "All good: $setup"
