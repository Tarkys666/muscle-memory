$ErrorActionPreference = "Stop"

$dir = Join-Path $env:LOCALAPPDATA "MuscleMemory"
$exe = Join-Path $dir "muscle-memory.exe"
$url = "https://github.com/muscle-memory-app/muscle-memory/releases/latest/download/muscle-memory.exe"

New-Item -ItemType Directory -Path $dir -Force | Out-Null
Write-Host "Downloading Muscle Memory..." -ForegroundColor White
Invoke-WebRequest -Uri $url -OutFile $exe -UseBasicParsing

# Windows Başlat Menüsü / Arama kısayolu oluştur
$startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$lnkPath = Join-Path $startMenuDir "Muscle Memory.lnk"
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($lnkPath)
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $dir
$shortcut.IconLocation = "$exe,0"
$shortcut.Description = "Muscle Memory — Esports Settings Backup & Sync"
$shortcut.Save()

Write-Host "Launching Muscle Memory..." -ForegroundColor Green
Start-Process -FilePath $exe
