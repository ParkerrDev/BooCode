# kern/desktop

The P3 desktop window in Kern. The Rust desktop (`desktop/src`) builds
the reference window with Rune. An offscreen test freezes what Rune laid
out for fixed sample states. The Kern window reads the same
states and must lay out the same boxes, to the thousandth of a point.

Run `bin/guard kern/desktop/check` from the project root to build the Kern task and compare every element's path,
role, box, tree order and every measured text width in all seventeen scenes.
It rejects duplicate paths and text ids, malformed inputs and excess history.

## How it works

`build.py` assembles the private fragments in `src/` and packs four static
TrueType files in `build/desktop.faces` next to the executable. The live
task and batch comparisons use the same native measurement path. The
compiler imports the shared Rune sources
with `--include "$KERN_TREE"`. The build script still selects the used
parts of the field scroll and line storage files.
The task reads a state file named on its command
line and prints one line per element: parent, role, key and the rounded box
in 64ths of a point. `compare.py` rebuilds Rune's element paths from those
lines and compares the boxes with the reference.

| Fragment | Ported from | What it does |
| --- | --- | --- |
| `store.kn` | | Globals: the text arena, state tables, faces, the node arrays |
| `forms.kn` | | Reads forms tables in text (integers, JSON strings, `~`) at run time |
| `state.kn` | | Looks up the state tables and their cells by name |
| `faces.kn` | Rune font | Loads the four faces and selects family, weight and size |
| `text.kn` | rune-text `measure`, `text_width` | Shapes style runs, wraps clusters and measures elided labels |
| `measure.kn` | Offscreen tests | Reports widths, lines, raw advances, cluster counts and fallback counts |
| `tree.kn` | `rune::El` builders | The element tree in preorder arrays, setters, text styles |
| `flex.kn` | rune-taffy (Taffy 0.15 flexbox) | Four passes over the preorder arrays in place of recursive layout |
| `emit.kn` | Rune element rects | Rounds each box to a 64th of a point and prints it |
| `controls.kn` | `controls.rs` | `button`, `small`, `named`, `scroll` |
| `identity.kn` | `identity.rs` | Monograms and provider marks |
| `sidebar.kn` | `sidebar.rs`, `assets/brand.rs`, `grid.rs` edge | The project rail |
| `toolbar.kn` | `view.rs` `toolbar`, `toolbar_actions`, `folder_button` | The bar above the panes |
| `grid.kn` | `grid.rs` | Rows, columns, dividers, tabs and zoom |
| `pane.kn` | `view.rs` | Headers, conversations, draft welcome, prompt editors and tools |
| `welcome.kn` | `accounts.rs` | Onboarding header, card and enabled provider rows |
| `history.kn` | `reading.rs`, Rune scroll anchoring and row windows | Live row measurements, visible range and spacers |
| `messages.kn` | `view.rs` | Message bubbles, provider labels and actions |
| `markdown.kn` | rune-kit Markdown | Paragraphs, bold runs, inline code and fenced code blocks |
| `minimap.kn` | `minimap.rs` | Positions the turn map using visible messages from the first layout pass |
| `hit.kn` | Rune `element_at_with`, `Pick::interactive` | Topmost interactive element, clipping and window bounds |
| `input.kn` | `layout.rs`, `view.rs`, Rune field keys | Focus pane titles and tabs, apply single-caret edits and refresh layout |
| `window.kn` | `view.rs` workspace, `frame.rs` | The workspace row, the main column, the window edge |

## Reference

