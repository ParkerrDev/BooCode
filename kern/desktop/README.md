# kern/desktop

The P3 desktop window in Kern. The Rust desktop (`desktop/src`) builds
the reference window with Rune. An offscreen test freezes what Rune laid
out for fixed sample states. The Kern window reads the same
states and must lay out the same boxes, to the thousandth of a point.

Run `bin/guard kern/desktop/check` from the project root to build the Kern task and compare every element's path,
role, box, tree order and every measured text width in all seventeen scenes.
It rejects duplicate paths and text ids, malformed inputs and excess history.

[The SlopLang launcher](launch.kn) parses the desktop arguments before
the host opens a store or a private session. Run `window.py --help` after
building to list the samples and options. The build takes the sample names
from the reference directory. The launcher checks for conflicting sources,
duplicate panes, missing recovery and duplicate or relative provider paths.
It keeps everything after `--diagnose` as crash facts, even a process name
that starts with a hyphen.

[The launch rule](src/launch_route.kn) selects the host actions for a sample,
a snapshot, an existing workspace or a new project. The [specification](src/launch_route.spec.kn)
checks each action independently. A valid plan starts with a zero byte,
the action bits, slot, review flag and four counts for threads, executables,
reports and crash facts. Zero-terminated fields carry the sample, directory,
private directory, snapshot, usage executable and report ID, then the
counted groups. Paths retain their original filesystem bytes. The host
checks the frame length before invoking the selected bindings.

Opening an existing store with `--workspace` or `--store` first runs
[check-format](../projects/README.md#native-commands). An incompatible
header stops startup once with a message on stderr, before reading
crash reports, creating private state or starting GTK. Use the matching
`build/projects` binary from the desktop build. This check covers the
desktop entry point. It cannot prevent a separate service from retrying
or a different client from replacing files after the check.

## How it works

`build.py` assembles the private fragments in `src/` and packs four required
TrueType files and an optional Arabic face in `build/desktop.faces` next to the executable. The live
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
| `faces.kn` | Rune font | Loads the required faces and the optional mixed editor pair |
| `text.kn` | rune-text `measure`, `text_width` | Shapes style runs, wraps clusters and measures elided labels |
| `geometry.kn` | rune-text `cursor_from_point` | Maps a visible multiline field point to a grapheme boundary |
| `caret.kn` | rune-text `TextFlow::caret`, `range_boxes` | Measures a directed range and the visible lines in the active field |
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
| `history_transfer.kn` | Private renderer handover | Rechecks previously measured row heights on Rewind |
| `messages.kn` | `view.rs` | Message bubbles, provider labels and actions |
| `activity.kn`, `activity_actions.kn` | `work/view.rs`, `work/rows.rs` | Saved call counts, timings, paging and reply validation |
| `markdown.kn` | rune-kit Markdown | Paragraphs, bold runs, inline code and fenced code blocks |
| `minimap.kn` | `minimap.rs` | Positions the turn map using visible messages from the first layout pass |
| `hit.kn` | Rune `element_at_with`, `Pick::interactive` | Topmost interactive element, clipping and window bounds |
| `reply.kn` | `branches.rs` Studio::respond | Verify an assistant response and prepend its quotation as a private edit |
| `navigation.kn` | Rune TextEdit and TextFlow | Move on measured lines and query strict neighbors |
| `input.kn` | `layout.rs`, `view.rs`, Rune field keys | Focus pane titles and tabs, apply single-caret edits and refresh layout |
| `workspace.kn` | `layout.rs`, `session.rs` | Route pane actions and transfer editor state by thread |
| `shelf.kn`, `shelf_actions.kn` | `drafts.rs` | Browse a project's saved drafts, preview, insert, edit, copy, remove and undo |
| `window.kn` | `view.rs` workspace, `frame.rs` | The workspace row, the main column, the window edge |

## Reference

The ignored tests in `desktop/src/samples/kern_reference.rs` generate
the rendering references. The [Rewind probe](rewind_reference.py)
generates the three transaction tables in the same temporary directory.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
export P3_KERN_REFERENCE=$(mktemp -d /var/tmp/desktop-reference.XXXXXXXX)
bin/guard cargo test --locked --offline -p omarchycode-desktop kern_ -- --ignored --test-threads 1
bin/guard python3 -B kern/desktop/rewind_reference.py --output-dir "$P3_KERN_REFERENCE"
for file in kern/desktop/reference/*.kn; do cmp "$file" "$P3_KERN_REFERENCE/${file##*/}" || exit 1; done
bin/guard kern/desktop/check
```

Run `bin/guard kern/desktop/check --arm-scenes` to build the desktop tasks
in a temporary directory and compare the same 17 scenes under
`qemu-aarch64-static`. The Python host also replays launch, delivery,
preview, editor transfer and limits checks against the AArch64 programs.
The check leaves the native desktop build in place and opens no window.

| File | Contents |
| --- | --- |
| `SCENE.kn` | The sample state as forms tables: window, palette, projects, threads, providers, panes, messages |
| `SCENE.boxes.kn` | Every element Rune laid out: path, key, role, box, opacity, text; then the text elements' resolved styles |
| `SCENE.hits.kn` | Integer coordinates with the picked element index or -1 for a miss |
| `split-black.edits.kn` | Input events and Rust snapshots after each step |
| `geometry.kn` | Rust text and triples of x, y (64ths of a point) and UTF-8 byte offset |
| `carets.kn` | Plain field text, directed range, scroll and exact reply bytes from the Rust capture |
| `reply/actions.kn` | Private Reply, Undo and Redo byte counts, SHA-256 digests, directed selections and refusals |
| `navigation/keys.kn` | Rune visual key sequences, directed selections, affinity, x and strict neighbors |
| `split-black.pointer.kn` | Rust presses in two prompts with the resulting pane, anchor and focus |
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

On hosts with Pango's `FontMap.add_font_file`, the GTK adapter opens
the packed faces on anonymous descriptors for the lifetime of the
process. Active and inactive editors use that font map and fractional
advances. The selection test compares both edges of the final letter in
`preserve this selection` with Rune to within half a pixel. Older Pango
versions retain the system font map, where a substituted face can put
the highlight beyond the last letter. No system font is installed.

Rune's `unicode_measure(4, 2, 0)` from Kern `eb958ce` now measures both
live and batch text. The desktop selects Inter first for sans and
Liberation Mono first for code. It selects the weight in each family
independently. Weights 560 through 700 in the eleven styles select
Inter SemiBold. The fractional styles keep their original binary32 sizes.
The first face covering the base and all its marks wins. Both style and
original bytes must match a cached run. Each process has one immutable
bank, family order per style and missing-glyph policy. The same 131,072
entries now hold 383 short runs up to 256 bytes and 31 long runs up to
1,056 bytes. The latter allow a complete lookahead cluster at a split.
Each lookup tries up to six slots in its own size class. A miss fills
the first empty slot or replaces the original slot if all six are full.
Arena offsets are rebuilt on each hit. The font checks wrap both slot
ranges, evict two of eight colliding strings in each and compare with
cold single-string measurements. They also cover styles and split points.

The supported subset includes Latin, Greek, Cyrillic, selected punctuation,
Han including Extension B and 41 combining marks. Rune orders and composes
up to seven marks on a base. An unmapped unmarked scalar uses the primary
face's glyph zero advance. LF has no glyph. Mono uses two cells for Han
and the non-ASCII cell rule for marked ASCII bases. Inline code retains
3.5 points of padding on each side and the measured 23.797 point line
height. Selected CJK and fullwidth punctuation uses the primary face's
glyph advance, including glyph zero, or two cells in mono.

An incomplete marked cluster would stop Rune's input stream. The desktop
checks coverage first. If neither face covers the cluster, a mark in
U+0300 through U+036F is unsupported or the seven-mark limit is exceeded,
it keeps the base advance and the entire original byte interval. Other
unsupported bases reserve one em each. Standalone unsupported combining
marks in that block, U+200B through U+200D, U+2060 and U+FE00 through
U+FE0F reserve zero. These estimates preserve input bytes. Full
normalization, bidi, joining scripts, emoji shaping and font discovery
remain open beyond the [mixed editor](#mixed-arabic-and-latin-fields).
GTK draws ordinary runs with Pango and uses [native pointer geometry](#native-pointer-geometry)
for clicks in supported fields. Pango handles the remaining clicks.
The native comparison excludes rasterization and mark offsets.

The desktop splits near 1,024 bytes for bounded substitution work. It
prefers a recent word boundary and shapes through the next cluster for
pair positioning, then rewinds whole clusters before continuing. This
keeps bases and marks together, including during elision. Longer contextual
substitutions across chunks or rich style changes can still differ. The
scratch cluster count is bounded by the 1 MiB text arena plus one suffix.

`font_test.py` calls the desktop task with `--measure`. Normal rows report
width in 64ths, lines, raw binary32 advance bits, cluster count and count
of secondary, missing or estimated clusters. The five-column `record`
form reports raw total advance bits followed by each exclusive UTF-8 byte
end, selected face index, first glyph id and cluster advance bits.

* [unicode.kn](reference/unicode.kn) freezes 95 Rust runs over five styles
  with system and bundled font discovery disabled. Checks cover both
  family orders, composition, stacked and reordered marks, missing Han,
  mixed scripts and mono cell widths.
* [marked.kn](reference/marked.kn) adds 30 Rust wrapping and elision
  cases to 77 labels, 1,089 advances and 107,811 ordered pairs. The
  original 198 printable scalars still run in all eleven styles.
* The suite checks all 41 marks on x in both families, seven and eight
  marks, an incomplete cluster, 32,000 marks followed by another label,
  and nine sequences at five offsets around chunk boundaries. It also
  tests four damaged banks, relocation and five invalid style requests.
  In the live split pane, separately inserted marks change font selection
  without changing the adjacent draft. Widths match the Rust records.

One guarded x86-64 run of `split-black` measured 31.69 ms median for five
process starts including layout and output to a null sink. Twenty warmed
resizes alternating 2,240 and 2,239 points measured 10.09 ms median with
pipe transport and Python frame decoding. These observations exclude GTK,
Cairo and Pango. The check prints timings without a performance threshold.

### Unicode line breaks

The live task and the offscreen probes use Rune `a5c1fd5` as described in
[the adoption notes](../rune-needs/README.md#unicode-line-breaks).
`lb_analyze` reads the whole UTF-8 paragraph across shaping runs.
`lb_project` maps opportunities to cluster starts. The desktop passes
those flags and advances in 1/16384 point to Rune's greedy breaker. Plain
conversation text and the prompt and draft editors allow emergency breaks.
Markdown and the welcome label use regular breaks, so long words can
overflow. Breaks keep Unicode 18 graphemes and ligatures together. CRLF
is one hard break. CR, LF, U+2028 and U+2029 also force a new line. Spaces
hang at soft wraps. At hard breaks and paragraph ends, spaces count up
to the available width.

A separate 509-slot cache holds scalar flags for complete paragraphs up
to 256 bytes. Hits compare length and every byte. A width or style change
can reuse the flags, then project them onto the current clusters. A shaped
run never stores surrounding paragraph decisions. Above 65,536 bytes,
on dictionary requests such as Thai, or with synthetic inline code padding,
the desktop keeps the provisional breaks from shaping. This fallback
preserves the entire input and hard breaks. It can differ from Rust for
punctuation and dictionary boundaries. The intrinsic minimum still uses
whitespace-delimited runs. Pretty wrapping and mixed wrap policies remain
open.

[The Rust capture](reference/linebreaks.kn) uses the isolated font bank
with Rune `30b9bd6`, Parley 0.12.0 and icu_segmenter 2.4.0. The
[reference commands](#reference) regenerate it. `font_test.py` expands
the `copies` column, then checks 386 layouts, all 1,936 exclusive UTF-8
ends and visible line widths, the widest line and total height at a
22-point line height. The eight-column probe reports fallback (0), fresh
analysis (1) or cache hit (2), followed by byte end and width pairs, then
width and height in 64ths. The test converts to Rust's thousandths.

* Both wrap modes and both families cover punctuation, negative numbers,
  mixed scripts, combining marks, nonbreaking and zero-width spaces,
  joiners, hard separators and trailing whitespace.
* Four 780-point captures replay in the live split composer. In the first,
  the closing comma and preceding Han character move together onto line
  two. The first capture repeats after the other three.
* The checks include hash collisions, 256 and 257 bytes, a shaping split,
  65,536 and 65,540 bytes against Rust, a dictionary fallback followed by
  a cache hit, joined emoji, flags, excess marks, an empty label, a long
  CRLF ending and two invalid modes.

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
rich text, glyph placement or every label. Persistent undo history,
attachments, structured citations, inspector, other pages and popups remain open.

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
inserts a newline. [Rune grapheme scanning](../rune-needs/README.md#field-editing)
from Kern `8e85897` uses P3's Unicode 18 data. Left and Right follow
graphemes. Backspace can remove a single combining mark. The desktop
allocates the field buffer to match its 1 MiB text arena so scanning
never starts partway through a long grapheme. `grapheme_test.py` compares
six live keyboard actions at 228 carets with the Rust capture, including
the selection, removed bytes and surviving text. See [mixed fields](#mixed-arabic-and-latin-fields) for visual arrows. See [input method composition](#input-method-composition)
and [sending a prompt](#sending-a-prompt) for the writable workspace.
Each request accepts up to 256 events, with separate 1 MiB limits on the
arena including intermediate drafts and on the buffered snapshot stream.

### Visual line navigation

The live editor uses [Rune visual navigation](../rune-needs/README.md#visual-line-navigation)
with policy 18 for the Linux desktop pin. For GTK, give popup and
application commands priority. When the field owns navigation, send
one event and consume the ordinary frame. Use the new anchor and focus
in [query 36](#native-caret-and-selection-geometry) to reveal the caret.

| Keys or gesture | Event | Arguments after the event number |
| --- | --- | --- |
| Up, Down, Home, End | 2, 3, 4, 5 | `mods, 0, 0, 0` |
| Ctrl+Home, Ctrl+End | 4, 5 | `10, 0, 0, 0` |
| Place from a point, extend from a point | 38, 39 | `scroll_y_64, x_64, y_64, 0` |

Use `window.send(key, mods)` with zero for a plain key. Add 1 to the
modifier for Shift. Shift retains the anchor. Vertical motion remembers
the original x across shorter lines. Up above the first line keeps x
and lands at byte zero. Down below the last line releases x and lands
at the end. Horizontal movement, word actions, Home, End, select all,
pointer placement and edits clear x. Moving closes a typing run without
writing text or adding an undo step. Each thread retains its own column
and affinity across a live workspace handover.

Events 38 and 39 take the same fixed-point coordinates and scroll as
[query 34](#native-pointer-geometry). They pick the field and remember
which side was hit. A miss leaves the frame unchanged. At a soft wrap
a trailing hit draws at the preceding line end and a leading hit draws
on the following line. The desktop pin computes vertical moves from
the downstream line even after an upstream hit. Shift+Up and Shift+Down
retain the old side. Home and End use downstream affinity, so End at
a wrap can draw at the start of the following line. Events 19 and 20
still place a supplied byte downstream. Use them for a host fallback.

For diagnostics send `window.request(37, 0, 0, 0, "")`. Read one LF-ended
line of tab-separated signed decimals, without a frame. The first six
values are anchor byte, focus byte, side (0 downstream, 1 upstream),
preferred x, zero-based row and actual x. Two triples follow, up then
down, each giving byte, side and preferred x for a strict hit from
the displayed side. A missing neighbor is three -1 values. The x values
are raw binary32 bits in logical points, including negative x in mixed fields. A free column is
-1. The query leaves the editor unchanged.

The task caches one measured layout by exact draft bytes, face and wrap
width. It uses the same untrimmed ends as painting, including hanging
spaces and the final empty row after a newline. The shared visual buffer
holds 65,536 bytes. Larger drafts use the desktop's provisional line
breaks and scan to the adjacent row for keyboard movement. Query 37
returns a single -1 for those drafts, invalid arguments, a missing field
or unsupported shaping. For tabs and unsupported scripts,
a key needing measured geometry leaves the selection in place and
`window.action(19)` consumes warning 4. Document edges still work.
The single-direction path covers plain left-to-right fields. GTK dispatches these keys,
resumes caret reveal after movement and checkpoints changed selections
when private recovery is enabled. A native pointer hit uses event 38 or
39. Unsupported layouts retain the Pango position and events 19 and 20.

[navigation_test.py](navigation_test.py) replays 955 steps in 190 traces
from 13 synthetic fields with the pinned Rust editor, including directed
selections, marks, mixed scripts, CRLF, blank lines, hanging spaces,
word and emergency wraps. Eight traces start from a trailing click at
a soft wrap, including four with a reversed selection. The test compares
all 12 integers after each step and checks the query 36 caret row and x.
Additional cases cover pointer affinity, reflow, long prompts, thread
handover, undo and redo, read-only revision selection and invalid packets.
The guarded reference suite regenerates the navigation capture. To check
it separately, run these commands from the repository root.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
capture=$(mktemp /var/tmp/navigation.XXXXXXXX)
bin/guard python3 -B kern/desktop/navigation_reference.py > "$capture"
cmp "$capture" kern/desktop/reference/navigation/keys.kn
rm "$capture"
bin/guard kern/desktop/check
```

