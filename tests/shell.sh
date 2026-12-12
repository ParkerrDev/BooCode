#!/usr/bin/env bash
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export HOME="$scratch" XDG_STATE_HOME="$scratch/state"
export OMARCHYCODE_HOME="$scratch/local"
mkdir -p "$scratch/.local/bin" "$XDG_STATE_HOME/omarchy/current/theme"
ln -s "$PWD/$1" "$scratch/.local/bin/omarchycode"
app="$scratch/.local/bin/omarchycode"
theme="$XDG_STATE_HOME/omarchy/current/theme/colors.toml"
printf 'accent = "#a4c166"\n' > "$theme"
omarchy/theme-icon
icon="$HOME/.local/share/icons/hicolor/scalable/apps/omarchycode.svg"
grep -q '#a4c166' "$icon"
printf 'accent = "#fa7405"\n' > "$theme"
omarchy/theme-icon
grep -q '#fa7405' "$icon"
grep -q '#ffffff' "$icon"
cat > "$scratch/capture" <<'CAPTURE'
#!/usr/bin/env bash
printf '%s\n' "$@"
CAPTURE
chmod +x "$scratch/capture"
sed "s|/usr/bin/omarchy-notification-send|$scratch/capture|" omarchy/crash/omarchy-notification-send > "$scratch/route"
check_route() {
  local expected=$1
  shift
  diff -u <(printf '%s\n' "$expected") <(bash "$scratch/route" "$@")
}
check_route "$(printf '%s\n' 'Crash report' Diagnose --exec "$app" diagnose 843)" \
  'Crash report' Diagnose --exec omarchy-agent-crash 843 'app --test' '/bin/file name' 11
check_route $'other\n--exec\nkeep' other --exec keep
check_route $'--exec\nomarchy-agent-crash\nx\napp\npath\n11' --exec omarchy-agent-crash x app path 11
echo '{"schema_version":1,"id":"probe","params":{},"action":"activity"}' | openair/adapter/activity | jq -e '.ok and .result == {"running":0,"threads":0}' >/dev/null
