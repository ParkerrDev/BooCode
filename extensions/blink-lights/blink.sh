#!/bin/sh
# Blinks and puts every light back as it was. Done is 2, needs you 4, failed 6.
case "$BOOCODE_EVENT" in
  needs-you) times=4 color=yellow ;;
  turn-failed) times=6 color=red ;;
  *) times=2 color=blue ;;
esac

# One blink at a time: a second one would take a dark keyboard for the normal.
mkdir -p data
lock=data/blinking
if [ -d "$lock" ] && [ -n "$(find "$lock" -maxdepth 0 -mmin +1)" ]; then rmdir "$lock"; fi
mkdir "$lock" 2>/dev/null || exit 0
back=
led=
restore() {
  [ -z "$led" ] || brightnessctl -q -d "$led" set "$back"
  rmdir "$lock" 2>/dev/null
}
trap restore EXIT
trap 'exit 1' INT TERM

if [ "$SETTING_LIGHTS" = 1 ] && command -v openair-home-api >/dev/null; then
  openair-home-api "{\"action\":\"attention_pulse\",\"color\":\"$color\",\"blinks\":$times}" >/dev/null 2>&1 &
fi
if [ -n "$SETTING_COMMAND" ]; then
  sh -c "$SETTING_COMMAND" >/dev/null 2>&1 &
fi

if [ "$SETTING_KEYBOARD" = 1 ] && command -v brightnessctl >/dev/null; then
  for path in /sys/class/leds/*kbd_backlight*; do
    [ -r "$path/brightness" ] || continue
    name=${path##*/}
    most=$(cat "$path/max_brightness")
    back=$(cat "$path/brightness")
    led=$name
    n=0
    while [ "$n" -lt "$times" ]; do
      # Off and on, starting with whichever is not there now.
      if [ "$back" -gt 0 ]; then first=0 last=$most; else first=$most last=0; fi
      brightnessctl -q -d "$led" set "$first"; sleep 0.18
      brightnessctl -q -d "$led" set "$last"; sleep 0.18
      n=$((n + 1))
    done
    break
  done
fi
wait
