-- shared-workspaces: one set of workspaces, 1 to 10, shared by every display,
-- in place of Omarchy's own (each display a block of ten of its own). Super+3
-- is workspace 3 wherever it is: shown, it is focused where it is; hidden, it
-- comes up where it was; new, it opens on the display that asked. A display
-- can be locked to the workspace it shows (Super+Shift+L, or a right click on
-- the number in a bar that knows of it), and nothing then switches it.
--
-- Settings, all optional, in ~/.config/shared-workspaces/config.lua, a file
-- that returns a table:
--   home   the display workspace 1 always lives on, as Hyprland names a
--          monitor ("desc:Make Model Serial" or a connector such as "eDP-1");
--          without it workspace 1 goes where it is asked for, like the rest
--
-- Loaded before Omarchy's defaults (install.sh puts it there), it stands in
-- for default.hypr.monitor-workspaces, so Omarchy's bindings call this. It
-- also keeps Omarchy's monitor-workspaces state file saying every display is
-- on the first block, so Omarchy's own bar, and any bar that reads that file,
-- numbers them all 1 to 10.
require("default.hypr.helpers")

local home_dir = os.getenv("HOME") or ""
local config_home = os.getenv("XDG_CONFIG_HOME") or (home_dir .. "/.config")
local state_home = os.getenv("XDG_STATE_HOME") or (home_dir .. "/.local/state")

local function settings()
  local path = os.getenv("SHARED_WORKSPACES_CONFIG") or (config_home .. "/shared-workspaces/config.lua")
  local file = io.open(path, "r")
  if not file then return {} end
  file:close()
  local ok, value = pcall(dofile, path)
  if ok and type(value) == "table" then return value end
  return {}
end

local M = { slots = 10, settings = settings() }
local identities = {}
function M.identities()
  local monitors, result, taken = hl.get_monitors(), {}, {}
  table.sort(monitors, function(a, b) return a.name < b.name end)
  for _, monitor in ipairs(monitors) do
    local description = monitor.description or ""
    local base = description ~= "" and description or monitor.name
    local identity = identities[monitor.name]
    if not identity or identity:gsub(" #%d+$", "") ~= base or taken[identity] then
      identity = base
      local n = 1
      while taken[identity] do n = n + 1; identity = base .. " #" .. n end
    end
    result[monitor.name], taken[identity] = identity, true
  end
  identities = result
  return result
end

local function action(fn, expression)
  o.bind_expressions[fn] = expression
  return fn
end

local function literal(value)
  if value == nil then
    return "nil"
  end
  return string.format("%q", value)
end

-- The home display, if one is set: workspace 1 lives there and never moves.
M.home = type(M.settings.home) == "string" and M.settings.home ~= "" and M.settings.home or nil
if M.home then
  hl.workspace_rule({ workspace = "1", monitor = M.home, default = true, persistent = true })
end

local function home_monitor()
  if not M.home then return nil end
  for _, monitor in ipairs(hl.get_monitors()) do
    if ("desc:" .. (monitor.description or "")) == M.home or monitor.name == M.home then return monitor end
  end
end

