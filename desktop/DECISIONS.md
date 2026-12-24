# Desktop decisions

The original checkout had a README and icon. The desktop, terminal and shell share the Rust store for projects, history, prompt reuse, provider readings and preferences. Rune renders snapshots on Linux and macOS. The Omarchy palette follows the current theme on disk. Explicit dark, black and light choices override it.

## Workspace

A workspace can show up to four panes. A new split starts with an empty draft. Sending the first prompt creates a thread. The first desktop window shares its thread order with the terminal. Other windows have independent sessions. Opening a thread that is already visible focuses its pane. A narrow window uses tabs so the active prompt remains usable.

Each pane owns its input state. Delegating opens another pane linked to the parent thread. Editing a saved message uses a separate buffer. A close request protects unsent drafts and active runs. A folder or project switch preserves the draft for that project and thread.

On a normal close each window atomically replaces its own private `desktop-N.json` in the store directory. An exclusive file lock assigns one of sixteen local session slots. The file holds unsent text in plaintext with owner-only permissions. Drafts never enter the shared transcript or prompt catalog until sent. Quitting saves the current slots, sidebar, zoom, active editor, divider ratios, and per-thread reading positions. Abrupt process termination can lose changes since the last normal close. If another client changed the shared thread order, the primary window adopts it unless doing so would displace an open draft.

Drag the divider handles to resize or double-click a handle to center it. Columns stay aligned across both rows. To keep prompts usable, the grid limits divider travel and switches to tabs when it runs out of space. The focused pane keeps its number when another pane closes.

## Conversation and settings

Open **Branches and history** beside the thread title to revisit a branch
or follow an imported T3 agent link. The **From T3 Code** section shows
archived plans and task outcomes. Choosing a linked conversation restores
its saved draft. No delegated task runs when you browse the archive.

