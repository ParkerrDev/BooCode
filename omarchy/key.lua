local binary = os.getenv("HOME") .. "/.local/bin/omarchycode"
local file = io.open(binary, "r")
if file then
  file:close()
  o.rebind("SUPER + SHIFT + CTRL + A", "OmarchyCode", "omarchycode open")
end
