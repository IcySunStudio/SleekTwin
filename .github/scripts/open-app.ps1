# Opens the app with two sample folders, scans them, takes a picture of the screen and closes the window.
# Fails if any of it goes wrong.
param([string]$App, [string]$Picture)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name User32 -Namespace Win -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);'

# A phone where one photo exists nowhere else, and one was renamed.
$sample = Join-Path $env:RUNNER_TEMP 'Sample files'
$files = @{
    'Phone 2026-12\Camera\IMG_0412.jpg'     = 'only on the phone'
    'Phone 2026-12\Camera\IMG_0413.jpg'     = 'sunset at the beach'
    'Phone 2026-12\Ski trip\IMG_0301.jpg'   = 'ski, first photo'
    'Phone 2026-12\Ski trip\IMG_0302.jpg'   = 'ski, the second photo'
    'Phone 2026-12\Ski trip\Thumbs.db'      = 'made by Windows'
    "Photos\$([char]0xC9)t$([char]0xE9) 2026\sunset.jpg" = 'sunset at the beach'
    'Photos\Ski 2026\IMG_0301.jpg'          = 'ski, first photo'
    'Photos\Ski 2026\IMG_0302.jpg'          = 'ski, the second photo'
}
foreach ($file in $files.GetEnumerator()) {
    $path = Join-Path $sample $file.Key
    $null = New-Item -ItemType Directory -Force (Split-Path $path)
    [System.IO.File]::WriteAllText($path, $file.Value)
}
# The app opens with the last folders used.
$folder = { param($name) $path = Join-Path $sample $name; @{ shown = $path; real = $path } }
$settings = @{ dark = $false; cleanup = @(& $folder 'Phone 2026-12'); reference = @(& $folder 'Photos') }
$null = New-Item -ItemType Directory -Force (Join-Path $env:APPDATA 'SleekTwin')
[System.IO.File]::WriteAllText((Join-Path $env:APPDATA 'SleekTwin\settings.json'), (ConvertTo-Json $settings -Depth 5))

$process = Start-Process $App -PassThru
$null = $process.Handle # Without this, the exit code is lost.
for ($i = 0; $i -lt 60 -and -not $process.HasExited -and $process.MainWindowTitle -ne 'SleekTwin'; $i++) {
    Start-Sleep -Milliseconds 500
    $process.Refresh()
}
if ($process.HasExited) { throw "The app stopped by itself, with exit code $($process.ExitCode)." }
if ($process.MainWindowTitle -ne 'SleekTwin') { throw 'No window after 30 seconds.' }
$null = [Win.User32]::ShowWindow($process.MainWindowHandle, 3) # 3 is maximized: the screen here is small.
Start-Sleep -Seconds 3
$null = (New-Object -ComObject WScript.Shell).AppActivate($process.Id)
[System.Windows.Forms.SendKeys]::SendWait('{F5}')
Start-Sleep -Seconds 5

$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$image = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
[System.Drawing.Graphics]::FromImage($image).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
$image.Save((Join-Path $PWD $Picture))

# The answers are red and green: count these two backgrounds, and the orange and the blue of the logo in
# the taskbar.
$safe = 0; $missing = 0; $orange = 0; $blue = 0
for ($y = 0; $y -lt $screen.Height; $y++) {
    for ($x = 0; $x -lt $screen.Width; $x++) {
        switch ($image.GetPixel($x, $y).Name) {
            'ffddf3e6' { $safe++ }
            'fffbe3e1' { $missing++ }
            'ffd97706' { if ($y -ge $screen.Height - 60) { $orange++ } }
            'ff2f7bde' { if ($y -ge $screen.Height - 60) { $blue++ } }
        }
    }
}

$null = $process.CloseMainWindow()
if (-not $process.WaitForExit(10000)) { throw 'The app is still running after its window was closed.' }
if ($process.ExitCode -ne 0) { throw "The app closed with exit code $($process.ExitCode)." }
if ($safe -lt 500 -or $missing -lt 500) { throw "The answers are not on screen: $safe green and $missing red pixels." }
if ($orange -lt 10 -or $blue -lt 10) { throw "The taskbar does not show the icon: $orange orange and $blue blue pixels." }
Write-Output "::notice title=Window::Opened, scanned two folders and closed on Windows. Screen $($screen.Width)x$($screen.Height), answers: $safe green and $missing red pixels. Icon in the taskbar: $orange orange and $blue blue pixels."