T3 Code's [font selection](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/appearanceFonts.ts)
and [styles](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/index.css)
guide the type hierarchy. Rune uses the system face on Apple devices. The
Linux build embeds the Latin normal weight axis from
[`@fontsource-variable/inter` 5.3.0](https://fontsource.org/fonts/inter)
under the [SIL Open Font License](assets/Inter-LICENSE.txt). The desktop
uses 14 for conversation text, 13 for code and 12 for captions. Turning
off the extra smoothing weight on macOS keeps small text light. Snapshot
renders use the same fonts as the workspace.

The desktop takes its [workspace reference](https://github.com/pingdotgg/t3code/tree/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components) from T3 Code. The [provider artwork](providers/README.md) ships with the app. A local executable name identifies a supported provider even when the account has a different name. Other profiles use initials. Enabling a profile makes it available for selection. It does not sign in to a provider.

- Switch between Projects and Recent above the thread list. Collapse a project with its chevron. Recent includes conversations from collapsed projects. Open a [conversation](conversation.png) and use the panel button beside Split to inspect the branch and files, open a terminal or jump to GitHub. The panel needs 920 points of workspace width after the sidebar.
- Open the [picker](picker.png) beside Send. Search across eligible accounts, star a model, select a reasoning level and choose **Done**. Choosing a model leaves the draft unsent. A draft can switch providers before the first message. A conversation with messages can delegate to another account. The chart opens Artificial Analysis. Select the provider name at the bottom for its account controls.
- The picker follows T3 Code's [row](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/ModelListRow.tsx), [list](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/ModelPickerContent.tsx) and [popup](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/ProviderModelPicker.tsx) measurements: a 360 by 346 list with a 44 rail, a 192 effort column, 32 rows 2 apart, a 16 provider mark on every row, a 24 star target, 4 row corners, 6 rail corners and 8 popup corners. The footer with usage, Artificial Analysis and **Done** is BooCode's addition.
- Model names read as they do in T3 Code. `src/names.rs` ports its two rules: a known slug becomes a name (`claude-opus-5-5` reads Claude Opus 5.5, `gpt-6.3-astra` reads GPT-6.3-Astra, where the dashes are Codex's own spelling) and the composer and sidebar drop the family their provider mark already shows (Opus 5.5, 6.3 Astra). Claude lists its full catalog instead of three aliases. OpenCode models take the names OpenCode gives them through `opencode api model.list`. Beside Send the effort follows the model in muted text and brightens with the button, with no separator. Effort rows use T3 Code's 9% hover and a dimmer Default marker. Not carried over: Claude's Ultrathink level, which is a prompt keyword in T3 Code, and effort levels for OpenCode, which BooCode cannot pass yet.
- The sidebar pairs the [Boo mark](../assets/boo.svg) with BooCode in the interface font. The wordmark follows the current text color. The phone and welcome screen use the same bird on its own. Run `assets/render-brand` after changing the source mark.
- Pull requests and Issues follow T3 Code's pages: one list over every project's repository with the open item beside it, or in its place in a narrow window. A press that others see or that is hard to take back asks once more on the same button. What you wrote stays until GitHub confirms it, and blocks opening another item until then. Starting a thread only fills its composer. The older GitHub card stays in the inspector for one repository, its watches and publishing.
- A project's edit button appears while the pointer or keyboard focus is on its row. A secondary click on the project opens the same card. Thread rows carry no edit button.
- Routine tasks open as a card over the conversation: edit a message, find a thread, change folders, add or edit a provider, import or review a report. Settings and first run keep a page. In a card the fields scroll and the actions stay pinned below them, so Save, Send test and every approval remain visible at any window size. [Edit provider](edit-provider.png) folds the account folder and usage fields under one row. That row opens by itself when the profile already uses one of them.
- **Experiments** in Actions opens [Auto Hillclimb](experiments.png) as a card. It compares naming rules for Organize threads on sample conversations with the local model, within a stated request limit. A result changes nothing until you review and apply it, and an applied revision can be undone. See [the bundled source](../integrations/auto-hillclimb/README.md).
- Open [Actions](actions.png) in the sidebar to search the selected folder's actions. Without a folder selection BooCode uses the project's first root. **Inspect** shows the operation, supported file measurements and number of examples for one revision. Each revision shows the reported source, UTC timestamp and author when available. A provider name alone cannot identify a human author.
- On a first launch, [connect an agent](welcome.png) or continue locally. The [Codex sign-in screen](sign-in.png) offers browser and device sign-in. Claude uses its local command line login. Signing out of the default CLI account also signs out other apps that share it.
- The paperclip [attaches files](attachments.png). Each selection saves a snapshot with a name, size and removal control. The folder button inserts a quoted local path. To reuse a saved file, attach it again or save a copy. The selected provider can read the attachments for this turn. Codex handles images and OpenCode takes files directly. Other local tools receive a manifest with temporary paths. Their access depends on their own permissions.
- Hover over a message or focus its controls with Tab to copy or edit the original text. Agent Markdown renders locally. Selecting a link copies its address. Errors and replies longer than 65,536 bytes stay in plain text.
- Open Settings from the gear or with Ctrl+Comma (Command+Comma on a Mac). Filter by a section name or keyword. Escape returns to the conversation and its draft.

| Section | Controls |
| --- | --- |
| General | Choose the send shortcut, show Markdown source, open the prompt catalog or change the default provider. |
| [Appearance](settings.png) | Preview System, Pure black, Dark and Light. Adjust reading width and type size. |
| [Providers](providers.png) | Select a default, enable or disable an account, edit its command and usage source or add a provider. |
| [Accounts](accounts.png) | Check an existing login or add a named Codex or Claude account with a private local folder. |
| [Models](models.png) | Refresh a catalog, add custom IDs, star favorites and choose which models appear in this window. |
| [Usage limits](usage.png) | Refresh reported limits, reset times and free reset credits. Missing readings stay unknown. Times use UTC. |
| Workspace | Change the sidebar density and initial order. Open folders, worktrees or GitHub. |
| Source control | Sign in to GitHub with `gh`, copy its one-time code, switch accounts or sign out. |
| Keyboard | Check platform shortcuts and the current send and line break keys. |
| Diagnostics | Open crash reports and identify the build and platform. |

Open windows share model preferences, text size, chat width, send shortcut, plain text mode, compact rows and sidebar sorting. Tasto records edits in SQLite with an expected revision. A refresh cannot replace a newer edit. The primary window supplies the initial values for older workspaces. Window snapshots still keep a copy for older clients. The inspector, open panes, drafts and reading positions remain local to each window.

[Settings > Devices](../remote/README.md) uses the same Rust sync code as the CLI. The file picker supplies an owner-only profile. The window holds its addresses, workspace ID and a content digest. A worker checks the digest before exchanging data, so a replacement profile requires fresh review.

The [narrow Mac view](mac-settings.png) uses the same controls. Screenshots use an isolated example project with illustrative messages, branches and readings. Run `tasto-desktop --check-render NEW_DIRECTORY` to reproduce them with the machine's renderer and System palette.

## Beside the conversation

- Agents talk in their own rooms, never in a thread. A room is per project,
  one is for everyone. What is said reaches a working agent with its next tool
  call where the provider has hooks, and with its next prompt elsewhere.
- Nothing is deleted without a press on Clear and a second one, except a
  thread's own scratch folder after the days set on the Storage page. Unused
  build files can go by themselves too, which is off at first.
- Folders with changes, unpushed commits or files outside a repository are
  never called safe.
- A prompt is written down after a short pause, before a large deletion, when
  it leaves the box and when the window closes. Versions stay for 14 days.
- An extension is off when it is added and shows what it runs first. It is a
  folder with one JSON file, so an agent can write one in a minute.
- Refining runs on the lightest model with usage left, apart from the thread.
  Filler goes on this computer before a model is asked.

## Window frame

Tasto draws the [title bar and window border](mac-titlebar.png) with Rune. On Mac, native traffic lights sit in the left side of the 52-point header. In [compact Settings](mac-settings.png), the back arrow stays clear of the controls. On Linux, Rune follows the desktop's window button layout, including the Omarchy setting that hides the buttons. Drag empty header space to move a floating window. Double-click uses the system title bar action. Fullscreen removes the border and returns the button space to the app.

The Mac renders use a simulated traffic light inset. Offscreen Metal captures contain the app's pixels only. AppKit supplies the three window buttons in a live window.

## Runtime

Provider processes run on worker threads. Bounded channels and Rune wake notifications deliver partial output. A store read reconciles the final history. Provider limits and resets appear only when the provider reports them. Artificial Analysis runs on an explicit search. The application uses Rune's native renderer and does not embed a browser.

## Keyboard

Use Command in place of Control on macOS. Press F1 to see the shortcuts in the app.

| Action | Keys |
| --- | --- |
| Split, focus, maximize or restore | Ctrl+T, Ctrl+1 through Ctrl+4, Ctrl+M |
| Adjust columns, adjust rows, center dividers | Ctrl+[ or Ctrl+], Ctrl+Minus or Ctrl+Equals, Ctrl+0 |
| Close the current pane, quit | Ctrl+W, Ctrl+Q |
| Start a thread, delegate to another provider | Ctrl+N, Ctrl+D |
| New project, toggle sidebar | Ctrl+O, Ctrl+B |
| Find in the current thread | Ctrl+F |
| Next match, previous match, return to the composer | Enter, Shift+Enter, Esc |
| Search the workspace | Ctrl+Shift+F |
| Changes and worktrees | Ctrl+G |
| Model picker, Actions | Ctrl+L, Ctrl+Y |
| Previous or next provider in the picker | Ctrl+Shift+Up or Ctrl+Shift+Down |
| Choose a visible picker row | Ctrl+1 through Ctrl+9 |
| Choose model, enter reasoning levels, apply | Up or Down, Right, Enter |
| Search keyboard shortcuts and run one | Ctrl+K |
| Prompt catalog, settings, refresh | Ctrl+Shift+K, Ctrl+Comma, Ctrl+R |
| Send, insert a line break | Enter, Shift+Enter |
| Save a message edit, dismiss a panel | Ctrl+Enter, Esc |

## Finding text without losing the thread

The search field sits above the active pane so the first prompt and page
controls stay readable. Changing panes dismisses the field. A new search
starts at the first match in or after the top visible message and wraps.
Stepping uses the pane, message and highlighted range together. This keeps
two matches in the same reply distinct, including on a newly mounted page.

The desktop worker reads a consistent SQLite snapshot one page at a time.
It skips attachments. Queries use Rune's Unicode folding and the same
plain text or Markdown mode as the message. Each request is limited to
200 characters, 8,192 hits and 512 pages. Once a page brings the text
total to 64 MiB the worker stops before reading another. A trailing plus
sign identifies an incomplete scan. Very dense rows paint up to 256
matches at once, moving that window with the selection. The current
draft and search terms stay out of the prompt catalog.

## Pane audit, B1

* Give the desktop a local session with a single writer and save it separately from shared history.
  * Hidden link. The terminal and desktop exchange ordered thread IDs. The desktop reconstructs pane numbers from that list even though empty panes have no IDs. A gap therefore moves drafts to different slots on restart. A launch with an initial prompt skips restoration altogether.
  * Special cases. Project drafts use a numeric slot while thread drafts pretend to occupy slot zero. Delegated drafts also need their parent. Closing a pane with a draft refuses the operation, but quitting the app discards every draft. Another window or an external launcher can replace the saved layout.
  * Surplus. The asynchronous save queue copies IDs then discards the queued values, and the last write can still be outstanding when the process exits. Retain the shared thread order for the terminal, isolate desktop geometry, and flush a private snapshot on a normal close. Keep the existing close guard for a pane containing unsent text.
* Give each thread its own reading position, page size and scroll key.
  * Hidden link. The timeline key is derived from a slot. Selection unconditionally scrolls to the bottom, a separate map holds the page depth, and the transcript arrives after its empty scroll view mounts. Zoom, tab mode and panels can also unmount that view.
  * Special cases. A reader following the latest output needs to stay at the bottom. A reader inspecting older output needs a stable offset. A new send should resume following the latest output.
* Put split geometry, visibility and activation in the pane module.
  * Needless link. The view infers available width from the outer window, even when the sidebar is visible. Rows and columns hard-code equal weights. Keyboard focus, click handling, restore and zoom each set a different subset of the active pane and editor state.
  * Hidden link. Pane actions assume pointer activation happened first. Keyboard activation or a window shrinking to tabs can leave a stale target. Four panes, two columns and the shortcuts are related constraints.
  * Special cases. One pane needs no divider. Three panes need only one vertical divider. Constrained windows need tabs and minimum pane sizes. A pending store mutation must keep its original target. A stream ending in another pane must leave keyboard focus alone.
* Test user actions against the rendered controls and a newly opened store.
  * The existing tests protect useful behavior, but the restore test compares two reads of the same IDs and calls the internal selection action. Exercise real draft input, drag, focus, zoom and a second launch. Keep meaningful assertions about delegation, cancellation, and accidental draft loss. There were no redundant implementation comments in the pane code.

## Reply actions and local speech

Keep the speech transport separate from the composer. The user may listen
while typing, change threads and return to a highlighted passage. A single
worker per window owns child processes. Changing replies must interrupt
both the current player and any preparation of the next passage. Pass
text on standard input and keep temporary audio private. The saved voice
choice is local to the window's machine.

Use the existing Markdown source ranges for reading, citing and search.
A selection can cover formatted spans, and its visible characters can
have different offsets from the stored source. A jump to an already
visible passage must not leave a second jump pending for the next mount.
Keep the selection toolbar's keyboard behavior tied to its visible actions.

## Live replies, A1-T8

* Give each reply a stable turn identity from prompt commit to final storage.
  * The provider can change its final answer, interleave progress, fail or
    stop. Thread position and the next message number cannot identify it.
    Side drafts can be submitted while the original provider is running.
    Store the local link with the quote and keep it out of the prompt.
  * Reuse existing message versions for saved passages. A local digest
    through the end of a live selection preserves its exact position when
    more text arrives. If that prefix changes, highlight only a unique
    visible match in the same reply. Never bind a stopped turn to its retry.
* Separate assistant text, progress and completed tools at the worker.
  * Flattening them at the event boundary made progress part of both
    Markdown and live search. A tool name could become a quote.
  * Keep the activity list bounded. Persist timing and references to the
    existing activity rows rather than storing another copy of tool output.
    Wake the elapsed display only for visible work. Read aloud stays tied
    to saved responses as in the pinned T3 timeline.

## Live tool calls, A1-T9

* Count a call once. Native Codex starts and completions share an item ID.
  The shell v1 stream has only a name, so pair those in start order. An
  interrupted call has no successful result to display, even when the
  provider returns a final answer. Keep its state distinct from a failure.
* Show the current operation in the collapsed thread. Use structured
  categories, filename leaves, durations, counts and exit codes. Command
  text, raw tool arguments, shell briefs, results and patches can include
  secrets. Do not copy them into the added activity fields. Resolve
  metadata only when a user opens the list. Keep old histories readable.

## Reviewing organizer suggestions, A2

* The draft is a separate conversation. The selected provider sees
  conversation metadata only after Send. Keep the review grouped by project
  because several checkouts can have the same thread titles.
* Show 24 rows at a time. Store selections by thread ID across pages.
  A project toggle affects the entire project, including offscreen rows.
  Apply the selected changes in one transaction, rechecking project, title,
  folder and idle state. Reopening a saved proposal shows remaining matches.
  Undo covers the latest applied batch.
