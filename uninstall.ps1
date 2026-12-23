param(
    [switch]$Force,
    [switch]$Purge
)

$ErrorActionPreference = "SilentlyContinue"
$dst = Join-Path $env:LOCALAPPDATA "DeskForge"
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\DeskForge.lnk"

Write-Host "Entferne DeskForge und stelle alle Systemeinstellungen wieder her..." -ForegroundColor Cyan

# 1. Stop DeskForge cleanly and guarantee Windows taskbar is visible again
Stop-Process -Name "deskforge" -Force
Start-Sleep -Milliseconds 400
try {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class DfTaskbarRestore {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string lpClassName, string lpWindowName);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string lpClassName, string lpWindowName);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
}
"@
    $tray = [DfTaskbarRestore]::FindWindowW("Shell_TrayWnd", $null)
    if ($tray -ne [IntPtr]::Zero) { [void][DfTaskbarRestore]::ShowWindow($tray, 5) }
    $sec = [IntPtr]::Zero
    while ($true) {
        $sec = [DfTaskbarRestore]::FindWindowExW([IntPtr]::Zero, $sec, "Shell_SecondaryTrayWnd", $null)
        if ($sec -eq [IntPtr]::Zero) { break }
        [void][DfTaskbarRestore]::ShowWindow($sec, 5)
    }
    Write-Host "  [OK] Windows-Taskbar wiederhergestellt." -ForegroundColor Green
} catch {}

# 2. Remove Autostart and Start Menu shortcut
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "DeskForge"
Remove-Item $startMenu -Force
Write-Host "  [OK] Autostart und Startmenue-Eintrag entfernt." -ForegroundColor Green

# 3. Remove Chromium BrowserThemeColor policies (Chrome, Edge, Brave)
foreach ($polKey in @(
    "HKCU:\Software\Policies\Google\Chrome",
    "HKCU:\Software\Policies\Microsoft\Edge",
    "HKCU:\Software\Policies\BraveSoftware\Brave"
)) {
    if (Test-Path $polKey) {
        Remove-ItemProperty -Path $polKey -Name "BrowserThemeColor"
    }
}
Write-Host "  [OK] Chromium BrowserThemeColor-Policies entfernt." -ForegroundColor Green

# 4. Uninstall Clink autorun & remove DeskForge scripts from %LOCALAPPDATA%\clink
$clinkBat = Join-Path $dst "clink\clink.bat"
if (Test-Path $clinkBat) {
    & cmd.exe /c "`"$clinkBat`" autorun uninstall" | Out-Null
    Write-Host "  [OK] Clink Command-Prompt-Autorun entfernt." -ForegroundColor Green
}
$clinkScripts = Join-Path $env:LOCALAPPDATA "clink"
if (Test-Path $clinkScripts) {
    foreach ($lua in @("deskforge_aliases.lua", "starship.lua")) {
        Remove-Item (Join-Path $clinkScripts $lua) -Force
    }
}

# 5. Remove DeskForge hook lines from PowerShell 5.1 & 7 profiles without touching other user lines
$profileTargets = @(
    (Join-Path $env:USERPROFILE "Documents\WindowsPowerShell\Microsoft.PowerShell_profile.ps1"),
    (Join-Path $env:USERPROFILE "Documents\WindowsPowerShell\profile.ps1"),
    (Join-Path $env:USERPROFILE "Documents\PowerShell\Microsoft.PowerShell_profile.ps1"),
    (Join-Path $env:USERPROFILE "Documents\PowerShell\profile.ps1")
)
foreach ($prof in $profileTargets) {
    if (Test-Path $prof) {
        $lines = Get-Content -Path $prof -Encoding UTF8
        $filtered = $lines | Where-Object {
            $_ -notmatch 'DeskForge\\rice\\shell_common\.ps1' -and $_ -notmatch '^# DeskForge Unified Shell'
        }
        Set-Content -Path $prof -Value $filtered -Encoding UTF8
    }
}
Write-Host "  [OK] PowerShell-Profil-Hooks bereinigt." -ForegroundColor Green

# 6. Remove DeskForge\bin from User PATH
$binDir = Join-Path $dst "bin"
$curPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($curPath) {
    $kept = ($curPath -split ';') | Where-Object { $_ -and ($_.TrimEnd('\') -ine $binDir.TrimEnd('\')) }
    [Environment]::SetEnvironmentVariable("Path", ($kept -join ';'), "User")
    Write-Host "  [OK] DeskForge\bin aus User-PATH entfernt." -ForegroundColor Green
}

# 7. Restore Windows key Scancode Map if installed
$regPath = "HKLM:\SYSTEM\CurrentControlSet\Control\Keyboard Layout"
$existingMap = (Get-ItemProperty -Path $regPath -Name "Scancode Map" -ErrorAction SilentlyContinue)."Scancode Map"
$restoreReg = Join-Path $dst "restore-win-key.reg"
if ($existingMap -and (Test-Path $restoreReg)) {
    $doRestore = $Force.IsPresent
    if (-not $doRestore) {
        $ans = Read-Host "Standard-Windows-Taste wiederherstellen (Scancode Map entfernen)? [J/n]"
        $doRestore = [string]::IsNullOrWhiteSpace($ans) -or $ans -match '^(j|y)'
    }
    if ($doRestore) {
        Start-Process "reg.exe" -ArgumentList "import `"$restoreReg`"" -Verb RunAs -Wait
        Write-Host "  [OK] Scancode Map entfernt (aktiv nach Windows-Neustart)." -ForegroundColor Green
    }
}

# 8. Optionally restore default Windows cursors if Bibata cursor restore script exists
$curRestore = Join-Path $dst "cursors\restore-default-cursor.ps1"
if (Test-Path $curRestore) {
    $doCur = $Force.IsPresent
    if (-not $doCur) {
        $ansCur = Read-Host "Standard-Windows-Cursor wiederherstellen? [j/N]"
        $doCur = $ansCur -match '^(j|y)'
    }
    if ($doCur) {
        & $curRestore
    }
}

# 9. Optionally remove installation directory
$doPurge = $Purge.IsPresent
if (-not $doPurge -and -not $Force.IsPresent -and (Test-Path $dst)) {
    $ansPurge = Read-Host "Ordner $dst (inkl. Widgets, Modelle & Backups) komplett loeschen? [j/N]"
    $doPurge = $ansPurge -match '^(j|y)'
}
if ($doPurge -and (Test-Path $dst)) {
    Remove-Item -Recurse -Force $dst
    Write-Host "  [OK] $dst vollstaendig geloescht." -ForegroundColor Green
} else {
    Write-Host "DeskForge sauber deinstalliert. Dateien in $dst wurden fuer eventuelle Neuinstallation behalten." -ForegroundColor Yellow
}
