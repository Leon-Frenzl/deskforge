$ErrorActionPreference = "SilentlyContinue"
$dst = Join-Path $env:LOCALAPPDATA "DeskForge"
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\DeskForge.lnk"

Stop-Process -Name "deskforge" -Force
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "DeskForge"
Remove-Item $startMenu -Force

$regPath = "HKLM:\SYSTEM\CurrentControlSet\Control\Keyboard Layout"
$existingMap = (Get-ItemProperty -Path $regPath -Name "Scancode Map" -ErrorAction SilentlyContinue)."Scancode Map"
$restoreReg = Join-Path $dst "restore-win-key.reg"
if ($existingMap -and (Test-Path $restoreReg)) {
    $ans = Read-Host "Standard-Windows-Taste wiederherstellen (Scancode Map entfernen)? [J/n]"
    if ([string]::IsNullOrWhiteSpace($ans) -or $ans -match '^(j|y)') {
        Start-Process "reg.exe" -ArgumentList "import `"$restoreReg`"" -Verb RunAs -Wait
        Write-Host "Scancode Map entfernt (aktiv nach Windows-Neustart)." -ForegroundColor Cyan
    }
}

Write-Host "DeskForge stopped and removed from Windows Startup & Start Menu." -ForegroundColor Yellow
Write-Host "You can now delete $dst if you want to remove all widgets and cached models."
