-- DeskForge Starship prompt for Windows Command Prompt (cmd.exe via Clink)
local adm = os.execute('fltmc >nul 2>&1')
if adm == true or adm == 0 then
    if os.setenv then os.setenv('DESKFORGE_ADMIN', '1') end
    os.execute('title ADMIN - Eingabeaufforderung')
else
    if os.setenv then os.setenv('DESKFORGE_ADMIN', nil) end
end

local p = io.popen('starship init cmd 2>nul')
if p then
    local script = p:read("*a")
    p:close()
    if script and #script > 0 then
        local fn = load(script)
        if fn then fn() end
    end
end
