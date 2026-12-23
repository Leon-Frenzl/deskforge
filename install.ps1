param(
    [switch]$CoreOnly,
    [switch]$All,
    [switch]$RemapWinKey,
    [switch]$SkipWinKeyPrompt,
    [switch]$FullRice,
    [switch]$SkipRicePrompt,
    [switch]$SkipBrowserPrompt,
    [switch]$Upgrade,
    [switch]$ToolsOnly,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"
$src = $PSScriptRoot
$dst = Join-Path $env:LOCALAPPDATA "DeskForge"
$srcNorm = [System.IO.Path]::GetFullPath($src).TrimEnd('\')
$dstNorm = [System.IO.Path]::GetFullPath($dst).TrimEnd('\')
$isSelfDir = $srcNorm -ieq $dstNorm
$isExistingInstall = Test-Path (Join-Path $dst "deskforge.exe")

New-Item -ItemType Directory -Force -Path $dst | Out-Null

if (-not $ToolsOnly.IsPresent) {
    if ($isExistingInstall) {
        Write-Host "Updating DeskForge in $dst (preserving user layout, profiles & widget data)..." -ForegroundColor Cyan
    } else {
        Write-Host "Installing DeskForge to $dst ..." -ForegroundColor Cyan
    }

    if (-not $isSelfDir) {
        Stop-Process -Name "deskforge" -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 350

        # Support installing both from extracted Release ZIP and directly from source repo
        $exeSrc = Join-Path $src "deskforge.exe"
        if (-not (Test-Path $exeSrc)) {
            $repoExe = Join-Path $src "target\release\deskforge.exe"
            if (Test-Path $repoExe) { $exeSrc = $repoExe }
        }
        if (Test-Path $exeSrc) {
            Copy-Item $exeSrc (Join-Path $dst "deskforge.exe") -Force
        }

        # Copy non-empty runtime DLLs (never clobber DirectML.dll with a 0-byte placeholder)
        $dllDirs = @($src, (Join-Path $src "target\release"))
        foreach ($dDir in $dllDirs) {
            if (Test-Path $dDir) {
                Get-ChildItem $dDir -Filter "*.dll" -File -ErrorAction SilentlyContinue | Where-Object { $_.Length -gt 0 } | ForEach-Object {
                    Copy-Item $_.FullName (Join-Path $dst $_.Name) -Force
                }
            }
        }
        $dstDml = Join-Path $dst "DirectML.dll"
        if (-not (Test-Path $dstDml) -or ((Get-Item $dstDml).Length -eq 0)) {
            $ortCache = Join-Path $env:LOCALAPPDATA "ort.pyke.io"
            if (Test-Path $ortCache) {
                $cachedDml = Get-ChildItem $ortCache -Recurse -Filter "DirectML.dll" -File -ErrorAction SilentlyContinue | Where-Object { $_.Length -gt 0 } | Select-Object -First 1
                if ($cachedDml) {
                    Copy-Item $cachedDml.FullName $dstDml -Force
                }
            }
        }

        # Copy widgets: update code/assets while preserving user data.json AND existing widget.toml layout/scale/state
        $srcWidgets = Join-Path $src "widgets"
        if (Test-Path $srcWidgets) {
            $dstWidgets = Join-Path $dst "widgets"
            New-Item -ItemType Directory -Force -Path $dstWidgets | Out-Null
            Get-ChildItem $srcWidgets -Directory | ForEach-Object {
                $targetDir = Join-Path $dstWidgets $_.Name
                $hasExistingManifest = Test-Path (Join-Path $targetDir "widget.toml")
                New-Item -ItemType Directory -Force -Path $targetDir | Out-Null
                Get-ChildItem $_.FullName -File | Where-Object {
                    $_.Name -ne "data.json" -and (-not ($hasExistingManifest -and $_.Name -ieq "widget.toml"))
                } | ForEach-Object {
                    Copy-Item $_.FullName (Join-Path $targetDir $_.Name) -Force
                }
            }
        }

        foreach ($doc in @("install.ps1", "uninstall.ps1", "README.md", "WIDGET_SDK.md", "LICENSE", "SECURITY.md", "enable-win-to-f24.reg", "restore-win-key.reg")) {
            $p = Join-Path $src $doc
            if (Test-Path $p) { Copy-Item $p (Join-Path $dst $doc) -Force }
        }

        foreach ($ext in @("chrome-theme", "chrome-newtab", "rice")) {
            $extSrc = Join-Path $src $ext
            if (Test-Path $extSrc) {
                Copy-Item $extSrc $dst -Recurse -Force
            }
        }
    }

    # Register Windows Startup (HKCU Run)
    Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "DeskForge" -Value "`"$dst\deskforge.exe`""

    # Create / refresh Start Menu shortcut
    $startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\DeskForge.lnk"
    $wsh = New-Object -ComObject WScript.Shell
    $sc = $wsh.CreateShortcut($startMenu)
    $sc.TargetPath = Join-Path $dst "deskforge.exe"
    $sc.WorkingDirectory = $dst
    $sc.Description = "DeskForge Windows Desktop Widgets"
    $sc.Save()
}

# ---------------------------------------------------------------------------
# Optional All-in-One Ricing Stack:
#   JetBrainsMono Nerd Font + Windows Terminal (Acrylic + DeskForge Obsidian)
#   + Starship Prompt + Fastfetch (live-synced with DeskForge wallpaper theme)
# ---------------------------------------------------------------------------
function Add-UserPathDir {
    param([string]$Dir)
    $cur = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not $cur) { $cur = "" }
    $parts = $cur -split ';' | Where-Object { $_ -and $_.Trim() -ne "" }
    if ($parts -notcontains $Dir) {
        $newPath = ($parts + @($Dir)) -join ';'
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    }
    if (($env:Path -split ';') -notcontains $Dir) {
        $env:Path = "$Dir;$env:Path"
    }
}

function Assert-FileSha256 {
    param(
        [Parameter(Mandatory=$true)][string]$Path,
        [Parameter(Mandatory=$true)][string]$ExpectedSha256,
        [string]$Label = "Download"
    )
    $actual = (Get-FileHash -Algorithm SHA256 -Path $Path).Hash.ToLowerInvariant()
    $expected = $ExpectedSha256.Trim().ToLowerInvariant()
    if ($actual -ne $expected) {
        Remove-Item -Force -Path $Path -ErrorAction SilentlyContinue
        throw "SHA256-Pruefsumme fuer $Label stimmt nicht ueberein (erwartet: $expected, erhalten: $actual). Abbruch zum Schutz des Systems."
    }
}

function Install-GitHubZipBinary {
    param([string]$CmdName, [string]$ExeName, [string]$ZipUrl, [string]$ExpectedSha256, [string]$BinDir, [string]$Label)
    if ((Get-Command $CmdName -ErrorAction SilentlyContinue) -or (Test-Path (Join-Path $BinDir $ExeName))) {
        Add-UserPathDir $BinDir
        Write-Host "  [OK] $Label ist bereits installiert." -ForegroundColor DarkGray
        return $true
    }
    Write-Host "  [+] Lade $Label direkt von GitHub (SHA256-geprueft)..." -ForegroundColor Cyan
    $tmp = Join-Path $env:TEMP ("deskforge-tool-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
    try {
        $zip = Join-Path $tmp "pkg.zip"
        Invoke-WebRequest -Uri $ZipUrl -OutFile $zip -UseBasicParsing -TimeoutSec 45
        if ($ExpectedSha256) {
            Assert-FileSha256 -Path $zip -ExpectedSha256 $ExpectedSha256 -Label $Label
        }
        Expand-Archive -Path $zip -DestinationPath $tmp -Force
        $found = Get-ChildItem $tmp -Recurse -Filter $ExeName | Select-Object -First 1
        if (-not $found) { throw "$ExeName im Archiv nicht gefunden" }
        Copy-Item $found.FullName (Join-Path $BinDir $ExeName) -Force
        Add-UserPathDir $BinDir
        Write-Host "  [OK] $Label installiert nach $BinDir\$ExeName." -ForegroundColor Green
        return $true
    } catch {
        Write-Host "  [!] $Label Download fehlgeschlagen: $($_.Exception.Message)" -ForegroundColor Yellow
        return $false
    } finally {
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Install-JetBrainsNerdFont {
    $userFonts = Join-Path $env:LOCALAPPDATA "Microsoft\Windows\Fonts"
    $existing = Get-ChildItem $userFonts -Filter "*JetBrainsMono*Nerd*.ttf" -ErrorAction SilentlyContinue
    if (-not $existing) {
        $existing = Get-ChildItem "C:\Windows\Fonts" -Filter "*JetBrainsMono*Nerd*.ttf" -ErrorAction SilentlyContinue
    }
    if ($existing) {
        Write-Host "  [OK] JetBrainsMono Nerd Font ist bereits installiert." -ForegroundColor DarkGray
        return
    }
    Write-Host "  [+] Lade JetBrainsMono Nerd Font (User-Install, kein Admin noetig)..." -ForegroundColor Cyan
    $tmpDir = Join-Path $env:TEMP ("deskforge-font-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
    try {
        $zipPath = Join-Path $tmpDir "JetBrainsMono.zip"
        $url = "https://github.com/ryanoasis/nerd-fonts/releases/latest/download/JetBrainsMono.zip"
        Invoke-WebRequest -Uri $url -OutFile $zipPath -UseBasicParsing
        Expand-Archive -Path $zipPath -DestinationPath $tmpDir -Force
        New-Item -ItemType Directory -Force -Path $userFonts | Out-Null
        $regFonts = "HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts"
        if (-not (Test-Path $regFonts)) { New-Item -Path $regFonts -Force | Out-Null }
        $installed = 0
        Get-ChildItem $tmpDir -Filter "JetBrainsMonoNerdFont-*.ttf" | ForEach-Object {
            $target = Join-Path $userFonts $_.Name
            Copy-Item $_.FullName $target -Force
            $regName = ($_.BaseName -replace "-", " ") + " (TrueType)"
            Set-ItemProperty -Path $regFonts -Name $regName -Value $target
            $installed++
        }
        Write-Host "  [OK] $installed JetBrainsMono Nerd Font Varianten installiert." -ForegroundColor Green
    } catch {
        Write-Host "  [!] Nerd Font Download fehlgeschlagen: $($_.Exception.Message)" -ForegroundColor Yellow
    } finally {
        Remove-Item $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Configure-WindowsTerminalRice {
    $candidates = @()
    $pkgs = Join-Path $env:LOCALAPPDATA "Packages"
    if (Test-Path $pkgs) {
        Get-ChildItem $pkgs -Directory -Filter "Microsoft.WindowsTerminal*" -ErrorAction SilentlyContinue | ForEach-Object {
            $p = Join-Path $_.FullName "LocalState\settings.json"
            if (Test-Path $p) { $candidates += $p }
        }
    }
    $unpackaged = Join-Path $env:LOCALAPPDATA "Microsoft\Windows Terminal\settings.json"
    if (Test-Path $unpackaged) { $candidates += $unpackaged }

    foreach ($settingsPath in $candidates) {
        try {
            $raw = Get-Content $settingsPath -Raw -Encoding UTF8
            $json = $raw | ConvertFrom-Json
            # Backup once before first DeskForge modification
            $bak = "$settingsPath.deskforge.bak"
            if (-not (Test-Path $bak)) { Copy-Item $settingsPath $bak -Force }

            if (-not $json.profiles) { $json | Add-Member -NotePropertyName "profiles" -NotePropertyValue ([pscustomobject]@{}) }
            if (-not $json.profiles.defaults) { $json.profiles | Add-Member -NotePropertyName "defaults" -NotePropertyValue ([pscustomobject]@{}) }
            $d = $json.profiles.defaults
            $d | Add-Member -NotePropertyName "colorScheme" -NotePropertyValue "DeskForge Obsidian" -Force
            $d | Add-Member -NotePropertyName "useAcrylic" -NotePropertyValue $false -Force
            $d | Add-Member -NotePropertyName "opacity" -NotePropertyValue 88 -Force
            $d | Add-Member -NotePropertyName "padding" -NotePropertyValue "12, 12, 12, 12" -Force
            if ($d.PSObject.Properties.Name -contains "unfocusedAppearance") {
                $d.PSObject.Properties.Remove("unfocusedAppearance")
            }
            if (-not $d.font) { $d | Add-Member -NotePropertyName "font" -NotePropertyValue ([pscustomobject]@{}) }
            $d.font | Add-Member -NotePropertyName "face" -NotePropertyValue "JetBrainsMono NF" -Force
            $d.font | Add-Member -NotePropertyName "size" -NotePropertyValue 11 -Force
            $json | Add-Member -NotePropertyName "useAcrylicInTabRow" -NotePropertyValue $false -Force

            # Make Windows Terminal the default host for PowerShell, CMD & Git CMD
            $startupKey = "HKCU:\Console\%%Startup"
            if (-not (Test-Path $startupKey)) { New-Item -Path $startupKey -Force | Out-Null }
            Set-ItemProperty -Path $startupKey -Name "DelegationConsole" -Value "{2EACA947-7F5F-4CFA-BA87-8676EEF3BEF3}"
            Set-ItemProperty -Path $startupKey -Name "DelegationTerminal" -Value "{E12CFF52-A866-4C77-9A90-F570A7AA2C6B}"

            # Replace legacy blue PowerShell conhost palette (#012456) with DeskForge Obsidian dark + 88% alpha
            $conKeys = @(
                "HKCU:\Console",
                "HKCU:\Console\%SystemRoot%_System32_WindowsPowerShell_v1.0_powershell.exe",
                "HKCU:\Console\%SystemRoot%_SysWOW64_WindowsPowerShell_v1.0_powershell.exe"
            )
            foreach ($ck in $conKeys) {
                if (-not (Test-Path $ck)) { New-Item -Path $ck -Force | Out-Null }
                Set-ItemProperty -Path $ck -Name "ScreenColors" -Type DWord -Value 0x07
                Set-ItemProperty -Path $ck -Name "PopupColors" -Type DWord -Value 0xF5
                Set-ItemProperty -Path $ck -Name "ColorTable00" -Type DWord -Value 0x00110E0D
                Set-ItemProperty -Path $ck -Name "ColorTable05" -Type DWord -Value 0x00DD78C6
                Set-ItemProperty -Path $ck -Name "ColorTable06" -Type DWord -Value 0x007BC0E5
                Set-ItemProperty -Path $ck -Name "ColorTable07" -Type DWord -Value 0x00F4F3F4
                Set-ItemProperty -Path $ck -Name "WindowAlpha" -Type DWord -Value 224
                Set-ItemProperty -Path $ck -Name "FaceName" -Type String -Value "JetBrainsMono NF"
            }

            if (-not $json.schemes) { $json | Add-Member -NotePropertyName "schemes" -NotePropertyValue @() }
            $hasDf = $false
            foreach ($s in $json.schemes) {
                if ($s.name -eq "DeskForge Obsidian") { $hasDf = $true; break }
            }
            if (-not $hasDf) {
                $scheme = [pscustomobject]@{
                    name                = "DeskForge Obsidian"
                    background          = "#0E1117"
                    foreground          = "#F4F6FA"
                    cursorColor         = "#88C0D0"
                    selectionBackground = "#263344"
                    black               = "#181B22"
                    brightBlack         = "#5C6475"
                    red                 = "#E06C75"
                    brightRed           = "#F0848D"
                    green               = "#8FBC8F"
                    brightGreen         = "#A6D4A6"
                    yellow              = "#E5C07B"
                    brightYellow        = "#F0D194"
                    blue                = "#61AFEF"
                    brightBlue          = "#7CC0F7"
                    purple              = "#C678DD"
                    brightPurple        = "#D694EB"
                    cyan                = "#56B6C2"
                    brightCyan          = "#72CCD7"
                    white               = "#D4D8E0"
                    brightWhite         = "#F4F6FA"
                }
                $json.schemes = @($json.schemes) + @($scheme)
            }

            $out = $json | ConvertTo-Json -Depth 12
            [System.IO.File]::WriteAllText($settingsPath, $out, (New-Object System.Text.UTF8Encoding($false)))
            Write-Host "  [OK] Windows Terminal konfiguriert (Acrylic + DeskForge Obsidian + Nerd Font)." -ForegroundColor Green
        } catch {
            Write-Host "  [!] Windows Terminal settings.json konnte nicht gepatcht werden: $($_.Exception.Message)" -ForegroundColor Yellow
        }
    }
}

$hasExistingRice = (Test-Path (Join-Path $dst "bin")) -or (Test-Path (Join-Path $dst "clink")) -or (Test-Path (Join-Path $env:USERPROFILE ".config\starship.toml"))
$doRice = if ($CoreOnly.IsPresent) {
    $false
} elseif ($All.IsPresent -or $FullRice.IsPresent -or $ToolsOnly.IsPresent -or ($Upgrade.IsPresent -and $hasExistingRice)) {
    $true
} elseif (-not $SkipRicePrompt.IsPresent -and -not $Upgrade.IsPresent) {
    $ansRice = Read-Host "[Baustein 2/4] Terminal-Ricing-Stack installieren (Windows Terminal, JetBrainsMono NF, Starship, Fastfetch, Yazi, Clink)? [J/n]"
    [string]::IsNullOrWhiteSpace($ansRice) -or $ansRice -match '^(j|y)'
} else {
    $false
}
if ($doRice) {
    Write-Host "Richte DeskForge Ricing-Stack ein..." -ForegroundColor Cyan
    $binDir = Join-Path $dst "bin"
    Install-JetBrainsNerdFont
    if (-not (Get-Command "wt.exe" -ErrorAction SilentlyContinue)) {
        if (Get-Command "winget" -ErrorAction SilentlyContinue) {
            Write-Host "  [+] Installiere Windows Terminal via winget..." -ForegroundColor Cyan
            & winget install --id Microsoft.WindowsTerminal -e --source winget --silent --accept-source-agreements --accept-package-agreements | Out-Null
        }
    } else {
        Write-Host "  [OK] Windows Terminal ist bereits installiert." -ForegroundColor DarkGray
    }
    $null = Install-GitHubZipBinary -CmdName "starship" -ExeName "starship.exe" -ZipUrl "https://github.com/starship/starship/releases/download/v1.28.1/starship-x86_64-pc-windows-msvc.zip" -ExpectedSha256 "902e7e321b0021e88a27d4faabd0d04798346a18721b857f139ef62e2d532601" -BinDir $binDir -Label "Starship Prompt v1.28.1"
    $null = Install-GitHubZipBinary -CmdName "fastfetch" -ExeName "fastfetch.exe" -ZipUrl "https://github.com/fastfetch-cli/fastfetch/releases/download/2.73.1/fastfetch-windows-amd64.zip" -ExpectedSha256 "1fa6d2e258d128c4853aa28e1adaa66e67aaa407efa87b30a4d742c71f3e593c" -BinDir $binDir -Label "Fastfetch 2.73.1"
    if (-not ((Get-Command "yazi" -ErrorAction SilentlyContinue) -or (Test-Path (Join-Path $binDir "yazi.exe")))) {
        Write-Host "  [+] Lade Yazi v26.9.1 (SHA256-geprueft)..." -ForegroundColor Cyan
        $tmpYazi = Join-Path $env:TEMP ("deskforge-yazi-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $tmpYazi | Out-Null
        New-Item -ItemType Directory -Force -Path $binDir | Out-Null
        try {
            $yzip = Join-Path $tmpYazi "yazi.zip"
            Invoke-WebRequest -Uri "https://github.com/sxyazi/yazi/releases/download/v26.9.1/yazi-x86_64-pc-windows-msvc.zip" -OutFile $yzip -UseBasicParsing -TimeoutSec 60
            Assert-FileSha256 -Path $yzip -ExpectedSha256 "7c033e5f2de6355fd03d865319053fc97db780275974ed17653c057f5d0f8d21" -Label "Yazi v26.9.1"
            Expand-Archive -Path $yzip -DestinationPath $tmpYazi -Force
            $yaziExe = Get-ChildItem $tmpYazi -Recurse -Filter "yazi.exe" | Select-Object -First 1
            $yaExe = Get-ChildItem $tmpYazi -Recurse -Filter "ya.exe" | Select-Object -First 1
            if ($yaziExe) { Copy-Item $yaziExe.FullName (Join-Path $binDir "yazi.exe") -Force }
            if ($yaExe) { Copy-Item $yaExe.FullName (Join-Path $binDir "ya.exe") -Force }
            Add-UserPathDir $binDir
            Write-Host "  [OK] Yazi installiert nach $binDir\yazi.exe." -ForegroundColor Green
        } catch {
            Write-Host "  [!] Yazi Download fehlgeschlagen: $($_.Exception.Message)" -ForegroundColor Yellow
        } finally {
            Remove-Item $tmpYazi -Recurse -Force -ErrorAction SilentlyContinue
        }
    } else {
        Add-UserPathDir $binDir
        Write-Host "  [OK] Yazi ist bereits installiert." -ForegroundColor DarkGray
    }

    # Install Clink for cmd.exe (brings Starship prompt + unified commands to Command Prompt)
    $clinkDir = Join-Path $dst "clink"
    $clinkBat = Join-Path $clinkDir "clink.bat"
    if (-not (Test-Path $clinkBat)) {
        Write-Host "  [+] Lade Clink v1.9.37 fuer Command Prompt (SHA256-geprueft)..." -ForegroundColor Cyan
        $tmpClink = Join-Path $env:TEMP ("deskforge-clink-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $tmpClink | Out-Null
        try {
            $czip = Join-Path $tmpClink "clink.zip"
            Invoke-WebRequest -Uri "https://github.com/chrisant996/clink/releases/download/v1.9.37/clink.1.9.37.7ac257.zip" -OutFile $czip -UseBasicParsing -TimeoutSec 45
            Assert-FileSha256 -Path $czip -ExpectedSha256 "89cb2deccad968e5569eb039baca51a27add52d90e71a37d4f60de19265380d5" -Label "Clink v1.9.37"
            New-Item -ItemType Directory -Force -Path $clinkDir | Out-Null
            Expand-Archive -Path $czip -DestinationPath $clinkDir -Force
            Write-Host "  [OK] Clink installiert nach $clinkDir." -ForegroundColor Green
        } catch {
            Write-Host "  [!] Clink Download fehlgeschlagen: $($_.Exception.Message)" -ForegroundColor Yellow
        } finally {
            Remove-Item $tmpClink -Recurse -Force -ErrorAction SilentlyContinue
        }
    } else {
        Write-Host "  [OK] Clink ist bereits installiert." -ForegroundColor DarkGray
    }
    if (Test-Path $clinkBat) {
        & cmd.exe /c "`"$clinkBat`" autorun install" | Out-Null
        $clinkUserScripts = Join-Path $env:LOCALAPPDATA "clink"
        New-Item -ItemType Directory -Force -Path $clinkUserScripts | Out-Null
        $clinkSrc = Join-Path $dst "rice\clink"
        if (Test-Path $clinkSrc) {
            Get-ChildItem $clinkSrc -Filter "*.lua" | ForEach-Object {
                Copy-Item $_.FullName (Join-Path $clinkUserScripts $_.Name) -Force
            }
            Write-Host "  [OK] Command Prompt konfiguriert (Clink + Starship + einheitliche Commands)." -ForegroundColor Green
        }
    }

    # Deploy bundled Starship & Fastfetch configs if not already customized by user
    $cfgDir = Join-Path $env:USERPROFILE ".config"
    New-Item -ItemType Directory -Force -Path $cfgDir | Out-Null

    $starshipDst = Join-Path $cfgDir "starship.toml"
    $starshipSrc = Join-Path $dst "rice\starship.toml"
    if (-not (Test-Path $starshipDst) -and (Test-Path $starshipSrc)) {
        Copy-Item $starshipSrc $starshipDst -Force
        Write-Host "  [OK] Starship-Config angelegt: $starshipDst" -ForegroundColor Green
    }

    $ffDir = Join-Path $cfgDir "fastfetch"
    New-Item -ItemType Directory -Force -Path $ffDir | Out-Null
    $ffDst = Join-Path $ffDir "config.jsonc"
    $ffSrc = Join-Path $dst "rice\fastfetch.jsonc"
    if (-not (Test-Path $ffDst) -and (Test-Path $ffSrc)) {
        Copy-Item $ffSrc $ffDst -Force
        Write-Host "  [OK] Fastfetch-Config angelegt: $ffDst" -ForegroundColor Green
    }

    # Allow local PowerShell profile execution for Starship prompt
    try {
        $pol = Get-ExecutionPolicy -Scope CurrentUser
        if ($pol -eq "Restricted" -or $pol -eq "Undefined") {
            Set-ExecutionPolicy -Scope CurrentUser -ExecutionPolicy RemoteSigned -Force
        }
    } catch {}

    # Wire DeskForge unified PowerShell commands + Starship into PowerShell 5.1 & 7 profiles (CurrentHost + AllHosts)
    $profileTargets = @(
        (Join-Path $env:USERPROFILE "Documents\WindowsPowerShell\Microsoft.PowerShell_profile.ps1"),
        (Join-Path $env:USERPROFILE "Documents\WindowsPowerShell\profile.ps1"),
        (Join-Path $env:USERPROFILE "Documents\PowerShell\Microsoft.PowerShell_profile.ps1"),
        (Join-Path $env:USERPROFILE "Documents\PowerShell\profile.ps1")
    )
    $shellCommon = Join-Path $dst "rice\shell_common.ps1"
    $psHook = "if (Test-Path '$shellCommon') { . '$shellCommon' }"
    foreach ($prof in $profileTargets) {
        $profDir = Split-Path $prof -Parent
        New-Item -ItemType Directory -Force -Path $profDir | Out-Null
        $existingProf = if (Test-Path $prof) { Get-Content $prof -Raw -ErrorAction SilentlyContinue } else { "" }
        if ($existingProf -notmatch "shell_common\.ps1") {
            Add-Content -Path $prof -Value "`r`n# DeskForge Unified Shell (Starship + Commands)`r`n$psHook" -Encoding UTF8
            Write-Host "  [OK] Einheitliches DeskForge-Profil eingetragen: $prof" -ForegroundColor Green
        }
    }

    Configure-WindowsTerminalRice
}

# [Baustein 3/4] Optional Browser-Sync Opt-In on fresh installations
$cfgLocal = Join-Path $dst "config.local.toml"
if (-not $ToolsOnly.IsPresent -and -not $Upgrade.IsPresent -and -not $isExistingInstall -and -not (Test-Path $cfgLocal)) {
    $enableBrowser = if ($CoreOnly.IsPresent) {
        $false
    } elseif ($All.IsPresent -or $SkipBrowserPrompt.IsPresent) {
        $true
    } else {
        $ansBrowser = Read-Host "[Baustein 3/4] Browser-Theme-Sync (Chrome/Edge/Brave/Firefox + Live-NewTab) aktivieren? [J/n]"
        [string]::IsNullOrWhiteSpace($ansBrowser) -or $ansBrowser -match '^(j|y)'
    }
    if (-not $enableBrowser) {
        Set-Content -Path $cfgLocal -Value "theme = `"wallpaper`"`r`n`r`n[sync]`r`nbrowser = false`r`n" -Encoding UTF8
        Write-Host "  [OK] Browser-Sync deaktiviert (jederzeit in Ctrl+Alt+W aktivierbar)." -ForegroundColor DarkGray
    }
}

# [Baustein 4/4] Optional: map Left Windows key -> F24 so solo Win opens DeskForge Spotlight (no Start Menu)
# Default is NO on public installs so foreign users never remap their Windows key accidentally.
$regPath = "HKLM:\SYSTEM\CurrentControlSet\Control\Keyboard Layout"
$existingMap = (Get-ItemProperty -Path $regPath -Name "Scancode Map" -ErrorAction SilentlyContinue)."Scancode Map"
$regFile = Join-Path $dst "enable-win-to-f24.reg"
$needsReboot = $false
if (-not $ToolsOnly.IsPresent -and -not $Upgrade.IsPresent -and -not $CoreOnly.IsPresent -and -not $existingMap -and (Test-Path $regFile)) {
    $apply = $RemapWinKey.IsPresent -or $All.IsPresent
    if (-not $apply -and -not $SkipWinKeyPrompt.IsPresent) {
        $ans = Read-Host "[Baustein 4/4] Linke Windows-Taste auf DeskForge Spotlight umlegen (erfordert Admin + Neustart; Win+Shift+S/L/E bleiben erhalten)? [j/N]"
        $apply = $ans -match '^(j|y)'
    }
    if ($apply) {
        Write-Host "Applying Left Win -> F24 Scancode Map (UAC prompt)..." -ForegroundColor Cyan
        Start-Process "reg.exe" -ArgumentList "import `"$regFile`"" -Verb RunAs -Wait
        $needsReboot = $true
    }
}

# Launch silently via Windows Explorer unless suppressed by caller (-NoLaunch / -ToolsOnly)
if (-not $NoLaunch.IsPresent -and -not $ToolsOnly.IsPresent) {
    Start-Process "explorer.exe" -ArgumentList "`"$dst\deskforge.exe`""
    Write-Host "DeskForge installed/updated, added to Windows Startup, and launched! Win / Alt+Space: Spotlight | Alt+Enter: Quake-Terminal | Ctrl+Alt+E: Edit-Mode | Ctrl+Alt+W: Studio | Browser Live-NewTab: http://127.0.0.1:47321/newtab" -ForegroundColor Green
}
if ($needsReboot) {
    Write-Host "Hinweis: Einmal Windows neu starten, damit das linke Win-Taste -> Spotlight Mapping aktiv wird (Rueckgaengig jederzeit per restore-win-key.reg)." -ForegroundColor Yellow
}
