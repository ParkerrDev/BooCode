-- The real bindings against a compositor stand-in; no desktop is touched.
local root = arg[1] or "."
local bindings, dispatched, log = {}, nil, {}
local settings = { ["dwindle:force_split"] = 2 }
local splits = {}
local window = { address = "a", at = { x = 0, y = 0 }, size = { x = 100, y = 100 } }
local workspace = { id = 1, name = "1" }
local current = { name = "laptop", active_workspace = workspace }
local adjacent = nil
local windows = { window }
-- Workspace 4, on the screen to the right: two windows side by side.
local others = {
  { address = "far", mapped = true, at = { x = 800, y = 0 }, size = { x = 400, y = 500 } },
  { address = "near", mapped = true, at = { x = 400, y = 0 }, size = { x = 400, y = 500 } },
}
local monitors = { current, { name = "TV", active_workspace = { id = 2 } } }
local dsp = setmetatable({}, { __index = function(t, k)
  local v = setmetatable({}, { __call = function(_, spec) return { kind = k, spec = spec } end,
    __index = function(_, action) return function(spec) return { kind = k .. "." .. action, spec = spec } end end })
  rawset(t, k, v); return v
end })
hl = {
  dsp = dsp, unbind = function() end,
  dispatch = function(value) dispatched = value; log[#log + 1] = value end,
  get_config = function(key) return settings[key] end,
  config = function(c)
    settings["dwindle:force_split"] = c.dwindle.force_split
    splits[#splits + 1] = c.dwindle.force_split
  end,
  get_active_window = function() return window end,
  get_active_workspace = function() return workspace end,
  get_workspace_windows = function(id) return id == 4 and others or windows end,
  get_monitor = function(direction) if direction then return adjacent end return current end,
  get_monitors = function() return monitors end,
  get_active_monitor = function() return current end,
}
o = {
  bind = function(key, _, fn) bindings[key] = fn end,
  rebind = function(key, _, fn) bindings[key] = fn end,
  workspaces = {
    move_window = function() return function() end end,
    toggle_lock = function() return function() end end,
    locked = function(name) return name == "locked" and 1 or nil end,
    focus = function(id) return function() dispatched = { kind = "workspace.focus", id = id } end end,
  },
}
dofile(root .. "/hypr/shared-workspaces-keys.lua")
bindings["SUPER + SHIFT + RIGHT"]()
assert(dispatched.spec.workspace == "3", "empty workspace is created while TV workspace is skipped")
adjacent = { name = "other" }
bindings["SUPER + SHIFT + RIGHT"]()
assert(dispatched.spec.monitor == "other", "an empty adjacent monitor is a destination")
-- A window moved onto a screen with windows lands on the near side: the
-- leftmost there takes the focus, force_split puts it left of that one, and
-- force_split is as it was after.
adjacent = { name = "right", active_workspace = { id = 4 } }
log, splits = {}, {}
bindings["SUPER + SHIFT + RIGHT"]()
assert(log[1].kind == "focus" and log[1].spec.window == "address:near", "the near window on that screen takes the focus")
assert(splits[1] == 1, "the window goes in on the left")
assert(log[2].kind == "window.move" and log[2].spec.workspace == "4", "then it moves onto that screen's workspace")
assert(settings["dwindle:force_split"] == 2, "force_split is put back")
adjacent = { name = "left", active_workspace = { id = 4 } }
log, splits = {}, {}
bindings["SUPER + SHIFT + LEFT"]()
assert(log[1].spec.window == "address:far" and splits[1] == 2, "moving left, it goes in right of the rightmost")
adjacent = { name = "other" }
-- A locked display keeps its workspace: the window does not step off it.
adjacent, current = nil, { name = "locked", active_workspace = workspace }
dispatched = nil
bindings["SUPER + SHIFT + RIGHT"]()
assert(dispatched == nil, "a window on a locked display does not take it to the next workspace")
current = { name = "laptop", active_workspace = workspace }
adjacent = { name = "other" }
windows[2] = { address = "b", mapped = true, at = { x = 100, y = 0 }, size = { x = 100, y = 100 } }
bindings["SUPER + SHIFT + RIGHT"]()
assert(dispatched.kind == "window.move" and dispatched.spec.direction == "r", "tile moves take priority over monitor moves")
window.floating = true
bindings["SUPER + SHIFT + UP"]()
assert(dispatched.spec.y == -80 and dispatched.spec.relative, "floating windows move spatially")
window = nil; dispatched = nil
bindings["SUPER + SHIFT + LEFT"]()
assert(dispatched == nil, "no active window is a no-op")

-- Super+Left/Right: the screen on that side comes before the next workspace.
window = { address = "a", at = { x = 0, y = 0 }, size = { x = 100, y = 100 } }
windows = { window }
adjacent = { name = "DP-2" }
bindings["SUPER + RIGHT"]()
assert(dispatched.kind == "focus" and dispatched.spec.monitor == "DP-2", "a screen on that side takes the focus")
adjacent = { name = "HEADLESS-OPENAIR" }
bindings["SUPER + RIGHT"]()
assert(dispatched.kind == "focus" and dispatched.spec.monitor == "HEADLESS-OPENAIR", "the TV's own output takes the focus too")
adjacent = nil
bindings["SUPER + RIGHT"]()
assert(dispatched.kind == "workspace.focus" and dispatched.id == 3, "with no screen there, the next workspace")
workspace = { id = 10, name = "10" }
dispatched = nil
bindings["SUPER + RIGHT"]()
assert(dispatched == nil, "nothing is past 10: no workspace 11 to show as a second 1")
workspace = { id = 9, name = "9" }
monitors[2].active_workspace = { id = 10 }
bindings["SUPER + RIGHT"]()
assert(dispatched == nil, "nor past 10 by skipping one another display shows")
monitors[2].active_workspace = { id = 2 }
o.workspaces.bring = function(id) return function() dispatched = { kind = "workspace.bring", id = id } end end
workspace = { id = 1, name = "1" }
bindings["SUPER + RIGHT"]()
assert(dispatched.kind == "workspace.bring" and dispatched.id == 3, "the next one is brought to this display")
windows[2] = { address = "b", mapped = true, at = { x = 100, y = 0 }, size = { x = 100, y = 100 } }
bindings["SUPER + RIGHT"]()
assert(dispatched.kind == "focus" and dispatched.spec.direction == "r", "a window on that side still takes the focus first")
print("PASS: empty workspace, visible TV, adjacent monitor, near side on arrival, locked display, tiled and floating movement, screen before workspace, TV included, stops at 10, brings the next one here")
