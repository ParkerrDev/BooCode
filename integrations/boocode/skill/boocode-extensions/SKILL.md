---
name: boocode-extensions
description: Make, change and debug BooCode extensions - scripts that react to agents, automations, prompt filters, buttons, panels, a different look, hidden parts, routines. Use when the person wants BooCode to do, show or look like something it does not.
---

# BooCode extensions

A folder with an `extension.json` and any scripts. No build step. Any language.

1. `extensions` create with an `id` and `name`. The answer has its folder.
2. Write `extension.json` and the scripts. Run each script by hand first.
3. `extensions` on. Then list: `problem` and `failures` say what is wrong.
4. Tell the person in one line what it does and where to see it.

## extension.json

Every field but `name` is optional. Unknown fields are an error.

```json
{
  "name": "Example", "about": "One short line", "version": "1.0.0", "author": "Me",
  "needs": ["git"],
  "on": {"turn-finished": "sh done.sh"},
  "before-send": "python3 filter.py",
  "tell": "A line every agent reads with each prompt",
  "routines": [{"title": "Morning", "when": "weekdays 09:00", "prompt": "What is open?"}],
  "buttons": [{"title": "Deploy", "icon": "play", "place": "top", "run": "sh deploy.sh"}],
  "panels": [{"title": "Status", "icon": "chart", "place": "side", "run": "sh status.sh", "every": 10}],
  "look": {"colors": {"accent": "#7aa2f7"}, "corners": 6, "font": "Inter", "placeholder": "Go", "hide": ["voice"]},
  "settings": [{"key": "loud", "title": "With sound", "start": true}],
  "servers": {"notes": {"command": "node", "args": ["server.js"], "env": {"TOKEN": "$token"}}}
}
```

- `on`: app-started, turn-started, turn-finished, turn-failed, turn-stopped, needs-you, all-done.
- `before-send` gets the prompt on its input and prints the one to send.
- `when`: every 15 minutes, every 2 hours, daily 09:00, weekdays 09:00, mon,wed 18:30. A routine has `prompt` or `run`.
- `place`: side, prompt, top, sidebar, home. A button has `run` or `prompt` (words for the composer).
- `settings`: `start` true or false is a switch, text is a field, `choices` makes a list.
- A `skills/NAME/SKILL.md` in the folder reaches every agent while it is on.

Commands run in the extension's folder with `BOOCODE_EVENT`, `BOOCODE_THREAD`, `BOOCODE_TITLE`, `BOOCODE_PROVIDER`, `BOOCODE_PROJECT` (the folder), `SETTING_KEY` for each setting (a switch is 1 or 0) and `BOOCODE_EXTENSION_DATA`, the only place to write. A command that fails shows its last line to the person.

## Panels

`run` prints text, or JSON rows that become real controls:

```json
[{"title": "Build", "note": "2 min"},
 {"text": "All green", "muted": true},
 {"bar": 0.6, "label": "Disk", "note": "60%"},
 {"chart": [1, 4, 2], "label": "Newest last"},
 {"button": "Again", "icon": "refresh", "run": "sh build.sh"},
 {"switch": true, "label": "Watch", "run": "sh watch.sh"},
 {"line": [{"text": "side"}, {"text": "by side"}]},
 {"card": [{"text": "in a frame"}]}]
```

The panel is read again after a press, and every `every` seconds while it shows.

## Look

- `colors`: background, surface, sidebar, line, text, muted, accent, selection, link, error, bubble, edge.
- `hide`: pulls, issues, tasks, usage, scores, stash, voice, actions, prompts, history, refine, activity, experimental, expert.
- `icon`: activity, bell, bolt, bookmark, branch, chart, chat, check, clock, code, copy, disk, download, edit, eye, flask, folder, goal, home, key, link, list, music, palette, people, picture, pin, play, refresh, search, settings, shield, sparkle, star, stop, sun, table, trash, wand, wrench.

## Good ones

- Do one thing, stay quiet when there is nothing to say, end within seconds.
- Put back what they change (lights, volume), also when stopped.
- Ask for keys in `settings`, never in a script.
- Share: a public GitHub repo with the topic `boocode-extension`. It then shows in the Marketplace.
