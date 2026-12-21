# P3 Code desktop preview

On Linux with Wayland, run `./p3-metal` from this directory. Keep the
executable and its assets together. This private build opens a sample
workspace with two panes. By default, closing the window discards your edits.

## Create a workspace

Choose an unused directory for the database and a separate recovery path.
Both need an existing parent. Keep both outside the project folders. Use
sample data because the preview saves drafts and messages unencrypted.

```sh
./p3-metal --new-workspace "$HOME/p3-sample" --recovery "$HOME/.p3-sample-drafts" \
  --delivery "Claude=$PWD/local-echo"
```

Enter an optional name, then browse for a folder or type one absolute
path per line. Choose **Create workspace**. Escape cancels the form
without creating the workspace. To return later, replace
`--new-workspace` with `--workspace` and keep the same paths.
The bundled echo runs on this computer and needs no account.

## Open a local snapshot

Use a trusted native P3 workspace directory containing KTB1 tables. The
first command opens its saved panes. The second selects two thread IDs.
Replace the path and IDs with ones from your workspace.

```sh
./p3-metal --store /path/to/workspace
./p3-metal --store /path/to/workspace --thread 2 --thread 11
```

Keep the included `projects` executable beside `p3-metal`. The reader
can create a missing lock file. It releases the lock before the window
opens. The window displays a snapshot and discards edits on close. Reopen
to see changes from other clients. Select up to four distinct threads.
If the snapshot reaches one MiB, try fewer threads. This mode cannot open
a SQLite file or save edits to your project.

## Compose text

On Wayland desktops with text-input-v3 and an active input method, the
prompt underlines the text you are composing. Press Escape to cancel it.
The window only saves committed text. Beginning composition cancels an
initial send during its three-second hold. An active input method can read
up to 4000 bytes around the selection in the focused prompt.

## Copy, cut and paste

Use Ctrl+C to copy selected text, Ctrl+X to cut and Ctrl+V to paste.
Ctrl+Z undoes a cut or paste in one step. Keep the window open while
pasting into another app unless your clipboard manager saves the text.

The native window transfers up to 128 KiB of plain UTF-8 text over
Wayland pipes. Each transfer has two seconds to finish. Typing, changing
panes or losing focus cancels an unfinished paste. Image paste is pending.

## Keep drafts for a local workspace

Open the saved panes with private draft recovery. Replace the workspace
path with a trusted native P3 directory. Use an absolute recovery path
outside that directory, with an existing parent.

```sh
./p3-metal --workspace /path/to/workspace --recovery "$HOME/.p3-drafts" --slot 1
```

Repeat the command to resume. Without `--slot`, the window takes the first
free session from 1 to 16 and shows its number in the title. An occupied
explicit slot is refused. Drafts and selections follow their thread if the
layout changes. A hidden thread keeps its draft for when you open it again.

Closing a pane leaves the others numbered as before. Split fills the first
free number. The focused thread, divider positions and sidebar width are
saved with your private drafts. If that thread has closed, the first open
pane takes focus. This build reads older drafts and upgrades the private
session on the next change. Older previews cannot open upgraded sessions.

If a private session cannot be decoded, the window displays a red warning
and keeps new edits in memory. You can still type, paste and undo. Sending
and layout changes are disabled. The window keeps the session slot locked
and leaves the damaged file intact. Unsafe files and occupied slots still
prevent opening.

When a workspace cannot save, choose **Keep working** or press Escape to
cancel closing. To discard unsaved edits, choose **Close window**. Tab
switches buttons and Enter activates the focused one. Repeated close
requests leave the dialog open. Record any text you need before discarding.

**Workspace actions write to the shared store.** Use a disposable copy
for testing. Opening can create a lock and a 16-byte `sync-id`. Thread
creation, forks and pane changes persist for other clients too. Use
`--store` for a read-only snapshot. The separate recovery directory contains
unencrypted text. Use a directory you own with mode 0700 or let the worker
create one. Keep both directories stable while the window is running.
Keep the included `store` worker with the app.

| Workspace action | Shortcut |
| --- | --- |
| Focus pane 1 to 4 | Ctrl+1 through Ctrl+4 |
| Split into a blank pane | Ctrl+T |
| Open a blank child conversation | Ctrl+Shift+T |
| Choose a provider in a blank conversation | Ctrl+L |
| Start a blank conversation in this pane | Ctrl+N |
| Close the active pane | Ctrl+W |
| Reload the saved layout | Ctrl+R |
| Close the workspace window | Ctrl+Q |

