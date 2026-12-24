#!/bin/sh
# Prints rows. BooCode turns them into real controls.
cd "$BOOCODE_PROJECT" 2>/dev/null && git rev-parse --git-dir >/dev/null 2>&1 || {
  echo '[{"text":"This project has no Git repository","muted":true}]'
  exit 0
}
branch=$(git branch --show-current | sed 's/[\\"]/\\&/g')
changed=$(git status --porcelain | wc -l | tr -d ' ')
days=
n=13
while [ "$n" -ge 0 ]; do
  count=$(git rev-list --count --since="$((n + 1)) days ago" --until="$n days ago" HEAD 2>/dev/null || echo 0)
  days="$days${days:+,}$count"
  n=$((n - 1))
done
last=$(git log -3 --format=%s 2>/dev/null | cut -c1-70 | sed 's/[\\"]/\\&/g; s/	/ /g; s/.*/,{"text":"&","muted":true}/')
cat <<ROWS
[{"title":"${branch:-No branch}","note":"$changed changed files"},
 {"chart":[$days],"label":"Commits, 14 days"},
 {"title":"Latest"}$last,
 {"button":"Write a commit","icon":"code","prompt":"Commit the current changes with a fitting message."}]
ROWS
