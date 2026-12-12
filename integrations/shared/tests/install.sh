#!/bin/bash
# install.sh and uninstall.sh against a home of their own.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
mkdir -p "$home/.config/hypr"
cat >"$home/.config/hypr/hyprland.lua" <<'LUA'
-- a user's config
dofile((os.getenv("OMARCHY_PATH") or "/usr/share/omarchy") .. "/default/hypr/bootstrap.lua")
require("hypr.shared_workspaces")
require("default.hypr.omarchy")
require("hypr.bindings")
LUA
cp "$home/.config/hypr/hyprland.lua" "$home/original.lua"
sed -i '/shared_workspaces/d' "$home/original.lua"
run() { HOME=$home XDG_CONFIG_HOME= XDG_STATE_HOME= XDG_RUNTIME_DIR=$home HYPRLAND_INSTANCE_SIGNATURE= "$@" >/dev/null; }
fail() { echo "FAIL: $*" >&2; exit 1; }

run "$here/install.sh"
cp "$home/.config/hypr/hyprland.lua" "$home/first.lua"
run "$here/install.sh"
diff -u "$home/first.lua" "$home/.config/hypr/hyprland.lua" || fail "repeat install changed layout"
lua=$home/.config/hypr/hyprland.lua
[[ $(grep -c '^-- >>> shared-workspaces' "$lua") == 3 ]] || fail "three blocks, once each, after two installs"
grep -q 'hypr.shared_workspaces' "$lua" && fail "the older require is taken out"
order=$(grep -n 'previous_monitor_workspaces = \|bootstrap.lua\|require("hypr.shared-workspaces")\|default.hypr.omarchy\|hypr.shared-workspaces-keys' "$lua" | cut -d: -f1 | tr '\n' ' ')
read -r a b c d e <<<"$order"
(( a < b && b < c && c < d && d < e )) || fail "before bootstrap, after it, before the defaults, keys last ($order)"
[[ -L $home/.config/hypr/shared-workspaces.lua && -L $home/.config/hypr/shared-workspaces-keys.lua ]] || fail "links"
[[ -f $home/.config/shared-workspaces/config.lua ]] || fail "a settings file to start from"

run "$here/uninstall.sh"
diff -u "$home/original.lua" "$lua" || fail "uninstall gives back the config as it was, less the older line"
[[ ! -e $home/.config/hypr/shared-workspaces.lua ]] || fail "links gone"
[[ -f $home/.config/shared-workspaces/config.lua ]] || fail "settings kept"
echo "PASS: install twice, block order, older line, uninstall"

ln -s "$home/original.lua" "$home/.config/hypr/shared-workspaces.lua"
if run "$here/install.sh" 2>/dev/null || run "$here/uninstall.sh" 2>/dev/null; then
  fail "refuse conflicting installation"
fi
[[ $(readlink "$home/.config/hypr/shared-workspaces.lua") == "$home/original.lua" ]] || fail "foreign link changed"
diff -u "$home/original.lua" "$lua" || fail "conflicting installation changed user config"
echo "PASS: foreign installations preserved"
