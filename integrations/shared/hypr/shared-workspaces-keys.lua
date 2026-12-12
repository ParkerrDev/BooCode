-- shared-workspaces' keys, on top of Omarchy's: the window keys and the arrows
-- for one row of workspaces shared by every display. Loaded after Omarchy's
-- own bindings (install.sh puts its require at the end of hyprland.lua), so
-- the keys it takes over are unbound first. Without the module itself (an
-- o.workspaces of its own), none of this applies.
if not (o.workspaces and o.workspaces.toggle_lock) then return end

-- Super+Shift+number sends the window to that workspace and stays where
-- it is. Omarchy's own goes along with the window; its silent one, on
-- Super+Shift+Alt+number, is left as it is.
for slot = 1, 10 do
  local key = "code:" .. tostring(slot + 9)
  hl.unbind("SUPER + SHIFT + " .. key)
  o.bind(
    "SUPER + SHIFT + " .. key,
    "Move window to workspace " .. slot .. " and stay",
    o.workspaces.move_window(slot, false)
  )
end

-- Super+Shift+L locks the focused display to the workspace it shows, so
-- nothing switches it, or frees it again. A right click on a number in the
-- bar does the same for that workspace on that display.
o.bind("SUPER + SHIFT + L", "Lock this display to its workspace, or free it", o.workspaces.toggle_lock())


-- Super+Left and Super+Right go to the screen on that side when there is one,
-- and otherwise through the workspaces, in the order the bar has them: the
-- numbers from left to right, and Windows (passthru's workspace, while Windows
-- is up) to the left of 1, where its button stands.
--
-- Omarchy has these two keys move the focus to the window on that side, and
-- they still do: only when no window of this workspace lies further that way
-- does the focus leave it. It then goes to the screen on that side, and with
-- none there, to the next workspace. With one window to a workspace, that is
-- every time. Up and down are as they were.
--
-- They work from inside Windows too, where no other key does (dont_inhibit),
-- so there the Windows key with an arrow no longer reaches Windows itself.
--
-- Workspaces form one global row across all monitors. The named Windows
-- workspace stays immediately to the left of workspace 1 while it exists.
local windows_workspace = "windows"

-- Whether a window of this workspace lies further to that side than the one
-- that has the focus. A workspace with a window in full screen shows no other.
local function window_beside(direction)
  local focused = hl.get_active_window()
  local here = hl.get_active_workspace()
  if not focused or not here or here.has_fullscreen then
    return false
  end
  local left, right = focused.at.x, focused.at.x + focused.size.x
  for _, other in ipairs(hl.get_workspace_windows(here.id)) do
    if other.address ~= focused.address and other.mapped and not other.hidden then
      if direction == "l" and other.at.x + other.size.x <= left + 1 then
        return true
      end
      if direction == "r" and other.at.x >= right - 1 then
        return true
      end
    end
  end
  return false
end

local function workspace_step(direction)
  if window_beside(direction) then
    hl.dispatch(hl.dsp.focus({ direction = direction }))
    return
  end
  -- A screen on that side comes before the next workspace. The TV's own
  -- output, which OpenAir creates to draw the stream on, is one of them: the
  -- keys go to it, and its workspace can be worked in while it goes out.
  local screen = hl.get_monitor(direction)
  local current = hl.get_active_monitor()
  if screen and (not current or screen.name ~= current.name) then
    hl.dispatch(hl.dsp.focus({ monitor = screen.name }))
    return
  end
  local here = hl.get_active_workspace()
  if not here then
    return
  end
  if here.name == windows_workspace then
    -- Nothing is left of Windows; 1 is to its right.
    if direction == "r" then
      o.workspaces.focus(1)()
    end
    return
  end
  if here.id < 1 then
    -- Some other workspace with a name: it has no place in the row.
    return
  end
  local target = here.id + (direction == "l" and -1 or 1)
  if target < 1 then
    -- Only while Windows has a screen to go to: this key never starts it.
    if hl.get_workspace("name:" .. windows_workspace) then
      hl.dispatch(hl.dsp.focus({ workspace = "name:" .. windows_workspace }))
    end
  else
    -- Leave workspaces currently visible on other monitors alone.
    local visible = {}
    for _, monitor in ipairs(hl.get_monitors()) do
      if monitor.active_workspace then visible[monitor.active_workspace.id] = true end
    end
    -- The row is 1 to 10: past 10 there is nothing (11 would show as a
    -- second 1 on the bars).
    local last = o.workspaces.slots or 10
    local steps = 0
    while visible[target] and steps < last do
      target = target + (direction == "l" and -1 or 1)
      steps = steps + 1
    end
    if target < 1 or target > last or visible[target] then return end
    local step = o.workspaces.bring or o.workspaces.focus
    step(target)()
  end
