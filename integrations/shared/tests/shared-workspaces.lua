-- The real module against a stand-in for Hyprland; tests/run.sh points its
-- settings, lock file and blocks file at files of its own.
local root = arg[1] or "."
local dispatched = {}
local laptop = { name = "eDP-2", description = "Tianma Microelectronics Ltd. TL160ADMP16-0", active_workspace = { id = 1 } }
local tv = { name = "HEADLESS-OPENAIR", description = "", active_workspace = { id = 10 } }
local monitors = { laptop, tv }
local current = laptop
local existing = { ["1"] = true, ["4"] = true, ["10"] = true }
local previous = { reconcile = function() error("old monitor allocator ran") end }
package.loaded["default.hypr.helpers"] = true
package.loaded["default.hypr.monitor-workspaces"] = previous
o = { bind_expressions = {} }
hl = {
  workspace_rule = function(spec) assert(spec.workspace == "1" and spec.persistent) end,
  get_monitors = function() return monitors end,
  get_active_monitor = function() return current end,
  get_monitor = function(name)
    if name == nil then error("get_monitor requires a selector; use get_active_monitor") end
    for _, monitor in ipairs(monitors) do if monitor.name == name then return monitor end end
  end,
  get_workspace = function(name) return existing[name] end,
  dispatch = function(value) dispatched[#dispatched + 1] = value end,
  on = function() end,
  exec_cmd = function(cmd) dispatched[#dispatched + 1] = { action = "exec", cmd = cmd } end,
  dsp = {
    focus = function(spec) return { action = "focus", spec = spec } end,
    workspace = { move = function(spec) return { action = "move", spec = spec } end },
  },
}
local workspaces = dofile(root .. "/hypr/shared-workspaces.lua")
assert(workspaces.home == "desc:" .. laptop.description, "the home display comes from the settings file")
local function read(path)
  local file = assert(io.open(path))
  local text = file:read("a"); file:close(); return text
end
assert(read(os.getenv("HYPR_WORKSPACE_LOCKS")) == "", "the lock file is there, empty, from the start")
assert(read(os.getenv("SHARED_WORKSPACES_BLOCKS")) ==
  "0\tHEADLESS-OPENAIR\tHEADLESS-OPENAIR\n0\teDP-2\t" .. laptop.description .. "\n",
  "Omarchy's blocks file puts every display on the first block")
workspaces.focus(10)()
assert(#dispatched == 1 and dispatched[1].spec.monitor == tv.name, "selecting a visible workspace focuses its monitor without moving it")
dispatched = {}
workspaces.focus(4)()
assert(#dispatched == 1 and dispatched[1].action == "focus" and dispatched[1].spec.workspace == "4",
  "a hidden workspace is focused in place, never moved to the requesting monitor")
dispatched = {}
workspaces.focus(5)()
assert(#dispatched == 2 and dispatched[2].action == "focus" and dispatched[2].spec.workspace == "5",
  "a new workspace is created on the focused monitor")
dispatched = {}
workspaces.focus(4, tv.name)()
assert(#dispatched == 1 and dispatched[1].spec.workspace == "4" and dispatched[1].spec.monitor == nil,
  "a bar click on another monitor cannot take an existing workspace")
dispatched = {}
workspaces.focus(5, tv.name)()
assert(dispatched[1].spec.monitor == tv.name, "a new workspace uses the explicitly selected monitor")
dispatched = {}
workspaces.focus(4, "disconnected")()
assert(#dispatched == 0, "a disconnected monitor is a no-op")
local ids = workspaces.identities()
assert(ids[laptop.name] == laptop.description and ids[tv.name] == tv.name)
dispatched = {}
current = tv
laptop.active_workspace.id = 3
workspaces.focus(1)()
assert(#dispatched == 1 and dispatched[1].action == "focus" and dispatched[1].spec.workspace == "1",
  "the existing laptop workspace is focused without moving it")
dispatched = {}
existing["1"] = nil
workspaces.focus(1)()
assert(dispatched[1].spec.monitor == laptop.name and dispatched[2].spec.workspace == "1",
  "a missing workspace 1 is recreated on the laptop")
existing["1"] = true
current = laptop
laptop.active_workspace.id = 1
monitors = { { name = "DP-2", description = laptop.description }, laptop, tv }
ids = workspaces.identities()
assert(ids["DP-2"] ~= ids[laptop.name], "identical display descriptions remain distinct")
previous.reconcile()
assert(o.workspaces == workspaces and package.loaded["default.hypr.monitor-workspaces"] == workspaces,
  "reloads must not restore the old per-monitor workspace allocator")

-- Locks, against a file of the test's own.
monitors = { laptop, tv }
current = laptop
laptop.active_workspace.id = 1
tv.active_workspace.id = 10
workspaces.lock_file = os.tmpname()
workspaces.locks = {}
local function read_locks()
  local file = assert(io.open(workspaces.lock_file))
  local text = file:read("a"); file:close(); return text
end
workspaces.toggle_lock()()
assert(workspaces.locks[laptop.name] == 1 and read_locks() == "eDP-2 1\n", "the key locks the focused display to what it shows")
dispatched = {}
workspaces.focus(5)()
assert(dispatched[1].spec.monitor == tv.name and dispatched[2].spec.workspace == "5",
  "a new workspace asked for on a locked display opens on a free one")
dispatched = {}
existing["4"] = { monitor = laptop }
workspaces.focus(4)()
assert(dispatched[1].action == "move" and dispatched[1].spec.monitor == tv.name and dispatched[3].spec.workspace == "4",
  "a workspace hidden on a locked display is brought to a free one")
dispatched = {}
workspaces.focus(1)()
assert(#dispatched == 1 and dispatched[1].spec.monitor == laptop.name, "the locked workspace itself is still reached")
dispatched = {}
laptop.active_workspace.id = 3
workspaces.enforce()
assert(dispatched[#dispatched].spec.workspace == "1", "anything else that switches a locked display is put back")
laptop.active_workspace.id = -1337
dispatched = {}
workspaces.enforce()
assert(#dispatched == 0, "a named workspace, such as the agents', may be looked at on a locked display")
existing["1"] = { monitor = laptop }
workspaces.focus(1)()
assert(dispatched[#dispatched].spec.workspace == "1" and dispatched[#dispatched - 1].spec.monitor == laptop.name,
  "the locked workspace behind it comes back where it is locked")
existing["1"] = true
laptop.active_workspace.id = 1
-- A step brings a hidden workspace to this display; a locked one goes as a
-- number key would.
current = tv
existing["4"] = { monitor = laptop }
dispatched = {}
workspaces.bring(4)()
assert(dispatched[1].action == "move" and dispatched[1].spec.monitor == tv.name and dispatched[#dispatched].spec.workspace == "4",
  "a step brings the hidden workspace to the display it is taken on")
current = laptop
dispatched = {}
workspaces.bring(4)()
assert(dispatched[1].spec.monitor == tv.name, "on a locked display a step goes to a free one, as a number key does")
dispatched = {}
current = tv
workspaces.locks[tv.name] = 10
workspaces.move_to_monitor(laptop.name)()
assert(#dispatched == 1 and dispatched[1].action == "exec", "a locked display's workspace is not moved away")
workspaces.locks[tv.name] = nil
current = laptop
dispatched = {}
workspaces.toggle_lock(10, laptop.name)()
assert(workspaces.locks[tv.name] == 10 and workspaces.locks[laptop.name] == 1 and #dispatched == 0,
  "a right click on a number another display shows locks it there")
workspaces.toggle_lock(1, tv.name)()
assert(workspaces.locks[laptop.name] == nil, "a right click on a locked number frees it")
dispatched = {}
workspaces.toggle_lock(4, laptop.name)()
assert(workspaces.locks[laptop.name] == 4 and dispatched[#dispatched].spec.workspace == "4",
  "a right click on a hidden number shows it on that display and locks it")
monitors = { laptop }
workspaces.enforce()
local tv_lock = workspaces.locks[tv.name]
assert(tv_lock ~= nil and workspaces.locks[laptop.name] == 4,
  "a display that is not there keeps its lock for when it comes back")
os.remove(workspaces.lock_file)
print("PASS: visible and hidden workspace ownership, creation, monitor selection, identities and locks")