`desktop/src/samples/kern_reference.rs` writes the reference (ignored tests,
nothing changes how the desktop runs):

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
export P3_KERN_REFERENCE=$(mktemp -d /var/tmp/desktop-reference.XXXXXXXX)
bin/guard cargo test --locked --offline -p omarchycode-desktop kern_ -- --ignored --test-threads 1
for file in kern/desktop/reference/*.kn; do cmp "$file" "$P3_KERN_REFERENCE/${file##*/}" || exit 1; done
bin/guard kern/desktop/check
```

| File | Contents |
| --- | --- |
| `SCENE.kn` | The sample state as forms tables: window, palette, projects, threads, providers, panes, messages |
| `SCENE.boxes.kn` | Every element Rune laid out: path, key, role, box, opacity, text; then the text elements' resolved styles |
| `SCENE.hits.kn` | Integer coordinates with the picked element index or -1 for a miss |
| `split-black.edits.kn` | Input events and Rust snapshots after each step |
| `edited-black.navigation.kn` | Click coordinates and resulting scene names for turn navigation |
| `fonts.kn` | Rust advances and pair adjustments for the differential test only |
| `labels.kn` | Rune layout widths and heights from 77 text elements with new labels |

The Rust product at `bf27a81` uses Rune `30b9bd6`. On Linux the ignored tests
use temporary stores, synthetic conversations and the offscreen renderer.

| Scene | Window in points | What it exercises |
| --- | --- | --- |
| `chat-black`, `chat-light` | 1420 by 900 | Single populated conversation |
| `compact-black` | 680 by 640 | No sidebar, shortened folder and title |
| `split-black` | 2240 by 550 | Two drafts and maps, first timeline at 41 points, second following |
| `edited-black` | 2240 by 550 | Both drafts after an editing replay |
| `tail-black`, `previous-black`, `next-black` | 2240 by 550 | Return to end and turn arrows in the left pane after editing both drafts |
| `unequal-light`, `clamped-light` | 1500 by 1000 | Four panes after real pointer drags, including both axis limits |
| `history-black` | 2240 by 550 | Two 64-message timelines, one detached at 3,101 points and one following the tail |
| `grid-light` | 1500 by 1000 | Four headers, three histories, one blank pane, both divider axes |
| `tabs-black` | 620 by 700 | Two tabs with pane two active |
| `zoom-black` | 1420 by 900 | Pane two maximized |
| `draft-black`, `empty-light` | 1420 by 900, 680 by 640 | Unsaved pane and empty saved thread with starter buttons |
| `welcome-black` | 1420 by 900 | Setup page with three eligible synthetic accounts |

The samples lay out with
Rune's own faces: `check::open` drops its fonts guard before the first
layout, so `fonts.kn` is measured without one as well.

Rune keeps a text run's width up to a 64th of a point less 0.001
(`text_width`), rounds element positions and sizes to the nearest 64th, and
lays out with flexbox defaults except that items do not shrink unless asked.
Taffy scales a shrinking item by its inner flex basis, without padding.

## Native text measurements

The build reads Inter Regular, Medium and SemiBold from Rune `30b9bd6` in
Cargo's git checkouts. Set `P3_RUNE_ROOT` to use an existing checkout at a
different location. `P3_RUNE_MONO` defaults to
`/usr/share/fonts/liberation/LiberationMono-Regular.ttf`. The build checks
all four hashes as in [the Rune checks](../rune-needs/fonts.py). Keep the
executable and its `.faces` sibling together. Each task loads them once.
The build and live process never read the Rust metric lists.

The desktop requests one of eleven styles and preserves the original
binary32 size for the fractional monogram and inline code styles. Weights
560 through 700 in these styles select SemiBold. Rune returns byte spans
and advances after substitution and positioning. Rich text shapes each
style separately. Each inline code pad is 3.5 points and a line containing
inline code uses the Rust probe's 23.797 points. Elision measures the
prefix with its ellipsis, trims trailing ASCII spaces and clips the first
scalar when a nonzero box is too narrow. Soft breaks follow ASCII spaces
and hyphens. A long unbroken Latin word can overflow.

For bounded substitution work the task splits long runs near 1,024 bytes
at a word or line boundary when available, otherwise at a UTF-8 boundary.
Shaping context stops there. Short runs up to 256 bytes share 509 slots.
A hit requires matching style, length and bytes. Arena offsets are rebuilt
on every use. The scratch cluster count is bounded by the 1 MiB text arena
plus one suffix.

The supported repertoire is printable ASCII, Latin-1 from U+00A0
through U+00FF except U+00AD, U+2013, U+2014, U+2018, U+2019, U+201C, U+201D,
U+2022, U+2026 and line feed. Other scalars keep their original bytes and
reserve one em each, with a soft break before each estimated cell.
U+0300 through U+036F, U+200D and U+FE00 through U+FE0F reserve zero.
These estimates do not model bidi order, graphemes, script shaping or a
fallback font. Caret events still address UTF-8 scalar boundaries. The
separate paint host uses Pango for drawing and pointer geometry.

`font_test.py` uses the desktop task's `--measure` option to compare
1,089 advances and 107,811 ordered pairs with Rust, then tests all 198
printable scalars in every style. The 77 new Rust text elements cover
accented words, punctuation, clipping, very narrow labels, soft wraps,
hard lines and a trailing newline. The test also checks unsupported
scripts, combining marks, emoji, long runs, five invalid style requests,
four damaged font banks and a valid relocated bank. In a live split pane
it compares the width of a newly inserted label to Rust and checks UTF-8
selection replacement while the other draft stays unchanged. The probe returns width
in 64ths, line count, original binary32 advance bits, cluster count and
fallback count. Its timing run excludes GTK, Cairo and Pango.

One guarded x86-64 run of `split-black` measured 31.58 ms median for five
process starts including layout and output to a null sink. Twenty warmed
resizes alternating 2,240 and 2,239 points measured 10.47 ms median
including pipe transport and Python frame decoding. Before caching short
runs the same measurements were 64.22 and 39.83 ms. These are observations
on this machine. The check prints timings without a performance threshold.

## Ported

| Region | Rust source replaced | Check |
| --- | --- | --- |
| Workspace row, main column, window edge | `view.rs` `workspace`, `window_header`; `frame.rs` `finish` | `./check`, 3 boxes a scene |
| Project sidebar | `sidebar.rs`, `assets/brand.rs`, `grid.rs` `edge`, `identity.rs` | `./check`, 155 boxes in the chat scenes |
| Toolbar | `view.rs` `toolbar`, `toolbar_actions`, `thread_controls`, `details_toggle`, `split_control`, `folder_button` | `./check`, 26 to 29 boxes a scene |
| Panes, history, maps, drafts and onboarding | `grid.rs`, `view.rs`, `reading.rs`, `minimap.rs`, `accounts.rs` | 7,079 boxes and 985 text widths across seventeen complete scenes |

The pane table holds the draft, optional parent and vertical offset per slot.
An absent offset means follow the tail. Rune `stick_settle` and `stick_far`
(Kern `32937f8`) resolve offsets and the return button in 64ths of a point.
The next pass reads each viewport's size and the intersection of its own
messages. Mutations check that changing a draft or offset leaves the other
pane unchanged. The check also exercises 22 state refusals, the 128-message
boundary, equivalent escapes, malformed reference rows and duplicate paths.

The full-tree comparison accepts one to four ordered slots, up to 128 messages
per visible timeline and 4,096 elements across the window. It rejects longer histories before emitting any layout.
The state file and labels share a 1 MiB arena. The forms reader decodes
strings in place so a long reply needs only one copy.
Starter buttons fit one row. Histories are idle,
unpaged and free of live jobs. The comparisons cover geometry, text widths,
picks and editor snapshots. They do not establish parity for color, opacity,
rich text, glyph placement or every label. Edit history,
attachments, quotes, inspector, other pages and popups remain open.

## Pointer checks

`hit_test.py` passes just the coordinates from the frozen hit table to the
Kern task as `table probes` with columns `x y`. It compares all 5,010 hits
and misses against Rune, including controls covered by a scroll clip,
draggable header backgrounds and out-of-window points. Each scene includes
the floored center of every element with repeated coordinates removed and
four boundary probes. The picker walks the tree backwards and checks parent
clips. It assumes rectangular targets in normal paint order. Rounded corners,
overlays, hover changes and dragging outside the dividers remain open.

## Grid dividers

`grid.rs` keeps one column share for both rows and a separate row share.
The optional single-row `splits` table stores their binary32 bits. Absent
shares default to half. The usable width excludes the rail, 20 points of
padding and a 10-point gutter. Height excludes the 52-point toolbar, 18
points of padding and the gutter. Clamp the nearer edge to 305 points
horizontally or 232 vertically, within 15 to 50 percent of the available
axis. A smaller viewport clamps the display without changing either saved
share. Finer grow weights use the local float path.

The host routes a press anywhere on a 10-point grid separator or the
5-point rail edge. Events 21 through 24 are down, move, up and cancel.
The second word carries the click count on down. Coordinates are signed
32-bit logical points with a limit of 65,536 either way. Motion is relative
to the original press. Cancellation retains the last value and releases
capture. A double click resets that axis. The rail ranges from 210 to 384
points and resets to 266. GTK handles Escape, gesture cancellation, focus
loss and resize. In a GTK 4 window on an isolated Wayland desk a drag
moved the divider from x=918 to x=1098. The two editors gained and lost
180 points respectively. Zooming and restoring preserved both drafts
and the split.

`drag_test.py` replays the 26 events in `grid-light.drags.kn` from Rust.
It compares the active pane and all four divider positions at each step
and the complete trees after the unequal and clamped drags. The trace
includes zoom, tabs, viewport clamping, an outside release, cancellation,
a stale release, double click and rail limits. Extra cases cover five
misses, switching tabs mid-resize, five invalid packets and five invalid
split tables. Inspector resizing and keyboard shortcuts remain open.

## Editor replay

`input_test.py` feeds only the five input columns of the Rust trace as
`table events`. The task dispatches clicks through the hit tree. For every
step it returns the active pane number, byte anchor, byte focus, byte count
and draft bytes, followed after the last step by the complete tree. All 17
snapshots and the resulting tree are checked against Rust, including the
widths of both edited prompts. Missed titles, malformed keys, Enter without
Shift and excess events must fail without partial output.

Rune `field_key`, `field_move` and `field_edit` (Kern `4acfdab`) handle the
Linux key decisions. The replay starts at the end of each draft. It covers
Left, Shift+Left, Right, Backspace, Delete, Select All and printable ASCII.
Event 13 clicks a title or tab, 14 inserts pasted text and 15 with Shift
inserts a newline. Arrow and deletion targets are scalar boundaries.
Grapheme clusters, IME, soft-line motion, undo and submit remain open.
Each request accepts up to 256 events, with separate 1 MiB limits on the
arena including intermediate drafts and on the buffered snapshot stream.

## Offline window

`src/live.kn` keeps the task alive across input events. `host.py` exchanges
frame records over pipes. `window.py` connects a GTK 4 drawing area, pointer
and keyboard to that task. `paint.py` uses Cairo, Pango and librsvg to draw
the tree with the project's brand and provider assets and the control paths
in `desktop/src/controls.rs`. The Linux host needs Python 3 with PyGObject,
PyCairo and introspection data for those libraries.

From the project root, build both tasks with `bin/guard kern/desktop/check`.
The checks run offscreen. Choose a sample scene or a snapshot from an
[imported Kern store](../store/README.md#workspace-snapshots).

```sh
kern/desktop/window.py split-black
kern/desktop/window.py --store /path/to/imported-store
kern/desktop/window.py --store /path/to/imported-store --thread 13 --thread 21
```

The window opens the saved panes in order. Supply one to four distinct
thread IDs to override the layout or open a store with no saved panes.
The first pane is active. Snapshots use the black palette, empty editors
and no account usage data. The host passes the snapshot through an
anonymous memory file. The store releases its read lock before the window
opens. Reopen the window to see later changes.

The live desktop supports 2,048 messages per pane. The snapshot and
window settings together must fit below 1 MiB with space for generated
labels. Oversized histories are refused. Paging remains open.

Click a title, prompt or tab to focus a pane. Type printable characters, select with Shift
and arrows or Ctrl+A, delete, use Shift+Enter for a newline, maximize and
restore, scroll a conversation, return to its end or pick a turn from the map.
Click inside the prompt to place the caret or Shift-click to extend the
selection. Pango uses the displayed line and scroll offset. Kern checks
the visible editor and UTF-8 boundary. Wheel events move 48 points per step. Other
controls are visual only. There is no writeback, provider connection,
send or OS clipboard support. Closing the process discards the drafts.

`workspace_test.py` checks saved and selected panes, including an unloaded
first turn, a 600,000-byte reply, custom providers and invalid selections.
It also checks that a second process can edit and compact the store while
the first window retains its snapshot. It creates a parent and child,
saves the child first, compacts the store and checks both messages appear
in the correct panes after reopening.

`live_test.py` compares the initial and edited live trees to Rust and
replays all editor snapshots. It checks wheel isolation, return to end,
zoom, tab activation, restoration after resize and ignored typing on the
welcome screen. Truncated headers and payloads, invalid UTF-8 and
out-of-range caret geometry must fail.
It replays three clicks captured by Rust, checks every resulting tree and
compares clicks at the ends of the track with the arrow destinations.
A click inside a pane activates it, including a press on a nested button.
Navigation puts the prompt 24 points from the top where the range permits.
Map previews, dragging, keyboard navigation and paged history remain open.
A live request carries five little-endian unsigned words (key, modifiers,
x, y and payload length) followed by up to 65,536 bytes of UTF-8. Event
16 sets window dimensions and 17 scrolls the viewport at the pointer.
Query 18 sends a viewport-relative caret top biased by 2147483647,
caret height and viewport height in 64ths, with a zero payload length.
It returns the signed vertical delta in 128ths on its own line. Events
19 and 20 place or extend the caret at the UTF-8 byte offset in the second
word. The next two words are the pointer position in logical points.
Drafts and updated messages share 256 KiB of scratch space and compact after each edit.
`paint_test.py` draws each scene to a Cairo image in memory and rejects
blank frames. A twelve-line insertion checks that only the active editor
scrolls and that returning to the first byte reveals the first line.
The paint check covers clicks after scrolling, clipping, multibyte text,
Shift-click across a newline, invalid offsets and selection replacement.
A separate GTK 4 check on an isolated Wayland desk exercised pane focus,
typing, multiline placement, a click after `é`, scrolling and zoom with
draft retention. IME composition and pixel parity remain unverified.

## Shared Rune layout

See [Rune needs](../rune-needs.md) for the inventory. The desktop checks
the shared decisions against the full Rust scenes on every run.

* `line_solve` (`ce2410c`) distributes space after the desktop resolves
  intrinsic minima, insets, gaps and margins. Exact multiples of 1/64 point
  fit its records. Lines with finer measurements or padded shrinkable
  children use the local float solver to keep the inner shrink basis.
  Alignment, cross sizes and absolute positioning stay in the desktop.
* `font_measure` (`4074c5e`) supplies cluster boundaries, advances and
  break flags. `greedy_mark` and `greedy_break` (`5f912a7`) choose breaks
  in units of 1/16384 point. The desktop handles trailing blanks, hard
  lines and the padding on each side of inline code.
* `field_reveal` (`49d700e`, `76da79e`) uses Pango's shaped caret and
  the clipped composer height at scale one. The host keeps one vertical
  offset per pane and clamps it to the text height. These composers wrap.
  Horizontal `field_shift` belongs with future single-line fields.
* `virtual_camera` and `virtual_skip` (`de65d6f`) clamp wheel offsets and
  partition measured rows. `stick_candidate` and `stick_settle` (`32937f8`)
  keep the first visible message at the same point when earlier rows change.

## Live history

The full-tree comparison preserves the Rust reference limit of 128 rows
per conversation. Live mode uses a measured window above 32 rows, up to
2,048 ordered positive message ids per pane. At a new width the task sizes
each bubble separately, reusing its temporary nodes. It caches heights
in 64ths of a point, builds prefix positions and uses binary searches for
the viewport and half a viewport of overscan on each side. Two optional
spacers preserve the omitted extent and the 18-point gaps. The turn map
can seek to prompts outside this range. Initial measurement and reflow
are linear in history length. Edits invalidate only the changed height.
The task indexes prompts when it loads the pane. Scrolling reuses the
prefix positions and binary searches both row boundaries and the active
turn. After an edit, only the suffix starting at the earliest changed
row needs new positions. Compacting changed text still scans the message
table after writes. Pointer motion and scrolling skip that copy.

Event 25 replaces the body of an existing message and 26 appends a UTF-8
chunk. Send pane number, message id and zero after the event code. The
body limit is 65,536 bytes. The live frame header appends each pane's
vertical offset in slot order in 64ths of a point. Updates are in memory
and can address a hidden pane. Provider delivery, adding or removing rows,
paging and retention of interactive state in unmounted bubbles remain open.

`history_test.py` checks the initial mounted paths, order, roles, boxes and
text widths against the full Rust tree, excluding the range spacers.
`history-black.updates.kn` records five body changes and 45 visible rows
across the six snapshots. The replay compares each message id, rectangle
and scroll offset. A separate synthetic case uses 2,048 prompts on each
side, bounds the initial mount to 20 messages, changes heights in both
panes, switches to tabs and back and seeks to the final prompt. Refusals
cover excess and duplicate rows, invalid pane, wrong thread and bad flags.

## Kern gaps

| Gap | Workaround here | Status |
| --- | --- | --- |
| No floor or round for floats in tasks | `floor64` adds and subtracts 2^52 | Open |
| Single include directory | `build.py` assembles private fragments and imports shared Rune files | Kern `364b3e3` supports source includes |
| Native store integration | `forms.kn` reads a snapshot from the Kern store | Read-only panes work. Live updates and writeback remain open |
| Complex shaping and font fallback | Static Latin faces and bounded estimates outside the supported range | Shared Rune work remains |
| A reserved word used as a name (`open`, `number`, `target`, `table`, `icon`, `layout`) reports only `E03 expected a name` | Renamed | Open |

Design notes for Kern: a procedure called as a statement must return zero,
so builders return 0 and leave the node in `cur` (open) or `made` (just
closed); an unused procedure is an error, so helpers land with their first
caller.
