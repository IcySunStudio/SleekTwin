# Opens the app, takes a picture of the screen, closes the window, and fails if any of it goes wrong.
param([string]$App, [string]$Picture)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$process = Start-Process $App -PassThru
$null = $process.Handle # Without this, the exit code is lost.
for ($i = 0; $i -lt 60 -and -not $process.HasExited -and $process.MainWindowTitle -ne 'SleekTwin'; $i++) {
    Start-Sleep -Milliseconds 500
    $process.Refresh()
}
if ($process.HasExited) { throw "The app stopped by itself, with exit code $($process.ExitCode)." }
if ($process.MainWindowTitle -ne 'SleekTwin') { throw 'No window after 30 seconds.' }
Start-Sleep -Seconds 3

$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$image = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
[System.Drawing.Graphics]::FromImage($image).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
$image.Save((Join-Path $PWD $Picture))

# The text is in the middle of the window: a window that draws nothing has a single color there.
$colors = [System.Collections.Generic.HashSet[int]]::new()
$x0 = [int]($screen.Width / 2) - 150
$y0 = [int]($screen.Height / 2) - 60
for ($x = $x0; $x -lt $x0 + 300; $x++) {
    for ($y = $y0; $y -lt $y0 + 120; $y++) { $null = $colors.Add($image.GetPixel($x, $y).ToArgb()) }
}
$middle = $image.GetPixel($x0, $y0).Name

# The taskbar must show the icon of the app: look for the exact orange and blue of the logo.
$orange = 0; $blue = 0
for ($y = $screen.Height - 60; $y -lt $screen.Height; $y++) {
    for ($x = 0; $x -lt $screen.Width; $x++) {
        switch ($image.GetPixel($x, $y).Name) { 'ffd97706' { $orange++ } 'ff2f7bde' { $blue++ } }
    }
}

$null = $process.CloseMainWindow()
if (-not $process.WaitForExit(10000)) { throw 'The app is still running after its window was closed.' }
if ($process.ExitCode -ne 0) { throw "The app closed with exit code $($process.ExitCode)." }
if ($colors.Count -lt 5) { throw "The window seems empty: $($colors.Count) color(s) in the middle, $middle." }
if ($orange -lt 10 -or $blue -lt 10) { throw "The taskbar does not show the icon: $orange orange and $blue blue pixels." }
Write-Output "::notice title=Window::Opened and closed on Windows. Screen $($screen.Width)x$($screen.Height), $($colors.Count) colors in the middle, background $middle. Icon in the taskbar: $orange orange and $blue blue pixels."