end

hl.unbind("SUPER + LEFT")
hl.unbind("SUPER + RIGHT")
o.bind("SUPER + LEFT", "The window on the left (or the screen, then the workspace)", function()
  workspace_step("l")
end, { dont_inhibit = true })
o.bind("SUPER + RIGHT", "The window on the right (or the screen, then the workspace)", function()
  workspace_step("r")
end, { dont_inhibit = true })



-- The tiled window on a workspace nearest the side a window comes in from:
-- the leftmost when it comes in moving right, and so on.
local function edge_window(workspace_id, direction, skip)
  local best, best_key
  for _, other in ipairs(hl.get_workspace_windows(workspace_id)) do
    if other.address ~= skip and other.mapped and not other.hidden and not other.floating then
      local key = direction == "r" and other.at.x
        or direction == "l" and -(other.at.x + other.size.x)
        or direction == "d" and other.at.y
        or -(other.at.y + other.size.y)
      if not best_key or key < best_key then best, best_key = other, key end
    end
  end
  return best
end

-- Put a window onto another workspace (on the next monitor or this one) on
-- the side it comes in from. Left alone, dwindle splits whatever window had
-- focus there, and force_split = 2 puts the newcomer right or below it, so a
-- window moved right could land at the far end.
local function move_into(window, workspace_id, direction)
  local edge = edge_window(workspace_id, direction, window.address)
  local before = hl.get_config("dwindle:force_split") or 2
  if edge then hl.dispatch(hl.dsp.focus({ window = "address:" .. edge.address })) end
  hl.config({ dwindle = { force_split = (direction == "r" or direction == "d") and 1 or 2 } })
  hl.dispatch(hl.dsp.window.move({ workspace = tostring(workspace_id), follow = true, window = "address:" .. window.address }))
  hl.config({ dwindle = { force_split = before } })
end

-- Move, rather than swap: empty monitors and empty workspaces are destinations too.
local function move_direction(direction)
  local window = hl.get_active_window()
  local workspace = hl.get_active_workspace()
  if not window or not workspace then return end
  if window.floating then
    local dx = direction == "l" and -80 or direction == "r" and 80 or 0
    local dy = direction == "u" and -80 or direction == "d" and 80 or 0
    hl.dispatch(hl.dsp.window.move({ x = dx, y = dy, relative = true }))
    return
  end
  for _, other in ipairs(hl.get_workspace_windows(workspace.id)) do
    if other.address ~= window.address and other.mapped and not other.hidden then
      local beside = (direction == "l" and other.at.x + other.size.x <= window.at.x + 1)
        or (direction == "r" and other.at.x >= window.at.x + window.size.x - 1)
        or (direction == "u" and other.at.y + other.size.y <= window.at.y + 1)
        or (direction == "d" and other.at.y >= window.at.y + window.size.y - 1)
      if beside then
        hl.dispatch(hl.dsp.window.move({ direction = direction }))
        return
      end
    end
  end
  local monitor = hl.get_monitor(direction)
  local current = hl.get_active_monitor()
  if monitor and current and monitor.name ~= current.name then
    if monitor.active_workspace then
      move_into(window, monitor.active_workspace.id, direction)
    else
      hl.dispatch(hl.dsp.window.move({ monitor = monitor.name, follow = true }))
    end
    return
  end
  if workspace.id < 1 then return end
  -- A locked display keeps its workspace: the window stays.
  if current and o.workspaces.locked and o.workspaces.locked(current.name) then return end
  local step = (direction == "l" or direction == "u") and -1 or 1
  local target = workspace.id + step
  local visible = {}
  for _, output in ipairs(hl.get_monitors()) do
    if output.active_workspace then visible[output.active_workspace.id] = true end
  end
  while visible[target] do target = target + step end
  if target >= 1 then
    move_into(window, target, direction)
  end
end
for key, direction in pairs({ LEFT = "l", RIGHT = "r", UP = "u", DOWN = "d" }) do
  o.rebind("SUPER + SHIFT + " .. key, "Move window " .. direction .. " across tiles, monitors or workspaces", function()
    move_direction(direction)
  end)
end
