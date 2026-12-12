#!/usr/bin/env bash
# Installs shared-workspaces for this user: links its two Hyprland files into
# ~/.config/hypr, puts its blocks into hyprland.lua (lib.py says where), and
# starts a settings file from examples/config.lua if there is none.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
config=${XDG_CONFIG_HOME:-$HOME/.config}
hypr=$config/hypr

[[ -f $hypr/hyprland.lua ]] || { echo "shared-workspaces: no $hypr/hyprland.lua; is this Omarchy?" >&2; exit 1; }
command -v python3 >/dev/null || { echo "shared-workspaces: python3 is needed" >&2; exit 1; }

for name in shared-workspaces.lua shared-workspaces-keys.lua; do
  if [[ -e $hypr/$name || -L $hypr/$name ]]; then
    [[ -L $hypr/$name && $(readlink "$hypr/$name") == "$here/hypr/$name" ]] || {
      printf 'shared-workspaces: %s already belongs to another installation. Left it intact.\n' "$hypr/$name" >&2
      exit 1
    }
  fi
done
for name in shared-workspaces.lua shared-workspaces-keys.lua; do
  [[ -L $hypr/$name ]] || ln -s "$here/hypr/$name" "$hypr/$name"
done
mkdir -p "$config/shared-workspaces"
[[ -e $config/shared-workspaces/config.lua ]] || cp "$here/examples/config.lua" "$config/shared-workspaces/config.lua"
python3 "$here/lib.py" add "$hypr/hyprland.lua"

if [[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} && -z ${SHARED_WORKSPACES_NO_RELOAD:-} ]]; then
  hyprctl reload >/dev/null
  errors=$(hyprctl configerrors)
  if [[ -n ${errors//[[:space:]]/} && $errors != *"no errors"* ]]; then
    echo "shared-workspaces: Hyprland reports config errors:" >&2
    echo "$errors" >&2
    exit 1
  fi
fi
echo "shared-workspaces: installed. Every display now shares workspaces 1 to 10; Super+Shift+L locks a display to its workspace."
echo "shared-workspaces: settings in $config/shared-workspaces/config.lua"
