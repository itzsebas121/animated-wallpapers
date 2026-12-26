# Runs the app on GitHub's Windows machine and saves screenshots of what is on screen.
$ErrorActionPreference = 'Continue'
$exe = Resolve-Path target/release/animated-wallpapers.exe
$library = "$env:USERPROFILE\Videos\Animated Wallpapers"
$data = "$env:LOCALAPPDATA\AnimatedWallpapers"
New-Item -ItemType Directory -Force $library, screenshots | Out-Null
Copy-Item tests/*.mp4 $library
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
function Save-Screen($name) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($i).CopyFromScreen($b.X, $b.Y, 0, 0, $i.Size)
  $i.Save("$PWD\screenshots\$name.png")
}
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
Save-Screen '0-before'
$player = Start-Process $exe '--run' -PassThru; Start-Sleep 6
Save-Screen '1-video-a'; Start-Sleep 1; Save-Screen '2-video-b'
$player.Refresh(); "Player: alive=$(-not $player.HasExited) RAM=$([int]($player.WorkingSet64/1MB)) MB"
Start-Process $exe '--close' -Wait
foreach ($scene in 'city/neon', 'grid/neon', 'cubes/ice', 'contours/ember') {
  $config = @{ screens = @(@{ id = '\\.\DISPLAY1'; video = "scene:$scene" }) }
  ConvertTo-Json $config -Depth 5 | Set-Content "$data\config.json"
  $player = Start-Process $exe '--run' -PassThru; Start-Sleep 5
  Save-Screen "scene-$($scene.Replace('/', '-'))"
  $player.Refresh(); "Scene ${scene}: alive=$(-not $player.HasExited) RAM=$([int]($player.WorkingSet64/1MB)) MB"
  Get-Content "$data\log.txt" -ErrorAction SilentlyContinue
  if ($scene -ne 'contours/ember') { Start-Process $exe '--close' -Wait }
}
Start-Process $exe '--close' -Wait
$widgets = @(@{ kind = 'clock'; x = 100; y = 0 }, @{ kind = 'system'; x = 100; y = 100 })
$config = @{ screens = @(@{ id = '\\.\DISPLAY1'; video = 'scene:blackhole/ember'; widgets = $widgets }) }
ConvertTo-Json $config -Depth 5 | Set-Content "$data\config.json"
$player = Start-Process $exe '--run' -PassThru; Start-Sleep 3
foreach ($i in 0..20) { [Windows.Forms.Cursor]::Position = New-Object Drawing.Point (150 + $i * 8), (600 - $i * 4); Start-Sleep -Milliseconds 60 }
Start-Sleep 1; Save-Screen '5-mouse-and-widgets'
$player.Refresh(); "Mouse and widgets: alive=$(-not $player.HasExited) RAM=$([int]($player.WorkingSet64/1MB)) MB"
Get-Content "$data\log.txt" -ErrorAction SilentlyContinue
$panel = Start-Process $exe '--panel' -PassThru; Start-Sleep 12
Save-Screen '3-panel'
"Panel: alive=$(-not $panel.HasExited)"
"Log:"; Get-Content "$data\log.txt" -ErrorAction SilentlyContinue
Start-Process $exe '--close' -Wait; Start-Sleep 1
"After closing: alive=$(-not $player.HasExited)"
Stop-Process -Id $panel.Id -Force -ErrorAction SilentlyContinue

# Install and uninstall for real.
Start-Sleep 2
$program = "$env:LOCALAPPDATA\Programs\AnimatedWallpapers"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\AnimatedWallpapers'
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Animated Wallpapers.lnk"
function Count-Processes { @(Get-Process animated-wallpapers -ErrorAction SilentlyContinue).Count }
Start-Process dist/AnimatedWallpapers-Setup.exe '--silent'; Start-Sleep 12
"Installed: program=$(Test-Path "$program\animated-wallpapers.exe") registry=$(Test-Path $key) shortcut=$(Test-Path $shortcut) processes=$(Count-Processes)"
Save-Screen '4-installed'
Start-Process "$program\animated-wallpapers.exe" '--uninstall', '--silent' -Wait; Start-Sleep 6
"Uninstalled: program=$(Test-Path $program) registry=$(Test-Path $key) shortcut=$(Test-Path $shortcut) data=$(Test-Path $data) videos=$(@(Get-ChildItem $library).Count) processes=$(Count-Processes)"