Click a sidebar thread to focus it or replace the active conversation.
You can also split, close a pane or fork a message with the pointer.
Switching conversations saves the current text and selection privately.
Look for parked conversations above recent ones in the project list.
Scroll the list to reach older drafts. A blank conversation keeps its
draft by project, parent and pane number. The first send creates a thread.
Canceling the hold keeps the newly created thread and the draft. A child
uses eligible parent history as of the handoff. Up to 64 drafts can be parked. Clear the draft before
closing a pane. The window keeps at least one pane and allows up to four.
If another window changes the layout,
press Ctrl+R. If a save is uncertain, reload before attempting another
change. Reopening the same private slot also restores parked drafts.

## Try a local reply

Delivery is off by default. For a top-level Claude thread in a disposable
workspace, the bundled Metal echo program runs locally without an account.

```sh
./p3-metal --workspace /path/to/workspace --recovery "$HOME/.p3-drafts" --slot 1 \
  --delivery "Claude=$PWD/local-echo"
```

Press Enter or click the send arrow. Shift+Enter inserts a newline.
During the three-second hold, click **Send now** or press Ctrl+Alt+Enter
to skip the wait. Click **Undo** or press Escape to cancel. Typing during
the hold starts a separate draft. If you cancel with a new draft present,
your first message and its files move to the front of the paused queue.
Withdraw that message into an empty composer to review it before sending.
The queue can retain a ninth item for recovery.
After release, click Stop to interrupt the reply. Escape also stops it
when the queue is empty. Check history before retrying.
The active pane shows provisional text and tool activity as they arrive.
Click the tool count to inspect details. An expanded list stays open when
the saved reply replaces the preview. Fast turns
may show only the final reply. Run one request per pane, up to four
at once. Focus a pane with Ctrl+1 through Ctrl+4. Escape applies to the
focused pane. Closing the window requests a stop in every active pane.
Wait for all sends to finish before changing the layout.
Keep the included `preview-wire` decoder with the other executables.

Use trusted absolute executable paths only. A real provider may send
your prompt and conversation history over the network and use your
account. This preview has only been tested with a local provider.

## Open a local project

Press Ctrl+O or use the project button in the sidebar. Type an optional
name. Press Enter to move to the folder field, then click Browse or type
an absolute path. Browse replaces the folder field. You can paste up to
32 folders, one per line. Press Enter in that field or click Open project
to confirm. Ctrl+Enter confirms from either field. Escape cancels.

Wait for active sends to finish first. Opening a project replaces the
active pane with a blank conversation, even when four panes are open.
The previous draft stays parked. A fresh empty session uses the preferred
provider when available. Only enabled, supported presets with a mapped
delivery program are available. Press Ctrl+L in a blank conversation,
use the arrow keys to choose and press Enter to confirm. Escape cancels.
When reopening a draft saved offline, choose a provider before sending.
The project form stays out of draft recovery. Closing the window drops
an unfinished form. If confirmation is uncertain, press Ctrl+R to reload
before trying again. The preview registers existing local directories.
Creating a Git repository and cloning remain unavailable here.

## Insert a file path

Click the button immediately to the right of the paperclip. Choose a file
to insert its quoted path at the cursor. A path inside the thread's working
folder appears relative to that folder. Other paths stay absolute. This
works without a provider and inserts only text. Use Ctrl+Z to undo it.

## Attach files to a new message

With delivery enabled, click the paperclip in a top-level thread. Choose
one or more files in the Linux desktop file chooser. Click the file counter
to cycle through the selection. Remove deletes the displayed file from
the draft. A blank prompt sends “Review the attached files.”

The preview saves copies in the private recovery directory. Reopen the
same workspace and slot to resume. Removing or replacing a source after
selection does not change what the provider receives. Check your files
before sending. A real provider can upload their contents.

The desktop portal must be available on the session bus. Keep the
`open-files` executable beside `p3-metal`. The encoded selection must fit
in 16 MiB and can contain up to 100 files. Images can be up to 10 MiB.

## Use a file from history

In a workspace with delivery enabled, click the file count under the
message. Use the counter beside the name to move through the files.
**Attach again** adds a copy of the selected file to the current draft in
that pane. **Save a copy** opens the desktop file chooser. Choose a new
filename in an existing folder. The preview refuses to replace an
existing file or follow a symlink in the destination path.

The preview reads the stored contents, so deleting the original file
does not prevent reuse. **Unavailable** means the message has metadata
without stored contents. You can still save files larger than the draft
limit if the archive has their contents. **Hide files** closes the details.

## Queue messages and files during a reply

