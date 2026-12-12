#!/usr/bin/env bash
# Takes shared-workspaces out again: its blocks from hyprland.lua, its links,
# the lock file, and the blocks file it kept for Omarchy's bar (Omarchy writes
# its own again at the reload). The settings file is left.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
config=${XDG_CONFIG_HOME:-$HOME/.config}
hypr=$config/hypr

for name in shared-workspaces.lua shared-workspaces-keys.lua; do
  [[ -L $hypr/$name && $(readlink "$hypr/$name") == "$here/hypr/$name" ]] || {
    printf 'shared-workspaces: %s is not managed by this installation. Left it intact.\n' "$hypr/$name" >&2
    exit 1
  }
done
[[ -f $hypr/hyprland.lua ]] && python3 "$here/lib.py" remove "$hypr/hyprland.lua"
for name in shared-workspaces.lua shared-workspaces-keys.lua; do
  [[ -L $hypr/$name ]] && rm "$hypr/$name"
done
rm -f "${XDG_RUNTIME_DIR:-/tmp}/hypr-workspace-locks" "${XDG_STATE_HOME:-$HOME/.local/state}/omarchy/monitor-workspaces"

if [[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} && -z ${SHARED_WORKSPACES_NO_RELOAD:-} ]]; then
  hyprctl reload >/dev/null
fi
echo "shared-workspaces: removed; Omarchy's own workspaces, a block of ten per display, are back."
