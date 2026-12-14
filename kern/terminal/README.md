# Kern terminal

The terminal opens an explicit local Kern workspace read-only by default.
An optional plain text composer saves private drafts. Both modes leave
sending disabled. A separate opt-in enables direct text turns.
The last saved pane has focus. Supply one through four
distinct positive thread IDs to choose a different order. Without a
layout it opens the newest thread, or shows an empty screen with a reload
shortcut. Opening, closing and resizing panes are local to this process.
No mode discovers provider programs, accounts or a default project.

From the P3 root, build with the same Kern compiler as the store.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
source kern/env.sh
bin/guard python3 -B kern/terminal/build.py
```

Choose one invocation of the POSIX entry point.

```text
kern/terminal/terminal.py STORE [THREAD ...]
kern/terminal/terminal.py --edit PRIVATE [--slot N] STORE [THREAD ...]
kern/terminal/terminal.py --edit PRIVATE [--slot N] --send PROFILE /absolute/executable STORE [THREAD ...]
```

Choose a dedicated local directory outside the store for PRIVATE, under
a trusted parent. Use slot 1 through 16 to resume a specific window. The
default is the first free slot, which can differ after other windows
close. The status line shows the selected slot. A locked slot refuses
a second writer. Reopen the same threads to see their saved drafts.

The adapter requires stdin and stdout on the same terminal. For automated
use, run the [check](check) below. It creates its own PTYs. The Rust
product and its existing terminal command remain available.

| Key | Action |
| --- | --- |
| Ctrl+O | Open Conversations. Type to filter by label, use arrows to select, Enter to open or focus, Esc to cancel. |
| Ctrl+K | Open the command list for Conversations, zoom or reload. |
| Tab | Focus the next pane, wrapping at the last. |
| Ctrl+B then 1 through 4, o or z | Select by position, cycle or zoom. Ctrl+Z also toggles zoom. |
| Ctrl+B then arrows or 0 | Change the split by five percentage points between 20 and 80 percent, or reset both axes. |
| Home, End | Top of the current page or latest transcript. |
| PgUp, PgDn | Move four wrapped lines. At a boundary, go to the adjacent page. |
| Ctrl+B then PgUp or PgDn | Go straight to an older or newer page. |
| Ctrl+R | Reload the snapshot, keeping local pane order, scroll anchors and focus. |
| Ctrl+W | Close the current pane. Closing the last one exits. |
| Ctrl+Q | Exit and restore the terminal. Ctrl+C also exits in the viewer. |

## Private editor

Each pane has a separate composer. Typing or pasting replaces the
selection. The bar shows the active caret and reverse video marks
selected text. The editor displays up to half the pane height, capped
at ten lines, and keeps the caret in view when the pane is resized.

| Key | Action in the editor |
| --- | --- |
| Left, Right | Move one Unicode scalar or collapse to the corresponding end of a selection. |
| Up, Down | Move by a wrapped row using the current cell column. |
| Shift+arrows | Extend or reverse a selection. |
| Ctrl+Home, Ctrl+End | Move to the start or end of the whole draft. |
| Shift+Home, Shift+End | Select to the start or end of the draft. |
| Ctrl+A, Esc | Select all, or collapse to the caret. |
| Backspace, Delete | Remove the selection, previous scalar or next scalar. |
| Enter | Insert LF. Enter still chooses a row in a list. |
| Ctrl+U or Ctrl+C | Clear the focused draft. |
| Ctrl+W | Park the draft and close the pane. Reopen with Ctrl+O. |

[editor.kn](editor.kn) keeps UTF-8 byte offsets for the anchor and caret.
Backspace follows Rust's scalar pop, including a single combining mark.
A grapheme may require more than one key. The tail uses Rust's 65,536
scalar wrap window. Movement into earlier text exposes that prefix.
The Rust terminal supports append, paste, scalar backspace, clear and
focus changes. Selection, arbitrary insertion, Delete, arrow motion,
parking on close and the newline key are local extensions. Plain text
is kept literally, without thread link expansion.

The maximum is 131,072 bytes per editor after replacement. Bracketed
paste is buffered until the closing marker, even across reads. Its
contents never enter the shortcut decoder. Invalid UTF-8, NUL or an
oversized paste rejects the whole insertion. An incomplete paste is
discarded at EOF. CR, LF, tabs and escape bytes persist exactly. Only
LF starts a new display row. Paste in lists and in the viewer is ignored.
The terminal must supply trusted bracket markers. An unbracketed paste
looks like typing and the first literal closing marker ends the paste.

### Recovery contract

The build compiles the composed store, private recovery, durable send
controller, watcher, runner and receipt reducer. Both editing modes call `store STORE workspace-id`. This may create the 16-byte
`sync-id` in a writable workspace. The host starts
`session PRIVATE WORKSPACE terminal SLOT` and passes the two pipe
descriptors and the lowercase hex workspace ID to the terminal task.
[private.kn](private.kn) reads the native [session protocol](../recovery/README.md#window-api)
directly. The directory is owner-only (0700), and the session's lock
and KTB1 file are private (0600). Terminal and desktop slots are separate.

The native task verifies the workspace ID under the store lock on each
snapshot. It issues `get` when opening a pane. Project, thread and
parent must match. A changed pane position is allowed. A refresh with
a vanished thread or changed identity fails closed. A corrupt session
or oversized recovered editor stops startup without rewriting the file.

A dirty input packet triggers a synchronous revision-checked
`checkpoint` of all open panes before the next frame. Closing, reloading
or entering a list flushes earlier edits in that packet first. Empty
drafts clear their own keys. All other parked threads survive. This
trades Rust's save delay for a clear acknowledgement boundary. After
interruption the last acknowledged edit is durable. A write still in
flight may also have landed. A stale revision, capacity failure or lost
acknowledgement pauses editing with the local text visible. Tab reviews
panes and Ctrl+Q leaves without retrying. Unsaved changes can be lost
on exit. There is no automatic merge or second writer takeover.

The session limit is 68 editors and 16 MiB including encoding. Local
focus, scroll, zoom and pane order are transient. Editing alone never
publishes project drafts, changes transcripts or submits prompts.

## Opt-in direct text turns

`--send` requires `--edit` and one exact profile name, `Claude`, `Codex`
or `Grok`, followed by an absolute executable file with execute permission.
The executable must be trusted. There is no PATH lookup or fallback.
Only existing top-level threads with that profile and settings supported
by the [bound watcher](../watch/README.md#bound-releases) can send.
The executable runs in the project with the watcher's normal permissions
and a provider deadline of 60 seconds. A real program could change
files or use the network. The tests use only a disposable project and a synthetic
child. Use the check below to reproduce them.

| Key | Action with delivery enabled |
| --- | --- |
| Ctrl+S | Start the focused draft's three second countdown. Repeating the key during progress has no effect. |
| Ctrl+G | Undo before release, or request Stop from a starting or accepted watcher. |
| Ctrl+Y | Check an unconfirmed ticket with the store. Never launch it. |
| Enter | Insert a newline. |
| Tab or Ctrl+B then a number | Move focus while another pane counts down or runs. |
| Ctrl+Q | Exit, cancelling holds and requesting Stop on open watchers. |

Each header shows its own countdown and outcome. Editing the held text
or beginning a bracketed paste cancels that countdown. A hold stays in
the composer. A released turn frees the composer for new typing, which
is checkpointed independently. The last saved session slot and thread
identify the recovery to reopen. Completion refreshes the snapshot while
keeping the user's scroll position and focus. An older history page
stays open until End. Opening lists and closing panes wait while any
turn is held or running. Switching, zoom, split resizing and history
navigation remain available.

[delivery.kn](delivery.kn) drives the existing [native send
controller](../send/README.md#bound-watcher) with client `terminal`
and the private session's slot. [transport.py](transport.py) uses
the existing [wire adapter](../desktop/delivery_wire.py) in this
standalone process. It supplies monotonic time, typed events and
bounded pipes to the terminal build's controller, store and watcher.
The controller owns the timer, token, thread claim and durable ticket.
The store owns acceptance. A target query can initialize the store's
ticket table. Sealed absence records the decision without prompt text.
The terminal shows stored replies through its normal control filter.
Raw provider output never reaches the PTY.

1. Checkpoint the editor and bind by thread. Resolve the configured
   target and intern the full route and predecessor. Start only a
   direct job. The controller's local commands (`/brain` and `/github`),
   blank drafts and unsupported targets stay in the editor. Other text
   uses the normal prompt path. There is no organizer flag.
2. At the deadline checkpoint the cleared editor while the held text
   is still durable. Resolve the target again. A mismatch or competing
   claim restores the original text and selection. Only a fresh
   `released` result permits `dispatch`. Pass that one packet intact
   to the bound watcher. The store checks the route and predecessor
   again inside its acceptance transaction.
3. On `started`, compare the watcher's turn ID with the store's
   `send-resolve` reply and pass its 160 bytes to `settle`. Follow
   the watcher until its matching final row or an interruption. Stop
   is a request. An accepted user turn stays in history even if stopped.
4. Reopen the same slot and thread after interruption. A held draft
   never auto-arms. A released ticket stays unconfirmed until Ctrl+Y.
   This probe can permanently seal absence. A sealed absence restores
   the unsent draft. Proof of acceptance consumes the ticket without
   restoring or resending the prompt. Missing evidence leaves it
   unconfirmed. The terminal also reports an interruption if settlement
   succeeds without a live completion callback. Check the history and
   reload with Ctrl+R. An accepted turn whose watcher disappeared can require
   separate store recovery after its thread lock clears.

If a durable draft differs from the private editor, both copies survive
and sending pauses on that thread. Review the local text before clearing
anything. Opening a slot with an empty editor can restore a durable draft.
There is no automatic merge, retry, queue editing or watcher reattachment.
A preexisting queue needs separate review. Each private send slot can
bind up to four threads.
Attachments, provider prompts for approval, streaming previews, account
selection and project creation remain outside this terminal.

## Native view

[build.py](build.py) composes the native Kern table and log readers with
checked sections of the store and core sources. It checks insertion
points, omits the unused write offsets and retains the shared lock
descriptor until the snapshot is ready. No shared source is edited.
In viewer mode the store reader can create an empty `lock` file.
All workspace KTB1 and KTL1 images stay untouched.

[view.kn](view.kn) checks layouts and replays the log once per snapshot.
It indexes interleaved messages and file metadata by native keys. The
shared lock is released before the input loop resumes. Ctrl+O and the
Conversations command refresh the snapshot, as does Ctrl+R. A vanished
open thread or invalid snapshot stops the reader. The host restores the
terminal on that error.

[history.kn](history.kn) takes up to 128 messages and 2 MiB of bodies
strictly below the prior page's oldest message ID. It keeps 256 return
cursors per pane. Following the end and reading from a fixed UTF-8
byte anchor are distinct states. Attachments display escaped names and
byte counts, never contents. [screen.kn](screen.kn) switches to two
columns at 100 cells, spans the last odd pane across the grid and
temporarily shows only the active pane if the grid is too short. The
viewer footer shows each pane number and thread title. Edit mode uses
that area for the composer. The focused pane has an accent and bold header.

[text.kn](text.kn) uses scalar advances frozen from unicode-width 0.2.3.
Rust character widths can differ from an emulator's grapheme shaping.
C0, DEL and C1 controls are filtered. Only LF creates a
line break. The viewer also removes directional formatting controls,
Unicode line and paragraph separators and BOM. Variable text never
writes a terminal escape. [keys.kn](keys.kn) owns key sequences, UTF-8
search, navigation, bounded split changes and bracketed paste handling.

The viewer caps the display at 512 columns by 256 rows. The Rust minimum
is 8 by 4 cells for panes and 10 by 5 for a list. Up to 4,096 recent
threads plus open panes participate in search. Search accepts 512 UTF-8
bytes and uses Kern's Unicode lowercase tables per scalar. Contextual
case rules, long query scrolling and exact grapheme placement remain
open. There are at most 1,048,576 index slots per table, subject to the
native codec's shared 160 MiB arena and cell budgets. A formatted page
must fit 4 MiB. Rows with extreme zero-width runs are clipped after a
bounded byte budget. Invalid IDs, malformed data and oversized pages
fail closed.

## Host boundary

[terminal.py](terminal.py) owns termios, raw bytes, window-size polling,
alternate screen, bracketed paste mode and cursor visibility. The task
has no terminal control syscall interface. The adapter passes raw input
to Kern in a little-endian record, three u32 values for columns, rows
and byte count followed by 0 through 4,096 bytes. Zero requests a
redraw. A count of 4,097 with no body expires an outstanding escape
after 50 ms. Once a CSI sequence has begun it can span slower reads.
The reply has two u32 values for screen byte count and pending escape
state (1 requests a timeout, 0 needs none), then the ANSI screen. Zero
screen bytes request exit. Terminal size is sampled on input and
every 150 ms when idle. Private recovery uses its own pipes. The task
takes the store path, optional `--edit TX RX WORKSPACE` and up to four
thread IDs. TX writes session requests and RX reads replies.

Only the opt-in host passes `--deliver TX RX WORKSPACE PROFILE` in
place of the task's `--edit` arguments. Bit 2 in the frame's pending
field requests another event after 150 ms of inactivity. Between input
and screen the task can emit a length of 0xffffffff, followed by a u32
header length, ASCII fields `verb slot thread token byte-count` and
exact draft bytes. The adapter returns `result phase token seconds
queue-count byte-count` plus LF and any recovered UTF-8 bytes. The
host consumes these control records privately. The viewer and editor
retain their original frame contract.

The host saves the slave's exact termios state. Its cleanup path restores
that state, resets styling, shows the cursor, disables bracketed paste
and leaves the alternate screen on quit, trapped exit signals and task
failure. SIGTSTP exits cleanly. SIGKILL, abrupt loss of the terminal,
preexisting hidden cursor or alternate screen modes, and suspend/resume
are outside that guarantee.

## Reproduction and results

From the P3 root with the exports above, run

```sh
export CARGO_TARGET_DIR="$HOME/.cache/p3-agents/core/target"
bin/guard cargo test --locked --offline --bin omarchycode -- tui::grid::tests::splits_tile tui::transcript::tests::multibyte_text
bin/guard kern/terminal/check --rust
bin/guard rustfmt --edition 2024 --check kern/terminal/reference.rs
bin/guard shellcheck -x -P SCRIPTDIR kern/terminal/check
bin/guard python3 -B tests/boundaries.py
```

The original two Rust tests passed. The isolated [reference](reference.rs)
uses the Rust 2024 edition and locked dev dependencies at P3 `d2f6269`,
including crossterm 0.29.0 and unicode-width 0.2.3. [freeze.py](freeze.py)
takes the actual geometry, resize, clip and transcript methods from the
Rust sources. It builds a disposable Rust store with the existing store
fixture functions and calls `Transcript::load`. An initial comparison
using only the message listing missed an attachment after message 116.
The captured Home view now includes the Rust file line. The 1,052 width
ranges are split across five Kern tables to fit 256 rows per table.
Without `--rust`, the check uses the committed captures.

[compare.py](compare.py) passed 96 geometry cases and 11 transcript
views, both Rust desktop workspace references, all 60 thread labels,
three pages of interleaved history, lock release during input, reload
after a torn log tail, controls, malformed events, duplicate IDs, empty
and missing layouts and the exact page limit plus one-byte overflow.
[pty_test.py](pty_test.py) ran the compiled task through disposable
pseudo-terminals, checked split, zoom, live resize, paging, search and
paste isolation, and compared the complete termios vector on return.
It checked the restore bytes on quit, last pane close, Ctrl+C, SIGTERM,
SIGHUP, SIGINT, SIGQUIT, SIGTSTP, invalid startup and broken reload. It
also checked that the store images were unchanged and pipes were refused.

[editor_test.py](editor_test.py) matched 18 frozen composer screens
from Rust's typing, backspace, paste, clear, next pane, geometry and
`draft_rows` code. The oracle feeds LF through Rust paste to check
the newline key. Independent tests checked directed byte offsets in
the decoded KTB1 rows, scalar movement, multirow selection, replacement,
deletion, resize, parked drafts, slot contention, two workspaces and
unchanged shared images. Negative cases included a stale revision,
a broken pipe, damaged storage, a changed parent or workspace, unsafe
directories, a busy slot and a recovered draft one byte over the limit.
The tests split UTF-8 and paste markers across packets, including after
an incomplete escape sequence. They checked literal control bytes, NUL,
malformed UTF-8, the exact 128 KiB limit, overflow, EOF and SIGHUP
during paste. The PTY cases checked terminal restoration on exit.

[delivery_test.py](delivery_test.py) passed six disposable PTY scenarios.
They exercised the compiled terminal, session, controller, store, watcher
and receipt path with the [synthetic child](../provider/fixture.py)
using the Claude preset. No live provider or real terminal was used.
Codex and Grok share this transport and were not run in this suite.

- A repeated send key produced one ticket and one reply turn. The saved
  prompt and turn ID matched, other-pane typing survived and the reply
  appeared on completion.
- Editor-only mode ignored Send. Two holds, explicit Undo, typing,
  bracketed controls, a local command, SIGTERM and quitting before the
  deadline created no turn.
- A changed lean setting and a new predecessor blocked separate holds.
  A child thread and a different profile were refused.
- An occupied slot failed. Two private slots on one thread could type
  independently. The second release failed while the first ran. Stop
  kept the accepted turn and the newer draft.
- A disposable adapter suppressed watcher callbacks after dispatch.
  The real child completed. Reopening blocked Send, withheld ticket
  evidence kept the result uncertain and restoring it allowed Ctrl+Y
  to reconcile exactly one turn. New typing survived both restarts.
- Removing the watcher in a disposable build sealed absence, left no
  shared prompt and recovered the exact text in the private editor.

The checks, formatting, ShellCheck and boundary inventory passed on
x86-64 Linux with shared Kern master `4a7f3b3` and concurrent local
changes. The compiler SHA-256 was
`7855ce671e7ce2bd88c9547a46f2233f485c4521eee4a0a36a4d1973d93118ea`.
No public Kern edits were needed. The POSIX boundary supplies the raw
terminal operations missing from the task interface. The terminal check
uses its own temporary build directory and leaves sibling builds untouched.
