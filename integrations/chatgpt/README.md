# chatgpt-agent

Coding agents on this machine use ChatGPT chats as subagents. The ChatGPT
window sits on the agents' workspace, and `chatgpt-agent` drives it through
agent-browser. Each subagent gets a new chat. The agent that started it gets
back only the final answer, plus any images and files ChatGPT made, and is told
when it is done because the command exits.

```
chatgpt-agent new NAME "task" [-f FILE]... [--model M] [--no-wait] [--once|--keep] [--no-window]
chatgpt-agent send NAME "follow-up" [-f FILE]...
chatgpt-agent wait NAME [NAME...]
chatgpt-agent read NAME [--turn N]
chatgpt-agent list | status | adopt
chatgpt-agent ready [--json]
chatgpt-agent signin [--timeout SECONDS]
chatgpt-agent done NAME... [--keep-chat]
chatgpt-agent gc [--all]
```

## How it works

- **Window.** `adopt` finds a Brave window holding only signed-in chatgpt.com
  tabs. It locates that window in Hyprland by setting a marker title for a
  moment, then moves it to the `agents` workspace without following it. The
  window, its home tab and the signed-in account are kept in
  `~/.local/state/chatgpt-agent/home.json`. Any tab signed in to another
  account (another Brave container) is refused.
- **Home stays open.** When no ChatGPT window is left (Brave restarted, the
  window was closed), any command opens one with `brave --new-window
  https://chatgpt.com/`. A Hyprland rule, on only for the seconds the window
  takes to map, puts it silently on `agents`, and the user's focus is put
  back. Brave's traffic-control rule sends chatgpt.com into its own
  container, so that container must be signed in (once) to the pinned
  account; until it is, the command says so.
- **Signing in.** `ready` says whether the agents' ChatGPT window is signed in,
  without starting a chat. `signin` brings that window to the person, waits
  until they have signed in (once per container), and puts it back. A command
  that meets a signed-out window ends with exit status 3.
- **Windows.** Each chat gets a window of its own: the home tab runs
  `window.open('about:blank', '_blank', 'popup')`, so the window shares the
  container ChatGPT is signed in to (a tab made by the extension would land
  outside it). The opener titles it `chatgpt-agent-NAME` before it maps, and
  a Hyprland rule that matches only that title, on only while the window
  opens, puts it on the agents' workspace without focus. If the rule misses
  it, the window is moved and the user's focus put back. The tab is kept
  focused and active through CDP (focus emulation, lifecycle state), and the
  window closes when the answer is in. `--no-window` uses a tab in the home
  window.
- **Deleting.** `done NAME` and `new --once` delete the conversation
  (`PATCH /backend-api/conversation/ID {"is_visible": false}`). Idle chats
  older than `CHATGPT_AGENT_TTL_HOURS` (6) are deleted at the next send, unless
  started with `--keep`. Answers stay on disk.
- **Sending.** Files go to the composer's file input (`DOM.setFileInputFiles`).
  The prompt goes in as a paste event, and the Send button is clicked once
  the uploads are done. Sends wait on a lock, so parallel subagents never mix
  their tabs.
- **Waiting.** The tool polls ChatGPT's own conversation API from the home
  tab: the chain from the current node back to the message we sent. The turn
  is done when the last message is the assistant's, ends the turn and has
  finished. The page's turn state is the fallback for errors that never reach
  the API.
- **The answer.** Only assistant messages on the `final` channel are kept.
  Thoughts, tool calls, tool output and commentary are dropped, and citation
  markers are replaced by their links.
- **Files.** Generated images (`image_asset_pointer`), library files
  (`libfile_…` links) and code-interpreter files (`sandbox:` links) are
  resolved to download URLs. They are fetched inside the page and read back
  in 6 MB base64 chunks, so nothing lands in `~/Downloads`.

Answers go to `~/.local/share/chatgpt-agent/NAME/turn-NN.md` and files to
`turn-NN/` beside them. Each send and answer is logged to
`~/.local/state/chatgpt-agent/log.jsonl`.

At most 20 subagents answer at once (`CHATGPT_AGENT_MAX`); the 21st send is
refused until one finishes.

## Install

It comes with BooCode: `bin/install` links `~/.local/bin/chatgpt-agent` to it
and links the [chatgpt-web-subagent skill](skill/chatgpt-web-subagent/SKILL.md)
where it is missing. It works through agent-browser with Brave connected.

## Test

```
python3 -m unittest discover -s tests
```

The tests read a turn with the same shape as a real one. A live check:
`chatgpt-agent new smoke "Reply with the word ok" --model Latest`.
