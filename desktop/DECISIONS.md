# Desktop decisions

The original checkout had a README and icon. The desktop, terminal and shell share the Rust store for projects, history, prompt reuse, provider readings and preferences. Rune renders snapshots on Linux and macOS. The Omarchy palette follows the current theme on disk. Explicit dark, black and light choices override it.

## Workspace

A workspace can show up to four panes. A new split starts with an empty draft. Sending the first prompt creates a thread. The first desktop window shares its thread order with the terminal. Other windows have independent sessions. Opening a thread that is already visible focuses its pane. A narrow window uses tabs so the active prompt remains usable.

Each pane owns its input state. Delegating opens another pane linked to the parent thread. Editing a saved message uses a separate buffer. A close request protects unsent drafts and active runs. A folder or project switch preserves the draft for that project and thread.

On a normal close each window atomically replaces its own private `desktop-N.json` in the store directory. An exclusive file lock assigns one of sixteen local session slots. The file holds unsent text in plaintext with owner-only permissions. Drafts never enter the shared transcript or prompt catalog until sent. Quitting saves the current slots, sidebar, zoom, active editor, divider ratios, and per-thread reading positions. Abrupt process termination can lose changes since the last normal close. If another client changed the shared thread order, the primary window adopts it unless doing so would displace an open draft.

Drag the divider handles to resize or double-click a handle to center it. Columns stay aligned across both rows. To keep prompts usable, the grid limits divider travel and switches to tabs when it runs out of space. The focused pane keeps its number when another pane closes.

## Conversation and settings

The desktop takes its [workspace reference](https://github.com/pingdotgg/t3code/tree/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components) from T3 Code. The [provider artwork](providers/README.md) ships with the app. A local executable name identifies a supported provider even when the account has a different name. Other profiles use initials. Enabling a profile makes it available for selection. It does not sign in to a provider.

- Switch between Projects and Recent above the thread list. Collapse a project with its chevron. Recent includes conversations from collapsed projects. Open a [conversation](conversation.png) and use the panel button beside Split to inspect the branch and files, open a terminal or jump to GitHub. The panel needs 920 points of workspace width after the sidebar.
- Open the [picker](picker.png) beside Send. A fresh draft can switch providers. Existing conversations keep their provider and can delegate to another account. Search the current account's recent models or choose **Compare or enter model ID** for Artificial Analysis and custom model IDs. Choosing a model leaves the prompt unsent.
- Use the paperclip to insert a quoted local path. It does not upload file contents. Hover over a message or focus its controls with Tab to copy or edit the original text. Agent Markdown renders locally. Selecting a link copies its address. Errors and replies longer than 65,536 bytes stay in plain text.
- Open Settings from the gear or with Ctrl+Comma (Command+Comma on a Mac). Filter by a section name or keyword. Escape returns to the conversation and its draft.

| Section | Controls |
| --- | --- |
| General | Choose the send shortcut, show Markdown source, open the prompt catalog or change the default provider. |
| [Appearance](settings.png) | Preview System, Pure black, Dark and Light. Adjust reading width and type size. |
| [Providers](providers.png) | Select a default, enable or disable an account, edit its command and usage source or add a provider. |
| [Usage limits](usage.png) | Refresh reported limits, reset times and free reset credits. Missing readings stay unknown. Times use UTC. |
| Workspace | Change the sidebar density and initial order. Open folders, worktrees or GitHub. |
| Keyboard | Check platform shortcuts and the current send and line break keys. |
| Diagnostics | Open crash reports or upstream reviews and identify the build and platform. |

Theme and default provider use the shared settings store. Reading, send, sidebar and inspector preferences follow each local desktop window on normal close. The [narrow Mac view](mac-compact.png) uses the same controls. Screenshots use an isolated example project with illustrative messages, branches and readings. Run `omarchycode-desktop --check-render NEW_DIRECTORY` to reproduce them with the machine's renderer and System palette.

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
| Find threads, changes and worktrees | Ctrl+F, Ctrl+G |
| Prompt catalog, settings, refresh | Ctrl+K, Ctrl+Comma, Ctrl+R |
| Send, insert a line break | Enter, Shift+Enter |
| Save a message edit, dismiss a panel | Ctrl+Enter, Esc |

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
