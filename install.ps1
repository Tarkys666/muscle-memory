$ErrorActionPreference = "Stop"

$dir = Join-Path $env:LOCALAPPDATA "MuscleMemory"
$exe = Join-Path $dir "muscle-memory.exe"
$url = "https://github.com/Tarkys666/muscle-memory/releases/latest/download/muscle-memory.exe"

New-Item -ItemType Directory -Path $dir -Force | Out-Null
Write-Host "Downloading Muscle Memory..." -ForegroundColor White
Invoke-WebRequest -Uri $url -OutFile $exe -UseBasicParsing
Write-Host "Launching Muscle Memory..." -ForegroundColor Green
Start-Process -FilePath $exe
