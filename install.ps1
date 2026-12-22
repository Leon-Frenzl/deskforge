param(
    [switch]$RemapWinKey,
    [switch]$SkipWinKeyPrompt
)

$ErrorActionPreference = "Stop"
$src = $PSScriptRoot
$dst = Join-Path $env:LOCALAPPDATA "DeskForge"

Write-Host "Installing DeskForge to $dst ..." -ForegroundColor Cyan
Stop-Process -Name "deskforge" -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

New-Item -ItemType Directory -Force -Path $dst | Out-Null

# Copy binary & runtime DLLs
Copy-Item (Join-Path $src "deskforge.exe") (Join-Path $dst "deskforge.exe") -Force
Get-ChildItem $src -Filter "*.dll" -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item $_.FullName $dst -Force
}

# Copy widgets (preserving existing user data.json files if upgrading)
$dstWidgets = Join-Path $dst "widgets"
New-Item -ItemType Directory -Force -Path $dstWidgets | Out-Null
Get-ChildItem (Join-Path $src "widgets") -Directory | ForEach-Object {
    $targetDir = Join-Path $dstWidgets $_.Name
    New-Item -ItemType Directory -Force -Path $targetDir | Out-Null
    Get-ChildItem $_.FullName -File | Where-Object { $_.Name -ne "data.json" } | ForEach-Object {
        Copy-Item $_.FullName (Join-Path $targetDir $_.Name) -Force
    }
}

foreach ($doc in @("README.md", "WIDGET_SDK.md", "AI_WIDGET_GUIDE.md", "uninstall.ps1", "enable-win-to-f24.reg", "restore-win-key.reg")) {
    $p = Join-Path $src $doc
    if (Test-Path $p) { Copy-Item $p (Join-Path $dst $doc) -Force }
}

foreach ($ext in @("chrome-theme", "chrome-newtab")) {
    $extSrc = Join-Path $src $ext
    if (Test-Path $extSrc) {
        Copy-Item $extSrc $dst -Recurse -Force
    }
}

# Register Windows Startup (HKCU Run)
Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "DeskForge" -Value "`"$dst\deskforge.exe`""

# Create Start Menu shortcut
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\DeskForge.lnk"
$wsh = New-Object -ComObject WScript.Shell
$sc = $wsh.CreateShortcut($startMenu)
$sc.TargetPath = Join-Path $dst "deskforge.exe"
$sc.WorkingDirectory = $dst
$sc.Description = "DeskForge Windows Desktop Widgets"
$sc.Save()

# Optional: map Left Windows key -> F24 so solo Win opens DeskForge Spotlight (no Start Menu)
# while DeskForge keeps Win+Shift+S, Win+L, Win+E, Win+V, Win+D, Win+Tab, Win+Arrows working.
$regPath = "HKLM:\SYSTEM\CurrentControlSet\Control\Keyboard Layout"
$existingMap = (Get-ItemProperty -Path $regPath -Name "Scancode Map" -ErrorAction SilentlyContinue)."Scancode Map"
$regFile = Join-Path $dst "enable-win-to-f24.reg"
$needsReboot = $false
if (-not $existingMap -and (Test-Path $regFile)) {
    $apply = $RemapWinKey.IsPresent
    if (-not $apply -and -not $SkipWinKeyPrompt.IsPresent) {
        $ans = Read-Host "Linke Windows-Taste auf DeskForge Spotlight umlegen (Win+Shift+S, Win+L, Win+E bleiben erhalten)? [J/n]"
        $apply = [string]::IsNullOrWhiteSpace($ans) -or $ans -match '^(j|y)'
    }
    if ($apply) {
        Write-Host "Applying Left Win -> F24 Scancode Map (UAC prompt)..." -ForegroundColor Cyan
        Start-Process "reg.exe" -ArgumentList "import `"$regFile`"" -Verb RunAs -Wait
        $needsReboot = $true
    }
}

# Launch silently via Windows Explorer
Start-Process "explorer.exe" -ArgumentList "`"$dst\deskforge.exe`""
Write-Host "DeskForge installed, added to Windows Startup, and launched! Win / Alt+Space: App-Launcher | Alt+D: Desktop-Peek | Ctrl+Alt+W: Studio." -ForegroundColor Green
if ($needsReboot) {
    Write-Host "Hinweis: Einmal Windows neu starten, damit das linke Win-Taste -> Spotlight Mapping aktiv wird (Rueckgaengig jederzeit per restore-win-key.reg)." -ForegroundColor Yellow
}
