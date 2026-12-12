#!/usr/bin/env bash
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export HOME="$scratch" XDG_STATE_HOME="$scratch/state"
unset PBRAINCODE_HOME
export OMARCHYCODE_HOME="$scratch/local"
mkdir -p "$scratch/.local/bin" "$XDG_STATE_HOME/omarchy/current/theme"
ln -s "$(realpath "$1")" "$scratch/.local/bin/omarchycode"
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
PBRAINCODE_HOME="$scratch/alternate" "$app" settings black >/dev/null
test -f "$scratch/alternate/state.db"
test -f "$scratch/local/state.db"
"$app" settings | jq -e '.theme == "system"' >/dev/null
PBRAINCODE_HOME="$scratch/alternate" "$app" settings | jq -e '.theme == "black"' >/dev/null
mkdir -p "$scratch/testbin" "$scratch/account"
cat > "$scratch/testbin/codex" <<'PROVIDER'
#!/usr/bin/env bash
set -eu
test "$CODEX_HOME" = "$EXPECTED_HOME"
test -z "${OPENAI_API_KEY+x}${ANTHROPIC_API_KEY+x}${CODEX_API_KEY+x}"
cat
PROVIDER
chmod +x "$scratch/testbin/codex"
"$app" account Separate Codex "$scratch/account" >/dev/null
thread=$("$app" new 1 Separate)
reply=$(EXPECTED_HOME="$scratch/account" PATH="$scratch/testbin:$PATH" OPENAI_API_KEY=fixture ANTHROPIC_API_KEY=fixture CODEX_API_KEY=fixture "$app" send "$thread" hello)
test "$reply" = hello
mkdir "$scratch/second"
"$app" account Other Codex "$scratch/second" >/dev/null
other=$("$app" new 1 Other)
EXPECTED_HOME="$scratch/second" CODEX_HOME="$scratch/account" PATH="$scratch/testbin:$PATH" \
  "$app" send "$other" second >"$scratch/other"
grep -qx second "$scratch/other"
EXPECTED_HOME="$scratch/account" CODEX_HOME="$scratch/second" PATH="$scratch/testbin:$PATH" \
  "$app" send "$thread" again >"$scratch/first"
grep -qx again "$scratch/first"
mv "$scratch/account" "$scratch/unavailable"
if PATH="$scratch/testbin:$PATH" "$app" send "$thread" retry >"$scratch/reply" 2>"$scratch/error"; then
  exit 1
fi
grep -q 'account directory is unavailable' "$scratch/error"
