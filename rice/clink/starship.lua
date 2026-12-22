-- DeskForge Starship prompt for Windows Command Prompt (cmd.exe via Clink)
local p = io.popen('starship init cmd 2>nul')
if p then
    local script = p:read("*a")
    p:close()
    if script and #script > 0 then
        local fn = load(script)
        if fn then fn() end
    end
end
