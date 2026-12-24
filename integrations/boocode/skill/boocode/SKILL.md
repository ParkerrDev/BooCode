---
name: boocode
description: Work inside BooCode, the app this agent may run in, and set it up for the person - threads, routines, providers, models, effort levels, fallback, storage, other agents. Use when they ask to change BooCode, or before heavy builds, benchmarks and edits in a project other agents share.
---

# BooCode

Everything goes through the `boocode` MCP server's tools. Never edit its files or database.

## Next to other agents

- Each prompt tells you who else works. `around` tells you now: threads, what they run and change, how busy the computer is.
- `say` what you hold before you edit what others may touch or start something heavy. Answer when one asks. This chat is yours, no permission needed. Never message another thread for this.
- Benchmark: `quiet` first, wait until nothing heavy runs, measure, then `quiet` with 0.
- Put throwaway files in `$BOOCODE_SCRATCH`. BooCode clears it. Never leave copies, logs or builds in the project or home folder.

## Set it up

| Wanted | Do |
|---|---|
| Another account | `update_provider` add_account, then the person signs in |
| Any other agent or model runner | `update_provider` add_command: a program that reads the prompt from its input and prints the answer |
| Which models there are | `list_models` with the account |
| Models and effort on the slider | `set_presets`: up to 8 stops of provider, model and effort, fastest first |
| What takes over at a limit | `set_fallback` |
| Theme, font, zoom, notices | `get_settings` with a word, then `change_setting` |
| Something by the clock | `routines`: a prompt in a new thread or a command |
| Free disk space | `leftovers` shows it. The person clears it on the Storage page |
| Something new in the window | the `boocode-extensions` skill |
| A skill or an MCP server | the `boocode-make` skill |
| What others made | `marketplace` |

Check with the matching list tool after a change. Say in one line what changed.
