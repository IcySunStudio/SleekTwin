# Makes the two files that a Windows user can download: the installer, and the app alone in a .zip.
# It needs `cargo build --release --locked` before, and Inno Setup 6.
#
#   packaging/windows/build.ps1 packages
param([string]$Output)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$null = New-Item -ItemType Directory -Force $Output
$output = (Resolve-Path $Output).Path
Set-Location (Join-Path $PSScriptRoot '../..')

$version = ((cargo metadata --no-deps --format-version=1 | ConvertFrom-Json).packages | Where-Object name -eq 'sleektwin').version
# Nothing is built again. This only says where the build has written the licenses and the icon.
$messages = cargo build --release --locked --quiet --message-format=json | ConvertFrom-Json
$made = ($messages | Where-Object { $_.reason -eq 'build-script-executed' -and $_.package_id -like '*#sleektwin@*' }).out_dir

$compiler = (Get-Command iscc -ErrorAction SilentlyContinue).Source ?? "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
& $compiler /Qp "/DVersion=$version" "/DIcon=$made\sleektwin.ico" "/O$output" packaging\windows\sleektwin.iss

Compress-Archive -Force -DestinationPath "$output\SleekTwin-$version-windows.zip" -Path @(
    'target\release\sleektwin.exe'
    'target\release\sleektwin-cli.exe'
    "$made\licenses.txt"
)
Get-ChildItem $output
