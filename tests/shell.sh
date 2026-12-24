#!/usr/bin/env bash
set -euo pipefail
python3 -B tests/activation.py
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export HOME="$scratch" XDG_STATE_HOME="$scratch/state"
unset TASTO_HOME PBRAINCODE_HOME
export OMARCHYCODE_HOME="$scratch/local"
mkdir -p "$scratch/.local/bin" "$XDG_STATE_HOME/omarchy/current/theme"
for name in boocode p3code tasto pbraincode omarchycode; do
  ln -s "$(realpath "$1")" "$scratch/.local/bin/$name"
done
app="$scratch/.local/bin/tasto"
for name in boocode p3code tasto pbraincode omarchycode; do
  "$scratch/.local/bin/$name" help | grep -Fx 'BooCode'
done
theme="$XDG_STATE_HOME/omarchy/current/theme/colors.toml"
printf 'accent = "#a4c166"\n' > "$theme"
omarchy/theme-icon
icon="$HOME/.local/share/icons/hicolor/scalable/apps/omarchycode.svg"
grep -q '#a4c166' "$icon"
printf 'accent = "#fa7405"\n' > "$theme"
omarchy/theme-icon
grep -q '#fa7405' "$icon"
grep -q 'fill-rule="evenodd"' "$icon"
grep -q 'fill="white"' assets/icon.svg
printf 'accent = "#ffffff"\n' > "$theme"
omarchy/theme-icon
grep -q 'fill="#ffffff"' "$icon"
python3 -B tests/crash_route.py "$app"
echo '{"schema_version":1,"id":"probe","params":{},"action":"activity"}' | openair/adapter/activity | jq -e '.ok and .result == {"running":0,"threads":0}' >/dev/null
python3 tests/openair_launch.py "$app"
PBRAINCODE_HOME="$scratch/alternate" "$app" settings system >/dev/null
test -f "$scratch/alternate/state.db"
TASTO_HOME="$scratch/alternate" "$app" settings | jq -e '.theme == "system"' >/dev/null
"$scratch/.local/bin/pbraincode" settings | cmp - <("$app" settings)
"$scratch/.local/bin/omarchycode" settings | cmp - <("$app" settings)
test -f "$scratch/local/state.db"
"$app" settings | jq -e '.theme == "black"' >/dev/null
PBRAINCODE_HOME="$scratch/alternate" "$app" settings | jq -e '.theme == "system"' >/dev/null
mkdir -p "$scratch/testbin" "$scratch/account"
cp tests/provider-fixture.py "$scratch/testbin/codex"
chmod +x "$scratch/testbin/codex"
"$app" account Separate Codex "$scratch/account" >/dev/null
thread=$("$scratch/.local/bin/pbraincode" new 1 Separate)
reply=$(EXPECTED_HOME="$scratch/account" PATH="$scratch/testbin:$PATH" OPENAI_API_KEY=fixture ANTHROPIC_API_KEY=fixture CODEX_API_KEY=fixture "$app" send "$thread" hello)
test "$reply" = hello
"$scratch/.local/bin/omarchycode" messages "$thread" | cmp - <("$app" messages "$thread")
"$scratch/.local/bin/pbraincode" messages "$thread" | cmp - <("$app" messages "$thread")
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