Press Enter while a reply is streaming to queue up to eight follow-ups in
that thread. Each gets its own three-second hold. A newer draft stays in
the composer. Stop pauses the queue. Reopen the same slot with delivery
enabled to see paused messages. Finish or withdraw them before changing
the layout.

Each message keeps its own files when you reorder it or edit the text.
Withdraw restores the files to an empty composer. If you click Undo
during the hold while writing a new draft, the queue pauses and keeps
the files with the queued message. A missing private copy pauses delivery.
Restore the copy before resuming.

| Queue action | Shortcut |
| --- | --- |
| Select next message | Ctrl+Alt+N |
| Move selected message | Ctrl+Alt+Up or Down |
| Pause or resume | Ctrl+Alt+P |
| Send during the hold | Ctrl+Alt+Enter |
| Withdraw or undo a held follow-up | Escape |
| Edit the selected message | Ctrl+Alt+E |

Withdraw into an empty composer. Editing opens a separate page and pauses
the queue. You can edit even when both panes contain drafts. Save changes
with Enter or Ctrl+Enter, or press Escape to cancel. Resume when ready.
Closing mid-edit discards the unsaved replacement. The original queued
message, your other drafts and their selections remain available.

## Save sample drafts

To keep sample text and selections between launches, run this command
each time from the unpacked directory.

```sh
./p3-metal --private "$HOME/.p3-metal-preview"
```

Keep the included `session` executable beside `p3-metal`. Use a dedicated
absolute path. The worker creates the directory with owner-only access.
Only one window can use this sample slot at a time. Text is stored locally
without encryption. A red save warning means the latest edit may be missing
from disk. Keep the window open to transcribe your text. Closing twice
discards unsaved changes.

## Controls

Click in a prompt to move the caret or focus the other pane. Type, select
text with Shift and the arrow keys, undo with Ctrl+Z, redo with Ctrl+Shift+Z
and insert a newline with Shift+Enter. Scroll a conversation with the wheel.
Drag the divider to resize the panes. Close the window using the compositor.

The renderer uses the four bundled font faces. Complex scripts,
platform-specific input methods, full clipboard support, advanced Markdown and exact reference
rendering remain incomplete.

### Thread links

Right-click a thread or use its menu to copy a reference or a link.
Ctrl+Shift+C copies the active thread's linked pull request when available,
otherwise its local URL. Paste a local thread URL into the composer to see
its title. Click the title to open that thread. Selecting and copying the
title puts the URL on the clipboard. Backspace removes the whole link.

Ctrl+Shift+O opens a selected thread URL or one occupying the entire draft.
With an existing workspace, pass `--open ID` or `--open URL` at launch to navigate directly.
Links from another workspace cannot select a thread here.

### Custom text providers

To use a registered custom text profile in an existing thread, add
`--stdin Echo=/absolute/path/to/trusted-wrapper` to the workspace command.
Replace Echo with the registered profile name. The wrapper receives the
conversation on standard input and returns a plain UTF-8 answer up to 2 MiB.
It runs with your permissions in the project directory. Use a program that
treats input as data. A shell or interpreter could execute conversation text.
Keep the executable and any symlink it uses under your control.

The mapping lasts until you quit. A change to the registered command,
arguments, folders or mapped executable path requires a fresh send.
The wrapper does not execute stored arguments. Files, account overrides,
custom homes and structured progress are unsupported on this route.

You can queue and edit a text follow-up while the first send waits for
acknowledgement. File follow-ups still require acknowledgement.

## Usage limits

In an existing workspace conversation, Ctrl+L opens Usage limits. In a
blank conversation it still chooses a provider. Ctrl+Shift+L opens Usage
limits in either case. Select a row for details. Escape returns to the
list or to your draft. Ctrl+R checks again.

By default this page lists local Codex profiles offline. Select a
profile and choose Hide or Show to change its availability in this
workspace. Hiding blocks new sends and keeps history. The last enabled
provider cannot be hidden. Refresh after changes in another window.

To request live readings, add `--limits-live /absolute/home /absolute/codex`
to the workspace command. Use the canonical paths of your own home
and a trusted executable. Opening the page can then start that program
for each linked private profile and contact the provider. The page
does not send your draft. Live mode is read only. You cannot redeem a credit.
An interrupted live check can require reopening the workspace.

## Start a side chat

Select a passage in a visible saved reply and choose **Ask in side chat**.
The app opens a new draft in a free pane with the quote and the original
provider. It leaves your original thread in place. Press Tab to move
between the two quote actions, then Enter to choose one.

Wait for active sends to finish first. Parked file selections can block
the new pane. While a side chat holds a source link or another parked
draft, older builds can open the session in protected mode. Return to this
version, clear and close the side pane before using an older build.
