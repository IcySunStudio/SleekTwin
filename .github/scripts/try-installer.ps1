# Installs the app as a user would, opens it, installs it again while it is open, then removes it.
# Fails if any of it goes wrong.
param([string]$Installer)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$folder = Join-Path $env:LOCALAPPDATA 'Programs\SleekTwin'
$app = Join-Path $folder 'sleektwin.exe'
$menu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\SleekTwin.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'SleekTwin.lnk'
$settings = Join-Path $env:APPDATA 'SleekTwin'
$cache = Join-Path $env:LOCALAPPDATA 'SleekTwin'
$list = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
$silent = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$env:RUNNER_TEMP\installer.log"

function Test-All([string]$What, [bool]$Is) { if (-not $Is) { throw "Wrong: $What" } else { "Right: $What" } }
function Get-Entry { Get-ItemProperty $list | Where-Object DisplayName -like 'SleekTwin*' }
function Save-Screen([string]$Picture) {
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $image.Save((Join-Path $PWD $Picture))
}
function Install {
    $setup = Start-Process $Installer $silent -PassThru
    if (-not $setup.WaitForExit(120000)) { throw 'The installer is still running after two minutes.' }
    if ($setup.ExitCode -ne 0) { Get-Content "$env:RUNNER_TEMP\installer.log"; throw "The installer ended with $($setup.ExitCode)." }
}
function Wait-For([scriptblock]$Done, [string]$What) {
    for ($i = 0; $i -lt 60 -and -not (& $Done); $i++) { Start-Sleep -Milliseconds 500 }
    Test-All $What (& $Done)
}
# Gives the focus to a window of the installer, then presses a key.
function Send-Key([string]$Title, [string]$Key) {
    $shell = New-Object -ComObject WScript.Shell
    for ($i = 0; $i -lt 40 -and -not $shell.AppActivate($Title); $i++) { Start-Sleep -Milliseconds 500 }
    Start-Sleep -Seconds 1
    [System.Windows.Forms.SendKeys]::SendWait($Key)
    Start-Sleep -Seconds 2
}

# What the user sees first. In French, for the accents.
$null = New-Item -ItemType Directory -Force pictures
$setup = Start-Process $Installer '/LANG=fr' -PassThru
Start-Sleep -Seconds 8
Save-Screen 'pictures\installer.png'
Get-Process | Where-Object { $_.Path -like "$env:TEMP\*" -or $_.Id -eq $setup.Id } | Where-Object Name -like '*setup*' | Stop-Process -Force
Test-All 'nothing is installed before the user agrees' (-not (Test-Path $folder))

Install
Test-All 'the app is there' (Test-Path $app)
Test-All 'it is in the Start menu' (Test-Path $menu)
Test-All 'nothing is on the desktop' (-not (Test-Path $desktop))
Test-All 'the settings of Windows show its version' ((Get-Entry).DisplayVersion -eq (Get-Item $app).VersionInfo.ProductVersion)

& "$PSScriptRoot\open-app.ps1" $app pictures\window.png
Test-All 'it has asked GitHub about new versions' (Test-Path "$cache\last-version.json")
Get-Content "$cache\last-version.json"

# A newer version, while the app is open.
$before = Get-Content "$settings\settings.json" -Raw
$process = Start-Process $app -PassThru
Wait-For { $process.Refresh(); $process.MainWindowTitle -eq 'SleekTwin' } 'it opens again'
Install
Wait-For { $process.HasExited } 'the installer has closed the app'
Test-All 'the settings are the same' ((Get-Content "$settings\settings.json" -Raw) -eq $before)
Test-All 'it is there only once' (@(Get-Entry).Count -eq 1)

# Removed without a question: the settings stay.
$remove = Join-Path $folder 'unins000.exe'
Get-Process sleektwin -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Process $remove '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait
Wait-For { -not (Test-Path $folder) } 'its folder is gone'
Test-All 'it has left the Start menu' (-not (Test-Path $menu))
Test-All 'it has left the settings of Windows' ($null -eq (Get-Entry))
Test-All 'its settings are still there' ((Test-Path "$settings\settings.json") -and (Test-Path $cache))

# Removed by a user, who also wants to forget the settings.
Install
$process = Start-Process $remove -PassThru
Send-Key 'SleekTwin Uninstall' 'y'
Save-Screen 'pictures\uninstall.png'
Send-Key 'SleekTwin Uninstall' 'y'
Send-Key 'SleekTwin Uninstall' '{ENTER}'
Wait-For { -not (Test-Path $folder) } 'its folder is gone again'
Wait-For { -not (Test-Path $settings) -and -not (Test-Path $cache) } 'its settings and its cache are gone'
Write-Output '::notice title=Installer::Installed, opened, installed again over itself, and removed on Windows.'
