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

# Zoxide smart cd (`z <dir>`, `zi` interactive)
if (Get-Command zoxide -ErrorAction SilentlyContinue) {
    Invoke-Expression (& { (zoxide init powershell | Out-String) })
}

# FZF Obsidian defaults (Ctrl+R fuzzy history via PSReadLine if available, plus `fz` file finder)
$env:FZF_DEFAULT_OPTS = "--height 45% --layout=reverse --border=rounded --margin=1 --padding=1 --color=bg+:#1f2330,spinner:#f472b6,hl:#f472b6,fg:#e5e9f0,header:#94a3b8,info:#c084fc,pointer:#f472b6,marker:#34d399,fg+:#ffffff,prompt:#f472b6,hl+:#f472b6"
if ($Host.Name -eq 'ConsoleHost' -and (Get-Command fzf -ErrorAction SilentlyContinue) -and (Get-Module -ListAvailable PSReadLine)) {
    try {
        Set-PSReadLineKeyHandler -Chord 'Ctrl+r' -ScriptBlock {
            $histFile = (Get-PSReadLineOption).HistorySavePath
            if (-not (Test-Path $histFile)) { return }
            $lines = Get-Content $histFile -ErrorAction SilentlyContinue
            [Array]::Reverse($lines)
            $sel = ($lines | Select-Object -Unique) | fzf --no-sort --prompt='󰋚 History ❯ '
            if ($sel) {
                [Microsoft.PowerShell.PSConsoleReadLine]::RevertLine()
                [Microsoft.PowerShell.PSConsoleReadLine]::Insert($sel)
            }
        }
    } catch {}
}

# Modern CLI wrappers with clean native fallbacks: eza (ls/ll/la/lt), bat (cat), fzf (fz)
$__dfHasEza = [bool](Get-Command eza -ErrorAction SilentlyContinue)
$__dfHasBat = [bool](Get-Command bat -ErrorAction SilentlyContinue)

if ($__dfHasEza) {
    Remove-Item Alias:ls -Force -ErrorAction SilentlyContinue
    function ls { & eza --icons=auto --group-directories-first @args }
    function ll { & eza -la --icons=auto --group-directories-first --git --time-style=relative @args }
    function la { & eza -a --icons=auto --group-directories-first @args }
    function lt { & eza --tree --level=2 --icons=auto --group-directories-first @args }
} else {
    function ll { Get-ChildItem -Force @args | Format-Table Mode, LastWriteTime, Length, Name -AutoSize }
    function la { Get-ChildItem -Force @args }
}

if ($__dfHasBat) {
    Remove-Item Alias:cat -Force -ErrorAction SilentlyContinue
    function cat { & bat --style=plain --paging=never @args }
}

function fz {
    if (-not (Get-Command fzf -ErrorAction SilentlyContinue)) {
        Write-Host "fzf nicht gefunden." -ForegroundColor Yellow
        return
    }
    $preview = if (Get-Command bat -ErrorAction SilentlyContinue) { "bat --style=numbers --color=always --line-range :120 {}" } else { "type {}" }
    $pick = fzf --preview $preview --prompt='󰍉 File ❯ '
    if ($pick) { Write-Output $pick }
}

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