-- Omarchy's bar reads which block of ten each display has from this file
-- (default/hypr/monitor-workspaces.lua writes it); here every display has the
-- first. Written in place, so a bar watching the file sees the change.
M.blocks_file = os.getenv("SHARED_WORKSPACES_BLOCKS") or (state_home .. "/omarchy/monitor-workspaces")
function M.write_blocks()
  local lines = {}
  for connector, identity in pairs(M.identities()) do
    lines[#lines + 1] = "0\t" .. connector .. "\t" .. identity .. "\n"
  end
  -- Hyprland can answer with no monitors for a moment (while one is added
  -- or taken away): an empty file then would tell every bar it has no
  -- block, and each would guess one from what it shows (2026-11-27: the
  -- Mac's screen, on 11, took itself for a block of its own).
  if #lines == 0 then return end
  table.sort(lines)
  local text = table.concat(lines)
  local current = io.open(M.blocks_file, "r")
  if current then
    local before = current:read("a")
    current:close()
    if before == text then return end
  end
  local file = io.open(M.blocks_file, "w")
  if not file then return end
  file:write(text)
  file:close()
end

-- Locks: a display held on one workspace, and that workspace held on it.
-- Super+Shift+L locks the focused display to what it shows, or frees it; a
-- right click on a number in a bar that knows of locks (Vetro's) does the same
-- for that workspace. While a display is locked nothing switches it: a
-- workspace asked for there opens on a display that is free. The locks are
-- kept in a file under XDG_RUNTIME_DIR, one "MONITOR ID" a line, so a config
-- reload keeps them and a bar can draw them; a new login starts with none.
-- The file is there, empty, from the start: its being there tells a bar that
-- locks can be made.
M.lock_file = os.getenv("HYPR_WORKSPACE_LOCKS") or ((os.getenv("XDG_RUNTIME_DIR") or "/tmp") .. "/hypr-workspace-locks")
M.locks = {}

local function load_locks()
  local file = io.open(M.lock_file, "r")
  if not file then return end
  for line in file:lines() do
    local name, id = line:match("^(%S+)%s+(-?%d+)%s*$")
    if name then M.locks[name] = tonumber(id) end
  end
  file:close()
end

local function save_locks()
  local names = {}
  for name in pairs(M.locks) do names[#names + 1] = name end
  table.sort(names)
  local file = io.open(M.lock_file .. ".new", "w")
  if not file then return end
  for _, name in ipairs(names) do file:write(name, " ", tostring(M.locks[name]), "\n") end
  file:close()
  os.rename(M.lock_file .. ".new", M.lock_file)
end

local function notify(text)
  hl.exec_cmd("notify-send -a Workspaces -t 2500 " .. string.format("%q", text))
end

-- A display a workspace may go to: the preferred one while it is free,
-- otherwise the first free one, a real screen before a stand-in output.
local function free_monitor(preferred)
  if preferred and not M.locks[preferred.name] then return preferred end
  local best, best_headless
  for _, monitor in ipairs(hl.get_monitors()) do
    if not M.locks[monitor.name] then
      local headless = monitor.name:find("^HEADLESS") ~= nil
      if not best or (best_headless and not headless) then best, best_headless = monitor, headless end
    end
  end
  return best
end

local function shown_on(slot)
  for _, monitor in ipairs(hl.get_monitors()) do
    if monitor.active_workspace and monitor.active_workspace.id == slot then return monitor end
  end
end

-- Show a workspace on that display, bringing it from wherever it is hidden.
local function show_on(slot, monitor)
  local existing = hl.get_workspace(tostring(slot))
  local owner = existing and type(existing) ~= "boolean" and existing.monitor or nil
  if existing and owner and owner.name ~= monitor.name then
    hl.dispatch(hl.dsp.workspace.move({ workspace = tostring(slot), monitor = monitor.name }))
  end
  hl.dispatch(hl.dsp.focus({ monitor = monitor.name }))
  hl.dispatch(hl.dsp.focus({ workspace = tostring(slot) }))
end

-- Existing workspaces stay on their screens even while hidden. Selection
-- focuses them there; only a new workspace uses the requesting monitor.
-- Workspace 1 stays on its home display, if one is set. A locked display is never
-- switched: what would show there opens on a free one.
function M.focus(slot, monitor_name)
  return action(function()
    local target = monitor_name and hl.get_monitor(monitor_name) or hl.get_active_monitor()
    if monitor_name and not hl.get_monitor(monitor_name) then return end
    if not target then return end
    local visible = shown_on(slot)
    if visible then
      hl.dispatch(hl.dsp.focus({ monitor = visible.name }))
      return
    end
    local existing = hl.get_workspace(tostring(slot))
    if existing then
      local owner = type(existing) ~= "boolean" and existing.monitor or nil
      -- The locked one itself, behind a named workspace looked at there, is
      -- shown where it is locked.
      if owner and M.locks[owner.name] == slot then
        show_on(slot, owner)
        return
      end
      if owner and M.locks[owner.name] then
        local free = free_monitor(target)
        if not free then return notify("Every display is locked") end
        show_on(slot, free)
        return
      end
      hl.dispatch(hl.dsp.focus({ workspace = tostring(slot) }))
      return
    end
    local home = slot == 1 and home_monitor()
    if home then target = home end
    if M.locks[target.name] then
      target = free_monitor(nil)
      if not target then return notify("Every display is locked") end
    end
    hl.dispatch(hl.dsp.focus({ monitor = target.name }))
    hl.dispatch(hl.dsp.focus({ workspace = tostring(slot) }))
  end, "o.workspaces.focus(" .. slot .. (monitor_name and ", " .. literal(monitor_name) or "") .. ")")
end

-- Super+Left and Super+Right step through the numbers on the display that
-- has the focus: the next one comes to this display, from wherever it is
-- hidden, rather than switching the display that last had it. A locked
-- display is not switched: the step goes as a number key would.
function M.bring(slot)
  return action(function()
    local here = hl.get_active_monitor()
    if not here then return end
    if M.locks[here.name] or shown_on(slot) then
      M.focus(slot)()
      return
    end
    show_on(slot, here)
  end, "o.workspaces.bring(" .. slot .. ")")
end

function M.locked(monitor_name)
  return M.locks[monitor_name]
end

-- Lock or free. With no slot: the focused display and what it shows. With a
-- slot and a display (a right click in that display's bar): free it if it is
-- locked where it shows, otherwise show it on that display and lock it there.
function M.toggle_lock(slot, monitor_name)
  return action(function()
    local monitor = monitor_name and hl.get_monitor(monitor_name) or hl.get_active_monitor()
    if not monitor then return end
    if not slot then
      if not monitor.active_workspace then return end
      slot = monitor.active_workspace.id
    end
    local visible = shown_on(slot)
    if visible and M.locks[visible.name] == slot then
      M.locks[visible.name] = nil
      save_locks()
      return
    end
    if not visible then
      M.locks[monitor.name] = nil
      show_on(slot, monitor)
      visible = monitor
    end
    for name, id in pairs(M.locks) do
      if id == slot then M.locks[name] = nil end
    end
    M.locks[visible.name] = slot
    save_locks()
  end, "o.workspaces.toggle_lock(" .. (slot and tostring(slot) or "nil") .. (monitor_name and ", " .. literal(monitor_name) or "") .. ")")
end

-- Anything else that switches a locked display to another number (Omarchy's
-- Super+Tab, Super and the wheel, another program) is put back at once. A
-- named workspace (the agents' workspace, say) may be looked at there: the
-- lock holds the numbers, and going back finds the locked one. A locked
-- display that is not there keeps its lock for when it comes back: Hyprland
-- can answer for no display for a moment, and dropping locks then is how they
-- kept vanishing (2026-11-27). Only a right click or Super+Shift+L frees one.
local enforcing = false
function M.enforce()
  if enforcing then return end
  enforcing = true
  for name, id in pairs(M.locks) do
    local monitor = hl.get_monitor(name)
    if monitor and (not monitor.active_workspace
        or (monitor.active_workspace.id ~= id and monitor.active_workspace.id > 0)) then
      show_on(id, monitor)
    end
  end
  enforcing = false
end

load_locks()
do
  local file = io.open(M.lock_file, "r")
  if file then file:close() else save_locks() end
end
M.write_blocks()
-- Registered once for the life of this Hyprland: a config reload keeps them,
-- and they call whatever o.workspaces is by then.
if not rawget(_G, "shared_workspaces_hooked") then
  _G.shared_workspaces_hooked = true
  for _, event in ipairs({ "workspace.active", "workspace.move_to_monitor", "monitor.removed" }) do
    hl.on(event, function() if o.workspaces and o.workspaces.enforce then o.workspaces.enforce() end end)
  end
  for _, event in ipairs({ "monitor.added", "monitor.removed" }) do
    hl.on(event, function() if o.workspaces and o.workspaces.write_blocks then o.workspaces.write_blocks() end end)
  end
end

function M.move_window(slot, follow)
  return action(function()
    local window = hl.get_active_window()
    if not window then
      return
    end

    hl.dispatch(hl.dsp.window.move({
      workspace = tostring(slot),
      follow = follow ~= false,
      window = "address:" .. window.address,
    }))
  end, "o.workspaces.move_window(" .. slot .. (follow == false and ", false" or "") .. ")")
end

function M.move_to_monitor(direction)
  return action(function()
    local monitor = hl.get_monitor(direction)
    local active = hl.get_active_monitor()
    -- Workspace 1 stays on its home display.
    if M.home and active and active.active_workspace and active.active_workspace.id == 1 then return end
    -- A locked display keeps its workspace, and takes no other.
    if active and M.locks[active.name] then return notify("This display is locked") end
    if monitor and M.locks[monitor.name] then return notify("That display is locked") end
    if monitor then
      hl.dispatch(hl.dsp.workspace.move({ monitor = monitor.name }))
    end
  end, "o.workspaces.move_to_monitor(" .. literal(direction) .. ")")
end

function M.move_window_to_monitor(direction)
  return action(function()
    local monitor = hl.get_monitor(direction)
    if monitor then
      hl.dispatch(hl.dsp.window.move({ monitor = monitor.name }))
    end
  end, "o.workspaces.move_window_to_monitor(" .. literal(direction) .. ")")
end

-- The module shipped with Omarchy has already registered monitor-change
-- handlers in this live Hyprland process. Its callbacks call this table method,
-- so disabling reconciliation here prevents a reload from rebuilding blocks.
local previous = rawget(_G, "omarchy_previous_monitor_workspaces")
  or package.loaded["default.hypr.monitor-workspaces"]
if type(previous) == "table" and previous.reconcile then
  previous.reconcile = function() end
end
_G.omarchy_previous_monitor_workspaces = nil

o.workspaces = M
-- Omarchy requires this module unconditionally. Return the global helper above
-- instead of installing its per-monitor workspace allocator.
package.loaded["default.hypr.monitor-workspaces"] = M

return M
