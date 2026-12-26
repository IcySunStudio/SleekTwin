# Temporary: drags a folder from another window, opens the folder dialog, clicks in the title bar.
param([string]$App)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name User32 -Namespace Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, IntPtr extra);
'@
function Shot($name) {
    $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $i = [System.Drawing.Bitmap]::new($s.Width, $s.Height)
    [System.Drawing.Graphics]::FromImage($i).CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
    $i.Save((Join-Path $PWD "try-$name.png"))
}
function Move-To($x, $y) { $null = [Win.User32]::SetCursorPos($x, $y); [Win.User32]::mouse_event(1, 1, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60 }
function Click($x, $y) { Move-To $x $y; [Win.User32]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80; [Win.User32]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 700 }

@'
param([string]$Folder)
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = 'None'; $form.StartPosition = 'Manual'; $form.TopMost = $true
$form.Location = '860,560'; $form.Size = '120,80'; $form.BackColor = 'Gold'; $form.ShowInTaskbar = $false
$form.Add_MouseDown({
    $list = New-Object System.Collections.Specialized.StringCollection
    $null = $list.Add($Folder)
    $data = New-Object System.Windows.Forms.DataObject
    $data.SetFileDropList($list)
    $null = $form.DoDragDrop($data, 'Copy')
})
[System.Windows.Forms.Application]::Run($form)
'@ | Set-Content source.ps1

$process = Start-Process $App -PassThru
Start-Sleep -Seconds 6; $process.Refresh()
$null = [Win.User32]::ShowWindow($process.MainWindowHandle, 3)
Start-Sleep -Seconds 2
$null = (New-Object -ComObject WScript.Shell).AppActivate($process.Id)
[System.Windows.Forms.SendKeys]::SendWait('{F5}'); Start-Sleep -Seconds 3
$sample = Join-Path $env:RUNNER_TEMP 'Sample files'

function Drag($folder, $x, $y, $name) {
    $source = Start-Process powershell -ArgumentList "-STA -NoProfile -ExecutionPolicy Bypass -File source.ps1 -Folder `"$folder`"" -PassThru -WindowStyle Hidden
    Start-Sleep -Seconds 5
    Move-To 920 600; [Win.User32]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 300
    for ($i = 1; $i -le 20; $i++) { Move-To (920 + ($x - 920) * $i / 20) (600 + ($y - 600) * $i / 20) }
    Move-To ($x + 2) $y; Start-Sleep -Milliseconds 700
    Shot "$name-over"
    [Win.User32]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Seconds 1
    Shot "$name-dropped"
    if (-not $source.HasExited) { $source.Kill() }
}
Drag "$sample\Phone 2026-12\Camera" 120 140 '1-subfolder'
Click 200 22; Shot '2-start-over'
[System.Windows.Forms.SendKeys]::SendWait('^z'); Start-Sleep -Seconds 1; Shot '3-undo'
Click 206 66; Start-Sleep -Seconds 3; Shot '4-dialog'
[System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Seconds 1
Click 880 22; Shot '5-dark'
if ($process.HasExited) { throw 'It stopped.' }
$null = $process.CloseMainWindow()
if (-not $process.WaitForExit(10000)) { throw 'Still running.' }
