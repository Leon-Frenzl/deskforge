-- DeskForge unified commands + PowerShell cmdlet passthrough for cmd.exe via Clink
local cmd_map = {
    ls    = function(rest) return rest ~= "" and ("dir /b " .. rest) or "dir /b" end,
    ll    = function(rest) return rest ~= "" and ("dir /a " .. rest) or "dir /a" end,
    la    = function(rest) return rest ~= "" and ("dir /a /b " .. rest) or "dir /a /b" end,
    clear = function(_)    return "cls" end,
    cat   = function(rest) return "type " .. rest end,
    pwd   = function(_)    return "cd" end,
    which = function(rest) return "where " .. rest end,
    grep  = function(rest) return "findstr /n /i " .. rest end,
    touch = function(rest) return rest ~= "" and ("type nul >> " .. rest) or "echo Usage: touch ^<file^>" end,
    ff    = function(rest) return rest ~= "" and ("fastfetch " .. rest) or "fastfetch" end,
    [".."]  = function(_)  return "cd .." end,
    ["..."] = function(_)  return "cd ..\\.." end,
    gs    = function(rest) return rest ~= "" and ("git status -sb " .. rest) or "git status -sb" end,
    gl    = function(rest) return rest ~= "" and ("git log --oneline -15 " .. rest) or "git log --oneline -15" end,
    gd    = function(rest) return rest ~= "" and ("git diff " .. rest) or "git diff" end,
    gp    = function(rest) return rest ~= "" and ("git push " .. rest) or "git push" end,
    y     = function(rest)
        local args = (rest and rest ~= "") and (" " .. rest) or ""
        return 'set "_df_ycwd=%TEMP%\\yazi-cwd.%RANDOM%" & yazi' .. args .. ' --cwd-file="%_df_ycwd%" & (for /f "usebackq delims=" %i in ("%_df_ycwd%") do @if not "%i"=="" cd /d "%i") & del /q "%_df_ycwd%" 2>nul'
    end,
}

-- Standard PowerShell verbs (Verb-Noun cmdlets) automatically forwarded to PowerShell
local ps_verbs = {
    get = true, set = true, ["new"] = true, remove = true, test = true,
    invoke = true, start = true, stop = true, restart = true, copy = true,
    move = true, rename = true, select = true, where = true, foreach = true,
    format = true, out = true, write = true, read = true, clear = true,
    add = true, measure = true, sort = true, group = true, convertfrom = true,
    convertto = true, export = true, import = true, expand = true, compress = true,
    resolve = true, split = true, join = true, update = true, find = true,
    install = true, uninstall = true, enable = true, disable = true, show = true,
    compare = true, wait = true, watch = true, enter = true, exit = true,
    push = true, pop = true, register = true, unregister = true,
}

local function wrap_powershell(ps_cmd)
    local escaped = ps_cmd:gsub('"', '\\"')
    return 'powershell.exe -NoLogo -NoProfile -Command "' .. escaped .. '"'
end

if clink and clink.onfilterinput then
    clink.onfilterinput(function(line)
        local trimmed = line:match("^%s*(.-)%s*$")
        if not trimmed or trimmed == "" then return end

        local cmd, rest = trimmed:match("^(%S+)%s*(.*)$")
        if not cmd then return end
        local lower = cmd:lower()

        -- 1. Explicit `ps <command>` prefix for arbitrary PowerShell expressions
        if lower == "ps" and rest ~= "" then
            return wrap_powershell(rest)
        end

        -- 2. Unified short aliases (ls, ll, ff, gs, ...)
        local fn = cmd_map[lower]
        if fn then
            return fn(rest or "")
        end

        -- 3. Automatic PowerShell Verb-Noun cmdlet detection (e.g. Get-Process, Test-Path, Invoke-WebRequest)
        local verb = lower:match("^([a-z]+)%-[a-z][a-z0-9]+$")
        if verb and ps_verbs[verb] then
            return wrap_powershell(trimmed)
        end

        -- 4. PowerShell variable / expression starting with $ (e.g. $env:PATH, $PSVersionTable)
        if trimmed:sub(1, 1) == "$" then
            return wrap_powershell(trimmed)
        end
    end)
end
