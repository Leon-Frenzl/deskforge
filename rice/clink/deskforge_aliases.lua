-- DeskForge unified commands for cmd.exe via Clink (matching PowerShell aliases)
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
}

if clink and clink.onfilterinput then
    clink.onfilterinput(function(line)
        local cmd, rest = line:match("^%s*(%S+)%s*(.*)$")
        if not cmd then return end
        local fn = cmd_map[cmd:lower()]
        if fn then
            return fn(rest or "")
        end
    end)
end
