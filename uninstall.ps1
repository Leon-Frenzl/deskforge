$ErrorActionPreference = "SilentlyContinue"
$dst = Join-Path $env:LOCALAPPDATA "DeskForge"
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\DeskForge.lnk"

Stop-Process -Name "deskforge" -Force
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "DeskForge"
Remove-Item $startMenu -Force

Write-Host "DeskForge stopped and removed from Windows Startup & Start Menu." -ForegroundColor Yellow
Write-Host "You can now delete $dst if you want to remove all widgets and cached models."