### Mixed Arabic and Latin fields

The desktop uses [Rune profile 18](../rune-needs/README.md#mixed-field-keyboard-movement)
for supported Arabic and mixed Arabic and ASCII prompts. It shapes and
wraps the whole field once per distinct text and width, including hard
breaks. The last result is cached. Arrow keys, Shift selections, Home,
End, hit testing and painting read the same visual rows. Clicking the
other pane uses the layout that was visible before the focus change.
Word shortcuts and deletion keep their original semantics.

The build accepts a fifth face when `RUNE_RTL_FACE` or the default
`/usr/share/fonts/noto/NotoSansArabic-Regular.ttf` matches Rune's pinned
SHA-256. The two-face shaper pairs it with Inter Regular. The painter
checks both selected font checksums before drawing glyph IDs with
Cairo. Without those exact fonts, Pango draws and picks the field.
No font files are installed or tracked.

The native path covers 14 point regular fields up to 4,096 UTF-8 bytes
with an integral wrap limit rounded down from the available width.
The [shared shaper](../rune-needs/README.md#wrapped-rtl-fields) can
refuse a whole field, including unsupported marks, ligatures and
scripts. Supported preedit text uses the same two faces and wrapping
as committed text. Hebrew, emoji mixed with Arabic and larger drafts
use the existing fallback. Visual navigation is limited on fallback.
A scalar offset supplied by the host inside a marked grapheme keeps
its exact Shift anchor. Movement starts at the cluster's first byte.

Query 36 returns `-1` for a mixed frame. The host then requests
`(81, scroll_y_64, anchor_byte, focus_byte, 0)`. Query 82 takes
`(82, scroll_y_64, pane, 0, 0)` to paint another pane without a caret,
selection or automatic scroll. Either request can return a single
`-1` line. Otherwise the LF-ended header has eleven tab-separated
integers. The first two are glyph and box counts. The rest are
height, view, scroll, reveal, origin and the clipped caret rectangle
in 64ths of a point. Only the painted stroke moves inward at the
right edge. Query 37 retains Rune's actual x.

Read the two binary arrays in sequence. Each visible glyph is a
little-endian `<IIff>` record with face (0 Arabic, 1 Inter), glyph ID
and x and y in points. Each selection rectangle is `<Iffff>` with a
row number and two corners. Add the field position and the supplied
vertical origin, then clip to the visible field. Disjoint highlights
on a single row stay separate. The private history block uses the high
bit of its change count for the preferred column's sign. Old unsigned
columns are unchanged. A pane width change clears the preferred column.

Run `P3_VERIFY_GUARDED=1 bin/guard kern/desktop/check` with the reviewed
face to compare [live frames](mixed_test.py) to unmodified Rust probes.
Coverage includes 28 wide and narrow layouts, scrolled pointer hits,
visual key sequences, directional selections, glyph positions, two-pane
painting, scalar placement, undo and signed column handover. Without
the fifth face the ordinary check covers the four-face fallback. The
fresh mixed Rust comparison requires the fifth face.

### Word editing and clipboard

Ctrl+Left and Ctrl+Right move by word. Hold Shift to extend the selection.
Ctrl+Backspace and Ctrl+Delete delete to a word boundary. Double-click
places the caret and sends event 35 to select the word there. These use
[Rune word editing](../rune-needs/README.md#word-editing) with Unicode 18.
The full scan accepts up to 65,536 bytes. Deleting an existing selection
or collapsing it without Shift skips the scan.

Some movements need the ICU4X dictionary. To prepare it from the locked
desktop dependencies on a machine with the Cargo sources cached, run

```sh
source kern/env.sh
CARGO_BUILD_JOBS=2 bin/guard python3 -B kern/desktop/words.py
```

`kern/verify` also runs this step. The exporter checks the digest of
495,045 entries against Rune. The generated `build/desktop.words` holds
7,304,555 bytes and stays out of Git. The editor first loads it when
movement requires a dictionary. If the file is missing, the unsupported
move leaves the selection intact and GTK tells you why. Restart after
installing it. See `rune/word/NOTICE` in Kern before distributing the data.
With the dictionary present, [word_test.py](word_test.py) checks 10,264
keyboard actions and 453 selections against the frozen Rune behavior,
including a separate pass without the dictionary. It also checks undo
and the scan limit.

Ctrl+C copies the selection, Ctrl+X cuts it and Ctrl+V replaces it with
clipboard text. A message's Copy button reads its entire saved text from
the displayed snapshot. Paste accepts up to 128 KiB and checks the space
available after removing the selection. If the window changes frames or
starts another operation before the clipboard returns, paste stops and
asks you to try again at the current selection.

The desktop normalizes CRLF to LF in multiline drafts. It preserves lone
carriage returns. Thread search and sent prompt search drop CR, LF,
U+2028 and U+2029. The 128 KiB input limit applies before normalization.
The editor checks the resulting text against the field and workspace
limits after normalization. A paste with no remaining text leaves the
selection intact.

Query 150 sends five little-endian u32 values for the command number,
mode, anchor, focus and payload byte count. Modes 0 and 1 request copy
and cut with no payload. The desktop returns a u32 byte count followed
by just the selected UTF-8. The host sets the clipboard first and sends
event 6 for a successful nonempty cut. Mode 2 sends clipboard UTF-8 and
returns a u32 status. Zero means empty, 1 means accepted, 2 means refused
and 3 means the target changed. Only status 1 sends a new frame. Accepted
pastes use the same undo path as event 14. Direct event 14 still inserts
exact bytes for programmatic edits. The desktop rejects embedded NUL
in clipboard input and keeps each editor's single directed selection.

### Input method composition

The [GTK adapter](gtk_ime.py) connects the focused workspace composer
to the system input method. Compose a character or choose a candidate
as usual. During composition, Enter goes to the input method. Press it
again after the mark disappears to send. Escape, Ctrl+Z and Ctrl+Shift+Z
cancel a mark without changing the saved draft. Moving focus, selecting
with the pointer, changing layout or closing the editor cancels the
mark too. Only committed text counts as an edit for private recovery.

The host filters both key presses and releases. It retains the original
key event while the workspace worker is busy. A commit can follow the
end of preedit during the same event. The host retires the old context
before reset and ignores late signals. Polls keep running during
composition and transcript replacements wait for the mark to finish.
Detached pages use the existing keyboard handling. External candidate services still need integration checks.

[Composition](ime.py) is a synchronous adapter for the active composer
in a writable workspace. Use it on the same serialized stream as the
other window commands. The platform owns the input context and focus.

1. On preedit start, keep `h = Composition.begin(window)`. A direct
   commit without preedit can begin once in the same filtered key event.
   `None` means the editor or selection is unavailable. Never begin again
   on behalf of a callback from a cancelled context.
2. Pass the whole replacement mark to `h.preedit(window, text, cursor)`.
   The zero-based cursor counts Unicode characters, as in GTK. An omitted
   cursor goes at the end. A fourth argument supplies a second endpoint.
   A forward range marks the clause being converted. An empty string
   clears the visible mark and retains the ticket for a following commit.
3. On commit call `h.commit(window, text)` once. Only `True` warrants a
   private autosave. `False` means an accepted empty or unchanged edit.
   `None` means refusal. For refusal or a failed preedit, cancel the
   handle and reset the platform context. Never retry against a new pane.
4. Call `h.cancel(window)` before focus loss, layout changes, pointer
   selection, handover or closing. Invalidate the callback binding before
   resetting the input context, since reset may emit signals. An end
   without commit cancels after the current filtered event has completed.
   Retire the handle on either successful commit or cancellation.
5. Filter key events before editor shortcuts and send. Consume Return
   and keypad Enter for the whole composing event, including when the
   filter synchronously commits. Escape cancels. While marked, native
   undo or redo calls `h.cancel(window, history=True)`. The renderer
   checks the ticket before closing the typing group for a visible mark.
   An empty mark leaves the group open. Do not send another undo or
   autosave for this cancellation. The native send
   button and shared draft save are suppressed while a ticket is open.
   The host must also guard its direct keyboard delivery path.

After accepted updates, queue a redraw. The renderer clears the manual
scroll override. After drawing, `painter.ime_cursor` gives the caret
rectangle in logical window coordinates or `None` when unavailable.
Use the rectangle to position the candidate window. Native geometry
supplies the visible rows and the caret. The existing Pango fallback
also draws the mark and exposes a caret. Never recover draft contents
from the prompt node or frame header. While marked these show the
projection and its collapsed display cursor. Queries 28, 30 and 33
continue to read only the committed model and directed selection.

Packets use the existing five little-endian u32 words and UTF-8 payload.
For 55 through 58, 94, 99 and 151, read one u32 reply. Zero refuses without a frame.

| Event | Three arguments before payload length | Success |
| --- | --- | --- |
| 55 | Active pane number, committed anchor, committed focus | Nonzero renderer ticket, no frame |
| 56 | Ticket, first byte, second byte | 1 and frame |
| 57 | Ticket, 0, 0 | 2 for changed bytes or 1 for unchanged, then frame |
| 58 | Ticket, 1 for undo or redo cancellation (otherwise 0), 0 | 1 and frame |
| 59 | 0, 0, 0 | Six u32 words, no frame |
| 94 | Ticket, first scalar, second scalar | 1 and frame |
| 99 | Ticket, first scalar, second scalar | 1 and frame |
| 100 | 0, 0, 0 | Clause count and records, no frame |
| 151 | Ticket, first scalar, second scalar | 1 and frame |

Events 56, 57 and 94 take text. Both endpoints are relative to the mark,
or both `0xffffffff` for absent. Event 94 accepts GTK character indices
and maps both to bytes in a single scan of validated UTF-8. A position
past the end refuses the update without changing the projection. Event
56 retains the byte-offset interface. Query 59 returns three half-open byte
ranges in the displayed string, the exact mark, the underline expanded
to grapheme edges and the expanded conversion target. Missing ranges
are zero pairs. Paint kind 9 on the active prompt requests underlines.
The painter requests managed geometry with query 95 (plain) or 96
(mixed). A successful reply contains the same geometry as 88 or 89,
then a u32 count and that many little-endian records of four u32 values
giving x, y, width and height in field-local 64ths of a point. Beyond
8,192 records a count of 0xffffffff requests platform painting. An unavailable layout returns only the
usual `-1` line. The count is zero without a mark.

Pass optional `clauses=[(start, end, target), ...]` to `preedit` for
platform clauses. Offsets are UTF-8 bytes relative to the mark. Event
99 sends UTF-8, up to 16,384 little-endian u32 triples, then a u32
count. Query 100 returns the count before the normalized triples.
Invalid spans discard the entire list. Rune preserves order, overlaps
and multiple targets. Query 59 uses the first target or a forward
cursor range. An absent list splits at the cursor range if present.
GTK sends Pango runs in event 151 using the same framing as event 99.
The third word holds the underline enum in bits 0 through 2 and the
background flag in bit 3. Metal clips the final run to the marked text,
drops unstyled runs and treats double underlines and background highlights
as conversion targets. Other visible underlines become ordinary clauses.
Overlapping, reversed or unknown Pango runs leave the projection unchanged.

Native painting expands clause boundaries to graphemes. Each visual
interval wider than four points loses one point at each end. Underlines
occupy the bottom point, or two points for targets, before clipping.
Pango fallback uses single and double underlines at the original byte
offsets. [Clause tests](clause_test.py) cover 63 pinned Rune states,
Pango attributes, invalid packets and the native fragment limit.
Visual navigation query 37 is unavailable during a mark. Ordinary edit, pane, pointer and
resize commands invalidate the ticket even if the selection later
returns to the same bytes. Scrolling and outbox status can redraw it.

[The native task](src/ime.kn) uses shared Rune `ime_step`, `ime_floor`,
`ime_clause` and `ime_take`. The task owns the display splice, memory bounds,
ticket and editor integration. It refuses NUL, invalid UTF-8, a selection
inside a grapheme, marks over 16 KiB, projections or drafts over 128 KiB,
and edits that exceed the existing aggregate or arena limits. Truncated
packets and payloads over 128 KiB close the pipe. Events 99 and 151 allow
212,996 bytes including the clause records and count. Cursor bytes floor to
UTF-8 and Unicode 18 grapheme boundaries. A commit that joins with the
suffix advances the caret to the end of the joined grapheme, including
on redo. This is stricter than Rune's scalar offsets. Losing focus
cancels here even where Rune would finish by committing. The adapter
does not implement secure fields or detached pages. The GTK host owns key filtering.

### Reconversion

In a writable composer, unmodified Henkan can convert committed text.
The selection changes only when GTK starts a preedit during the key
press. With a collapsed caret, Rune takes the nonblank Unicode word
segment at that byte. A caret at the end of the document stays there.
A platform that already deleted the text supplies its own replacement
span. The adapter skips automatic selection in that case and on a
direct commit. A commit replaces the selected bytes. Undo restores the
original selection.

`Composition.begin(window, reconvert=True)` sends event 103 with the
same arguments as 55. The renderer selects the target and opens a
composition in one operation. Success returns a ticket and a frame.
A refusal leaves the selection and history unchanged.

For platform clients that need the text, query 101 returns the full
selection plus up to 1,024 bytes on each side, stopping at LF and UTF-8
boundaries. Unlike the GTK surrounding window, it can span a selection
larger than 4,096 bytes. A new context or frame retires the previous
handle. Open composition tickets block reconversion.

Query 101 takes the active pane, anchor and focus. A zero u32 refuses.
On success it sends ten little-endian u32 words followed by UTF-8.
The first five words are ticket, document origin, relative anchor,
relative focus and byte length. The remaining five give the relative
target start and end in bytes, conversion start and length in UTF-16
units, and the UTF-16 document feed position. Event 102 takes the
ticket and two relative byte offsets. Native selection clamps each
offset to the context and floors it to a scalar boundary. P3 refuses
partial graphemes. One means success with a frame. Zero refuses
without a frame. See [the reconversion replay](reconvert_test.py).

### Surrounding text

The focused writable workspace answers GTK's `retrieve-surrounding`
and `delete-surrounding` signals. The input method can receive up to
4,096 UTF-8 bytes of committed text around the selection. The renderer
withholds context for an open preedit or oversized selection. The GTK
adapter ignores callbacks during a workspace operation or after focus
loss. The input method can issue a direct deletion during key filtering.

Request `(97, pane, anchor_byte, focus_byte, 0)` against the current
frame. A zero u32 means unavailable. Otherwise read the returned u32
ticket, then four u32 values giving absolute start, local anchor, local
focus and byte length. The UTF-8 bytes follow. The shared Rune window
keeps its origin while both margins fit. It preserves the selection
direction for GTK, including when the anchor follows the focus.

Event `(98, ticket, offset, count, 0)` deletes Unicode characters relative
to the focus. Encode a negative offset as a two's complement u32. A
new frame or request retires the previous ticket. A zero reply leaves
the editor unchanged. Success returns 1 and a frame. The deletion must
fit inside the offered text and both endpoints must be grapheme
boundaries. The resulting selection collapses at the translated focus.
Undo restores the original directed selection. The adapter schedules
the same private save as a committed edit.

[The replay](surrounding_test.py) covers multibyte characters, CRLF,
joined emoji, stale callbacks, one-use tickets, clipping, undo and redo.

[The capture](ime_reference.py) compiles the locked Rune `30b9bd6`
TextEdit and its runtime caret function without a window. [The replay](ime_test.py)
checks [74 states](reference/ime/events.kn) across eleven traces. These
cover reversed selections, kana coalescing, CRLF and lone CR, empty
updates, cancellation and undo. Committing the selected text unchanged
collapses the selection without adding an undo step. Reversing the
preedit cursor keeps the same text, moves the caret to the second
endpoint and removes the forward target. The desktop preserves this
direction because Rune's ordered display range alone cannot recover it.

Additional offscreen tests cover renderer and
pane changes, stale callbacks, malformed packets, grapheme joins,
scroll reveal, clipped candidate positions under fallback painting, the
exact 128 KiB draft limit and unchanged store and handover bytes.
From the repository root, run the following with the shared compiler
available and the guard's default single slot.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard bash -euo pipefail -c '
  cd kern/desktop
  python3 -B ime_reference.py | cmp - reference/ime/events.kn
  python3 -B build.py
  ../watch/build.sh "$PWD/build"
  timeout 60s python3 -B ime_test.py
'
```

### Undo and redo

Ctrl+Z and Ctrl+Shift+Z dispatch command 11 with `z` and modifier 2 or
3. Both use the normal private autosave path. Event 12 accepts one typed
scalar, including a space or a multibyte character. Event 14 remains a
paste. Each editor retains up to 128 changes and 1 MiB of changed UTF-8
bytes, as in Rune `30b9bd6` (`rune-edit/src/history.rs`). Each step stores
the replaced and inserted spans, the directed selection before the edit
and the caret afterward. Undo and redo check the expected length and span
before applying a step. New edits drop redo. Empty stacks do nothing.

Typing continues across spaces and title switches. Adjacent Backspace
and Delete operations join each other and subsequent typing. Deletion
after typing starts another step. Motion, pointer selection, Select All,
undo and redo close the run. Paste and Shift+Enter each stand alone
because `desktop/src/view.rs` inserts the newline programmatically.

`undo_test.py` replays all 86 actions from [the Rust split editor](reference/split-black.undo.kn)
through both batch and live input. It compares every draft, active pane,
anchor and focus, including reversed multibyte selections, combining
marks, emoji, two independent stacks and editing after undo. Additional
checks cover pointer placement, the 128-step limit, the byte budget,
malformed keys and nine damaged history blocks. The captures use the
same guarded reference command as the scenes.

The host requests query 28 with modifier 1 for a workspace change. The
original length-prefixed session is followed by a second private block
up to 4,208,744 bytes. Its size and row count precede one entry per
thread in the original order. Each entry holds a 64-bit thread id, then
32-bit step count, cursor, run state and byte length, then packed changes.
The run word holds 0, 1 or 2 as before. Moving ends the run, so a retained
column or upstream caret can use the same word. Its value is
`1073741824 + 2 * (goal_bits + 1) + side`, with a minimum of 1073741825.
The reader checks the column before restoring it by thread id. The
recovery snapshot stays unchanged.
Each change has seven 32-bit words followed by removed and inserted text.
The replacement task checks thread ids and replays both directions in
scratch space before showing its first frame. Query 28 with modifier 0
and the original `--resume` path still transfer only current drafts.

The live test reorders threads, replaces an empty pane, opens a split,
and preserves both stacks and the active typing run on surviving threads.
A new occupant starts empty. If restoring text would exceed the 256 KiB
shared draft and update budget, undo or redo stays pending until retried
with space available. The check fills the budget, frees another editor
and retries. Closed threads and process restarts discard history. Private
autosave exports only the current text and selection. Applying a recovered
draft starts a fresh stack.

The catalog has its own editor. Opening another saved draft or cancelling
an edit resets that editor's history. The conversation keeps its stack,
including an insertion from the catalog as one undoable operation.
`catalog_test.py` opens a second draft with the same bytes as the first
editor's final text and verifies that Ctrl+Z cannot leak the earlier draft.
If typing continues while a project edit is saved, the list stays closed
and the new text remains available for Save a copy.

## Keyboard routing

[The keyboard task](keyboard.kn) routes key presses on a dedicated pipe.
This keeps input available while the workspace worker is using a renderer.
The host supplies GDK key symbols, retains deferred events and runs the
input method before applying an action. SlopLang chooses the action,
editor command, modifier handling and whether to defer a key or warn the
user. The task exits at EOF. Its queue stores only recovery and release
flags. The original key events stay with GTK.

Each event uses 27 bytes in little-endian order. Two u32 values hold the
original and lowercase key symbols. Twelve bytes give Shift, control
(0 none, 1 Ctrl, 2 Alt or Super), page, active pane, busy, saving,
outbox, pointer capture, held edit, writable workspace, reviews and
printable character. A u16 counts pending presses. Five bytes follow for
phase (0 press, 1 release, 2 cancel, 3 replay, 4 recover), available
Markdown actions, document focus, image help visibility and an active
input method composition.
Build the host and keyboard task together when this packet changes.
The router defers up to 256 presses and distinguishes queue and send
warnings from a full buffer. The four reply bytes are operation, argument,
modifiers and IME treatment. Treatment 0 bypasses filtering, 1 requests
ordinary filtering and 2 through 5 indicate Enter, Escape, undo and redo.
Treatment 6 requests Henkan reconversion on preedit start. The desktop leaves the three document flags clear.
An input method that consumes the press suppresses the proposed action.

A deferred press reports the queue length before insertion. Replay
reports the remaining length after removing the oldest event. Recovery
reports the full length and drains the queue. A mismatch closes the pipe.
For recovery the task replies with operation 22, a little-endian u16
count and a zero byte, followed by one flag per event. Only printable
text without Ctrl, Alt or Super is offered. Consumed repeats are excluded.
The host asks before inserting the text. Acceptance uses the same
selection, size and stale-frame checks as paste and makes one undo step.

Run `python3 -B keyboard_test.py` from this directory after building to
exercise all eleven page contexts, the queue limit, modifier handling,
Unicode replacement, undo, redo and malformed requests without GTK.

## Offline window

`src/live.kn` keeps the task alive across input events. `host.py` exchanges
frame records over pipes. `window.py` connects a GTK 4 drawing area, pointer
and keyboard to that task. `paint.py` uses Cairo, Pango and librsvg to draw
the tree with the project's brand and provider assets and the control paths
in `desktop/src/controls.rs`. The Linux host needs Python 3 with PyGObject,
PyCairo and introspection data for those libraries.

From the project root, build the window and its helpers with `bin/guard kern/desktop/check`.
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
selection. Up and Down move by visible line. Home and End move to the
line edges, or to the document edges with Ctrl. Hold Shift to select.
Kern checks the visible editor and UTF-8 boundary. Wheel
events move 48 points per step. Scrolling by hand keeps the chosen view
until the next edit or caret move. Caret reveal includes the full
22-point line so that the first row stays visible.
Samples and `--store` keep every change in the running window. Closing
the process discards the drafts. Neither mode sends a provider request.

`workspace_test.py` checks saved and selected panes, including an unloaded
first turn, a 600,000-byte reply, custom providers and invalid selections.
It also checks that a second process can edit and compact the store while
the first window retains its snapshot. It creates a parent and child,
saves the child first, compacts the store and checks both messages appear
in the correct panes after reopening.

### Usage and launch choices

Ctrl+L opens [Usage limits](../limits/README.md). In Accounts, choose
**Add Codex** to name a local profile. Select a profile and use **Show**
or **Hide** to change its availability in the picker. A concurrent change
requires a reload. Ctrl+R refreshes the list outside the name editor.

Supply `--limits-snapshot FILE` for native tables or repeat
[`--limits-report NAME ENABLED SIGNED_IN SELECTOR FILE`](../limits/README.md#read-reports-in-the-desktop)
for offline collector reports. Ctrl+R rereads those files and recomputes
freshness. A missing reading leaves usage unknown. Local visibility
and the snapshot's sign-in status come from separate sources. Adding a
profile does not sign in.

For a trusted workspace, [`--limits-codex /absolute/path/to/codex`](../limits/README.md#read-linked-codex-accounts)
enables a separate read-only source. Open **Accounts**, select a Codex
profile and choose **Link folder**. Confirm the Codex home that already
holds your sign-in. Checks run while Usage limits is open, including for
hidden profiles. **Unlink** removes the association and preserves the
folder. A linked profile cannot send through the preset launcher. Add a
separate named profile to keep the default preset available. Credit
redemption and interactive sign-in remain unavailable.

In a writable workspace, click **Usage** or press Ctrl+U to open the
[usage report](../statistics/README.md). Choose 24 hours, 7, 30 or 90
days. Selecting a range refreshes the report. Switching between Overview,
Providers, Models and Timeline keeps the same snapshot. Unreported cost,
unreported cache savings and measured zero have distinct meanings.

Press Ctrl+H to see the launch choices for future turns. Ctrl+1 switches
Codex and Ctrl+2 switches Claude Code. A reply with a measurement shows
the first request's token count and the mode used at that time. The
adjacent button changes future launches. The [store](../store/README.md#writable-desktop)
checks the saved mode and reply version before writing. Escape returns
to the original editor. Both views preserve the draft and undo history.
The host sends action 85 for Usage and 72 for launch settings. Action 19
reads a word-editing warning.

### Choose a provider

In a writable workspace, press **Ctrl+M** for the active pane or click
the model icon immediately to the left of a pane's provider name. The
adjacent chevron still opens harness settings. The list shows the saved
provider and offers enabled Claude, Codex and OpenCode profiles.
Built-in presets show **Harness default** or **P3 Code lean**. OpenCode
uses its default launch. A changed or custom preset marked **Save only**
can be selected without enabling execution. Sending still requires
a configured executable. Ctrl+L manages Codex visibility.

Choose a row to review it. **Done** changes an empty idle local thread
to the provider default. With saved messages, **Hand off** opens a new
branch in the same pane. The original remains in history. Changing a
pending handoff moves it on that branch. Choosing its sender shows
**Return to** and **Done** cancels the pending handoff. These follow the
[Rust picker cases](../../desktop/src/handoff/tests.rs). No choice sends
a prompt. Individual models, effort selection and custom launches stay
outside this picker.

**Branch** counts all saved messages and files kept locally.
**Next send** shows the history that would accompany a text request
right now. Errors are skipped. Up to 32 recent messages can fit
within a budget of 98,304 bytes. A long message can be shortened. Counts include
role labels and line breaks and exclude the request headings and your draft.
Files stay local. A save-only profile shows the same estimate under
**Text context**. Later edits can change the actual request.

Cancel or Escape returns from review to the list. Back or Escape closes
the list. Ctrl+M closes either screen. Ctrl+R refreshes choices. After
a pane or provider change elsewhere, close the list and reload the
workspace. Confirmation requires a click. Enter never confirms or sends.

The [private build](picker_build.py) adds picker commands to the accounts task
in `build/picker`. The [renderer](src/picker.kn) uses action 50 to open
the list. [Picker actions](src/picker_actions.kn) carry the exact UTF-8
name as decimal bytes. Only the confirmed choice emits `assign-provider`.

- `picker-view THREAD PROJECT PROVIDER` checks the originating pane's
  project and provider and reads the [selection](../accounts/README.md#desktop-picker-contract)
  and [transfer counts](../accounts/README.md#handoff-preview) under one
  shared lock. The `transfer_preview` row is `messages files shared bytes`.
  Candidate columns are `name version mode preset returning lean`.
  Modes 1, 2 and 4 mean Claude, Codex and OpenCode. The remaining bits
  identify an exact preset, the pending sender and a lean launch.
- `picker-assign` takes the arguments of `assign`, the four preview
  counts, the selected lean bit, then one to four pane IDs in saved order.
  The desktop sends a single mode digit in the command slot. The writer
  checks it against the locked profile using the same rule as the preview.
  Existing callers can still pass the command name.
  The [native writer](picker_store.kn) checks these values, the thread,
  history and both profile versions under the exclusive lock. A fork
  updates its pane in the same KTL1 frame.
  The preview carries the destination ID as a little-endian i64, then a
  little-endian u32 byte count and the writable workspace tables.
- The [transfer task](transfer.kn) checks the pane order, draft ranges
  and history sizes before changing the selected thread ID in both
  handover blocks for a fork. It reads and writes only private pipes.
  The [host](picker.py) keeps the workspace alive and verifies the
  replacement's drafts, selections, offsets and undo histories before
  acknowledging with byte 1. Closing the pipe before acknowledgement
  cancels the change. The usual private checkpoint runs separately.
  A lost response after acknowledgement requires a reload.

Run the headless suite on disposable tables from the repository root.
The final command repeats only the [picker tests](picker_test.py) with
the built helpers.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
. kern/env.sh
bin/guard kern/accounts/check --check-rust
bin/guard kern/desktop/check
bin/guard python3 -B kern/desktop/picker_test.py
```

The tests exercise 320, 480 and 1420 point widths, Unicode, 64 profiles,
hidden and unsupported commands, stale choices and layout, simultaneous
handoffs, cancellation, a failed renderer, undo and redo in split panes,
compaction and private recovery. They use offscreen Cairo surfaces.
The offline watcher verifies an OpenCode preset change and four
[handoffs compared with Rust](../accounts/reference/transfer.out).
To compare native view times with a prior picker executable, run
`bin/guard python3 -B kern/desktop/picker_test.py --measure /path/to/prior/picker`.
Each history gets four warmup pairs then 50 timed pairs with alternating
order. Times include process startup and pipes and exclude the renderer.
These timings exclude GTK and provider execution.

### Recover a private draft after a handoff

A provider handoff saves the new branch and the private editor separately.
If the window stops between those writes, reopen the same workspace,
private recovery directory and slot. When the new pane is empty and the
original draft still matches, a notice identifies the pane. Focus it,
press **Ctrl+M** and click **Copy private draft from thread** followed by
the original thread number. The copy keeps the exact text and selection
direction. The original stays in its own private editor. Nothing is sent
or added to shared history. Escape leaves the draft where it was.

The offer is for the most recent recorded handoff in that slot. A later
private checkpoint in any pane invalidates it. Clicking an unchanged
empty pane keeps it available. Saving and then clearing a draft cannot
bring the offer back. Wait for outstanding edits or sends to finish
before trying to copy. The combined editor limit is 262,144 UTF-8 bytes.
If there is no offer, including for older versions without a private
record, open the original thread in the same private session to check
its draft.

The [host](handoff.py) uses `picker-assign-private` with the workspace
ID appended to the usual arguments. While the branch writer waits, the
[session](../recovery/README.md#interrupted-desktop-handoffs) verifies
the replacement pane against the saved original and records the intended
fork. The session requests live editor bytes only for a current offer.
It checks the destination identity, vacancy and remaining space, then
returns the pane and thread order. Before showing the offer and again
on click, `picker-handoff THREAD PROJECT PROFILE ORIGIN
CUT CONTEXT CHOICE WORKSPACE_ID PANE THREADS...` checks the actual
branch, recipient, last copied message, versions and saved pane order.
It holds the shared read lock through the private checkpoint. On click,
`copy-offer` returns the latest offer and the destination editor from
one private snapshot. The host checks the offer against the one on screen
and forwards the binary editor to event 104. The renderer checks the empty
destination, text budget and selection before installation. An
interrupted reply can leave the copy already saved. Reopen the slot
to check it. There is no automatic retry.

Run the [interruption tests](handoff_test.py) after building the desktop.
The measurement repeats the same disposable two-pane fork with and
without the private record, alternating order for three warmup pairs
and 20 measured pairs. It times the separate offer check on the
interrupted state. The separate `--measure-opens` run times private
recovery startup, pane restore and the offer lookup on a new renderer.
It alternates the full `pending` read and the desktop's advisory `probe`
for the same three warmup pairs and 20 measured pairs. The offer lookup
includes reading the open editors from the renderer. The timing excludes
renderer creation, shared branch verification, GTK painting and shutdown.

```sh
bin/guard python3 -B kern/desktop/handoff_test.py
bin/guard python3 -B kern/desktop/handoff_test.py --measure
bin/guard python3 -B kern/desktop/handoff_test.py --measure-opens
```

### Crash diagnosis

Click **Reports** in the sidebar or press Ctrl+I in a writable workspace.
**Diagnose with AI** opens the chosen report directly in a new unsent
draft. An application crash uses the journal path below. Reports without
a recorded PID use the local incident text and skip the journal. The list
shows the newest 100 open, submitting or unconfirmed reports. Page buttons
use the same snapshot. Ctrl+R reloads it. Escape returns to the editor.
An occurrence, status, PID or timestamp change requires reloading before
diagnosis. The host rechecks the selection after gathering the journal.

Use a disposable [local workspace](#local-workspace) with a saved layout.
The direct path takes the same four facts as Omarchy's crash notification.
The second path reads the PID and recorded signal from an imported report.

```sh
kern/desktop/window.py --workspace DIR --diagnose PID PROCESS BINARY SIGNAL
kern/desktop/window.py --workspace DIR --diagnose-report ID
```

Put `--diagnose` last. The PID is required. Omitted process, executable
and signal fields come from `coredumpctl info`. The [Kern formatter](../branch/diagnosis.kn)
uses the last `coredumpctl list` row for the time and Omarchy's prompt
from [the Rust reference](../../src/incidents/crash.rs). It keeps the
first 120 complete log lines within 16 KiB and omits an empty log section.
Journal output travels through pipes. Each command has a three-second
deadline and a 1 MiB capture limit. Unavailable output leaves facts
unknown. Check the process and time in the draft because PIDs can recur.

The [host](diagnose.py) opens a new pane, or replaces the active pane
if all four are open and that editor is empty. It verifies the full text
before acknowledging the new thread and layout. A failed preview leaves
the original layout intact. The crash text stays in the private editor
and, if selected, [private recovery](#private-recovery). Nothing goes to
a provider, the shared transcript or the prompt catalog.

For notification clicks the [adapter](../../omarchy/crash/omarchy-notification-send)
accepts two optional variables in the watcher's environment.
`P3_KERN_DESKTOP` names the absolute path to this built checkout's
executable `window.py`. `P3_KERN_WORKSPACE` names an absolute store
directory. With both set, the adapter calls the adjacent `build/store`
to record the incident before showing the notification. This path works
without Rust installed. A capture failure still permits a draft on click
and never redirects the incident to a second store. Missing or invalid
paths keep the original Rust capture and click action.

**Dismiss locally** closes an eligible report by ID and occurrence count,
then reloads the inbox. If a new occurrence arrived, reload with Ctrl+R
and review it before dismissing. Diagnosis leaves the report open.
Automatic exchange, issue search and publication remain outside this view.

`reports_test.py` exercises the list, paging, selection, private drafts
and stale data. For a fresh comparison pass the Rust CLI path as the
first argument. The test inserts synthetic rows into a disposable Rust
store and compares `inbox list` and a non-crash `inbox draft` with the
frozen digest. The crash prompt checks use `diagnose_test.py`.

[diagnose_test.py](diagnose_test.py) checks 15 frozen Rust prompt hashes,
including supplied fields, absent and damaged input, Unicode limits,
line boundaries and a rotated journal. It exercises report lookup,
private recovery and a rejected replacement with a full workspace.
`kern/verify` also runs the actual Rust CLI against the same synthetic
journal and compares all bytes. Run the adapter check separately with
`python3 -B tests/crash_route.py target/debug/omarchycode`.

### Local workspace

To start with a local folder, choose a new workspace path under an
existing, trusted directory. Keep it separate from the project folders
and the private recovery directory. After building the desktop, run

```sh
kern/desktop/window.py --new-workspace /absolute/path/to/new-store
```

Fill in the [project form](#new-local-project) and press Ctrl+Enter.
The window renders the proposed first pane before creating the store.
Cancel leaves the path unused. Initialization creates an idle Codex
thread without contacting a provider. Optional recovery and delivery
start after the store commits. If either fails, reopen the existing
store after correcting the options. See [first workspace](../projects/README.md#first-workspace)
for interrupted creation and recovery.

Reopen with `kern/desktop/window.py --workspace DIR`. This also works
with a disposable copy of an imported store. It needs a saved order
of one to four threads. If the copy has no saved order, pick an ID
from `kern/desktop/build/store DIR threads` and run
`kern/desktop/build/store DIR save-layout ID`. Opening a window alone
does not change the order. The sidebar also shows up to six other
threads from the open projects.

| Action | Shortcut | Result |
| --- | --- | --- |
| Open project | Ctrl+O | Open one or more local folders in a new pane |
| Split | Ctrl+T | Add a new thread in the active project |
| Delegate | Ctrl+Shift+T | Add a child with the parent's handoff and folder |
| New | Ctrl+N | Replace the active pane with a new thread |
| Close | Ctrl+W | Remove the pane and keep its thread |
| Select | Ctrl+1 through Ctrl+4 | Focus an open pane |
| Reload | Ctrl+R | Read current history and the saved order |
| Save for later | Ctrl+S | Save this pane's prompt as a project draft |
| Project drafts | Ctrl+P | Browse drafts for the active project |
| Quit | Ctrl+Q | Confirm before discarding unsent text, or finish the private checkpoint when enabled |

Click a sidebar thread to focus it or open it in the active pane. Fork
copies through the selected version of a message. It opens a new pane
when there is space and replaces the source pane when all four are open.
New threads use the source provider if it is enabled and supported by
the store. Otherwise they use Codex if enabled. Changing the layout never starts an agent.

The [pane transaction](../branch/README.md#desktop-pane-transactions)
checks that the saved order still matches the window. A separate renderer
must reconstruct the first frame before the write commits. The old window
keeps its drafts if another client changed the order or edited the fork
target. A close, replacement or reload that would lose typing is refused.
Selection, scroll, divider positions and text move with surviving threads
in memory. By default only thread changes and pane order persist across launches.
Private text stays out of the project drafts and prompt catalog.

`panes_test.py` checks all six writes, reload, hidden drafts, caret and
divider restoration, two competing windows and a changed message version.
It rejects a broken renderer handover and a closed confirmation pipe. It
interrupts a child write at four offsets, checks the original threads and
layout, retries to the exact original record and refuses a damaged checksum.

### Workspace search

Use **Search** in the sidebar or Ctrl+Shift+F. Enter submits the query.
Use the arrow keys to select a conversation, then Enter to open it.
Page Up, Page Down and the wheel move between pages. Escape returns to
the workspace without changing the draft. A matching conversation in
another pane focuses that pane. Stop or undo an active send before
replacing its pane. The original text, selection and undo stack follow
the conversation when you return through Search or the sidebar.

[Search](search.py) owns a detached renderer for the Find panel and a
bounded set of parked editors. Keep one instance per writable workspace
session. The GTK host owns shortcut dispatch, worker serialization,
private checkpoints and swapping displays. Keep the original Display
open while searching. Resize the detached display with event 16 and
paint it normally. Keep its query out of autosave, the outbox and send.

| Host input | Window command | Result |
| --- | --- | --- |
| Sidebar Search or Ctrl+Shift+F | Click `find` or `source.action(60)` | `find` with active slot and ordered thread ids |
| Type, paste, select, undo | Existing editor events on `page.window` | Only the private query changes |
| Search button or refresh | Click `search` or `action(7)` | `lookup` |
| Return | `action(18)` | Submit edited query or open selected result |
| Up, Down, Page Up, Page Down | `action(61)` through `action(64)` | `move` with direction 1 through 4 |
| Previous or Next | Click `search-prev` or `search-next` | `move` with direction 3 or 4 |
| Result | Click `thread-ID` | `open-thread` with one-based rank and full thread id |
| Back or Escape | Click `search-back` or `action(15)` | `back` |

Use the existing click command `window.action(0, x, y)`. A `pass` over
the query lets the host place the caret. Consume all page shortcuts
before the composer handles them, especially Return. Commands are
synchronous. Serialize the following calls with window input and worker
updates so no two calls read the same pipe at once.

1. For `find`, call `page = search.open(source)` with the workspace
   Window. Keep the exact source and page objects. The initial page
   offers 30 recent threads. Enter submits the empty query unless the
   user has moved the selection. A result click always chooses that id.
2. For `lookup`, call `next_page = search.submit(page)`. Swap only on
   success and close the previous page. The query is preserved. Results
   start at the first row with a fresh query undo stack. For `move`,
   use `page.window.send(60, *args)` and redraw. Event 60 takes a
   direction in its modifier word, zero coordinates and no body.
3. For `back`, call `search.close(page)` and reveal the parked workspace.
   No pane transaction or editor handover is needed.
4. For `open-thread`, use the existing in-flight send guard before
   replacing a pane and flush private recovery first. On the worker call
   `result = search.apply(page, source, args, recovery)`. A return of
   `None` means the source already contains the result and now focuses
   it. Otherwise install the returned Display and retire the old Display.
   Close the page on success. On refusal keep the source and page alive,
   report the error and allow refresh or Escape.

The GTK host splits these calls between its UI and worker. It captures
the workspace command and query on the UI thread before dispatching
`load`. For a result, `prepare` validates the pick and checks the sending
pane. After flushing private saves, the worker rechecks the store and
switches the hidden workspace. The worker never reads the visible
search renderer during GTK painting.

The [reader](search_reader.kn) composes the store's `find_cmd` in a
separate [desktop build](search_build.py). A shared read lock covers
pane order, matching and labels. Query bytes travel on stdin. The
reader trims Unicode whitespace at submission, matches ASCII case
insensitively in project, provider, title and non-error message text,
and returns at most 500 of the newest 4096 threads. It tracks the case
of folded ASCII with one bit per arena byte so titles retain their
spelling. Only ids, project and provider labels, titles, status and
pane numbers travel with the query in native forms. Labels are bounded
to 96, 64, 256 and 24 UTF-8 bytes respectively and ASCII controls display
as spaces. The 512-byte query budget applies before trimming. An edit
hides every previous hit until the exact query returns or a new search
completes. The renderer mounts 1 to 14 rows per page according to height.
The pinned Rust panel uses a scrolling list. The keyboard selection and
page controls here keep large lists bounded.

Opening rechecks the source window and active pane. The adapter calls
`page.window.action(60, rank, sending)` on the input thread. Page input
invalidates the pick. The renderer checks the current query and selected
rank. During a send it allows focus changes and refuses replacement.
A failed switch leaves the keyboard highlight in place.

The SlopLang `results` command selects 30 recent threads or up to 500
matches after submission, including an empty query. It writes the tables
directly into the renderer's anonymous file. The host seals the file against
writes and resizing before opening the renderer. Each page keeps a read-only
handle at the result offset until it closes. Closing a page or failing to
start the renderer releases the handle.

On selection the worker rewinds that handle and passes it to `pick`.
The query travels separately on stdin. The existing `search` and `choose`
commands still support callers using byte streams.
Under a shared lock the reader checks pane order,
matches the selected rank to its thread and compares every byte of the
fresh results, including the end of the stream. The `link` command checks
the exact Markdown URL against the existing 16-byte workspace identity
and a live thread. It leaves imported workspaces without an identity
unchanged. Both commands return the same kind of pane action. Action 29
focuses a visible thread. Action 6 replaces the active pane and carries
the previous pane order into the normal staged transaction.
The store rechecks pane order and target existence under the write lock.
The earlier query read and the write are separate. An edit between
them can change a label or match, but cannot redirect the request to
a different rank. Failure to restore a valid preview cancels publication.
The session keeps up to 64 displaced drafts or undo stacks, including
redo for an empty field. Native editor and history blocks stay together
by thread id. Search and sidebar switches both park the outgoing editor,
even when the destination has never been opened. Returning restores the
editor and its full history. The in-memory
cache lasts only for that Search owner. Ordinary private recovery owns
durable text and selections, and undo is session-only.

[The transfer task](transfer.kn) handles editor swaps for Search and Rewind.
For a provider change it updates the focus, draft owner and undo owner in
one handover. A destination already open in another pane is refused.
It checks the owner and boundaries of every draft and history record before
writing any output. A new project also checks the complete handover before
opening a staged workspace. A replacement renderer must preserve focus
on the requested thread and return byte-identical
records for every retained thread. Only a newly recovered target can have
different contents. The renderer checks the individual edits against its text.

Search and Rewind share a directory of up to 64 sealed Linux memory
files, one per parked editor. Each 20-byte row holds the thread id, file
descriptor, draft length and history length. The host passes a fresh
output descriptor and a list of the inherited input descriptors in row
order. Metal checks each row against that list and opens the selected file
through `/proc/self/fd` for an independent read from byte zero. It rejects
a short or oversized record. Rewind refuses an already parked branch id.

The transfer task stages the displaced editor in the fresh file and
returns the handover, pane order, recovery exception, unsent-text flag
and proposed directory. The host seals the new file against writes and
size changes before using the preview. Retained records share the same
handles. Only a successful workspace transaction publishes the proposal.
Discarding a preview releases its new file without changing the previous
directory or another preview. Each file holds at most 1,314,356 bytes.
Parked history never enters the workspace tables. A redo-only entry
survives without triggering the discard-drafts warning.

[Transfer tests](transfer_test.py) compare 128 switches with the previous
desktop and 256 provider changes with independently assembled records.
They exercise full draft and history budgets, 147 published switches and
49 abandoned proposals at capacity, invalid directories and truncated
records on both CPUs.

For delivery, request 30 with a one-based pane number reads just that
editor from the renderer. The response contains a 48-byte descriptor and
the draft. The descriptor holds three signed 64-bit IDs (project, thread,
parent), then six unsigned 32-bit fields (pane, anchor, caret, byte offset,
length, replacement capacity). All fields are little-endian. Selections
are directed UTF-8 byte positions. Each pane can replace its own bytes and
use the remaining free space in the shared 256 KiB pool.

Request 30 with slot zero still returns the complete private recovery
snapshot. The worker passes its canonical decimal rows to transfer mode 5.
The task validates every identity, range, selection and draft before
returning any descriptors. Each offset points into that immutable snapshot.
Transfer mode 6 validates one checkpoint and returns the put or clear
header. The host appends the original bytes and checks the revision
acknowledgement. A replacement moves both selection ends to the new end.
The single-pane read uses the existing renderer pipe during live polls.

[The comparison](search_reference.py) rebuilds the Rust store example
in isolation, checks its 17 frozen Find cases and overview, and checks
the desktop's query dispatch, limits and labels. [Offscreen tests](search_test.py)
exercise actual native queries and actions at 320 by 240, 480 by 360 and
1500 by 960, title case, literal punctuation, Unicode, stale clicks,
changed results, competing layouts, malformed tables, the 4096 and
500 bounds, parked undo, directed selections, recovery after reopening
and rollback on a rejected recovery preview. Run from the root.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
P3_VERIFY_GUARDED=1 bin/guard kern/desktop/check
bin/guard cargo build --release --locked --offline --bin omarchycode
bin/guard python3 -B kern/desktop/measure_search.py
```

The [timing check](measure_search.py) recreates the original SQLite
fixture and compares all 17 cases with the imported native tables.
It requires the same ordered IDs or the same length refusal. It times
process launch through output collection on five queries in rotating
order, with four warmups and 40 measurements per executable per query.
The desktop reader also returns display labels and verifies pane order.
The comparison excludes Python result decoding, window layout and paint.

### Reviewing a rewind

Click **Rewind** under the latest saved reply or press Ctrl+Shift+R
in its pane. Use Page Up, Page Down or the wheel to read a long prompt.
Escape or **Cancel** returns to the original conversation. Only a click
on **Create branch** confirms the change. Typing and Enter have no effect
in this review. Find the original conversation with Ctrl+Shift+F.

A writable pane offers Rewind for a user prompt immediately followed by
an assistant message in an idle thread or an error message in a stopped
or failed thread. The review labels stopped and failed results. An error
alone does not establish that a turn finished. The desktop snapshot has
no work ids, so the [private reader](rewind_store.kn) requires an
unambiguous saved local work row linking that prompt to the latest
nonempty reply. It rejects active or stopping turns, recovery without a
reply and mismatched roles. A queue, outbox state or pending composition
also blocks the action.
After a live transcript replacement, reload the saved view first.

When the conversation has saved files or visible quotes, two lines show
how many go to the new branch and how many stay only in the original.
The branch gets copies of earlier messages with their saved files and
citations. The final prompt, its reply and all their attachments remain
only in the original. An unavailable import stays unavailable. An empty
file stays empty. Rewind never opens a source path or looks up the latest
version of a quoted message. Editing away the Markdown prefix hides its
quotes, as in Rust. The saved citation rows still copy with the message.

Rewind never requests a stop, starts a provider, resends text or inserts
the prompt into a composer. A failed send can independently restore its
retry draft. That draft stays with the original thread. Other open panes
can continue their own turns during the review.

The Rust desktop selects the new thread in the source pane. It keeps
the original in history. The [review](src/rewind.kn) adds a separate
confirmation step and shows the original and proposed branch ids.
It displays the entire prompt, beyond the Rust store preview's 96
characters. The new branch starts before that prompt with an empty
composer. A first turn produces a branch titled `New thread`. The review
explains that a prompt already sent to a provider cannot be recalled
and that file changes and external actions remain.

Keep one [Rewind](rewind.py) instance per workspace, constructed with
`owner = Rewind(search)` using the same Search owner that holds parked
editors. Serialize calls on the workspace worker. Keep the original
Display alive, and let `source` refer to its Window. The GTK integration
in [window.py](window.py) owns shortcuts, in-flight send checks, private
checkpoints and swapping displays.

| Host input | Native request | Host response |
| --- | --- | --- |
| Click `rewind-ID` or request the active turn | `source.action(0, x, y)` or `source.action(71)` | For `rewind`, call `page = owner.open(source, args)`. For `unavailable`, check the send state and reload the saved result. |
| Resize | `page.window.send(16, 0, width, height)` | Paint the new frame. |
| Previous or Next | `page.window.action(0, x, y)` | For `page`, call `page.window.send(75, *args)`. Direction 1 goes back, 2 goes forward. |
| Escape or Cancel | `page.window.action(15)` or click `rewind-cancel` | For `back`, call `owner.close(page)` and reveal the source unchanged. |
| Create branch | Click `rewind-confirm` | Only for `confirm-rewind`, use the confirmation sequence below. |

Consume other input on the page. Return and typing do nothing. Keep
this page out of send, draft recovery and editor state. The open action
carries the one-based slot, prompt id and version, reply id and version,
then the saved order of thread ids. The adapter rechecks that slot with
`source.action(71, slot)`, including when the clicked pane is inactive.
The detached renderer reports original thread, proposed branch, prompt
and context revision via action 71. Action 74 consumes the pending
confirmation click once. The adapter owns both internal queries.

1. Recheck the host's in-flight send guard and flush private recovery for
   the source. Call `replacement = owner.confirm(page, source, args, recovery)`
   with the original page and the exact confirmation tuple. Serialize
   the entire operation with input, reloads and other pane operations.
2. On success install the returned Display, retire the old Display and
   resume private checkpoints. On refusal keep the original open and
   report the error. Close the page with `owner.close(page)` in either
   case. Review again before another attempt. If acknowledgment was
   interrupted, reload the durable order before retrying.
3. Return to the original via Search. Its parked draft, selection and
   undo history use the same 64-editor session budget as other switches.
   After restart private recovery restores saved text and selection.
   Undo history remains local to the session.

The [desktop composition](rewind_build.py) uses the normal checked
planner with stopping disabled. It loads the branch tables once per
request. The lock is released before the user reads the review. Confirmation
rebuilds the complete native forms under the write lock and compares
them byte for byte, including the pane order, slot, turn, text, message
versions, context revision and prospective branch id. An error edit
can leave the context revision unchanged. The proof therefore also
binds the original thread, branch ancestry and copied thread settings,
the final work row, every ordered message and version, transfers, prompt
models, raw citations and attachment metadata. The reader hashes file
contents in ordered 128 KiB blocks with the existing
[BLAKE3 implementation](../send/digest.kn). It hashes blocks of the
encoded snapshot, including those file digests, and then hashes their
ordered digests. The review gets the final digest, counts and status
alongside the prompt. File names, bytes, source paths and citation records
stay in the reader. Quoted Markdown in the prompt remains visible.
The branch and pane change
share one log frame. The host starts a replacement renderer
and verifies the editor blocks and focus before acknowledging that
frame. EOF, refusal or a failed renderer before acknowledgment publishes
nothing. A short final record is ignored and repaired on the next
successful write. A lost response after acknowledgment can leave the
whole frame committed. The original messages remain in either case.

Prompts are limited to 131072 UTF-8 bytes, turn ids to 256 bytes and
the private review to 790528 bytes. The encoded transcript is bounded
to 2 MiB with another 16 MiB for message metadata and file digests.
Each message allows up to 16 saved quotes in 1 MiB of JSON. Excerpts
and comments each allow 8,000 UTF-16 units. The combined quoted prefix
must fit in 128 KiB. The renderer uses measured editor breaks, mounting
at most 24 lines per page. Copies must fit in one 16 MiB log transaction.
Existing scene, history, store and editor limits apply. Rewind does not
add file upload, citation composition, external rollback or provider recall.

The [Rust capture](rewind_reference.rs) uses disposable desktop pages,
`rewind_preview` and `rewind_checked` with synthetic rows. It checks
both prefix lengths, original histories, stale edits and live refusal.
[Offscreen tests](rewind_test.py) compare the [frozen cases](reference/rewind.kn),
exercise 320 by 240 and 1440 by 900 reviews, multibyte paging, cancellation,
one-shot confirmation, busy and malformed input, competing edits and
layouts, four panes with 64-bit ids, renderer failure, truncated log
records, private recovery and undo.

The [saved file comparison](reference/rewind_material.kn) records eight
rows from the Rust store across both histories. Both clients check the
copied IDs, binary bytes, null and empty files, original quotes and
message bodies. Desktop checks also cover stale changes across a file
block boundary, changed citation sources, stream excerpts, hidden quotes,
invalid spans and late completion of a stopped turn with attachments.

The [final turn cases](reference/rewind_final.kn) come from fresh
Rust `run_for` calls with a bound destination. The probe runs with only
the [synthetic child](../provider/fixture.py) on its executable path.
It cancels after the first preview or receives a result followed by exit
code 7. [Native delivery tests](rewind_final_test.py) compare the saved
status, role, exact error, prompt, branch title and history counts. They
drive the compiled sender, watcher, renderer and recovery with another
pane running. They check late previews and finish attempts, paused
follow-ups, draft and selection recovery through Search, undo and redo,
ambiguous work rows, missing replies and changes during review.
Run from the repository root.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard kern/desktop/check
bin/guard python3 -B kern/desktop/rewind_reference.py
```

### Sending a prompt

Delivery is off by default. For a writable workspace, add a separate
[private recovery directory](#private-recovery) and enable each provider
with its own trusted executable. A real executable can send private data
to a service and consume quota. The example uses the offline test child
and needs a disposable top-level Claude thread.

```sh
kern/desktop/window.py --workspace /path/to/disposable-store \
  --recovery /path/to/private-editors --slot 1 \
  --delivery "Claude=$PWD/kern/provider/fixture.py"
```

For a synthetic reply, start with an empty history, type `paired "π"`
and add a newline with Shift+Enter. The fixture expects this exact input.

Use the send arrow in a pane or press Enter. Shift+Enter inserts a line
break. During the three-second countdown, **Undo** or Escape restores
the prompt. **Send now** skips the remaining delay. After release, **Stop**
or Escape requests cancellation. The displayed result comes from the
saved turn. A provider may have finished before cancellation arrived.

A second submission during an active run queues a follow-up. **Pause**
holds queued work while the current request finishes. **Resume** permits
the next countdown. **Edit next** moves the first paused entry into an
empty composer. Undo with newer typing leaves the older prompt paused.
**Keep both** parks a conflicting recovered draft for review. Withdraw
that draft with **Edit next** and review it before sending. Reopening a
session never resumes delivery. **Check store** looks up the original
release ticket without a second launch.

[The native outbox](outbox.kn) derives the countdown, queue controls,
Escape action, notice, preview lifecycle and next wakeup from each
delivery update. The worker holds one process per delivery window. It
shares the result with the UI thread. A zero delay leaves no deadline.
Active watchers poll every 125 ms. A held prompt wakes at the next
whole second. Reopening or reconciling uncertain delivery never starts
a timer. [The rules](src/send_state.kn) have
[strict laws](src/send_state.laws.kn) for refusal, conflicts, countdown
boundaries and polling. [The replay](presentation_test.py) checks 40,441
responses against the previous desktop behavior.

The [pane planner](src/bindings.kn) runs in both the replacement
renderer and the serialized worker. It checks the entire proposed
layout before removing a binding. A move keeps its thread. Removing
a thread with a countdown or active watcher refuses the whole plan,
including changes to unrelated idle panes. Later worker I/O failures
can still interrupt an accepted plan.

The layout header has a little-endian u32 tag of 255, four delivery
state bytes and four signed little-endian i64 thread IDs. Unused slots
at the end are zero. Event 111 with this 40-byte header checks against
the renderer's own panes. The worker takes the same header followed by
four proposed thread IDs. Result 1 accepts, 2 refuses a busy pane.
Only the worker returns eight additional bytes on success, one removal
flag per old slot and one attachment flag per proposed slot. A malformed
layout returns zero from the renderer and stops the worker protocol.

The final byte of a normal presentation header keeps its two low bits
for polling and queue selection. Bits 2 through 5 carry the native
[draft and pane policy](src/send_policy.kn). Bit 7 marks this format.
The desktop checks 41,600 transitions on each CPU target and verifies
the [policy laws](src/send_policy.laws.kn) with a negative control.

The [renderer](src/outbox.kn) orders up to four pending deadlines.
Event 111 takes a delay in milliseconds in the second header word. Its
80-byte body contains a thread ID, monotonic time and four pairs of
thread IDs and absolute deadlines, all signed little-endian i64 values.
Zero pairs pad the end. Thread zero with delay zero checks the layout
and restores the schedule without moving deadlines. A named thread
with delay zero cancels its timer. Rescheduling goes behind existing
entries at the same deadline. The [deadline rule](src/send_deadline.kn)
rejects negative clocks, delays above 1000 ms and signed overflow.

The reply starts with the next one-based pane number, or zero if idle.
The updated 64-byte schedule and four i64 pane thread IDs follow.
A refusal returns 255 alone. The host caches the first deadline and
pane until another update or renderer replacement. It checks the clock
locally, so idle GTK ticks need no renderer round trip. Checking a
replacement layout and routing a wakeup require no draft bytes. The
worker still gets a fresh editor snapshot after the save barrier.

Each 48-byte request contains eight single bytes for phase, queued count,
stopping, running, first route present, reopen, outcome length and reason
length. Signed little-endian i64 milliseconds follow, then two 16-byte
fields for outcome and reason. The worker keeps long error text locally.
The reply gives eight bytes for state, label, Escape action, terminal,
retire preview, accept preview, notice size and original reason fallback.
A little-endian u32 delay and one flag byte precede the UTF-8 notice.
Bit 0 selects a poll instead of a tick. Bit 1 tells the renderer to follow
the controller selection after a move, edit or withdrawal. This pipe carries no drafts or release requests.

The [worker](outbox.py) serializes recovery, countdowns and watcher calls
with the [bound controller](../send/README.md#desktop-transport). It
rechecks the destination before release. The host reloads the transcript
after acceptance and completion. A reload that would change another
pane's text, selection or identity leaves the old window in place.
Packet 44 updates the pane's controls. Delivery sends packet 105 with
the expected [editor header](../recovery/README.md#desktop-editor-block),
the exact draft bytes and the proposed text. The renderer checks project,
thread, parent, pane, directed selection, current bytes and available space
in one request. A worker may clear the submitted draft or restore text to an
empty editor. It cannot replace newer typing. A clear keeps the same undo
step as packet 45 and leaves the focused pane in place.

The one-byte reply is 0 for refusal, 1 for an unchanged empty editor or 2
for a change followed by one frame. Refusal leaves ongoing composition
intact. The host no longer reads all open drafts before and after the edit.
[The measurement](measure_delivery.py) compares keyboard commands, packet
45 with both snapshot reads and the conditional update. Every sample checks
the final tree and editor history against the other two paths.

This path supports top-level text turns up to 128 KiB with explicit
Claude, Codex, Grok or OpenCode executables. The watcher timeout is 60 seconds.
[In-progress assistant text](#in-progress-assistant-text) appears in
the sending pane when the provider supplies it. [Live calls](#live-tool-activity)
can stay expanded when the saved reply arrives. Attachments and custom
profile launches remain open. The private files are unencrypted.
Run `bin/guard kern/desktop/check` to exercise the transport and the
[desktop schedule](outbox_test.py) on disposable tables.

### OpenCode offline delivery

Use a disposable workspace with a built-in OpenCode thread and a single
registered project folder. Choose the absolute path to a trusted offline
executable. The desktop never searches PATH or starts a program named
by a saved profile. To try the [test peer](../provider/opencode_fixture.py),
run the following command from the repository root.

```sh
kern/desktop/window.py --workspace /path/to/disposable-store \
  --recovery /path/to/private-editors --slot 1 \
  --delivery "OpenCode=$PWD/kern/provider/opencode_fixture.py"
```

Type `usage "π"`, add one newline with Shift+Enter, then press Enter.
The saved answer is `final`. In a second empty thread, repeat with
`stopmeta "π"`. After the preview shows `waiting`, press Escape to stop.
Reopening the private slot does not launch another turn. This tests
the [bound watcher](../watch/README.md#opencode-adapter) and saved
measurements. A cleared child environment does not isolate a live
service. Live accounts, approvals, session resumption, model overrides
and extra folders are outside this preset.

### Queued follow-ups

The row above each composer shows one queued prompt at a time. Select
the position to cycle through the queue. The arrows move the visible
prompt, the pencil edits it and the curved arrow returns it to an empty
composer. The regular **Edit next** button still takes the first item.
A return with newer typing pauses the queue and leaves both texts intact.

| In the sending pane | Action |
| --- | --- |
| Ctrl+J, Ctrl+Shift+J | Show the next or previous prompt |
| Ctrl+Shift+Up, Ctrl+Shift+Down | Move this prompt earlier or later |
| Ctrl+E | Edit this prompt separately |
| Ctrl+Shift+E | Return this prompt to the composer |

Opening an edit pauses the queue. A follow-up in its countdown returns
to the front first. The active provider can finish while you edit.
Enter adds a line, Ctrl+S saves and Escape cancels. Neither closing nor
saving restarts delivery. Use **Resume** when ready. The editor holds
up to 128 KiB. Its unsaved changes are temporary. A stale save leaves
the editor open so you can copy the text.

The [send controller](../send/controller.kn) supplies a
[bound-panel packet](../send/README.md) with the thread, queue version
and up to nine excerpts. Each excerpt contains at most 140 scalars.
ASCII and C1 controls become spaces. The [host](outbox.py) forwards
the packet without decoding excerpts. It prepends the zero-based
position and action as little-endian u32 values. Event 108 names the
pane, delivery label and queue length in its envelope. Action 0 restores
the position, 65 advances and 66 goes back. The renderer checks the
current position, version, label and count before cycling. It checks
every excerpt before applying the change and clears the input buffer.

The desktop uses event 109 with the same envelope. Its first u32 is a
one-based hint. For action 0, zero keeps the renderer's current position.
Action 1 adds a 36-byte record from the previous renderer. Each of four
entries holds a little-endian i64 thread and a one-byte position. The
[renderer](src/queue_cursor.kn) restores by thread when panes move.
A successful reply gives the position, an updated record and a frame.
A single-row cycle returns 254 alone. A refusal returns 255 alone.

After drawing, the host sends event 110 with slot zero and expects no
reply. A nonzero slot queries a drawn row. The next word selects a
one-based row or zero for the current row. The reply holds two little-endian
i64 values for thread and version, then one position byte. Stale queries
return 17 zero bytes. A new projection requires a fresh draw. Replacing
the renderer preserves positions only. Unchanged delivery updates need
no editor snapshot.

The [position rule](src/queue_position.kn) hides the queue for conflict,
uncertain delivery and session recovery. It clamps the position when a
queue shrinks. For event 108 the renderer returns a one-byte position followed by a
frame. Zero means hidden and 1 through 9 identify the visible row.
A refusal returns 255 alone. The [tests](queue_test.py) compare native
trees and layout with events 44 and 65. No preview
goes into the workspace or editor handover. Text originally typed in
the composer can still appear in its private undo history. The worker
checks the original thread, slot, version, index and queue contents
before submitting a native command. A recovered prompt without a
destination still requires an explicit return and a fresh submission.
Run `bin/guard python3 -B kern/desktop/queue_test.py` after building
the desktop with `kern/env.sh` sourced.

### Grok permission requests

Grok denies permission requests by default. To review them during an
explicitly enabled run, supply `--review-grok` together with
`--delivery Grok=/absolute/path` and a private recovery directory.
Use a trusted executable. An approval can let it act on your files.

Click **Review Grok request** or press Ctrl+G. The button shows the
pane and remaining time. The dialog identifies the thread and shows
the full request as plain text. **Deny** has initial focus. **Allow once**
applies to this request only. Escape closes the dialog without choosing.
You can reopen it until the request expires. Stop cancels the turn.

The [host](grok_review.py) keeps the displayed request fixed when
another pane asks. It discards the dialog on expiry, replacement or a
change of pane number. The [worker](../watch/README.md#bound-grok-review)
checks the original request against the current active turn before
writing one decision. The 60-second deadline for the whole turn can
shorten the review. No decision is retried. The desktop never restores
a review after restart. Text in the conversation cannot approve a request.

Run `bin/guard kern/desktop/check` for the two-request offline fixture,
stale panes, single-use decisions, blocked writes, expiry and cancellation.

### New local project

In a writable workspace, press **Ctrl+O** or click the plus beside Projects.
Enter an optional name and press Tab. Put each absolute folder path on a
separate line, in order. The first folder supplies the default name and
working directory. All listed folders are available to an enabled provider.
Use **Open project**, Ctrl+Enter or Ctrl+S to create an idle Codex thread
in a new pane. Opening a project never sends a prompt. Escape or **Cancel**
offers to discard a filled form. A full layout needs a free pane first.

The [GTK host](window.py) keeps the original workspace alive while the
detached page is open. Other hosts can use the same protocol.

1. Route Ctrl+O to `main.window.action(79)` or pass a sidebar click through
   `main.window.action(0, x, y)`. The existing `project` button produces
   the same result. Handle `full` by asking the user to close a pane.
   For `("new-project", threads)` construct
   `dialog = project_form.ProjectForm(scene, threads)`. Display
   `page = dialog.page()` with a fresh painter. The root key is
   `new-project`. Keep the page out of autosave and private recovery.
2. Use the regular text, pointer and scrolling events. Slot 1 is the
   optional name. Slot 2 accepts one absolute local path per line, up to
   32. Use `page.window.send(29, slot)` to switch fields on Tab or
   Shift+Tab. Enter inserts a newline in the folder list. Use Ctrl+Enter
   for `page.window.action(13)` and Escape for `page.window.action(15)`.
   Dispatch clicks through action 0. A `pass` goes to the painter's
   pointer event. The two buttons yield the same actions as the shortcuts.
3. On `back`, close the detached display and restore the original. Action
   12 reports `clean` or `draft` for a discard prompt. On `open-project`
   pause further input, capture `request = project_form.fields(page.window)`
   and `state = main.window.handover()` on the input thread. Run
   `replacement = dialog.submit(state, request)` on the worker. It checks
   the pane order, renders the replacement and acknowledges the native
   preview. Swap displays and close both old displays only on success.
   On error retain both and show the reason. Reload before retrying if
   the commit outcome is uncertain.

The [project writer](../projects/README.md) creates one idle thread and
focuses it. The shared compactor accepts the project and folder rows.
[Watched turns](../watch/README.md) recheck every saved folder and
bind queued work to their order. The desktop check builds
`build/projects` and runs `project_test.py` offscreen. It covers three
window sizes down to 320 by 240, button hits, keyboard actions, independent
undo, scrolling, cancellation, invalid fields, a stale layout, a rejected
renderer handover and reopening the committed workspace. It checks that
a Reply quotation, its undo history and a selection in another draft
survive the transition and stay out of the durable project record.

### Reply to a message

[Studio::respond](../../desktop/src/branches.rs) inserts a visible Markdown
quotation at the **start** of the private draft. The button appears on
nonblank assistant responses, including saved responses in another pane.
It takes the original Markdown, trims Unicode whitespace, keeps the first
600 Unicode scalars and appends `…` only if more remain. Each LF starts
another line with `> `. Two LFs separate the excerpt from the previous
draft. The prefix can use at most 2,407 bytes. The original draft survives
even if it had a selection. The caret moves to the end of the whole draft.

The text in the composer is the indication. There is no second target,
chip or hidden citation. Ctrl+Z immediately after Reply cancels the edit
and leaves the caret at byte zero. Ctrl+Shift+Z restores it with the caret
just after the quote. These positions follow Rune's selection at insertion
time. Repeated replies prepend independent edits. The ordinary private
editor handover carries the text, selection and undo stack by thread.
Recovery saves text and selection. Pending clicks never enter either block.

**GTK integration.** [Reply](reply.py) uses the existing renderer pipe.
The [GTK host](window.py) checks primary clicks on workspace controls
before dispatching event 13.

1. On the input thread call `pending = Reply.pick(scene, window, x, y)`
   using logical window points. A `None` result leaves normal click routing
   in charge. The existing `window.action(0, x, y)` still returns `pass` on
   Reply, so the hook can also run in that branch. Skip detached pages.
2. Consume a matched click. Run `pending.check` on the worker and await
   its result. It reads a fresh `desktop-view` under the store read lock.
   The compiled task's `--reply-check SLOT THREAD MESSAGE VERSION` checks
   the displayed slot, thread, assistant role, positive message id,
   revision and nonblank body. It reads the displayed bytes from stdin
   and compares the entire original response, including text beyond the
   quotation limit. Only an exact match through EOF returns `match`.
   Update the renderer and Reply adapter together.
3. On the input thread call `pending.apply(window)` with the **current**
   window. It consumes the new frame itself. On success focus the composer,
   clear its manual scroll override, use query 36 to reveal the caret,
   call `autosave.changed()` when enabled and queue a redraw. On cancellation
   or a failed check call `pending.cancel(window)`. Report a validation,
   store or timeout error without replaying the click or saving an edit.
   Canceling after successful insertion uses normal Undo.

| Host call | Wire result |
| --- | --- |
| `window.action(40, x, y)` | `pass`, `stale` or `reply TICKET SLOT THREAD MESSAGE VERSION ROW` for the visible button. Read the displayed bytes via `window.record(ROW)[1]`. |
| `window.action(41, ticket)` | `cancelled`, with no frame. Only a matching pending ticket is cleared. |
| `window.send(40, ticket)` | One normal frame. The task consumes the ticket, rechecks the target and applies a single edit. |
| `window.action(19)` immediately after event 40 | `warning 0` on success, 5 for a stale or invalid pick, 6 for insufficient space. Reading consumes the warning. |

The first two calls use packet 27. Event 40 takes zero x, y and text
length. Tickets are single use within one renderer. Another pick or frame
invalidates the last ticket. The adapter also checks frame identity across
renderer replacements. The validation is stricter than Rust's in-memory
lookup. A reordered pane, changed version, same-version body change or
stream-only replacement requires a fresh pick. The read lock ends at
snapshot creation. A later external edit cannot change the saved excerpt.
On failure Kern leaves the active pane unchanged. Rust activates the
clicked pane before checking. In addition to Rust's 131,072-byte combined
limit, the desktop checks its shared 256 KiB live text budget and reserves
64 KiB for layout in the 1 MiB arena.

**Delivery boundary.** Reply never sends, schedules a turn or writes a
public message. A later explicit submission takes the current plain
draft once, including any edits to the visible quote. Rust's selected-excerpt
and comment workflow is a separate action.

[reply_reference.py](reply_reference.py) compiles the unchanged
`Studio::respond` method from P3 `82cc580` with the locked Rune editor
`30b9bd6` and the product prompt limit. The disposable harness substitutes
in-memory history and focus and autosave callbacks. [reply_test.py](reply_test.py)
checks 11 traces after Reply, Undo and Redo, including scalar boundaries,
CRLF, a reversed selection, exact capacity, overflow and stale versions.
It compares 17 matching single-excerpt cases from the core Rust quote
fixtures. The compiled workspace tests also cover cancellation, ticket
reuse, body changes, a second editor's committed revision, large ids,
pane reorder, shared capacity, first-context controls and unchanged store
bytes. They use offscreen frames and synthetic private tables. No GTK
events or provider calls are exercised.

From the repository root, regenerate and compare the evidence and run
the complete suite with the shared Kern checkout.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard python3 -B kern/desktop/reply_reference.py | cmp - kern/desktop/reference/reply/actions.kn
bin/guard kern/desktop/check
```

### Edit a message

In a writable workspace, select the pencil on a prompt, reply or error.
Ctrl+S or **Save edit** changes the saved message. **Save on branch**
keeps the original conversation and opens the copy through that message.
Neither command starts a provider. A running conversation must stop
before a change can commit.

Use **Older** and **Newer** to inspect earlier versions. **Back to edit**
or Escape restores the text, selection and private undo stack. Ctrl+Z
edits the local text. **Undo saved edit** and **Redo saved edit** change
the stored message. Escape in the editor confirms before discarding
unsaved changes. A failed save leaves the editor open. Unsaved message
edits live only in that window and are excluded from composer recovery.

Opening the editor or browsing history checks the entire saved pane
order, message owner and version. The host checks the workspace before
requesting an edit. Event 116 takes the operation in the modifier word,
zero coordinates and up to 160 bytes of the original selection from
`revision_target`. The renderer compares the selection and reads the
current text in one request. Save and fork return `edit` and the exact
bytes, including a zero-length edit. Undo and redo return `history`
without text. A mismatched page, a read-only view or an unavailable
operation returns `refused` without text. Each response uses the draft
record format with an ASCII label, byte count, newline and body.

The [transaction](../branch/README.md#desktop-pane-transactions) rechecks
the pane order, owner and version before issuing a preview. The renderer
must accept it with all surviving drafts intact before the store commits.
The editor accepts at most 256 KiB, subject to the 1 MiB workspace limit.
The store applies the smaller 128 KiB limit to prompts and errors.
Run `bin/guard kern/desktop/check` for the [revision cases](revision_test.py)
including concurrent writers, reopening, cancellation and compaction.

### Project drafts

Click the save icon beside the prompt tools or press Ctrl+S. The desktop
passes the selected pane's plain text to the [project draft store](../store/README.md#explicit-project-drafts).
It clears the prompt only after a successful save and a byte-for-byte
match with the submitted text. Whitespace-only prompts stay in place.
Open the catalog icon in a pane or press Ctrl+P to browse its project.
Select a row to insert the saved text at the caret or over the selection.
The draft stays available for reuse. The combined prompt must fit 128 KiB
and the remaining editor budget.

The pencil opens a separate Kern editor. Ctrl+S saves the edit against
the original version. If another window changed it, the local text stays
open and **Save a copy** preserves both versions. Escape cancels the edit
or returns from the list. Discarding unsaved changes needs confirmation.
Remove and edit offer ten minutes of Undo. Forget drops that recovery copy.
Project edits stay separate from the conversation's private autosave.
In-progress edits to a saved version live only in the catalog renderer.

`catalog.py` transports complete Kern forms rows through an anonymous file.
The renderer reads up to 16 rows, reducing the page for large bodies and
short windows. Older drafts continues after the last visible sequence.
Newest returns to the beginning. The preview shows up to 150 scalars
with line breaks flattened. Insert and edit use the full original bytes.
`catalog_test.py` exercises restart, project isolation, selection, two
competing edits, save as copy, removal, Undo, Forget, a 128 KiB draft
and paging at 480 by 360 and 1600 by 1200.

After [offline draft exchange](../sync/README.md), reopen Ctrl+P to see
the new versions. Concurrent replacements appear as separate **Parallel
edit** rows. A stale editor keeps its text for **Save a copy**.
[The two-catalog check](draft_peer_test.py) creates two new local
workspaces, saves a Unicode draft, exchanges concurrent edits and
removes one sibling. It checks both private drafts after compaction
and compares the paused send files byte for byte. Run
`bin/guard kern/desktop/check` to build the exchange task and reproduce
it. The desktop does not initiate exchange. Peer selection, network
transport, rich references and attachments remain open.

### Sent prompts

Press Ctrl+P, choose **Sent prompts**, type a phrase and press Enter.
Search covers all projects in this store. It accepts up to 512 UTF-8
bytes. An empty query shows the newest prompts. **Older prompts**
continues from the last visible result. **Newest** repeats the same
search from the start. Click a result to replace the current selection
in the original composer. Ctrl+Z undoes the insertion. The search field
has its own editor and never enters recovery.

The [catalog reader](../branch/README.md#search-sent-prompts) uses
literal matching with SQLite's default ASCII case folding. Unlike the
desktop reference's first 500 results, subsequent pages can reach older
matches. [The tests](sent_test.py) run the SQL from the Rust store against
the same disposable rows. They cover 16 searches, edits, reuse, narrow
windows, long prompts and isolation from unsent drafts.

### Private recovery

To keep local text and selections across launches, add a private directory
outside the store. Its parent must already exist and be trusted. The
[session task](../recovery/README.md) creates the final directory with
mode 0700 and its files with mode 0600. The files are unencrypted.

```sh
kern/desktop/window.py --workspace /path/to/imported-store --recovery /path/to/private-editors
```

If the recovery directory exists, you must own it and its mode must be
0700. The desktop checks the path before requesting a workspace ID.
The first launch creates a random `sync-id` in the store if missing.
The title shows the first free desktop session number. Supply `--slot 2`
to request session 2 explicitly. A busy slot or damaged snapshot stops
startup. A mismatch in project, thread or parent leaves that draft parked.
Moving an existing thread to a different pane restores the correct text
and directed selection. A recovered draft must fit the editor budget.
The private directory should stay local to this machine.

When opening an existing workspace the desktop reserves the slot and
[restores all panes together](../recovery/README.md#opening-all-panes-together).
The session returns one binary block. The Python host passes that block
unchanged to the renderer. The renderer validates every project, thread,
parent, pane number, byte budget and selection before changing any editor.
A valid batch needs one redraw, even when all four panes have drafts. A diagnosis launch
restores existing drafts before adding its new unsent prompt. First
project creation and reconnects keep the original session handshake.

The [SlopLang autosave controller](../recovery/README.md#desktop-autosave)
schedules a save after 400 ms of quiet or two seconds of continuous edits.
It tracks the generation in flight and decides when navigation can resume.
The host schedules GLib wakeups and submits the requested snapshots. A single worker writes all open panes together and leaves other
drafts parked. Pane changes and normal quit wait for the newest edits.
If a write fails the editor stays open and retries after five seconds.
If the timer exits, the host retries its last request once with the same state.
If both attempts fail, the window reports the error and treats edits as
unsaved until the window closes. A stale revision prevents an automatic overwrite. A forced exit before
a write completes can lose the latest edits. Attachments, rich marks and
legacy Rust session import remain open.

`recovery_test.py` exercises the compiled tasks and the GTK host's
scheduler offscreen. It races identity creation, reserves two slots,
reverses four panes after a narrow resize, edits during an outstanding
save, interrupts a session, changes revisions and checks corruption,
failed publication, clear and private file permissions.

To compare both startup paths on Linux, run
`bin/guard python3 -B kern/desktop/recovery_test.py --measure` after the
desktop build. Each pair uses the same two panes and one parked draft.
The test alternates order for three warmups and 20 measured pairs per
size. Total time includes the workspace ID lookup, session and timer
startup and private restore. The renderer is already running. The
session process read count includes pipe input and runtime overhead.

### Workspace timing

After `kern/desktop/check`, run the [paired workload](measure_workspace.py)
on a quiet machine with a disposable temporary directory.

```sh
TMPDIR=/var/tmp bin/guard python3 -B kern/desktop/measure_workspace.py
```

The two writable windows open the same two imported threads. Each gets
the same multiline draft and 44 single-letter edits in alternating order.
Every frame and editor state must agree. The timed interval includes the
Kern event, layout, pipe transport and Python frame decoding. The second
window also notifies the native autosave timer. Each private checkpoint
is forced after the pair and timed separately, including editor export,
publication, sync and timer acknowledgement. Normal use coalesces edits.

Each pane trial starts with a fresh fixture, types an unsent draft,
splits and closes the new pane, then compares the surviving editors.
The time includes both task launches, rendering, handover and durable
commit. Each message trial opens saved prompt 1139 in a fresh copy,
replaces it with two lines of Unicode text and commits the edit. The
commit includes exporting the edit, handing over the original editors,
writing and acknowledging the new version. A mixed-case search for
`ReViEw this` must return the exact saved bytes. The original private
draft must still be present. Timing excludes fixture setup, previous process teardown, GTK, screen
presentation and thread pool scheduling. Each row discards four warmups
and reports a median and nearest-rank p95. This measures a local cost.
Comparisons against Rust and other products require equivalent workloads.

To isolate long-run reuse, source `kern/env.sh` and run
`bin/guard python3 -B kern/desktop/measure_runs.py`. It compiles the
same source twice, changing only the maximum cacheable span from 256
to 1,056 bytes. Both builds keep the same short-run index. The benchmark
alternates order, discards three warmups and measures 20 insertions per
build and workload. Timing includes the input event, frame transfer and
decoding, and a query for visible caret and selection geometry. Draft
bytes, the complete tree and visible geometry must agree on every step.
The host does not paint those frames.

Add `--probes` to compare one candidate with six while keeping the
1,056-byte span limit in both binaries. In that run, `base` means one
candidate and `new` means six. Neither build allocates a larger cache.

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
x, y and payload length) followed by up to 65,536 bytes of UTF-8 for a
normal event. Event 14 accepts up to 131,072 bytes for insertion. Event
16 sets window dimensions and 17 scrolls the viewport at the pointer.
Query 18 sends a viewport-relative caret top biased by 2147483647,
caret height and viewport height in 64ths, with a zero payload length.
It returns the signed vertical delta in 128ths on its own line. Events
19 and 20 place or extend the caret at the UTF-8 byte offset in the second
word. The next two words are the pointer position in logical points.
Query 27 asks for a workspace action, 28 transfers the private state
between renderers, and 29 focuses a slot. Query 30 exports only the
editor rows for recovery. Event 31 restores one empty editor and permits
a payload up to the full shared draft budget. Event 32 opens or cancels
a saved draft edit. Query 33 reads a version and length-delimited text
for the host to pass between the project view and the store.
Drafts and updated messages share 256 KiB of scratch space and compact after each edit.
`paint_test.py` draws each scene to a Cairo image in memory and rejects
blank frames. A twelve-line insertion checks that only the active editor
scrolls and that returning to the first byte reveals the first line.
The paint check covers clicks after scrolling, clipping, multibyte text,
Shift-click across a newline, invalid offsets and selection replacement.
A separate GTK 4 check on an isolated Wayland desk exercised pane focus,
typing, multiline placement, a click after `é`, scrolling and zoom with
draft retention. See [composition checks](#input-method-composition).
Pixel parity remains unverified.

## Native pointer geometry

The GTK adapter uses [query 87](src/pointer.kn) for divider cursors
and event 93 for presses and scrolling. The task checks painted fields in reverse order,
using the actual Cairo clip. A stale field is left out until it is drawn
again. The task selects native placement or a Pango byte lookup, requests
word selection on an unmodified double click and clamps prompt scrolling
in 48-point steps. A scrollable prompt consumes the wheel even at an end.
Search and rewind pages handle the wheel before any prompt.

Send five little-endian u32 values `(87, mode, flags, 0, payload_bytes)`.
Mode 0 checks hover, 1 through 3 give the press count capped at three,
4 scrolls up and 5 scrolls down. Use flags 0 for hover. For presses bit 0 extends a selection.
The next two bits give the page (ordinary, search, rewind or picker).
The payload starts with two binary64 coordinates in logical points.
Up to four 48-byte prompt records follow in paint order. Each holds
the node index, scroll and text height in 64ths, and native geometry
flag as four u32 values, then left, top, right and bottom as binary64.

The reply contains four u32 values. The first is the event or action,
the second its argument, and the third the one-based prompt slot or
zero. Event 21 reports the cursor in the fourth word (0 default,
1 column resize, 2 row resize). For placement events 19, 20, 38 and 39 the fourth
word requests word selection after placement. Events 19 and 20 need a
Pango byte lookup. Events 38 and 39 use the returned scroll and coordinates
rounded to the nearest 64th with ties to even. Reply 87 updates the
painted field offset. Reply 0 ignores a repeated press. Query 87
leaves selection, capture and scrolling unchanged. Event 93 uses the
same packet and reply format. It reads the renderer's stored offset
instead of the supplied one and applies successful wheel steps to that
pane. The adapter sends zero in the unused offset slot.

Query 115 resolves a logical byte position in a text node. Send
`(115, node_index, byte_offset, trailing_scalars, 0)` as five little-endian
u32 values. The adapter checks the current frame before sending. A prompt
returns one plus the caret byte after advancing by the trailing count.
Zero means a miss, including an index inside a UTF-8 scalar.
This query leaves the selection and frame unchanged.

Query 34 reads the last frame. Send five little-endian unsigned 32-bit
words `(34, scroll_y_64, x_64, y_64, 0)`. The three distances are in 64ths
of a logical point. Supply the field's nonnegative vertical scroll distance
and the pointer's window coordinates. Read one signed decimal line, with
no frame. A nonnegative result is a UTF-8 byte offset in the picked field.
This example takes a visible pointer position and scroll in logical points.

```python
window.request(34, round(scroll_y * 64), round(x * 64), round(y * 64), "")
offset = int(window.task.stdout.readline(16))
if offset >= 0:
    window.send(20 if extend else 19, offset, int(x), int(y))
```

Use the same frame for both requests. Events 19 and 20 still take whole
points, repeat the pick and place the caret or extend from its anchor.
The query alone leaves focus, selection, undo history and scroll unchanged.
It returns `-1` outside a visible multiline editor, for scroll above
2,147,483,647 units or when shaping needs tabs or an unsupported script. Keep the host's existing hit test as a fallback. Truncated packets
and nonempty payloads fail the protocol.

Kern checks clipping before translating into the field and clamps scroll
to the available range. Short text starts at the top on detached pages
with root key `revision` or `project-drafts` and in the list of project
folders. The main composer and sent
search field center it vertically. Layout and picking use
the same shaped advances and line breaks. Midpoint ties go to the leading
edge. A hard line ends before its separator. The result carries no visual
affinity at a soft wrap. Unicode 18 boundaries keep joined emoji and marks
together even when their widths are estimated. Above 65,536 bytes the
query shares layout's provisional breaks. Each query shapes the addressed
field and scans breaks through the requested line.

`bin/guard kern/desktop/check` runs [geometry_test.py](geometry_test.py)
offscreen. It compares 1,276 positions on 29 visual lines in ten pinned Rune
layouts at 780 points, with kerning, marks, missing glyphs, trailing spaces,
hard separators, empty lines, word wrapping and emergency breaks. Eight real Rust
presses check both split prompts and forward and backward Shift selections.
Additional cases cover scrolling, clipping, resize, a top-aligned saved draft,
multibyte replacement and undo, a 65,537-byte prompt and invalid requests.
The [reference commands](#reference) regenerate both captures. These checks
exclude Pango, rasterization and GUI input.

## Native caret and selection geometry

Query 36 is the inverse of [query 34](#native-pointer-geometry) for the
active single-direction editor. Query 81 handles [mixed fields](#mixed-arabic-and-latin-fields). Send `(36, scroll_y_64, anchor_byte, focus_byte, 0)`
as five little-endian unsigned 32-bit words. The offsets are UTF-8 bytes
in the current field. Both must be Unicode 18 grapheme boundaries. Use
the frame's anchor and focus for the current selection, or supply another
range to measure it without changing any editor state.

Read a tab-separated line of signed decimal integers ending in LF.
A lone `-1` means no visible field, an invalid range or scroll, or the
same unsupported shaping as query 34. Otherwise read exactly `visible`
more lines. There is no frame. Each rectangle below occupies four columns
in x, y, width, height order. All distances use 64ths of a logical point
relative to the field's top left, including the current scroll translation.

| Record | Columns in wire order |
| --- | --- |
| Header | visible, total lines, content height, viewport height, clamped scroll, reveal target, focus line, focus rectangle, clipped focus rectangle |
| Visible line | line index, start byte, exclusive end byte, top, baseline, height, full advance, measured width, clipped selection rectangle |

Lines are zero-based. The full advance includes hanging spaces. The
measured width follows the layout's hanging and rounding rules. A selected
hard break adds Rune's newline highlight. An empty field keeps the font's
line metrics with a zero-length source range. Empty intersections return
four zeros. The focus rectangle uses Rune's 1.5 point logical stroke even
for a range, so the host can reveal the directed end while hiding the caret.
For the current directed selection, soft wraps use the active caret's
affinity. Other probes use downstream affinity. The reveal target is an absolute
scroll position calculated by `field_reveal` with zero margin. To reveal,
apply it in the host and query again for the translated boxes.

The [Rust capture](../../desktop/src/samples/kern_reference/caret.rs)
uses Rune `30b9bd6` and Parley 0.12.0 at scale one. It measures an Inter
14 point field with 22 point lines, 780 points of width and an 84 point
height cap. It adapts Rune's boxes to the clipped viewport and applies
the pinned zero-margin reveal rule. [caret_test.py](caret_test.py)
compares 369 complete replies byte for byte, including 1,022 visible
lines, 294 nonempty ranges and 100 scroll adjustments. It also checks
round trips with query 34, invalid grapheme interiors, page alignment,
pane focus, malformed packets and a 32,769-line field. Run the
[reference commands](#reference) to regenerate and compare the captures.

### Renderer-owned prompt scrolling

The GTK painter uses [managed viewport state](src/viewport.kn). Each
pane number has a vertical offset and a flag for manual scrolling.
Redrawing with a new painter, resizing the window and scrolling the
conversation preserve the flag. Editing or moving the caret resumes
automatic reveal. The renderer keeps this state out of saved drafts,
undo history and handover bytes.

* Requests 88, 89 and 90 have the same inputs and output format as
  36, 81 and 82 respectively. Send zero for the scroll argument.
  Active fields apply reveal before emitting visible rows or glyphs.
  A passive mixed field only clamps its saved offset. Explicit probes
  36, 81 and 82 still leave the renderer's viewport unchanged.
* For a Pango fallback send `(91, node_index, height, midpoint, 0)`.
  Both measurements are whole logical points. The midpoint is the
  vertical center of the caret from the top of the unscrolled layout.
  Send 4294967295 for a passive field. Read a signed decimal line with
  the local origin in 128ths of a point.
* Send `(92, pane_number, 0, 0, 0)` to inspect a pane. The two little-endian
  u32 reply words give scroll in 64ths and the manual flag. Pane zero
  clears all four slots on a display switch and returns two zeros.

[The viewport replay](viewport_test.py) discards the painter on each
redraw, scrolls away from the caret, resizes, edits and switches panes.
It exercises native rows and forced Pango fallback. The caret replay
also checks all 264 Rune captures starting at zero scroll against the
managed reveal target and the translated explicit-offset reply.

The GTK host uses these positions to draw the active field. It paints
each visible UTF-8 span at Rune's baseline with Pango, with the clipped
selection behind the text. Only an empty selection shows a caret.
Scrolling by hand suppresses reveal until the next edit or caret move.
Pango handles the entire field if the native query declines the layout.
Shaping still covers the whole field, with the same draft, script and
long-input limits as query 34. One left-to-right selection interval per
line is supported. Bidi, multiple carets and pixel parity remain open.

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
* `field_reveal` (`49d700e`, `76da79e`) uses the complete caret line and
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

During a checked Rewind the replacement renderer can reuse measured
heights from the old window. The old renderer answers request 28,
mode 2, before the store transaction begins. It emits one block up to
1 MiB including its little-endian length. A pane records its slot,
the exact float bits of its content width, its provider and the rows
it could fit. Each row records role, height in 64ths and exact body
bytes. The host keeps this data on the two renderer pipes. It contains
transcript text and never goes into a recovery file or shared table.

`--resume-measured` takes the two ordinary editor handover blocks,
then this third block. Only the previous in-memory renderer supplies
heights. A new branch has different message IDs, so the recipient
checks the position, body bytes, role, provider and content width.
It measures missing rows, changed rows and replies with first-request or
saved tool captions directly. An incompatible pane width invalidates all its rows.
The renderer recomputes the prefix positions, viewport and visible
tree. A normal cold start still measures the entire history.

After building, source `kern/env.sh` and run
`bin/guard python3 -B kern/desktop/history_transfer_test.py` to compare
the warm and cold trees, positions, editor state and measurements.
The [timing driver](measure_rewind.py) uses disposable stores and a
synthetic local provider. See the [timing record](../../docs/progress.md#desktop-rewind-timing-december-14)
for the comparison boundaries.

The [history comparison](measure_history.py) switches only the renderer
and its companion face and word files. With a current desktop build and
`kern/env.sh` sourced, run
`bin/guard python3 -B kern/desktop/measure_history.py /path/to/older/desktop --pairs 5 --rows 1000`.
Keep `.faces` and `.words` beside both executables. The driver alternates
their order, uses the same store and review command, checks the returned
frames and confirms that the original history survives the branch.
It times opening, resizing, review and confirmation without GTK. Passing
the current build as both inputs exercises the comparison itself.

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

### Saved tool activity

In a writable workspace, click a reply's tool count to see what ran.
Click it again to collapse. The count includes calls outside the list.
**Older** and **Newer** page through up to 64 saved calls, four at a time.
Each pane can keep one reply open. The newest page opens first. Above
the answer, elapsed time appears after two seconds or whenever the turn
has tools. Each call shows its saved display label and outcome. Missing
durations stay blank. A measured zero reads `<1 ms`. Timed receipts
supply per-call durations. A count without saved rows shows
“No saved tool details”.

The [workspace snapshot](../store/README.md#saved-tool-activity) contains
the summary. On expansion, event 27 returns `reply-tools THREAD MESSAGE
VERSION RECORD`. The GTK worker reads that reply outside the window loop.
If the originating renderer is still current, the host forwards the
binary result in event 83 with the payload size in the fifth word.
The renderer checks the pending selection, message version, thread,
turn, record, original counts and elapsed time. It validates the full
list before replacing the previous expansion. A four-byte little-endian
one precedes the new frame. Zero rejects the result without a frame.
The next workspace action or a response retires the pending selection.

Paging and collapsing stay local. Manual reload closes saved lists. No activity
goes into draft recovery or editor handover. Both the history height
cache and the new renderer skip height reuse for measured replies.
Short windows keep the collapse button visible when the list is taller
than the available space. The desktop supports 98,304 cells within the
existing 1 MiB snapshot limit. A full store can still exceed that byte
limit. External changes need a refresh.

After building, source `kern/env.sh` and run
`bin/guard python3 -B kern/desktop/work_test.py --rust`. This compiles the
original Rust count and duration helpers and checks the display against
them. The tests exercise a synthetic watched provider, malformed packets,
per-pane expansion, measured and cold layouts, the 132,688-byte maximum
response and 8,192 messages across four panes. The checks use pipes and
offscreen paint. A separate [GTK check](../../docs/progress.md#saved-history-performance-and-gtk-december-14)
exercised clicks and keyboard input on a disposable workspace. Real
provider calls, live tool rows, screen readers and the Rust view's
scrollable icon list remain separate.

For a paired snapshot measurement, build the standalone store from
`5ac2772` and this revision with the same compiler. Supply both executable
paths to `bin/guard python3 -B kern/desktop/work_test.py --compare-store BEFORE AFTER`.
The test verifies byte equality outside the new table, warms both readers
twice, alternates launch order and reports the median of 20 runs for
each reader. Use `--compare-exact BEFORE AFTER` with the `e319787` reader
and a newer version to check every byte including the summary. It measures
100 alternating pairs without issue rows, then 100 with issues on one
reply in five. Both tests include process launch and pipes. They exclude
loading the desktop tree, expanding details and painting.

### Live tool activity

During explicitly enabled delivery, the newest running tool appears
under the provider. The heading reports elapsed time from watcher startup
and switches to “Waiting for approval” during a Grok review. Click the
count to see the latest 64 calls, four at a time. Click again to
collapse. Calls can finish out of order.
Opening the list during work keeps it open when that turn finishes,
fails or stops. The new list comes entirely from the saved reply.

The [worker](delivery.py) uses `preview=True, activity=True`. After
acceptance, the desktop outbox delivers complete [tool frames](../watch/README.md#live-tool-activity)
and text together in `Update.batch`. Direct delivery callers still receive
`Update.activity` and `Update.preview`. Text uses its own offset and limit.
The SlopLang decoder keeps at most 512 KiB of tool frames per turn for
replay on a verified renderer replacement.
If the pipe fills or this limit is reached, the list may stay incomplete
until the final refresh. A fast turn can finish before the first preview.
Activity never enters the message body, draft, private session or queue.

Event 84 uses the same 48-byte identity as event 47, a separate byte
offset, and up to 65,536 bytes of complete tool frames. The fourth word
can be one on the first batch to restore expansion. The renderer checks
each batch before changing state, keeps all 4,096 ordinal states and
only the latest 64 labels. A late result can update the issue count after
its label has left the list. Each observed start has at most one result.
A result without a start has no duration.

Event 86 uses the same identity with no additional payload. It carries
elapsed whole seconds in the third word and a pending review flag in
the fourth. Polls send this event only on a changed second or review
state. A delayed poll can skip seconds. The renderer rejects backward
clock updates. The heading cannot grant permission. Final elapsed
time always comes from the stored turn.

During automatic refresh the worker can send event 85 with the pane
number and 32 turn bytes. A match in the new snapshot requests the
same versioned read as a click on a saved count. The host checks the
original thread and turn before forwarding the result through event 83.
Only the newly saved list can supply labels and timings. A stale or
unavailable read leaves the list closed.

Run `bin/guard kern/desktop/check` to exercise split pipes, private
review routing, completion, cancellation, reverse order, stale updates,
paging, maximum batches and offscreen painting with disposable stores.

To compare the same desktop source with two compiler builds, first run
the desktop check above. From the repository root, use absolute paths
to both compilers and source `kern/env.sh` so both use the same Rune tree.

```sh
. kern/env.sh
bin/guard python3 -B kern/desktop/measure_activity.py "$BASELINE_COMPILER" "$KERN"
```

Add `--opt` to compile both with optimization or `--opt-second` to
optimize just the second. To check the cost of optimization alone,
pass the same compiler twice with `--opt-second`. Reverse the two
paths on a second run to check process order effects. Neither the
comparison nor its optional flags change the installed desktop.

The [comparison](measure_activity.py) uses two disposable workspaces
with one and 2,048 earlier messages in the active pane. For each size
it alternates 64 pairs of clock or review changes and 64 pairs of
126 tool events. It checks the full decoded tree, scroll and selection
after each pair. Times include pipe transfer, native layout and host
decoding. They exclude process startup, polling, providers and GTK.

### In-progress assistant text

The [preview adapter](preview.py) and renderer handle a single active
turn per visible or hidden pane. The GTK [schedule](outbox.py) opts
into [watcher previews](../watch/README.md#live-assistant-preview).
Each accepted turn binds to the saved prompt after a transcript refresh.
The [decoder](../watch/preview.kn) retains the prefix and tool history
until the watch closes. The UI forwards each poll to the renderer in one event.
After a reload, the worker requests a full batch from the decoder.
The new renderer must bind to the same accepted turn before the UI can
apply it. The UI keeps the expansion choice across a refresh.
The desktop collects up to 2 MiB of UTF-8 per pane. A blocked pipe
ends preview collection early. The final
saved reply replaces the preview even if their text differs.

Event 107 applies a poll. It takes the same identity and optional batch
as event 106. The third word holds elapsed seconds plus one, or zero
to leave status alone. Bits zero through two of the fourth word request
tool expansion, show a pending review and bind the turn. The
[poll rule](src/preview_poll.kn) checks the state, flags, monotonic clock
and batch length. The renderer checks identity even on unchanged polls.
A rejected first replay leaves the pane available for binding. A later
failure leaves both cursors and the clock intact. Acknowledgement 0
means refusal, 1 introduces a single new frame and 3 means no change.
The [laws](src/preview_poll.laws.kn) cover the three outcomes.
The desktop tests compare published trees and layout against
the separate bind, status and batch events.

Event 106 applies a batch after checking the same 48-byte identity as
event 47. The third envelope word must be zero. The fourth can be one
to reopen a previously expanded list on the first tool batch. The body
contains complete tool frames followed by complete UTF-8 text and three
little-endian u32 values giving the previous tool byte count, previous
text byte count and incoming tool byte count. Both offsets must match.
The renderer validates the entire batch before changing either stream
and emits one frame on success. A refused update leaves both offsets
unchanged. A full batch carries up to 512 KiB of tools and 2 MiB of text.

Other hosts can use the single-stream adapter. It never starts or stops a job.

1. On the serialized worker, call `Preview.accept(outbox, editor, update)`
   after a poll returns an accepted update. Use the exact object returned
   by the outbox and the editor from the current workspace snapshot.
   The worker checks the active controller token. One SlopLang
   [store read](../store/README.md#preview-binding) checks the saved
   pane order and matching open turn under the same shared lock. A stale, stopped or completed job returns
   `None`. Treat a failed store read as unavailable preview and keep
   polling delivery. Check once per binding, outside the paint loop.
2. Pass the result to the renderer owner only while the same delivery
   is current. Use the refreshed workspace showing the saved prompt and
   running thread. After `schedule.paint(window, reset=True)`, call
   `preview.bind(window)`. Skip the preview if it returns false. Keep
   each handle bound to that window and that watcher turn. Check
   `preview.thread`, `preview.turn` and `preview.token` when routing
   queued callbacks. Never route a chunk by the currently focused pane.
3. Call `preview.append(window, byte_offset, chunk)` in order. Start at
   zero, use nonempty bytes of at most 16 KiB, and advance by the raw
   byte count on success. Coalesce small deltas before dispatch. Each
   successful call receives a complete frame. Queue a redraw without
   requesting a draft save. Stop preview updates on false or
   `preview.full`. Keep draining the watcher normally.
4. On terminal, cancellation or loss of the binding, call
   `preview.clear(window)` before the final transcript refresh and
   discard the handle. Event 44 also retires a bound preview when the
   active state ends, including Stop. A redundant clear returns false.
   Each renderer slot binds once. On a renderer replacement, discard
   pending callbacks, obtain a fresh acceptance and replay from offset
   zero only if the same turn is still running. No preview enters the
   handover. Serialize all pipe operations with normal window events.

The private little-endian packet uses five u32 fields for event, one-based
pane, byte offset, reserved zero and payload length. Every payload starts
with positive i64 thread and delivery token followed by the 32 lowercase
ASCII hex bytes of the turn. Bind (46) and clear (48) have offset zero
and no further bytes. Append (47) adds 1 to 16,384 bytes. The u32 reply
is 0 for refusal with no frame, 1 for success or 2 for a full prefix.
Both successes include the normal frame. A truncated or oversized
envelope ends the renderer. Use the adapter instead of Window.send.
The renderer trusts the serialized worker for durable acceptance and
checks the snapshot, controls, identity and offset locally. Store checks
are separate reads and the pipe carries no independent store authority.

[Live::apply](../../desktop/src/work.rs) accumulates text, clipping at
UTF-8 boundaries. [Studio::live_messages](../../desktop/src/view.rs)
places it after history and suppresses it when the matching answer
arrives. Four independent 2 MiB reply slices follow the 1 MiB styled
text arena. Event 47 retains its 64 KiB limit and can hold three bytes
of a pending scalar. A filled buffer or low
layout arena space shows “Preview limit”. The live block uses the
provider mark and a working label. The existing Markdown subset
applies through 4 KiB and 32 lines when there is room, then wrapped
plain text takes over. [Tool events](#live-tool-activity) and permission
prompts use separate records. The preview has no message id, turn marker,
selection, quote, copy or edit actions. Only the final saved message
can supply these actions.

The desktop check runs `preview_test.py`. The frozen probe compiles the
Rust reducer and live row builder against a recording element stub.
It compares text and row presence, including suppression and scalar
clipping. Regenerate with `python3 -B preview_reference.py` under the
guard. The offscreen suite checks the compiled delivery fixture,
native completion, splits with 1 and 2,048 rows, following and held
scroll, tab changes, reflow, undo, private handovers, Markdown, byte
splits, stale identities, malformed packets and the exact prefix limit.

## Kern gaps

| Gap | Workaround here | Status |
| --- | --- | --- |
| No floor or round for floats in tasks | `floor64` adds and subtracts 2^52 | Open |
| Single include directory | `build.py` assembles private fragments and imports shared Rune files | Kern `364b3e3` supports source includes |
| Native store integration | `forms.kn` reads a snapshot from the Kern store | The workspace writes pane order, threads and forks. Other clients' changes require Reload |
| Complex shaping and font fallback | Static Latin faces and bounded estimates outside the supported range | Shared Rune work remains |
| A reserved word used as a name (`open`, `number`, `target`, `table`, `icon`, `layout`) reports only `E03 expected a name` | Renamed | Open |

Design notes for Kern: a procedure called as a statement must return zero,
so builders return 0 and leave the node in `cur` (open) or `made` (just
closed); an unused procedure is an error, so helpers land with their first
caller.
