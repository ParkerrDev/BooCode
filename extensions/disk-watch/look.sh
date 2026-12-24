#!/bin/sh
free=$(df -Pk "$HOME" | awk 'NR==2 {print int($4 / 1048576)}')
below=${SETTING_BELOW:-15}
mkdir -p data
if [ "$free" -ge "$below" ]; then
  rm -f data/told
  echo "$free GB free"
  exit 0
fi
# Once for each time it gets full, not every half hour.
if [ ! -e data/told ]; then
  text="$free GB left. BooCode's Storage page shows what can go."
  if command -v notify-send >/dev/null; then notify-send -a BooCode "The disk is nearly full" "$text"
  elif command -v osascript >/dev/null; then osascript -e "display notification \"$text\" with title \"The disk is nearly full\""
  fi
  touch data/told
fi
echo "Only $free GB free"
