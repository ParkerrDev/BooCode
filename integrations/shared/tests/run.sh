#!/bin/bash
# Runs the tests against stand-ins for Hyprland: nothing on the desktop, and
# no file of the live session, is touched.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

printf 'return { home = "desc:Tianma Microelectronics Ltd. TL160ADMP16-0" }\n' >"$work/config.lua"
SHARED_WORKSPACES_CONFIG=$work/config.lua \
  HYPR_WORKSPACE_LOCKS=$work/locks \
  SHARED_WORKSPACES_BLOCKS=$work/blocks \
  lua tests/shared-workspaces.lua .

# Without settings there is no home display, and no rule for workspace 1.
SHARED_WORKSPACES_CONFIG=$work/none.lua \
  HYPR_WORKSPACE_LOCKS=$work/locks2 \
  SHARED_WORKSPACES_BLOCKS=$work/blocks2 \
  lua -e '
    package.loaded["default.hypr.helpers"] = true
    o = { bind_expressions = {} }
    hl = { workspace_rule = function() error("no home, no rule") end, get_monitors = function() return {} end,
           on = function() end }
    local m = dofile("hypr/shared-workspaces.lua")
    assert(m.home == nil and o.workspaces == m)
    print("PASS: no settings, no home display")'

lua tests/keys.lua .
bash -n install.sh uninstall.sh
tests/install.sh
