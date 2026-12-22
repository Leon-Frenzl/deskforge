# DeskForge unified shell commands & Starship prompt for PowerShell (5.1 & 7+)
if ($global:__DeskForgeShellLoaded) { return }
$global:__DeskForgeShellLoaded = $true

$dfBin = Join-Path $env:LOCALAPPDATA "DeskForge\bin"
if ((Test-Path $dfBin) -and (($env:Path -split ';') -notcontains $dfBin)) {
    $env:Path = "$dfBin;$env:Path"
}

# Detect elevated Administrator session for clear visual prompt + tab badge
try {
    $__dfPrincipal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    if ($__dfPrincipal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        $env:DESKFORGE_ADMIN = "1"
        $Host.UI.RawUI.WindowTitle = "ADMIN · PowerShell"
    } else {
        Remove-Item Env:DESKFORGE_ADMIN -ErrorAction SilentlyContinue
    }
} catch {}

if ($Host.Name -eq 'ConsoleHost' -and $env:TERM -ne 'dumb' -and (Get-Command starship -ErrorAction SilentlyContinue)) {
    Invoke-Expression (&starship init powershell)
}

function ll { Get-ChildItem -Force @args | Format-Table Mode, LastWriteTime, Length, Name -AutoSize }
function la { Get-ChildItem -Force @args }
function .. { Set-Location .. }
function ... { Set-Location ..\.. }
function which {
    param([Parameter(Mandatory=$true)][string]$Name)
    (Get-Command $Name -ErrorAction SilentlyContinue).Source
}
function touch {
    param([Parameter(Mandatory=$true)][string]$Path)
    if (Test-Path $Path) { (Get-Item $Path).LastWriteTime = Get-Date }
    else { New-Item -ItemType File -Path $Path -Force | Out-Null }
}
function grep {
    param([Parameter(Mandatory=$true)][string]$Pattern, [string]$Path = "*")
    Select-String -Pattern $Pattern -Path $Path
}
function ff {
    if (Get-Command fastfetch -ErrorAction SilentlyContinue) { fastfetch @args }
    else { Write-Host "fastfetch nicht gefunden." -ForegroundColor Yellow }
}
function gs { git status -sb @args }
function gl { git log --oneline -15 @args }
function gd { git diff @args }
function gp { git push @args }
function y {
    if (-not (Get-Command yazi -ErrorAction SilentlyContinue)) {
        Write-Host "yazi nicht gefunden." -ForegroundColor Yellow
        return
    }
    $tmp = [System.IO.Path]::GetTempFileName()
    try {
        & yazi @args --cwd-file="$tmp"
        $cwd = Get-Content -Path $tmp -Encoding UTF8 -Raw -ErrorAction SilentlyContinue
        if ($cwd) {
            $cwd = $cwd.Trim()
            if ($cwd -ne "" -and $cwd -ne $PWD.Path -and (Test-Path -LiteralPath $cwd)) {
                Set-Location -LiteralPath $cwd
            }
        }
    } finally {
        Remove-Item -Path $tmp -Force -ErrorAction SilentlyContinue
    }
}
