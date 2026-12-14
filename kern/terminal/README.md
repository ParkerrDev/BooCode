# Offline terminal

The terminal opens an explicit local Kern workspace read-only by default.
An optional plain text composer saves private drafts. Sending is disabled
in both modes. The last saved pane has focus. Supply one through four
distinct positive thread IDs to choose a different order. Without a
layout it opens the newest thread, or shows an empty screen with a reload
shortcut. Opening, closing and resizing panes are local to this process.
No provider command, account, profile, default project or network is used.

From the P3 root, build with the same Kern compiler as the store.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
source kern/env.sh
bin/guard python3 -B kern/terminal/build.py
```

The POSIX entry point accepts either invocation.

```text
kern/terminal/terminal.py STORE [THREAD ...]
kern/terminal/terminal.py --edit PRIVATE [--slot N] STORE [THREAD ...]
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

The build also compiles the existing store and recovery tasks. Only
edit mode calls `store STORE workspace-id`. This may create the 16-byte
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

A dirty input packet triggers one synchronous revision-checked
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
focus, scroll, zoom and pane order are transient. The editor never
publishes project drafts, changes transcripts or submits prompts.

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

## Host boundary and future sending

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

The host saves the slave's exact termios state. Its cleanup path restores
that state, resets styling, shows the cursor, disables bracketed paste
and leaves the alternate screen on quit, trapped exit signals and task
failure. SIGTSTP exits cleanly. SIGKILL, abrupt loss of the terminal,
preexisting hidden cursor or alternate screen modes, and suspend/resume
are outside that guarantee.

The input protocol has no send operation. A future client needs a separate
explicitly enabled, versioned channel. Follow the [durable send
API](../send/README.md#durable-window-api) and [bound watcher
protocol](../send/README.md#bound-watcher).

1. Reuse the private terminal session's slot. Launch
   `durable PRIVATE WORKSPACE terminal SLOT bound`. Match the native
   thread IDs in the ready reply before binding or moving slots.
2. Forward composer edits with the current send controller revision.
   Resolve the profile, route and predecessor with
   `send-target THREAD PROVIDER`. Local pane
   order may differ from the desktop layout. No current input submits.
3. Checkpoint before arming a hold. Bind clock events to the private
   slot, thread and token. The terminal keeps the direct hold in the
   composer. Typing cancels it. Recheck the target before release.
4. Forward only a fresh dispatch packet to the bound watcher. On an
   interrupted acknowledgement use a probe, the store's `send-resolve`
   decision and native `settle`. Never replay an old ticket. Reload the
   transcript on acceptance and completion. Keep uncertain turns paused.

Mouse input, files, send, provider actions, handoff annotations,
clipboard operations and desktop integration are outside this client.
No actual terminal or live service was used.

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
uses the Rust 2024 edition and locked dev dependencies at P3 `4b7aefd`,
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

The checks, formatting, ShellCheck and boundary inventory passed on
x86-64 Linux with shared Kern master `ac6cb04` and concurrent local
changes. The compiler SHA-256 was
`1fefc0c35d7dc7000bdb1955aaa8472e4cc0b46ae57ea3f5c847cb0c1a447533`.
No public Kern edits were needed. The POSIX boundary supplies the raw
terminal operations missing from the task interface. This directory is
self-contained and has its own check. The parent can register it in the
combined check when integrating the client.
