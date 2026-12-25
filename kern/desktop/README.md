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

## Offline Metal desktop

After sourcing `../env.sh`, run `python3 -B build.py` from this folder.
Start `./build/desktop` on a Wayland session to open the packaged
split-pane sample. The executable resolves its sibling assets from
argv[0]. The build uses FontTools and Pillow with FreeType to pack
the character maps and masks of the four verified Rune faces. Runtime layout,
alpha compositing, input dispatch and buffer submission run inside the
Metal executable. The ordinary GTK launcher remains available separately.

Run `python3 -B package_preview.py build /path/to/new-folder` for a
relocatable Linux copy. For a test build from arm_check.py add `--arm`
to select the ELF instead of the local test runner. The package includes
the optional word dictionary when present. See [the preview guide](PREVIEW.md)
for supported interactions and limitations.

Run `./build/desktop --store DIR [--thread ID ...]` for a read-only view.
[The native loader](src/project_window.kn) runs the sibling Metal projects
task with `check-format` and then `workspace`. It joins the bundled
workspace layout and the pipe output in memory, below the same one MiB
limit as the GTK host. It allows 30 seconds for the two operations together.
Opening can create a missing store lock. The reader exits before the window
connects to Wayland. No private session or provider starts in this mode.
[Project window tests](project_window_test.py) compare the initial frames
with the two frozen workspace exports and check change log replay, locking,
selection failures, incompatible headers and the combined byte limit.

For saved project panes with local edits, run
`./build/desktop --workspace DIR --recovery /PRIVATE/DIR [--slot N]`.
The [projects worker](../projects/private_view.kn) checks the recovery
location and returns the workspace ID and desktop view under one lock.
The native window uses that ID for the desktop session. It checks the
reserved slot and shows it in the window title. [Workspace window
tests](workspace_window_test.py) cover two simultaneous slots, recovery
after reordering and parking panes, distinct stores with overlapping thread
IDs and rejection of invalid locations before workspace identity creation.
[Native pane navigation](src/pane_window.kn) routes the workspace
shortcuts and clicks through the same action planner used by the GTK
host. It flushes drafts, verifies the workspace identity and expected
pane order with the [store](../branch/panes.kn) and stages the change
under lock. A separate instance of the Metal renderer reads the candidate
and window handover from a pipe. It matches editors through the session
worker and renders the replacement before the window acknowledges the
change. An uncertain commit requires a fresh reload. The window waits
synchronously for the transaction, so a contended lock can pause input.
[Pane tests](pane_window_test.py) cover the shortcuts, pointer actions,
cancelled previews, changed identity, stale layouts and a failed exit
after a real commit.

[Private draft tests](park_window_test.py) exercise switching and reopening
unsent conversations. The native window sends only the saved editor keys
to the store through a pipe. The [private sidebar](../branch/parked.kn)
shows hidden conversations in the current projects first. The session
worker keeps the text and directed selections. It rejects a replacement
that would leave more than 64 parked editors. New thread checks for one
eligible empty conversation in the same project and pane position under
the workspace lock. The current store gives blank conversations real
thread IDs, so two ambiguous candidates cause a fresh thread to open.

The [native window](src/dispatch_window.kn) can send text in up to four
top-level threads at once. One worker per window owns the durable controller.
It tracks each display row separately from its controller slot, checks the
thread before binding a preview and polls each provider independently.
Active streams pin the layout during transcript reloads. The [worker](send_window.kn) validates the
target, holds the request for three seconds and dispatches through the
controller and watcher. The window keeps newer typing when the receipt
arrives. [Offline tests](send_window_test.py) use the packaged local echo
program. See [preview instructions](PREVIEW.md#try-a-local-reply).
After the store confirms acceptance, the native worker checks the watcher's
desktop stream against that turn with [preview-wire](../watch/preview.kn).
The window reloads the saved user message and verifies the thread before
rendering provisional text and tool events. A stalled or missing decoder
can end the preview. Final history still comes from the workspace.
Click the tool count to expand or collapse details. On completion the
window matches the live turn ID to the saved reply and validates the
store's tool records before reopening it. Reloads preserve expansion and
the selected page when the thread, message, version and record still match.
Offline provider tests cover file selection, queued follow-ups with files,
editing, reordering, withdrawal, recovery after a restart, reattaching
archived files and exporting copies without overwriting existing files. See
[the preview guide](PREVIEW.md) for limits. Live accounts remain unverified.

The package includes the standalone Metal recovery worker. The sample
uses a dedicated workspace ID and slot 1 with `--private DIR`. To use a
trusted state file, run `./build/desktop SCENE --private DIR WORKSPACE SLOT`.
Supply an absolute private directory, a 32 digit lowercase hexadecimal
workspace ID and a slot from 1 to 16. Nonempty live prompts take precedence.
Empty prompts can recover matching rows. Unmatched rows stay parked.
Only editor text and selections are saved. The window uses the session
timer with a 400 ms idle delay and a two second limit on continuous edits.
[Recovery tests](private_window_test.py) run both executables on a private
Wayland socket and check restart, contention, stalls and revision conflicts.

The renderer accepts a trusted state file followed by `--wayland` and
an absolute socket path. With `--pixels WIDTH HEIGHT` it instead writes
one opaque BGRA frame to stdout. An invalid size returns 64. An unhandled
draw command in this offscreen mode returns 65. Both use the P3D4 paint
list, the shared artwork index, Rune line breaks and editor geometry.
The rasterizer currently supports the seven command types in the frozen
samples. It approximates clipping, uses a limited 9 to 24 pixel glyph bank,
and does not reproduce all effects, complex scripts or picture rendering.

[The direct window test](pixel_test.py) checks both panes through a
private Wayland socket. It reads the submitted memory files, checks
insertion, deletion and two resizes, and compares frames with offscreen
output. Run `python3 -B compare_pixels.py` with NumPy installed to count
pixel differences from the existing Pango and Cairo host. The report
also excludes background, rail and surface colors in a separate count.
Neither test establishes Rust pixel parity.

## Native Wayland presentation

[wayland.kn](wayland.kn) uses Metal's local socket, memory file and
descriptor transfer operations with Rune's Wayland client. Rebuild the
local compiler with `make metal cross` after updating those operations.
The desktop build produces `build/wayland` and `build/wayland.keys`
alongside the GTK host. Keep both together and launch by path. Building
the key name table uses libxkbcommon. Layout tests also use xkbcli.

The probe takes one absolute trusted Wayland socket path. By default it
negotiates an offline P3 Code toplevel without mapping it. With a second
argument of `--frame`, supply two little-endian u32 dimensions and a single
opaque BGRA frame on stdin. They must match the configured size. The probe
exits after a frame callback. On success it writes four little-endian u32
values giving width, height, configure serial and supported format bits.
It shares a three-second deadline across startup and first frame input.

With `--stream`, keep the input pipe open for the window lifetime. Read
20-byte records from stdout while writing. Each frame begins with three
little-endian u32 values for width, height and configure serial, followed
by the opaque BGRA pixels. The upload deadline is three seconds from the
first header byte. Closing the input between frames ends the session.

The final u32 in each record identifies its meaning.

| Kind | First four little-endian words |
| --- | --- |
| 1 configured, 2 frame callback, 3 stale input, 4 closed | Width, height, current serial, supported formats |
| 5 enter, 6 move, 7 leave | Signed 24.8 x and y, timestamp when available, zero |
| 8 press, 9 release | Same coordinates, timestamp, Linux button code |
| 10 vertical wheel, 11 horizontal wheel | Same coordinates, timestamp, signed 24.8 axis delta |
| 13 key press or repeat, 14 release | Keysym, Unicode scalar, XKB modifiers, evdev code |
| 15 keyboard focus | Three zeros and a focus bit |

After a configuration change, render the new size and tag it with that
serial. A size suggestion takes effect only after the corresponding
xdg_surface configure. The client discards stale input without attaching
its buffer. Wait for a frame callback before submitting another frame.
A callback permits repainting. The previous buffer may still be in use.

The native renderer accepts an unmodified 20-byte record as the body of
event 152 with three zero arguments. It returns a u32 repaint flag and a
new frame when the flag is 1. It handles workspace sizes from 320 by 240,
single primary clicks, native caret placement, prompt and timeline
scrolling, table wheels and divider drags. A focused keyboard supports
direct text, selection, cursor movement, deletion, Shift+Enter, Ctrl+A
and undo or redo. Rune reads serialized layouts with conventional modifier
masks. Custom XKB actions, composition, IME, clipboard and full shortcut
routing still need work. Other UI actions still need the desktop host.

The [test](wayland_test.py) runs as part of the normal desktop check and
its Arm scene mode. It uses a C compiler, libwayland-server, wayland-scanner
and the stable xdg-shell XML from wayland-protocols. A private test peer
checks all 17 reference scenes at 1120 by 740, including byte-for-byte
comparison of the shared pixels. A second check sends 51 frames through
one connection with 17 resizes and delayed releases. The test harness
still relays records and supplies frames from the Python and Cairo
painter. The regular application still opens through GTK.

## How it works

`build.py` assembles the private fragments in `src/` and packs four required
TrueType files and an optional Arabic face in `build/desktop.faces` next to the executable. The live
task and batch comparisons use the same native measurement path. The
compiler imports the shared Rune sources
with `--include "$KERN_TREE"`. The launcher, outbox and renderer use
`--opt`. The desktop checks replay frozen layouts and delivery decisions
with these settings. The build script still selects the used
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
| `markdown.kn` | rune-kit Markdown | [Markdown blocks and code spans](#markdown-blocks-and-code-spans), nested emphasis and message layout |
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

Run `bin/guard kern/desktop/check --arm-scenes` to build the renderer and
artwork task for AArch64 Linux and compare the same frozen scenes under
`qemu-aarch64-static`. It also checks saved and streamed Markdown,
reply quoting, the editor transfer tests and the
desktop recovery suite with an AArch64 store, session and renderer.
The artwork replay checks packed images, mixed dynamic sizes, Cairo row
padding, file and request errors, and a worker restart on AArch64.
The interrupted handoff replay builds the account and picker tasks for
AArch64 too. It checks private draft staging, process exit, restart and
copy under the shared lock. Python drives the tasks and Cairo draws to
memory on the host. The replay leaves the desktop build in place and
opens no window.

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
The first face covering the base and all its marks wins. Style, figure mode and
original bytes must all match a cached run. Each process has one immutable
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
and the non-ASCII cell rule for marked ASCII bases. Ordinary inline code defaults to 3.5 points of padding on each side.
With default fonts, measured prose and list items keep a 22.4 point baseline. Legacy prose
with ordinary inline code keeps its 23.797 point line height. Selected CJK and fullwidth punctuation uses the primary face's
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
run never stores surrounding paragraph decisions. Above 65,536 bytes or
on dictionary requests such as Thai,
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

### Cold history and Rewind review

A new renderer still measures each row before choosing the visible range.
On a width change it rewraps the whole conversation. The expensive part
for distinct text was repeating OpenType searches inside Rune, including
a contextual lookup with 61 subtables in the pinned Inter faces.

[The desktop cache](src/font_cache.kn) shares three facts across different
strings. The character map uses the face and scalar. Pair positioning
uses the face and both glyph IDs and returns an unscaled adjustment.
Substitution eligibility uses the absolute lookup offset in the immutable
font bank and the current glyph. A chained rule must cover its first
input glyph after the backtrack list. Only a definite miss skips the
lookup. For every possible match Rune still reads the actual surrounding
glyphs in order, applies substitutions, compacts ligatures and computes
binary32 advances. The caches store no text or layout positions. Collisions
replace a slot after a full key check. The [storage](src/font_cache_storage.kn)
adds 324 KiB per renderer. Nothing crosses processes or changes the
[measured row transfer](src/history_transfer.kn).

[The build](build.py) binds three sites in the local desktop composition.
A changed or ambiguous site stops the build for review. The control uses
the same compiler, faces and original Rune includes. At this milestone its
source matched the saved desktop source at `2def0fe` byte for byte.
Run from the repository root with the usual offline dependencies.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard kern/desktop/check
bin/guard python3 -B kern/desktop/measure_font_cache.py --pairs 6
```

The [driver](measure_font_cache.py) also accepts a saved desktop executable
with its adjacent faces and words files as a positional argument. The
desktop check runs one 64-row pair per corpus. The full run compares
1,000 distinct 256-byte ASCII rows and 1,000 distinct mixed rows,
alternating prompts and answers before the two saved turns. Mixed rows
include punctuation, strong text, inline and fenced code, combining marks,
Greek, Cyrillic, Han and emoji. The last prompt is short in the ASCII
case and contains 32 mixed samples in the second case.

* Outside the timers, compare the cluster records and wrapped line records
  for every generated row plus 44 probes per corpus across all eleven
  styles, including contextual punctuation and 1,024-byte shaping splits.
  These compare the two native binaries. The separate pinned Rust checks
  above cover text, complete trees and scrolling.
* Compare the live tree, text widths, coordinates, scroll, selection,
  editor transfer and measured row bytes on open, after typing and
  scrolling away from the tail, after resize and after confirmation.
  Compare the detached review and verify the branch copies the earlier
  messages. The existing transfer check also compares a cold reopen.
* Open includes the store snapshot, process start and first frame at
  1,420 by 900 points. Resize runs through the decoded frame at 770 by
  650. Review includes the locked proof read. Remainder subtracts that
  read per trial and includes action checks, detached renderer startup
  and layout. Confirm runs from the click through publication and
  replacement with measured history. No GTK paint or provider runs.

Median milliseconds on strixy across six pairs per corpus, alternating
executable order with a fresh disposable workspace each time. Compiler
SHA-256 began `73825c7a9a2d`, control `24530b63fb7d`, cached
`b48843a03e63`. Each column has its own median.

| History | Renderer | Open | Resize | Review | Proof read | Remainder | Confirm |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| ASCII | Control | 2123.39 | 1871.62 | 14.02 | 9.71 | 4.33 | 34.88 |
| ASCII | Cached | 122.29 | 102.07 | 13.13 | 10.31 | 2.80 | 28.16 |
| Mixed | Control | 1903.61 | 1867.97 | 86.17 | 10.11 | 76.11 | 28.51 |
| Mixed | Cached | 132.55 | 116.26 | 18.04 | 8.92 | 7.38 | 19.55 |

A separate 1,000-row run matched the original saved executable
(`ad9430e2e45d`) on both corpora. Three disposable negative controls
disabled substitutions or dropped the face from either the map key
or the pair key. The 64-row mixed probe caught both changed cluster
records and the invalid glyph from cross-face mapping.

The short review still spends most of its time in the unchanged native
reader. These small samples characterize local latency under ordinary
load. They do not establish a tail bound. Resizing remains linear in
the history size, and the regular run and paragraph cache limits still
apply.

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

## Markdown blocks and code spans

The desktop build uses the shared SlopLang `rune/markdown` sources. The scanner
keeps the original message intact. The view builds a separate display copy,
so replies retain heading markers, code fences and line endings.
Saved and streaming replies use the same formatting trigger and parser
for messages up to 65,536 bytes. A live reply retains its own interaction
rules. For example, the Reply action needs a saved message ID.

### Stable block keys

`Window.markdown_block_keys` replaces the complete map of reply keys
to ordered pairs of source byte offsets and block IDs. Pass an empty
mapping to restore ordinal keys, or supply `block_keys` to `window.run`
for the initial display and each replacement. A live owner uses the
thread number, as in `live-reply-61`. A saved owner uses the message
number, as in `response-1`.

Keep the IDs stable when editing a message. Use `replace` to install the
updated offsets and the new source in one frame. The tuple contains
the pane number, existing message number and replacement text.

```python
prefix = "雪\n\n"
window.markdown_block_keys(
    {"response-1": [(0, "intro"), (len(prefix.encode()), "tasks")]},
    replace=(1, 1, prefix + "- [ ] work"),
)
```

An offset identifies the start of a top-level block's first line,
including indentation. The first pair for an offset wins. Empty,
unmatched or duplicate IDs leave the block with a generated name.
The renderer reserves all matching IDs before selecting fallbacks.
Nested blocks keep their own keys. Task callbacks report the outer ID
and the marker offset in the new source.

Query 134 carries a little-endian u32 owner count. Each owner has
two u32 values for name length and pair count, then the UTF-8 name.
Each pair has a u32 offset, a u32 byte count and the ID bytes.
The optional replacement text follows the maps. The header's three
arguments give pane, message and replacement byte count, all zero
for a map-only update. The reply is a complete frame.

The map accepts up to 64 owners, 8192 pairs and 512 KiB total.
Owner names use 1 to 64 UTF-8 bytes. IDs use up to 256 bytes, with
the same control-byte and tilde restrictions as image keys. The
existing 4096-node limit applies to the whole desktop.

Code fences use the shared SlopLang highlighter and bundled
`build/desktop.lex` table. The 211 aliases select 80 named lexers. An
empty tag or an explicit plain tag such as `log` or `csv` leaves the
text uncolored. Other tags use Rune's automatic lexer. A live fence
colors completed lines and leaves the unfinished line plain.

The desktop retains one block. The automatic lexer can resume at the last
completed line and recover nested comment and string state after edits.
Named lexers reuse an exact match and rescan changed blocks. A missing or
mismatched table or a lexer limit leaves the code readable in the regular
monospace face. Color spans preserve byte positions and geometry.

A `diff` or `patch` fence creates a full-width row for each line. The
shared Rune reader decodes the language and tracks whether the fence is
still open. Rows use keys `l0`, `l1` and so on. File and hunk headers
use muted text. Added and removed rows use opaque green and red tints.
An empty line occupies one monospace space. The original bytes remain
available to Reply, including the markers and line endings. The layout
pass reserves two nodes per row before mounting the card. If those nodes
do not fit, the reply stays readable as plain Markdown.

The desktop makes no image requests. Without a supplied picture,
it renders a nonempty target
in ordinary prose as a separate image row, with a 16-point missing-image
glyph, a 6-point gap and the decoded alt text. Margins collapse at 24
points. An empty alt produces a zero-height block. Headings, table cells,
emphasis and surrounding links retain inline alt text. Only the enclosing
link provides a clickable destination. Quoting still copies the complete
Markdown. The artwork worker includes Rune's glyph and the build copies
its MIT license into `build/LICENSE.rune`.

Call `window.markdown_image(source, width, height, rgba)` to supply a
decoded picture for saved and live Markdown. Use the resolved source
string and straight RGBA bytes, left to right and top to bottom.
Calling the method again replaces that source. Passing just the source
removes its picture and restores the configured missing-image mode.
The cache belongs to the current renderer and stays out of saved drafts
and handovers. It holds up to 64 sources of 4,096 UTF-8 bytes each and
64 MiB of pixels. Each picture may have up to 4,194,304 pixels and a
maximum dimension of 16,384.

An unkeyed ready picture occupies one node of role 8 and kind 38. The alt text
becomes its label, with `Image preview` for an empty alt. Normal layout
uses the intrinsic width up to the available column width. Rune's
centered prose setting replaces the width limit on unframed pictures,
including when that expands a small picture. The height follows the
aspect ratio. Ordinary inline labels keep the surrounding text style.

Use `window.markdown_image(source, width, height, rgba, key="open-diagram")`
to keep a caller key on the image. The kind 39 outer column owns the
document block key, margins and centering. The kind 38 child keeps
its natural width up to the available space and receives focus and
presses. Repeated uses of a source share the key under distinct block
paths. Replacing the source without a key restores the single node.
Keys take 1 to 256 UTF-8 bytes. ASCII control bytes and the reserved
single tilde are invalid. The GTK adapter accepts an optional
`image_keys` mapping by source alongside `images`.

Event 132 converts up to one MiB of RGBA at a time in SlopLang and
returns the same byte count in premultiplied BGRA for Cairo. Event 131
binds a source to a slot, width and height, or clears the slot with
zero dimensions and an empty source. The modifier word holds the slot
in its low byte and the key byte count above it. The source bytes
precede the key bytes in the payload. The reply is a new frame. The
slot, title byte count and flags follow the label length on picture nodes.
Flag bit 0 distinguishes an empty alt from a literal `Image preview`.
Bit 1 identifies the focused image.
The UTF-8 title follows the label payload. Each frame can store one
MiB of titles. A title that does not fit is omitted without losing the
picture. Detached height measurements release their title storage.
The host keeps each picture until the last drawing using it expires.

Pass `images={source: (width, height, rgba)}` to `window.run` to install
decoded pictures on startup and replacement displays. This mapping
stays with the caller. The renderer makes no external requests.
Pass `on_image(source, alt, node)` as the optional action callback.
It receives the decoded source, original plain alt (possibly empty)
and the displayed node including its picture, title and bounds.
Use the same keyword with `Window.task_event` for offscreen input.

Actionable pictures get a zoom-in cursor. Press and release over the
same picture to activate it. Tab and Shift+Tab traverse pictures, links
and enabled tasks in document order. Space activates a focused picture.
Enter leaves it focused. Keyboard focus paints a three-point outline
at half opacity. A layout update can retain focus by path but clears
an unfinished press. Without a callback, pictures remain passive.

The desktop reserves room for the document and its text before layout.
Only resolved images that split a paragraph consume extra rows. Escaped
and unfinished markers cost no extra nodes. If the rows exceed the shared
limit, the renderer restores the node, text and link cursors and displays
that message as plain text. Other panes keep their remaining capacity.

The laws in `src/markdown_room.laws.kn` check that the available row
count fits both the tree and the text arena and that one more row would
exceed a limit. `markdown_budget_test.py` compares the compiled rule
with an independent calculation on the native target and optionally Arm.

The default Rune dialect omits raw HTML blocks and inline tags from
formatted replies. Text between inline tags keeps its styles. Code spans
and fenced code keep their literal tags. A link or reference definition
inside a raw block cannot add a clickable range. This includes raw blocks
in quoted list items. Text resumes after a closing line, an applicable blank
line or a line outside the item. Hidden parts still count toward the list
index limit. Reply still quotes the original source. The plain display fallback keeps all source bytes.

A scene can opt into Rune's literal HTML dialect by including one table.

```text
table markdown_dialect {
  html_as_text hard_breaks
  1 0
}
```

Both fields accept 0 or 1 and default to zero when the table is absent.
Saved messages and streamed replies share the parsing settings. HTML stays literal text. Inline tags
inherit the surrounding style, and blocks render as multiline paragraphs.
Raw HTML cannot supply Markdown reference definitions. Bare URL detection
still applies to visible prose. Set `hard_breaks` to 1 to show a newline
at soft breaks, including those inside inline tags. Block breaks remain
newlines in either mode.

To select the five parsing options, add `autolink autolink_code math_allow_suffix`
to the header and three values to the row. Their defaults are `1 0 0`.
Prose URLs and HTTP(S) URLs inside inline code can be enabled independently.
Explicit links retain their destinations. The last option allows text
immediately after a closing math delimiter.

An optional sixth column, `missing_image`, selects how a block image
appears when no picture is available. Both shorter table forms use 0.

| Value | Python argument | Display | Nodes per image |
| --- | --- | --- | --- |
| 0 | `"glyph"` | Broken image glyph and alt text | 3 |
| 1 | `"alt_text"` | Alt text aligned with the left edge | 2 |
| 2 | `"hidden"` | Zero-height block | 1 |

An empty label always uses one zero-height block. These modes keep block
margins, inline labels and the source used by Reply intact.

Call `window.markdown_dialect(html_as_text=True, missing_image="alt_text")`
to replace the current renderer's settings. Omitted arguments take their
defaults. The method returns true after reading a changed frame and false
for an unchanged request. A new renderer starts with its scene settings.
There is no desktop settings control for this yet.

An optional seventh field, `stream_tables`, accepts 0 or 1. It affects
only live preview sizing. Use `window.markdown_dialect(stream_tables=True)`
to turn it on, including during a reply. Saved history keeps its existing
measurements if only this setting changes.

An optional eighth field, `table_tabular_figures`, defaults to 1.
Set it to 0 or call `window.markdown_dialect(table_tabular_figures=False)`
to restore proportional figures in table cells. Changing this setting
invalidates saved history measurements.

The optional ninth and tenth fields, `table_widest_first` and
`table_full_width`, both default to 0. For example, call
`window.markdown_dialect(table_widest_first=True, table_full_width=True)`
to fill the row and let short columns keep their natural width while
longer columns wrap. Spare space follows each column's natural share.
Start, center and end alignment place it after, around or before the
cell in reading order. With full width alone, cells expand proportionally.
Both settings invalidate saved row measurements.

The optional eleventh field, `table_column_rules`, accepts a packed
RGBA integer, with red in the high byte and alpha in the low byte.
Omit it or use -1 to disable rules in a scene. At runtime, use
`window.markdown_dialect(table_column_rules=0x3366ccff)` for opaque
blue or pass `None` to turn rules off. A half-point line spans the row
at the leading edge of every column after the first, on the right
in a right-to-left table. It adds no layout width or hit target.
Changing just the color preserves measured history.

The optional twelfth field, `table_flush_left`, defaults to 0. Set it to
1 to remove padding at the start of the first column.
In right-to-left tables this is the right edge. The optional thirteenth
field, `table_column_align`, defaults to 1. Set it to 0 to align every
cell to the start of its column regardless of Markdown alignment markers.
For both settings together, call
`window.markdown_dialect(table_flush_left=True, table_column_align=False)`.
These settings apply to the header, sampled and offscreen rows, and saved
history. They also affect how full-width tables place spare space.

To change cell padding, pass horizontal and vertical distances in points.
For example, `window.markdown_dialect(table_cell_padding=(3.25, 2.5),
table_header_pad=(17.75, 8.25))` gives the header more room than the
body. Body padding defaults to (10, 6). The header inherits body padding
unless overridden. The equivalent scene fields after `table_column_align`
are `table_pad_x table_pad_y` followed optionally by
`table_head_pad_x table_head_pad_y`. Supply both axes in each pair, in
thousandths of a point. Negative and nonfinite values become zero. The
desktop rejects individual insets at or above 8,388,608 points because
a pair would exceed the signed display-list coordinate range.

Use `window.markdown_dialect(inline_code_pad=8)` for eight points on
each side of ordinary inline code. Scene field 29 (`inline_code_pad`)
uses thousandths of a point. Negative and nonfinite values become zero.
The desktop supports up to 65,504 points per side. Links enclosing code
and shortcut keycaps keep their own spacing. Each of the two narrow
spaces takes half the inset. Break opportunities stay at zero width.

Use `window.markdown_dialect(inline_code_font=(1.125, 530))` to set
the scale relative to the surrounding font and the weight. The defaults
are 0.9 and 400. Scene fields 30 and 31 are a pair, `inline_code_scale`
in thousandths and `inline_code_weight` in whole units. The desktop
shaper supports sizes from 1 through 1024 points and weights from 1
through 1000. Scale must fit all four parent sizes, from 13 through 17.
SlopLang measures each line using the larger ascent and descent of the
surrounding text and its code runs. Linked code uses the same font.
Shortcut groups keep their own label sizes. The painter passes the
rounded weight to Pango, which selects an available monospace face.

Use `window.markdown_strong(weight=530, color=0xe6374cb2)` for strong
text. The weight defaults to 670 and accepts values from 1 through
1000. Both shapers round fractional requests up to preserve the font
selection boundaries above 400 and 500. The
optional packed RGBA color defaults to the surrounding ink. Zero is
transparent. Links and inline code keep their own colors, and code
keeps its own weight. Table headers inherit the weight. Their plain
text keeps its regular header ink.

A saved scene accepts one `markdown_strong` row with integer columns
`weight` and `color`. Use -1 for inherited ink. Event 137 carries a
color presence bit in the modifier word, the binary32 weight in x and
the packed color in y. Without an override y must be zero. The event
has no trailing bytes. A call with no arguments restores the defaults.

Closed inline code containing only a shortcut such as `Ctrl+Shift+P`
or `⌘K ⌘S` renders as keycaps by default. Linked code, prose mixed
with shortcuts and unfinished spans stay ordinary text. Call
`window.markdown_dialect(shortcut_keycaps=False)` to use code styling
instead. The corresponding scene field 28 is `shortcut_keycaps`.
The history pane word stores the disabled bit at position 25.

The frame keeps the authored text and pads. Rich faces 9 and 25 mark
a shortcut, with 32 added for strikethrough. The two face values keep
adjacent groups distinct. After the range array, nodes containing face
15 or 47 carry a little-endian binary32 inset in points. If the node
contains ordinary or linked code (base face 8 or 10), three binary32
values follow any inset. They give the scale, weight and line height
with code. Nodes with ordinary code or shortcuts (base face 8 or 9)
then carry a presence byte. Bits 0 and 1 select the foreground and
background respectively. Each selected color adds one little-endian
packed RGBA word in that order. Bit 2 requests a forced-colors inset
on shortcuts and has no payload. It is valid only when the node has
shortcuts. Nodes with strong spans (base face 7) then carry a
binary32 weight, one color presence byte and, when set, a packed
RGBA word. Shortcut records follow these fields and precede links. Nodes with shortcuts carry
six bytes shared by all groups. They encode the
cap side in points, cap gap, stroke gap and radius in half points,
font size in quarter points and tracking in 1/1024 of a point.
Each shortcut supplies a u32 group advance and u8 stroke count. Each stroke
supplies a u8 cap count, followed by a u8 byte length, u8 width, u32
horizontal position and UTF-8 label per cap. Positions and dimensions
are in half points. SlopLang treats a group as one atom and the painter
reserves its advance on the first pad, conceals the rest and draws the
labels over it. SlopLang uses Rune's neutral cap heights of 21 points
for H1, 18 for H2, 16 for H3 through H6 and 17 for body text.

Use `window.markdown_reveal_lines({"response-1": 1.5, "live-reply-61": 2})`
to reveal the start of each reply's final paragraph. A fractional count
adds a soft bottom edge three quarters of a body line deep. The text
keeps its full layout inside the clip. The paragraph must be the last
rendered leaf, including inside a quote or list. A final code fence or
heading leaves earlier paragraphs alone. Negative counts become zero.
None and nonfinite counts remove the limit. Each call replaces the map.
Pass an empty map to clear it.

Event 136 accepts up to 64 records. Each starts with a little-endian
u32 name length and nonnegative finite binary32 line count, followed
by 1 to 64 UTF-8 bytes for the reply key. Measured row transfer stays
off while a limit is installed. Clip groups use kind 40 for whole
lines and 41 for a fractional reveal. Kind 41 uses the bottom edge
of the shared mask row and rotates it vertically during paint.

Use `window.markdown_dialect(scroll_wide=True, wrap_code=True)` to keep
tables scrollable while wrapping ordinary code at cluster boundaries.
The default for `wrap_code` is false. It also works without wide scrolling.
With wide scrolling, the keyed viewport and its children keep their
paths across toggles. The wrapped viewport ignores horizontal wheel
events. Returning to scrolling restores its previous offset.

```python
window.markdown_code_wrap({
    "response-1": {0: False, (2, "print(42)"): True},
    "live-reply-61": {1: True},
})
```

Each call replaces the complete set of overrides. Pass `{}` to clear it.
Ordinals start at zero per document. Nested code and Mermaid blocks
count. Mermaid fallback uses the ordinary prose wrapping option and
ignores the code override. Diffs follow prose and consume no ordinal.
An optional source matches the entire displayed code string after
indent removal and line ending normalization. A mismatch uses the
dialect default. Overrides are runtime state. Measured row export is
disabled while they are installed.

Event 135 carries a little-endian u32 owner count. Each owner has a
u32 name length and record count, then its UTF-8 name. Records have
three u32 fields for the increasing ordinal, boolean and source size.
Zero size matches any source. A positive size is one plus the number
of UTF-8 bytes that follow. Limits are 64 owners, 64 bytes per name,
8192 records per owner, 65536 bytes per source and 512 KiB per update.

Use `window.markdown_dialect(wrap_anywhere=True)` to break an oversized
token at cluster boundaries in prose, headings, lists, quotes, table
cells, code and diffs. Spaces remain preferred breaks. The default is
false. Scene field 25 (`wrap_anywhere`) and event 114 bit 18 carry the
setting. With `scroll_wide=True`, ordinary code keeps hard lines and
scrolls horizontally inside the card. Diff rows still wrap. Event 119
scrolls the viewport under the pointer for both code and tables.

The SlopLang code layout counts grapheme clusters and advances a tab
to the next multiple of four columns on its logical line. CJK text,
emoji presentation selectors and regional pairs use the shared Rune
cell rules. Scrolling keeps the original UTF-8 bytes and line breaks.
The reference font measurements target Linux at scale one.

Call `window.markdown_dialect(scroll_wide=True)` to keep natural column
widths when a table overflows. The default wraps. Use the horizontal
wheel or Shift with the vertical wheel to move the header and body
together. RTL tables start at the right. The renderer remembers the
last 256 distinct displaced code and table paths in a circular buffer, including
when vertical scrolling replaces the visible rows. Paths use keyed
ancestors and must fit in 512 bytes.

Use `window.markdown_dialect(prose_width=480, prose_center=True)` to
center prose in wider panes. Without centering, paragraphs, lists,
quotes and headings align to the document's start edge. Centering
also limits code, rules and image blocks. Positive widths from 0.001
through 65504 points are stored in thousandths. Omit the width or
pass a nonpositive or nonfinite value to remove the cap. Centering
has no effect without a cap.

A centered table can widen past the prose column evenly on both sides.
Content-width tables hug their columns. Full-width tables keep at least
the prose width when space permits. Nested tables stay inside their
list or quote and account for the marker or quote gutter. When no
fixed text width is supplied, a scrolling table has a full-width block
and a separate child keyed `scroll` for the visible viewport.

If you know the Markdown text width, pass `table_text_width=300` with
`scroll_wide=True`. The value is in points. Columns shrink to fit that
measure, including the one-point outline. A word that cannot fit stays
whole and can scroll into view. The outline stays at the viewport edges.
Without centered prose, `table_full_width=True` fills the pane even if the
measure is smaller. With `table_widest_first=True`, short columns keep
their natural widths while longer ones share the remaining space.
Without a measure, wide tables retain the natural sizing described above.

Scrollable code fades over 12 points by default and tables over 24.
Use `window.markdown_dialect(scroll_wide=True, wide_fade=18, table_fade=0)`
to soften the code edges and keep table edges sharp. Set `wide_fade=0`
to turn off code fading. Negative and nonfinite values also disable it.
A fitting or wrapped block has no scroll fade. Changing the width keeps
the current horizontal position. Scene field 27 (`wide_fade`) uses
thousandths of a point.

Use `window.markdown_dialect(dir_tentative="rtl")` or `"ltr"` to set the
initial reading direction. Pass `None` to restore automatic direction.
The first strong block sets the document edge. A leading numeric table
keeps its tentative column order even when later text moves the table.
Scene field 24 (`dir_tentative`) and bits 16 and 17 of event 114 encode
automatic (0), left to right (1) or right to left (2).

Scene fields 19 through 23 are `scroll_wide`, `table_fade`,
`table_text_width`, `prose_width` and `prose_center`. The first and last
are booleans. The other three use thousandths of a point. A zero width
removes that measure. Event 119 carries signed horizontal motion in the modifier
word and unsigned pointer coordinates in x and y, all in 64ths of a
point. A positive delta moves content right. A zero reply leaves the
event unconsumed. A one precedes the updated frame. The renderer
retains 16 fractional bits for the scroll position. It passes the wheel
to the parent when half a point or less remains in that direction.
Smaller amounts of overflow can still produce visible edge fades.

A scrolling code or table viewport's PUSH command sets bit 14 of argument d when a and b
hold left and right IEEE binary16 ramp widths in points. The reader
also accepts the earlier 16.16 strengths when the bit is clear.
Argument c holds the configured width in 64ths of a point. A code
viewport reports at least one unit for a positive ramp. Its packed
width retains binary16 precision even below that unit. The low 14
bits of d pack the two seven-bit fade origins with the left first.
The artwork task samples both ramps at device pixel centers. It multiplies
their coverage where they overlap. Cairo repeats one A8 row vertically
inside the viewport clip. The outline paints after the mask in fixed mode.

Set `window.markdown_dialect(table_row_hover=0x3366cc80)` to highlight
the body row under the pointer. The optional eighteenth scene field
`table_row_hover` takes a packed RGBA color or -1 for the default, off.
The header and horizontal dividers stay clear. A row lights immediately
and fades out over 100 ms. The last body row follows the outline's
5.5-point inner bottom corners. Moving over a link keeps its hit target.
Layout changes pick the row under the current pointer again and drop
old fades so recycled slots cannot inherit an unrelated highlight.

Table measurement uses Liberation Sans regular and bold advances and
pair adjustments for the 27 Hebrew letters. Plain Arabic cells up to
4,096 bytes use Noto Naskh Arabic regular, medium and bold advances
when the optional Arabic face is available. Plain letters from U+0621
through U+064A and spaces use the Unicode joining masks directly.
Other runs use the editor's joining analysis when supported.
Unsupported runs keep the fallback estimate. The pinned advances match
Rune's font selection on this Linux system. Other systems can differ.

Event 114 takes a mask in the modifier word. From low to high the bits
select literal HTML, hard breaks, disabled prose URLs, linked code URLs
and math suffixes. Bits 5 and 6 encode the missing image mode. Bit 7
selects streaming table widths. Bit 8 disables tabular figures.
Bits 9 and 10 enable widest-first sizing and full width. Bit 11
selects an RGBA color in the x word. Bit 12 removes the first column's
start padding and bit 13 ignores Markdown alignment markers.
Bit 14 enables horizontal scrolling and bit 15 is reserved. Bits 16
and 17 select the tentative direction (0 through 2). Bit 18 permits
emergency breaks. Bit 19 enables code wrapping, also available through
scene field 26 (`wrap_code`). Bit 20 disables shortcut keycaps. Higher
bits and bit 15 must be zero.
The low seven bits must be at most 95.
The x word must be zero when bit 11 is clear. The y word defaults to zero.
With bit 14 set, values 1 through 4192257 encode one plus the table fade
width in 64ths of a point.
An empty payload restores default padding. A 16-byte payload specifies
body x, body y, header x and header y as little-endian binary32 points.
A 20-byte payload appends a little-endian u32 hover color. Shorter
payloads turn off the hover style. A 24-byte payload adds a final u32
holding the text width in thousandths of a point shifted left one bit.
The low bit enables the preceding hover color, which must otherwise
be zero. A 28-byte payload appends another u32 with the prose width in
thousandths shifted left one bit and centering in the low bit.
A 32-byte payload adds the code fade as little-endian binary32 points.
Shorter packets restore the 12-point code default.
A 36-byte payload adds the inline code inset as little-endian binary32
points. Shorter packets restore the 3.5-point inset.
A 44-byte payload appends two little-endian binary32 values for inline
code scale and weight. Shorter packets restore the default font.
The renderer returns a 32-bit status of 0 for invalid flags or coordinates, 1 followed
by a frame for a change, or 2 for no change. In measured history, the low
byte of the pane word holds its index. The next byte holds bits 0 to 6
and the proportional figure setting in its high bit. Bits 16 and 17
of the pane word store widest-first sizing and full width. Bits 18 and 19
store the padding and alignment overrides. Bit 20 stores horizontal scrolling.
The fixed table measure sets bit 9 of the history pane count and adds
one u32 in thousandths after any padding. Bit 10 adds the prose word
after any table measure. Different measures invalidate
cached heights. Custom padding sets bit 8 in the history pane count and inserts the four
normalized padding words before the first pane. The default layout keeps
the original encoding. A custom inline code inset sets bit 16 of the
history pane count and adds one binary32 value after any code frame
dimensions. Bit 17 appends the custom scale and weight after any inset.
Changing the font invalidates cached line heights and shaped code runs.
Bit 18 appends a binary32 strong weight when it differs from 670.
Bit 19 appends a binary32 header weight when it differs from the
strong weight. The cache compares the effective weights, so explicitly
selecting the current inherited weight preserves measured heights.
A weight change invalidates strong runs and cached row heights.
A color change preserves measurements.
Only matching masks, fonts, padding and measures can reuse heights. Hover color is paint-only.

Events 118 and 128 track ready image titles and table rows. Event 128
also tracks editable task boxes. A titled picture opens help after
500 ms over the same visible target. Moving off it or receiving a new
tree clears the help. Missing pictures keep their ordinary fallback.
Both take elapsed microseconds in the modifier word and x and y in
64ths of a point. Use x = 0xffffffff for leave or 0xfffffffe for a clock
tick at the same point. In the four-byte response bit 0 requests a
paint list and bit 1 requests another clock tick. Bit 2 adds a u32
help node index before any paint list. Zero closes the card. The existing
tree, editor selection and link identities remain valid. The GTK host
only sends motion for a frame that requested tracking.

The host measures image titles at Rune's system wrap width of 300
points. The artwork worker centers the help card six points below the
image. If the card would overflow and fits above the image, it flips
above with the same gap. Both axes clamp to a four-point margin.
The worker snaps the origin and size independently to device pixels.

With zero width and height, a 44-byte `P3H1` request contains the tag,
eight little-endian signed i32 values and two binary32 device scales.
The first six integers give the image rectangle relative to the viewport
and the viewport dimensions in 64ths of a point. The last two give the
measured text size in whole points. The reply gives two rectangles as
eight binary32 values, first in logical points and then in device pixels.

A backslash before ASCII punctuation displays the punctuation literally.
Escaping the first backtick of a longer run leaves the remaining backticks
available to open code. Inside code the backslash is part of the text.
Reply keeps the original escapes.

Heading levels one through six retain their level in the live tree. The first two
use 17 and 15 point type with 24 point lines. The rest use 13 point type with
20 point lines. Levels four through six use muted ink. An underline after prose
makes a heading. A thematic break takes half a point of layout height and paints a one-pixel rule at scale one. The Rust
formatting trigger still applies, so a message containing only letters, spaces,
newlines and equals signs stays plain. A document too large for the available
node or text budget also displays as plain text.

The renderer first builds a provisional tree with one text leaf per
reply. This reserves space for the surrounding controls, other panes and
their raw messages. When a reply needs formatting, the renderer rebuilds
the tree using the remaining capacity for Markdown. Only the final tree
goes through layout. The renderer reserves 128 nodes and 64 KiB of text
space for measurement and live updates. Hidden history rows reuse the
same temporary space for links, text and nodes after each measurement.
A reply that falls back to plain text can regain formatting on the next
frame if another pane releases space.

Each quote level adds a two-point rule and twelve points of left padding.
Paragraphs, headings, lists and code blocks inside a quote use the same
scanner as the rest of the document. A continuation can omit its marker.
A greater-than sign in a quoted code block remains part of the code after
the enclosing markers are removed. Both indented and fenced code preserve
interior blank lines.

Tables share column widths across rows. For up to 32 body rows, every
cell contributes to column sizing. Larger tables use the header, the first
24 body rows and the union of each column's eight longest remaining cells
by displayed UTF-8 byte length. Earlier rows win ties. All rows wrap at the
chosen widths. Cells clip overflow at their own boundaries.
The minimum content width uses the longest sampled word, capped at
120 points by default. Set the cap with `window.table_min_column(80)`
or restore the default with `window.table_min_column()`. Apply the cap
before adding cell padding. Short words can still occupy less space.
Both proportional and widest-first shrinking use this limit. Scrolling
tables retain their natural or fixed-width sizing.

A saved `markdown_table_min_column` table takes one integer column,
`millipoints`, and one row. Live event 141 carries binary32 points in x
with zero modifiers, zero y and no payload. Negative and nonfinite
values map to zero. Measured history stores a nondefault cap as a
binary32 word after the weight fields and marks it with bit 21.

The table frame reserves half a point on each edge and uses a six-point
corner radius. A half-point rule precedes each body row. Above 32 body
rows, two binary searches select rows intersecting the conversation viewport
plus two viewport heights on either side. Only those body rows emit paint
commands. The header stays in the display list and scrolls with the table.

P3 reserves a pool of body rows using the window height, with space for
five viewports plus two boundary rows and a minimum of 33 slots. A shorter
table uses only its own row count. For longer tables P3 stores cell text
and link ranges separately, measures full row heights at the chosen widths,
and searches cumulative heights to bind the pool when scrolling. A
1,200-row, two-column table in a 460-point window uses 68 body slots.
The frame can store 65,536 compact body cells. The existing document byte,
link and node limits still apply, including to very wide tables.

P3 selects the sizing sample before shaping text, so excluded rows skip
intrinsic width measurement. A
single-line cell whose measured text fits reuses that width during layout.
For detached history, P3 uses Rune's row height estimate when every cell
fits or has a single unbreakable alphanumeric word. Wrapped text, alternate
line heights and ambiguous breaks retain the full measurement path.

A trailing pipe-prefixed header can appear before the delimiter is complete.
By default both saved and live replies use Rune's document mode, so a
partial final row can participate in sizing. With `stream_tables` enabled,
live previews size columns from the header and all finished rows. The
last row stays visible while it arrives. Its text starts affecting widths
as soon as a line feed follows the row's start. A lone carriage return
does not settle it. Width changes take effect in the next frame without
animation.
The first strong character in the header, then the body in source order,
sets the table direction. Numeric tables inherit the previous strong block
or the document direction. Inline code, math, addresses and file paths
are excluded from that choice. A right-to-left table puts its first column
on the right. Start and end alignment follow the table even for cells
whose own text reads the other way. The renderer preserves source byte
offsets for links and computes alignment again when it binds new rows.

Markdown prose, headings and cells keep code, math, addresses and
technical words such as file paths in left-to-right isolates. The layout
uses invisible marks around each unit. Reply and the logical node text
retain the original bytes.

Use `window.table_font(size=13.25, weight=500, line_height=19.75)`
to set the table text size, body weight and absolute line height.
The defaults are 14 points, 400 and 22.4 points. Size accepts 1 to 256
points, weight 1 to 1000 and line height 1 to 1024 points. The table
uses the installed face set. A smaller line height mounts more rows
to keep the viewport filled. The table sizes inline code relative
to the cell font, with the shaper's 1 to 1024 point size limits.

Use `window.table_font(13, 440, 16, tracking=-0.04)` to tighten
table lettering by 0.04 points. Tracking accepts finite values from
-16 to 16 points and defaults to zero. It affects column widths,
wrapping and link hit areas. Keycaps, code padding and surrounding
prose keep their own spacing.

A saved `markdown_table_font` table has one row. The `size`,
`line_height` and optional `tracking` columns use integer thousandths
of a point. The `weight` column uses whole units. Event 142 uses zero
modifiers and coordinates and three little-endian binary32 values
in size, weight, line height order. Nonzero tracking adds a fourth
binary32 value. Measured history stores the first three after the
optional minimum column width when bit 22 is set. Bit 23 adds tracking
after them. In rich text frames a leading -1 and the unsigned binary32
bits of tracking precede the span count when tracking is nonzero.
Omitting tracking resets it to zero.

Table headers inherit the strong weight (670 by default). Call
`window.table_header_weight(500)` to set an independent weight for
ordinary header text, or `window.table_header_weight()` to resume
inheritance. Explicit strong spans, inline code and body cells retain
their own weights. A saved scene can supply a `markdown_table_header`
table with one integer column named `weight` and one row from 1 to
1000. Live event 138 carries the binary32 weight in x, or zero to
reset. The modifier and y words are zero and there is no payload.

Use `window.table_colors(rules=0x2266afff, header_rule=0xed9e35bb,
header_fill=0x67991177, header_text=0xffffffff)` to replace the table
colors. Omitted fields and `None` restore inheritance. The half-point
line above the first body row uses `header_rule`, falling back to
`rules`. Later lines use `rules`. A header alone has no divider.
Transparent fills and rules suppress paint and keep the same spacing.
Links retain their own color. These settings leave column rules,
row measurements and scroll position unchanged.

A saved `markdown_table_colors` table has one row with the four
columns above in packed RGBA format. Use -1 for inheritance.
Live event 139 sets modifier bits 0 through 3 in the same order.
Both coordinates are zero. The payload holds four little-endian
32-bit words, with zero for absent fields. A present zero means
transparent black.

### Streaming motion

Pass `streaming_motion=False` to `window.markdown_dialect` to show
incoming reply blocks and completed table widths immediately. A partial
last row still waits for completion when `stream_tables=True`. Pointer
hover, manual scroll, and transitions on saved message edits remain
independent. Turning streaming motion off during a resize lands the
columns at their measured widths.

The default is enabled. Saved scenes can append `streaming_motion` as
field 32 after both inline font settings. Event 114 uses bit 21 to
disable motion. Changing this preference preserves history measurements.

### Table growth

Set `table_growth=True` alongside `stream_tables=True`, `scroll_wide=True`
and a fixed `table_text_width` to reveal appended rows through a moving
bottom clip. This models a table inside Rune's default growth stack.
The measured table keeps its final height. The clip limits painting and
pointer hits while the new area opens. Turning off `streaming_motion`
immediately shows the whole table. Ordinary streams default to no growth
clip. Event 114 uses bit 22 and saved dialects use optional field 33,
`table_growth`, after `streaming_motion`.

Set `windowed_cards=True` before applying the card preset to match Rune's
windowed divider placement. Above 32 body rows each row after the first
owns a one point top rule. Smaller cards and ordinary cards put the rule
below each row except the last. The choice follows the logical row when
a desktop node is reused. Event 114 uses bit 23 and saved dialects use
optional field 34, `windowed_cards`, after `table_growth`. This option
does not change row pooling or estimate the heights of unseen rows.

Set `windowed_rows=True` with streaming tables, motion, wide scrolling
and a fixed text width to use fractional height estimates for plain live
tables above 32 body rows. An unseen single line uses the configured
leading before rounding. A measured line uses the snapped text height.
At the default size and padding this gives 34.9 and 34.90625 points per
body row including its divider. Wrapped rows keep their measured heights.
New rows beyond the viewport enter the measured range in batches of up
to half a viewport per frame, with at least one row per batch. Event 114
uses bit 24. Saved dialects use field 35 after `windowed_cards`.

A pane following the latest reply scrolls with the revealed height.
Scrolling up keeps the current reading position while rows arrive.
Scrolling back to the visible end restores following. Each pane keeps
its own offset. A growing table reserves only its presented height for
the surrounding conversation, including when older messages are virtual.
When a card gains a row, the former last row gains its divider on the
same spring as the columns.

Paint command 24 opens the growth clip on the table viewport. Its first
two arguments carry the presented height in 64ths of a point and the
binary16 bottom fade width in points. Command 25 closes the group after
the outline and scrollbar. All unused arguments are zero.

### Streaming table widths

With `stream_tables=True`, `scroll_wide=True` and a fixed
`table_text_width`, a live reply holds its column measurements until
a row is complete. New rows appear at their measured widths. The
viewport and existing visible cells move toward the new widths, each
keeping its own velocity when another row arrives. Cells outside the
old viewport take their new widths immediately. This works with the
scrollbar disabled too.

The optional thumb follows the changing extent on its own spring.
A hand scroll or viewport resize interrupts that glide. The visible
thumb and its hit area travel together. Motion status bit 3 with bit 0
returns the updated tree and paint commands so hit testing follows
the cells. A paint tick requests another frame until motion settles.

A right-to-left table stays anchored to the moving right edge of the
viewport. Drag distance starts at the right end of the track, so an
incoming row can widen the table without reversing or resetting the
drag. A pointer over the expanding block can reveal its scrollbar.
Only the visible thumb strip accepts a press.

### Horizontal table scrollbar

Call `window.table_scroll_bar(0x123456cc, 0xabcdefee)` for regular and
hovered RGBA colors. Call it without arguments to disable the bar.
Saved scenes accept a single `markdown_table_scroll_bar` row with
`thumb thumb_hover` columns. Enable horizontal scrolling and set a
fixed table text width. Only overflowing tables with room for the
thumb show a bar. The overlay leaves the measured rows unchanged.

Hover the table to reveal the thumb. A press needs more than 140 ms
of hover unless the table just scrolled. Dragging works outside the
table until release or cancellation. The wheel keeps the bar visible
for 800 ms, then it fades over 200 ms when the pointer is away.

Event 147 takes the enable flag and both colors. Event 148 takes
press, move, release or cancel (1 through 4) and signed coordinates
in 64ths of a point. Both events have empty payloads. Paint command
23 carries the rounded thumb rectangle in 128ths, RGB and alpha.
A hidden thumb keeps its command so the host can detect hover.

### Table style presets

Use `window.table_card()` for Rune's neutral dark table card or
`window.table_card(dark=False)` for the light kit. Both use a filled
frame, raised body and a faint header. They set 16-point table margins,
full width, tabular figures, 12-point horizontal padding and 10-point
vertical padding (8 in the header). The 13-point font uses 16-point
line height, -0.04 tracking and weight 440 (500 in the header).

A custom kit supplies `layer`, `border`, `base`, `faint`, `size` and
`line_height` as keywords. The four colors use packed RGBA. Supply
`shadows` in resolved paint order using the body format below. The
neutral kit puts its contact ring before the drop shadow.

To match a data table, pass `size`, `weight`, `line_height`, optional
`tracking`, `cell_pad`, `row_height`, `rule` and `header_text` as
keywords to `window.table_like`. Cell padding and row height accept
0 to 1024 points. Both row types receive half the space left after
subtracting line height from row height, with a minimum of zero.
This removes the frame, body and separate header padding. An existing
outline takes the rule color. A missing outline stays absent. Header
weight, width policy, figure style and margins keep their values.

Saved scenes apply `markdown_table_card` then `markdown_table_like`
after individual settings. The card takes one row with `dark` (0 or 1)
or the six custom kit columns. Optional `markdown_table_card_shadows`
uses the body shadow format with a custom kit. The data table takes one
row with all eight keywords above. Scene lengths and tracking are in
thousandths of a point and weight uses whole units.

Event 145 uses modifier 0 for light or 1 for dark with zero coordinates
and no payload. Modifier 2 uses x for the layer count and carries four
little-endian color words, binary32 size and line height, then the
shadow records. Event 146 uses zero modifiers and coordinates, six
binary32 values in the order above and two color words. Unused
coordinates are zero. History stores the resulting settings.

Use `window.table_frame(0x112233ff, 0x55667780, pad=2)` for a rounded
fill and a half-point inset ring. Both colors are packed RGBA. The
desktop accepts padding from 0 to 1024 points. Rune reserves at least
half a point on every side, even with transparent colors. A fixed text
width keeps the frame in place as the rows scroll horizontally. Without
a fixed width, the frame moves with the rows. Calling `table_outline`
clears the frame.

A saved scene can specify either `markdown_table_frame` or
`markdown_table_outline`. The frame takes a single row with `fill`,
`ring` and `pad`. The padding uses thousandths of a point. Event 143 uses
zero modifiers and coordinates. Its little-endian payload contains two
unsigned 32-bit colors followed by binary32 padding in points. History
bit 24 adds the effective binary32 inset after any table font fields.
Changing only the colors preserves the cached measurements.

Use `window.table_body(0x202020ff, radius=4, shadows=[(0, 1, 2, 0,
0x00000040, False)])` to place body rows on a raised card. Omit the
arguments to clear the card. The header has no fill or separator.
Each body row except the last reserves one pixel for its bottom rule.
A header-only table has no card. With a fixed text width, the rows
scroll over a stationary card and the edge fade applies to the contents.

Each shadow supplies horizontal offset, vertical offset, blur, spread,
packed RGBA and an inset flag. The desktop accepts up to eight layers.
Lengths use points. Offsets and spread range from -128 to 128, blur from
0 to 128, and the body radius from 0 to 1024. Outer shadows paint in
order behind the body. Inset shadows paint in order over the fill.
A translucent fill clears the interior of its outer shadows. A fully
transparent fill lets the shadows show through.

For a saved scene, `markdown_table_body` has one row with `fill` and
`radius`. Optional `markdown_table_shadows` rows have `x y blur spread
color inset`. Use thousandths of a point, packed RGBA and 0 or 1 for
the inset flag. Event 144 uses modifier 1 to enable the body, x for
the layer count and zero for y. Its little-endian payload starts with
a 32-bit fill and a binary32 radius, then four binary32 lengths and
two 32-bit words per shadow. To reset, send zero modifiers, coordinates
and eight zero bytes. Measured history bit 25 records body presence.
Changes to color, radius and shadows preserve cached row measurements.

Call `window.table_outline(None)` to remove the rounded outline.
The rows start at the top and side edges, the clip is square, and a
half-point rule follows the final row. A header-only table uses the
header rule for this line. Pass packed RGBA to set a rounded outline.
Even fully transparent RGBA keeps the border inset and rounded clip.
Call `window.table_outline()` to restore the theme.

For saved scenes, `markdown_table_outline` takes one row and one
integer column named `color`. Use -1 to remove the outline, or omit
the table for the theme. Event 140 uses modifier 0 for the theme,
1 for removal and 2 for RGBA in x. Unused coordinates are zero and
the payload is empty. Measured history marks an absent outline with
bit 20. Changing the color alone preserves the cached measurements.

All cells
add Rune's 0.01 point wrapping allowance before rounding their
intrinsic widths. The default table style
uses the bundled Inter faces and their OpenType `tnum` substitutions
for both measurement and drawing. At 14 points the digits in a regular
cell each advance 9.078125 points. The corresponding header advance is
9.0576171875 points. Inline code keeps its monospace face. On older
Pango versions without private font loading the host uses its default
font map, so the painted advances can differ. Other optional table
styles remain open.

Use `window.markdown_margins(paragraph=(0, 6), list=(0, 6), h3=(20, 8))`
to set top and bottom spacing in points. Each call replaces the full
margin style. Supplying any pair enables Rune's fractional paragraph
leading even at the neutral values. Pass no arguments to restore P3's
original line metrics and default margins. Values range
from 0 to 1024 points and round to 1/64 point. The optional scene table
`markdown_margins` has columns `kind top bottom` with one row per override.
Use the numeric kinds below and give both dimensions in 64ths of a point.

| Kind | Option | Default top | Default bottom |
| --- | --- | ---: | ---: |
| 1 | paragraph | 0 | 12 |
| 2 | h1 | 28 | 12 |
| 3 | h2 | 24 | 10 |
| 4 | h3 | 20 | 8 |
| 5 | h4 | 20 | 8 |
| 6 | image | 24 | 24 |
| 7 | code | 12 | 24 |
| 8 | table | 12 | 16 |
| 9 | list | 8 | 12 |
| 10 | quote | 16 | 16 |
| 11 | rule | 32 | 32 |

Levels 4 through 6 inherit h3 unless h4 is supplied. Adjacent blocks
use their larger facing margin. After a heading, only another heading,
an image or a horizontal rule can increase that gap. The first and last
edges pass through lists and quotes. The document suppresses the two
outer edges. An item's first paragraph has no margins. Later paragraphs
inside that item keep 8 points above and 12 below. Nested lists keep
4 points on each side.

Code blocks default to 12 points of padding on each side and a 6-point
corner radius. Use `window.code_frame(x=8, y=4, radius=2)` to change
horizontal padding, vertical padding and rounding in saved and streamed
replies. Each value accepts 0 to 1024 points in steps of 1/64 point.
Omitted values return to their defaults. Changing only the radius keeps
the cached text layout.

Use `window.code_colors(fill=0x141820ff, border=0x70809080)` for code and
diff cards. Each color is packed RGBA. Zero is transparent. Omit either
color to follow the active palette for that part. A saved scene can set
one `markdown_code_colors` row with columns `fill` and `border`, using
-1 for palette colors. Color changes preserve measured rows.

Use `window.code_inks(text=0xddeeffff, plain=0xccccccff,`
`shell=(0x152030ff, 0x556677ff, 0x99ccffff))` to change the base text
color of code blocks. Syntax spans keep their own colors. Untagged code
and the tags `text`, `txt`, `plain` and `plaintext` use the plain color
when set. Unknown tags use the general color. The shell tuple sets fill,
border and text together for `bash`, `sh`, `shell`, `zsh`, `fish`, `console`
and `terminal`. These tags ignore ASCII case. The tuple suppresses syntax
colors until removed. Diff rows keep their own colors.

A saved scene accepts one `markdown_code_inks` row with columns `text`,
`plain`, `shell_fill`, `shell_border` and `shell_text`. Use packed RGBA
or -1 to inherit. Set all three shell values together or leave all three
at -1. Append both `inline_text` and `inline_bg` columns for inline
code and shortcut keycaps. Each accepts -1 independently.

Use `window.code_inks(inline_text=0x22d769ff, inline_bg=0x2547de58)`
to change those colors live. Explicit Markdown links keep their link
style. URLs detected inside code keep the inline colors until hover or
keyboard focus adds an accent and underline. Zero is fully
transparent. Omitted colors inherit the palette. Each call replaces
the whole set, so include any block overrides you want to keep.
Calling `window.code_inks()` clears all overrides.

Use `window.code_inks(forced_colors=True)` when the system forces
theme colors. A saved scene can append an eighth column named
`forced_colors` with 0 (default) or 1. Each shortcut keycap gets a
half-point inset border in the palette's text color, even with a
transparent fill or a custom label color. The border leaves layout
and link hit areas unchanged. Increasing palette contrast alone
leaves the border off.

To keep the same text color readable across the background, rail and
surface, add the following optional table to the scene.

```
table palette_contrast {
  increased
  0
}
```

The desktop resolves the palette's text and muted colors against all
three backgrounds. Use 0 for a 4.5 to 1 target or 1 for 7 to 1. If the
target is impossible, Rune's algorithm maximizes the lowest contrast.
Omit the table to use the palette unchanged. The desktop caches the two
resolved colors across frames while the inputs stay the same.

Use `window.diff_style(added=0x18a05040, removed=0xe0303040, increased=True)`
to tint added and removed lines. The other optional RGBA values are
`text` for context, `hunk` for headers, `added_text` and `removed_text`.
Omitted colors use the palette. Call `window.diff_style()` to reset.

SlopLang treats the card RGB as opaque, blends row colors in linear
light and adjusts the text in OKLab. The default contrast target is
4.5 to 1. Increased contrast targets 7 to 1. When neither black nor
white reaches the target, the more legible of the two wins. A saved
scene can set one `markdown_diff` row with columns `text hunk added_text
removed_text added removed increased`. Use -1 to inherit a color and
0 or 1 for the contrast setting.

Each block quote reserves three nodes. Its row owns an anonymous
rule and an anonymous padded column. The first block inside the quote
has path `#1/b0` relative to the row, including in nested list items.
Block quotes use a two-point rule and twelve points of padding on the
leading side. Set `window.quote_style(width=1.25, pad=8, rule=0x31415980,
text=0xf0e0d0ff)` to change saved and streamed replies. Dimensions are
points from 0 to 1024 rounded to 1/64. Zero width hides the rule. Colors
are packed RGBA. Omit either color to inherit the palette. Paragraphs
inside quotes inherit the text color, while headings keep their own.
Call `window.quote_style()` to restore defaults.

The optional one-row `markdown_quote` table takes `width pad rule text`
with dimensions in 64ths and -1 for inherited colors. History measurements
depend on the combined inset. Moving space between the rule and padding
or changing only colors keeps the saved heights reusable.

Ordered and bullet lists share the same item scanner. Numbers advance from
the first source number. Each level defaults to a 32 point marker column.
An ordered group sizes that column from its last ordinal with tabular digits.
Nested rows belong to the parent item's body and contribute to its height.
By default a task replaces the marker with a 16 point square keyed `control`,
eight points from the text. The control centers a 10 point `mark` for open
and completed tasks or a six point `active` dot for work in progress.
The gutter follows the item's reading direction. Only the original
Markdown is quoted.

Use `window.task_style(size=13, radius=2, left=12, top=4, active="ring",
nested=(16, 28), gap=8)` to style saved and streamed replies together.
Call `window.task_style()` to restore defaults. Each call replaces the
whole list style. Dimensions are points rounded to 1/64, from zero to
1024. Explicit top and left offsets must round below 1024. Omit top
to center the box on the first line. Omit left to keep an eight point
gap before the text. Otherwise the gap comes from the top-level
`indent`, left and size. The two `nested` widths apply to bullets and
numbers. A narrow column first reduces the leading space and then
widens to preserve the checkbox gap.

Pass `markers_outside=True` to draw discs on the first line and align
tabular numbers toward the item text with one measured space between
them. The default centers bullet glyphs and numbers. Both modes widen
the column for the last ordinal and mirror the gutter for right-to-left
items. The desktop resolves discs at device scale one.

In-progress marks support `dot`, `dash` and `ring`. Optional `colors`
takes seven packed 0xRRGGBBAA values in order, checked fill, check
mark, open fill, open border, active mark, active fill and active border.
Omit the tuple for the P3 palette. Radius, colors and active mark
do not affect cached row heights.

With an active task handler, hovering a checkbox immediately tints its
fill. Leaving the box fades the tint over 100 ms. The label still toggles
the task without triggering the tint. Read-only tasks keep their base
colors. For direct replay use `window.table_motion(point, tasks=True)`
and keep the flag set on clock ticks. Omitting it clears any task tint.

The same settings can be supplied before the first frame in a
`markdown_tasks` table with one row. Use `size left top indent bullets
numbers gap radius active` in 64ths of a point, with -1 for automatic
offsets and 0, 1 or 2 for the active mark. Optionally append
`fill_on mark fill_off border_off active_ink active_fill active_border`.
Append an optional `outside` column (0 or 1) after the basic fields or
the complete palette. History transfers include marker placement and
the seven layout fields when customized.

Conversation tasks are read-only by default. Pass `on_task` to
`window.run` to receive `(reply_key, block_key, marker_offset, checked)`.
Set `tasks_read_only=True` to suppress activation with a handler installed.
The reply key identifies a saved response or live thread. The block key
identifies the outer Markdown block. The offset counts UTF-8 bytes to
the opening bracket in that reply's original source, including quote
prefixes. Open and active items request a check. Done items request
an uncheck. The owner decides whether to update the source.

Click and release on the same row, or use Tab and Shift+Tab to move
among visible tasks and Space to activate. Enter leaves the state
unchanged. Escape clears task focus. A new desktop frame cancels
pending presses so a recycled row cannot toggle a different task.
Native clients use `Window.task_event` for these actions. Event 120
returns the decision, top-level node, source offset and focus node.
Tab and Shift+Tab show a one-pixel ring around the focused checkbox.
Clicking hides the ring even when the same row retains focus for Space.
Bit 2 of the decision signals a fresh paint stream when the visible
ring moves, appears or disappears.

A resize, style change or reply update retains focus by the row's path
inside its reply. If the row loses its checkbox, focus moves to the
next surviving task in the nearest list, then the previous task, then
the enclosing task. An ordinary item at an existing path can become a
task during that update. Space uses the new source offset and state.
Focus clears when the reply disappears or no eligible path remains.
An in-flight press is canceled on a new frame. A retained task row
(kind 18, role 0) appends a single 1 to its drawing attributes so the
host can route keys without relying on the previous node number.

A reply edit that inserts a visible task row fades in the row and its
children together. Turning an existing item into a task fades in the
checkbox alone. An existing task keeps its elapsed time when later text
arrives at the same keyed path. The initial desktop frame shows the
mounted tasks immediately. A layout rebuild outside reply updates
can settle these transitions early.

P3D4 verb 14 opens an insertion group when the second coordinate is 1.
The first coordinate carries 16-bit opacity, including zero. Both
coordinates are zero on close. A group can cover a reply paragraph or
heading, a list (kind 17), a row (18), a checkbox gutter (20 to 22)
or a quote (23). The same group can enclose a code card, a table
or a thematic break. Nested rows share their entering parent's opacity
so their contents fade only once.

New reply blocks use the same spring as checkboxes. Rewriting the text
at an existing position keeps its age. The first paragraph also keeps
its age when a plain reply becomes a Markdown document. A single list
row owns its timer so later siblings can appear independently. Initial
history loads display immediately. A layout reset outside reply edits
can settle an in-flight insertion early.

When a mounted task changes between open, checked and in progress,
SlopLang animates the fill and outline in premultiplied OKLab. A second
change samples the current position and velocity of each color channel.
Edits to the label preserve the animation. Open and checked tasks share
a check whose opacity changes with the control spring. Moving between
either state and an active task also changes which mark is mounted.
The incoming mark paints first, followed by the departing mark until
it fades. Reversals carry position and velocity for both marks. The
default colors still come from the P3 palette.

When the pointer hovers over a changing checkbox, the desktop composites
the hover surface over the animated fill in sRGB before rounding to
bytes. A reply edit at the same task path preserves the remaining hover
fade, including when the task changes state again during that fade.
After the spring settles the desktop uses the original palette bytes.

While any such change is active, P3D4 verb 15 on the root with zero
payload requests motion ticks even if the pointer is stationary.
The renderer skips this record. Paint uses the usual verb 11 commands
and the desktop releases the color clock after 500 ms. A layout rebuild
outside a reply update can finish the change early.

When a reply edit removes a visible checkbox, the desktop keeps its old
drawing under the closest surviving ancestor while the control fades.
The departing drawing has no hit target or keyboard action. A checkbox
restored on the same list row replaces the departing drawing. Overlapping
edits advance independent clocks. Checkboxes use up to five commands
each and share a limit of 1,024 departing groups with other blocks. A new layout outside the reply update
path can end the effect early.

P3D4 verb 13 opens a group with its 16-bit opacity in the first coordinate.
The same verb with zero closes it. Inside are one to five box or task
commands attached to the same node. Start the frame clock when
`window.entering_tasks` or `window.exiting_tasks` is true, even when
the pointer is stationary. Advance it with
`window.table_motion(..., elapsed_us)` until the pending flag clears.

P3D4 verb 16 draws a departing reply block at its old coordinates.
It carries a 16-bit opacity, a positive identity, the first and last
node ordinals from the prior frame, and two zeros. SlopLang marks the
drawing commands to retain, including matched clips, table cell fills,
code backgrounds and quote rules. A plain code card clips its contents
to its rounded border. A diff card paints a rounded border without
clipping its lines. Old links have no
pointer or keyboard targets. The renderer limits retained spans to
4,096 nodes in total and discards them when their clocks finish.
A return to the same block position during removal takes over the
current opacity and velocity. The first paragraph keeps its position
when a formatted reply becomes a plain text leaf.

The plain text trigger also preserves a message containing only an ordered list or plus
bullets when it has no formatting punctuation recognized by P3.

The first row starts at the top of its list. Neighboring rows use the
largest of four points, the previous item's bottom margin and the next
item's top margin. A single paragraph adds no margin. A heading inside a
quote can increase the space above the whole row, including the marker.

A list item can contain several paragraphs, ATX and setext headings,
dividers and fences. Indented code can start after a blank line or five
columns after the marker.
Tabs in list padding and code indentation advance to four-column stops
measured from the original line, including any quote markers. When the
indent ends inside a tab, P3 shows its remaining columns as spaces.
Tabs beyond the indent stay literal.
Only the first block gets a marker.
After a nested list, a new parent paragraph returns to its original text
column. A fence keeps links and list markers literal. If the display
would run out of nodes, the whole message falls back to its source.
A table can open on the marker line or at a new paragraph inside an
item. Delimiters and body rows must reach the item's text column.
Short rows reserve their empty cells before layout. A table that would
exhaust the node budget leaves the original message visible. A quote
inside a list item can contain headings, paragraphs, code, tables and
another list. The quote bar starts at the item's text column. Adjacent
depth changes keep their shared bars. Quoting a selection preserves
the original list markers and quote prefixes. Lists and quotes can
alternate repeatedly. Reference lookup, node reservation and drawing
visit nested blocks in the same order. If a message exceeds the node
budget, P3 shows its original Markdown.

Headings, lists, quotes and table rows accept LF, CRLF and lone CR.
A streaming update can split CRLF between chunks. Rescanning consumes
the pair as one line ending. A lone CR inside a fenced code line remains
literal, as in Rune's pinned parser.

In Markdown paragraphs, two trailing spaces or an unpaired backslash
force a new line. A soft break becomes a space. CRLF counts as one break
outside code spans. Inside code spans, literal normalization applies.
Rune's wrapping rules for CJK text and punctuation add zero-width spaces
to the display padding around inline code. Face 15 gives those markers
zero advance. Quoting a reply copies the original Markdown, including
line endings and indentation. Run `python3 -B reply_test.py --markdown`
after building the desktop to check saved replies and streaming previews.

Saved and streaming replies pair asterisks, underscores and tildes within a
paragraph. Single and double tildes strike text when the widths match.
An active task box can consume a closing tilde without striking the item.
An incomplete pair remains visible until the closing marker arrives. Inline
code keeps its own weight and inherits italics and strikethrough. Pango paints italic runs
while the layout task measures them with the corresponding upright face.

When a reply takes the Markdown path, inline equations preserve their TeX,
including dollar or parenthesis delimiters. Links and images written inside
an equation stay literal. A link around the whole equation still works.
Standalone display equations use the code block layout with delimiters
removed. An unfinished display block remains eligible for ordinary Markdown
until its closer arrives. P3 does not typeset TeX or change which messages
qualify for Markdown. Quoting restores the original source.

The live task sends emphasis, inline code and code padding as ordered UTF-8 byte
ranges. A styled text node appends the range count to its drawing attributes.
After the text come that many nine-byte records, each containing little-endian
u32 start and exclusive end offsets and a one-byte face. The base faces are
1 for prose, 7 for bold, 8 for code, 9 for shortcut groups, 10 for code
in link labels and 15 for padding. Italic adds 16 to prose, bold and
both code faces. Shortcut groups use that bit to separate adjacent groups. Strikethrough adds 32 to any face, including italic faces
and code padding. Plain prose needs no record.
Nodes without styles, links or isolates keep their original format. The host rejects truncated,
overlapping and out-of-bounds records and ranges that split a character.

Written links display the label with its own emphasis and code. Code
inside the label uses monospace text with the link's color and underline.
It has no pill background, padding, extra break opportunities or keycaps.
The label includes an inner LRI and PDI around the code. The marked
projection adds the outer isolate for display. URLs detected inside
ordinary code keep the code background and padding. Angle
URIs and email addresses display their contents. The prose scanner
recognizes HTTP, HTTPS and lowercase `www.` outside code and existing links.
The same formatting trigger applies to every message, so a plain URL
without a Markdown trigger stays plain. A split destination stays visible
until its closing parenthesis arrives. Reply retains the original Markdown.

Saved replies and live previews resolve `[label][key]`, `[key][]` and
`[key]` against definitions anywhere in the same message. A definition
can follow its use. The first matching definition wins after case folding
and whitespace normalization. A preview updates earlier labels as the
definition arrives. Reply preserves the definition lines and the label syntax.
Each document can spend up to 256 KiB of the remaining frame space on
reference records, including 20 bytes per record plus the destination.
References that do not fit remain visible as Markdown.

A text node with links appends a byte count after the style count,
including a zero style count when needed. After the style records come
ordered link records. Each has three little-endian u32 values for start,
exclusive end and destination byte length, a signed 64-bit thread ID
(zero for ordinary links), then the UTF-8 destination. The host checks
record lengths, UTF-8 boundaries and ordering. Hit testing uses the
painted layout and clip, and ignores a superseded frame.

When a text node needs isolates, a third optional count after the style
count and link byte count gives the marked UTF-8 length. Either preceding
count can be zero. After the logical text and its style and link records
come the marked bytes, then one pair of little-endian u32 offsets per
style and per link, in that order. Each pair addresses the marked text.
The SlopLang renderer adds U+2066 and U+2069 around each unit, including
its padding. A span inside a unit excludes its boundary marks. A span
crossing more than one unit can include marks. Pango uses the marked
version for drawing and pointer geometry.

The pointer becomes a hand over a link. Resting underlines use 40%
accent mixed against the page background. Hover uses the full accent.
Pass `on_link_hover` to `window.run` to receive a destination and a
window rectangle as `(left, top, width, height)` in points. An exit
sends `(None, None)`. Switching links inside a text node reports only
the new link. Moving to a different block reports the exit first.
Entering a wrapped link reports the hit line, and moving within the
same link does not repeat the callback. Redraws check a stationary
pointer against the replacement layout. The desktop uses its bundled
Inter face where the local Pango font map supports loading font files.

A primary click copies ordinary destinations to the clipboard. Canonical
`p3code://thread/WORKSPACE/ID` links require a writable workspace. A worker
checks the workspace ID before focusing an existing pane or switching
through the same parked-editor transaction as Search. Foreign workspaces
are refused. No external browser launches. Tab and Shift+Tab visit visible
links in source order, interleaved with editable task boxes. Enter and
Space activate the focused link through the same handler as a click.
Escape clears focus. Read-only task labels still expose links.
Accessibility, per-occurrence image styling and exact Rune underline opacity remain open.

After all nodes, `src/paint.kn` writes a `P3D4` display list. It reads the
eight RGB colors by column name from the live scene. The host can redraw
without opening the scene again. Rebuild the task with the paint host.

The header contains the four magic bytes, a little-endian u32 command
count and 27 u32 colors. The first ten are in background, rail, surface,
text, muted,
line, accent, error, diff addition and diff removal order. The two diff
colors use Rune's neutral dark or light tints, selected at a background
luminance of 0.35. The remaining 17 are the desktop's fixed dark or light
syntax colors. Only code nodes of kind 36 accept style IDs 64 through 80.
They index these colors in order. The host uses foreground attributes
without changing line height. A final u32 gives the default inline code size in
1/1024 pixel units. Each command names a node (u16), operation
(u8), palette slot (u8) and six signed i32 arguments. All multibyte
fields are little-endian. Bit 7 of the operation byte marks commands
available for reply removal. The decoder strips that bit before dispatch
and checks that both ends of a clip agree. The renderer keeps the original
command order and draws a clip inside the enclosing opacity group.
The decoder limits the list to seven
commands per node on average and
requires balanced clips before passing the list to Cairo.

| Operation | Arguments |
| --- | --- |
| 1, 2 | Push a clip with corner radius in argument five (64ths of a point for code cards, zero for a rectangle), argument six enables table motion, or pop the matching node |
| 3 | Box x, y, width and height in 128ths of a point, radius in points (64ths for code cards), outline flag |
| 4 | Three stroke vertices in 128ths of a point |
| 5 | Brand asset number |
| 6 | Alignment, editor, flags, size in 1/1024 pixels, Pango weight, line height |
| 7, 8 | Control mask or provider artwork from the node |
| 9 | Rectangle x, y, width and height in 128ths of a point, 24-bit RGB, 8-bit alpha. Palette slot must be zero |
| 10 | Body row bounds as in operation 9, RGB, and alpha in the low byte with the bottom radius in 128ths above it. Palette slot must be zero |
| 11 | Rounded shapes for tasks, quote rules and code cards. Bounds as in operation 9, RGB, then alpha in bits 0 to 7, shape in bits 8 and 9 and radius in 128ths above them. Code cards use shape 0 for fill and 1 for outline |
| 12 | Text arguments as in operation 6, with packed RGBA replacing the editor for quoted prose, code block text or diff lines |
| 17 | Draw the registered picture in the node bounds with a four-point corner radius |

Text alignment uses 0 for left, 1 for center and 2 for right. Editor
value -1 requests active geometry, 0 draws ordinary text and 1 through
4 identify passive prompts with Arabic text of at most 4,096 Unicode
scalars for mixed-script geometry.

Layout and paint share the sizes and weights in `src/typography.kn`.
The renderer scales badge and code sizes in binary32 before converting
to Pango units. Text flags select monospace (1), word wrapping (2),
unlimited width inside a clipped badge (4), IME underlining (8),
right-to-left Markdown text (16) and tabular figures (32). Only table
cells accept the figure flag. Table cells, marked runs and right-to-left
Markdown use physical alignment and a fixed Pango base direction.
Wrapping and unlimited width are mutually exclusive. Plain paragraphs
use the default line spacing. Fields, headings and paragraphs with
styled spans or links request an explicit line height in whole points.
Table cells request absolute line heights in negative 1/1024 point units
for Pango. The default is -22938. SlopLang rounds the
combined line height once per cell to the nearest 1/64 point for layout,
including offscreen rows and restored history. Pango still
rasterizes text. Python still handles native surface replay and input.
`frame_test.py` checks malformed records, palette column order, redraw
after deleting a temporary scene, and the focused prompt and border
after a pointer click.

Run `kern/desktop/check` to replay tables, lists, headings, live transitions, quote
source, large document fallback, inline code, fenced code, links and nested
emphasis. Native OS heading announcements remain open.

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
Detached pages use the existing keyboard handling. External candidate
services still need integration checks.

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

After accepted updates, clear the active prompt's manual scroll override
and queue a redraw. After drawing, `painter.ime_cursor` gives the caret
rectangle in logical window coordinates or `None` when unavailable.
Use the rectangle to position the candidate window. Native geometry
supplies the visible rows and the caret. The existing Pango fallback
also draws the mark and exposes a caret. Never recover draft contents
from the prompt node or frame header. While marked these show the
projection and its collapsed display cursor. Queries 28, 30 and 33
continue to read only the committed model and directed selection.

Packets use the existing five little-endian u32 words and UTF-8 payload.
For 55 through 58, 94 and 99, read one u32 reply. Zero refuses without a frame.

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
does not implement secure fields or detached pages. The GTK host owns
key filtering.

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

## Offline window

`src/live.kn` keeps the task alive across input events. `host.py` exchanges
frame records over pipes. `window.py` connects a GTK 4 drawing area, pointer
and keyboard to that task. `paint.py` uses Cairo and Pango to draw
the tree with the project's brand and provider assets. The Linux host needs
Python 3 with PyGObject, PyCairo and introspection data for those libraries.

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
Treatment 6 requests Henkan reconversion on preedit start.
An input method that consumes the press suppresses the proposed action.

Phase 5 carries input method callbacks on the same dedicated pipe. GTK
owns the live context, cursor rectangle and marked text handle. The Metal
task tracks the filter pass, Henkan request, one-use surrounding text
ticket and pending preedit end. An end signal followed by a commit within
one key event must commit before cancellation. Outside a filter pass, each
end gets a distinct generation. Only the latest generation can cancel a
mark, even when a new preedit reuses the same text handle.

Each 27-byte callback starts with `IME1`, then one byte each for signal,
mark present, renderer available, platform consumed and cancel on a miss.
A little-endian u32 holds the filter treatment, surrounding text ticket
or end generation. Nine zero bytes, phase 5 and four zero bytes follow.
The five-byte reply contains a decision and a little-endian u32 ticket
or generation. [The GTK adapter](gtk_ime.py) names the signal and decision
codes. The router rejects an unmatched filter result, malformed flags
and reserved bytes. Detaching a context invalidates its outstanding
tickets before GTK reset can emit callbacks.

Operation 20 tries the renderer's document action before filtering.
Tab and Shift+Tab traverse controls. At a traversal boundary the input
method can still handle the key. Enter returns the renderer's response.
For Escape and Space the modifier byte is one, so even a missed action
consumes the key. Operation 21 dismisses image help. After Space activates
a control the router consumes repeats across page changes and busy periods
until release, cancellation or focus loss. If release happens while the
press is queued, replay stops at that release and preserves the next tap.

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

[The control task](src/symbols.kn) selects the icon for a button and uses
the shared SlopLang SVG scanner to resolve its path. The first use of an
icon sends its ID and command count after the drawing attributes of a role
3 node. After any artwork text, each 28-byte record holds a little-endian
u32 verb and six binary32 coordinates. Later uses send the ID and a zero
count. The host checks the verbs and finite coordinates once, then
caches the exact bytes as the artwork lookup key. A new task starts a
fresh cache. The live task and artwork compiler share
[the same paths](src/symbol_data.kn).

The build runs [the artwork task](artwork.kn) in two modes. With
`controls`, it writes `build/desktop.strokes` through standard output.
The P3S1 header and u32 icon count precede 63 records. Each holds a u32
path byte count, u32 mask count, the command bytes and sixteen square
masks. A u32 side precedes each mask's tightly packed alpha bytes.
All integers are little-endian. Identical paths share a runtime lookup.

SlopLang draws round 1.65-unit strokes in a 24-unit view. The bank
covers sides 12 through 19 at 1x and 2x. The artwork worker draws other
sizes from the same path commands and pads each A8 row to a multiple of
four bytes. Cairo applies the ink color through the returned mask. The
host caches 256 path and size pairs.

Without arguments the task runs from the project root. It opens 19 SVG files and three RGBA files, compiles paths and
resolves local gradient, mask and filter IDs. It rasterizes Antigravity's
11 filtered layers, applies Rune's Gaussian weights to padded alpha
planes and composites the field in premultiplied BGRA. Only the smooth
interior is sampled at 144 pixels. Its outline, the other marks and
Muse's gradients scale with the target.

The build saves the task's output as `build/desktop.art`. The bank
starts with `P3A2` and a little-endian u32 record count. Two u32 lengths
precede each ASCII name and binary payload. Brand records contain
146-row premultiplied images. A provider payload starts with a u32
document length and a u32 raster count. The document contains the vector
commands and paint definitions. For the masked mark a 144-square BGRA
field replaces filter records after the mask path. Each raster following
the document starts with a u32 side and contains square BGRA pixels.

The task packs all seven desktop sizes at 1x and 2x. SlopLang computes
coverage, gradient interpolation, bilinear mask sampling and source-over
compositing for other sizes. Cairo displays the resulting surface.
The host caches 128 provider surfaces and scales any request above 640
pixels to fit. Keep both banks beside the executable and rebuild after
changes to the sources. The build copies the tiny-skia license too.

On the first cache miss the host starts `artwork serve` in the build
directory. The task indexes both banks once with a combined limit of
4 MiB. Each request begins with three little-endian u32 values for
width, height and key length, followed by exactly that many key bytes.
A positive width and zero height request a square control mask by path.
For a checked Markdown task, the key is the nine ASCII bytes `kit-check`
followed by the little-endian binary32 glyph size in device pixels. Use
the ceiling of that size less 1/64 pixel for the canvas, with a minimum
of one pixel. The worker keeps the fractional scale and pads each A8 row
to four bytes. Both palette and custom colors use this mask. Run
`python3 -B artwork_test.py --worker` to compare all 640 integer sizes
and 2,048 fractional samples with the recorded Rune digests.

A zero width with
height 146 requests a brand by name. Two positive dimensions request
a provider by name. Each response begins with its u32 byte count, then
the A8 mask or premultiplied BGRA image. The worker exits on EOF or a
bad request. The host drops an interrupted connection and starts a new
worker on the next miss. The one-shot `render` and `stroke` modes still
accept a width, height and raw document for independent comparisons.

The desktop measures both transformed axes with Cairo and asks the
artwork worker for device geometry. With zero width and height the
64-byte key contains `P3G1`, a little-endian u32 mode and seven binary64
values for x, y, width, height, the two axis scales and the presented
height. Only growth uses the last field. Check marks use a device-space
origin. Other modes use logical coordinates.

The reply holds two u32 raster dimensions and four binary64 values.
Growth (0) returns the clip rectangle after snapping the target bottom
and subtracting the distance still to reveal. Horizontal and vertical
edges (1 and 2) return the sample count as raster width, then the scale
and offset for the mask axis. Provider marks (3) fit within 640 pixels
on each axis. Controls (4) return a centered square origin and scale.
Providers and controls round ties to even. Checks (5) snap the origin
to device pixels and return the scale and fractional sample size.
The desktop caches 256 plans and applies them through Cairo.

With zero width and height, a 32-byte key requests a horizontal edge mask. It
contains a u32 sample count (1 through 65,536), binary32 logical span,
then six u32 fields for left and right ramps, width, flags and two packed
stop words. Width and flags follow the table PUSH command. Flags 15 and
16 select explicit stops on the left and right respectively. The worker
also accepts negative half widths for linear ramps. The desktop currently
requests smooth ramps. The response is a single A8 row with zero padding
to a multiple of four bytes.

The painter reads up to 1,024 P3D4 commands at a time and sends the
boxes, strokes, fills, scroll bars, task shapes, clips and text in each group
to the artwork worker. It replays the answers in the original draw order,
including any intervening text and images. The cache holds 32 batches.

With zero width and height, a `P3V2` key starts with the four tag bytes
and a little-endian u32 count from 1 through 1,024. Each 32-byte shape record
holds four bytes for verb, role, kind and palette slot, six signed i32
operands and the current u32 palette RGB. For PUSH the first four
operands give the node rectangle in 64ths of a logical pixel.

Each 56-byte shape reply holds a u32 mode, u32 RGBA and six binary64
values. Mode 0 skips drawing. Modes 1 and 5 give x, y, width and height
for a rectangle or check mask. Modes 2 and 6 give opposite arc centers
for a rounded box or a header with a square bottom join. Mode 3 gives
left, top, right and the lower arc center y for a bottom-rounded fill.
For boxes the last two values give radius and stroke width. Mode 4
uses all six values for three points along a stroke.

The artwork worker also reads shape-only `P3V1` batches. In `P3V2`,
verbs 6 and 12 each take 64 bytes. Eight bytes identify the verb,
role, kind, wrap, alignment, shortcut or link presence, marked text and
code face. Two u32 values give the paint flags and font size, followed
by signed i32 leading and binary32 tracking. Five binary64 values give
the box width, height, inline scale, inline weight and inline line height.

[Metal text planning](src/text_plan.kn) returns a 56-byte record for each
run in draw order. The first eight bytes select the field font map,
fractional advances, wrapping, direction, alignment, table treatment,
header ink and low flags. Eight signed words give width, tab stop, line
height, tracking, inline size, weight, line height and extra leading.
Two binary64 values give the horizontal inset and usable height.
Unconstrained text uses width -1. Keep fractional widths for editors
and list markers. Round ordinary labels up to the next whole point
so a rounded advance cannot elide the end of a fitting word.
The host still supplies Pango glyph measurements and draws through Cairo.

For rounded paths with fractional dimensions, the host sends an 80-byte
`P3R1` key with zero width and height. A little-endian u32 mode follows
the tag. Nine binary64 values give x, y, width, height, radius and four
mode arguments. Mode 0 takes four zeros. Mode 1 takes the clip extents
(left, top, right, bottom) and trims distant table edges before Cairo
converts them to fixed point. Mode 2 takes a positive stroke width and
three zeros. It places the whole stroke inside the original bounds.

The reply is one vector record with mode 0, 1 or 2 and an unused color.
The host keeps its current ink, caches up to 512 plans and replays each
path in order. A keycap sets its pen before constructing the path. An
image focus ring sets it afterwards. Rebuild the worker and host together.

The desktop sends each table card to the artwork worker as a single
`P3C1` request with zero width and height. The four tag bytes precede
three little-endian binary64 values for owner x, owner width and device
scale. The body and up to eight shadows follow in their original six
signed 32-bit paint fields. The worker snaps the body to device pixels,
preserves equal horizontal insets and computes each shadow's spread,
position, corner radius and blur. It orders the outer shadows before
the fill and the inset shadows after it.

The first 40 reply bytes give x, y, width, height and clamped radius
as binary64 values. Each subsequent 56-byte operation holds a u32 mode,
a u32 RGBA color and six binary64 values for the cast rectangle, radius
and Gaussian sigma. The low three mode bits select a solid path (1),
blurred mask (2), ring (3) or full inset coverage (4). Bit 3 clips to
the body and bit 4 cuts out its interior. The painter caches up to 128
plans by body, shadows, owner geometry and scale. It uses the returned
bounds for both paint and foreground clipping.

With zero width and height, a 36-byte key requests a shadow tile. Three
little-endian u32 fields give width (1 to 2048), height (1 to 128) and
inset (0 or 1). Six binary32 values give the first pixel center relative
to the cast center (x, y), half width, half height, corner radius and
Gaussian sigma in device pixels. The worker uses the same four samples
as Rune and returns A8 rows padded with zeros to a multiple of four bytes.

The live painter uses a 96-byte key with zero width and height to let
Metal choose the tiles. Eleven little-endian binary64 fields carry the cast
rectangle (x, y, width, height), clip edges (left, top, right, bottom),
radius, Gaussian sigma in pixels and device scale. Two u32 fields carry
the inset flag and the zero-based tile index. The worker clips outer
shadows to three standard deviations and keeps the full clip for inset
shadows. It rounds outwards in device pixels before splitting the result
into columns of up to 2048 pixels and rows of up to 128 pixels.

An empty intersection returns a single zero u32. Otherwise the payload
starts with the u32 tile count, signed 64-bit device x and y, and u32
width and height. A8 samples follow with four-byte row alignment. The
host requests one tile at a time in column order and passes the mask to
Cairo. The worker accepts up to 65,536 tiles per cast and positive scales
up to 4096. The 36-byte form remains available for direct sampler tests.

The offscreen tests require librsvg introspection data. [The artwork
test](artwork_test.py) compares the original vector packets with librsvg,
checks the 266 packed rasters against on-demand rendering and compares
171 native renders to frozen Rune pixels. [The reference adapter](artwork_reference.py)
records the probe interface and the upstream Rune revision. The fixture
contains zlib-compressed BGRA in sorted file order and increasing size.
The tests also check rectangular marks, fractional scales, truncated
records and every brand byte.

The window runs without reading Rust source. [The symbol test](symbol_test.py)
uses `desktop/src/controls.rs` as an independent reference for all 63 paths.
Grip's six small circles use different arc subdivisions in Rune and librsvg.
The test pins the command stream checked against Rune and measures the
raster difference at three scales. It also compares 1,197 masks across
19 sizes against `reference/controls.a8.z`, a zlib stream of Rune alpha
planes in source order and then increasing side. The reference adapter
takes the probe executable followed by `controls` to rebuild this fixture.
Small curved hairlines and clipped outlines can still differ from Rune.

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

The Python host handles approval and forwards incremental results to
the page. The [Metal batch worker](limits_batch.kn) runs one reader at
a time, checks the approved identities and account versions around each
read and stops when the host closes its control pipe. The
[offline tests](limits_batch_test.py) pause a synthetic provider while
changing the workspace, executable or linked folders.

In a writable workspace, click **Usage** or press Ctrl+U to open the
[usage report](../statistics/README.md). Choose 24 hours, 7, 30 or 90
days. Selecting a range refreshes the report. Switching between Overview,
Providers, Models and Timeline keeps the same snapshot. Unreported cost,
unreported cache savings and measured zero have distinct meanings.

The SlopLang helpers write usage, revision, draft and sent prompt pages
directly into an anonymous file. The host checks the page prefix and total
size before passing the file descriptor to the renderer.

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
diagnosis. The [Metal report worker](diagnose.kn) reads the selection,
releases the store lock, gathers the journal and checks the same selection
again before returning a crash draft. It checks dismissal receipts against
both the selected ID and occurrence count. A mismatched receipt leaves
the outcome uncertain. Reload Reports before taking another action.

Use a disposable [local workspace](#local-workspace) with a saved layout.
The direct path takes the same four facts as Omarchy's crash notification.
The second path reads the PID and recorded signal from an imported report.

```sh
kern/desktop/window.py --workspace DIR --diagnose PID PROCESS BINARY SIGNAL
kern/desktop/window.py --workspace DIR --diagnose-report ID
```

Put `--diagnose` last. The PID is required. Omitted process, executable
and signal fields come from `coredumpctl info`. The [Metal formatter](../branch/diagnosis.kn)
uses the last `coredumpctl list` row for the time and Omarchy's prompt
from [the Rust reference](../../src/incidents/crash.rs). It keeps the
first 120 complete log lines within 16 KiB and omits an empty log section.
Journal output travels through pipes to the worker. Keep `build/diagnose`
and `build/store` with the desktop executable. Each journal command has a three-second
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

[diagnose_native_test.py](diagnose_native_test.py) runs on x86-64 and
emulated AArch64. It checks malformed UTF-8, NUL bytes, exact and excess
capture sizes, a process that closes stdout before exiting, independent
journal lookups and refusals before any subprocess starts.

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
session. The keyboard task chooses shortcuts. GTK handles worker serialization,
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

### Queued follow-ups in the Python host

For the standalone Metal window, see [Queue messages and files](PREVIEW.md#queue-messages-and-files-during-a-reply). The controls below apply to the Python host.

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
trees, layout and paint commands with events 44 and 65. No preview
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

In the [Metal preview](PREVIEW.md#open-a-local-project), Ctrl+O opens a
blank conversation in the active pane, even with all four panes occupied.
A private checkpoint keeps the previous draft. The first send creates the
thread. The [project worker](../projects/README.md#open-from-a-running-desktop)
and [session worker](../recovery/README.md#private-blank-panes) coordinate
recovery if the window closes during a save.

#### GTK project form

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

Event 113 reads both committed editor cells in one request. Its reply
starts with `ok`, a space, the payload byte count and LF. The payload
holds two little-endian 32-bit byte counts, then the name and folder
text in UTF-8. The name can use 128 bytes and the folders 131,072.
A refusal returns a diagnostic followed by a space, zero and LF.
The host checks the lengths again before staging. This keeps extra
bytes out of the writer's acknowledgement channel.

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
   let the renderer reveal the caret on the next paint,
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

The SlopLang [store](../store/README.md#explicit-project-drafts) assembles
the draft page, including its title, navigation flags and undo row.
`catalog.py` filters the display title and transports complete forms through
an anonymous file. The store limits the page to 16 rows and shortens it
for large bodies. The renderer also accounts for short windows.
Older drafts continues after the last visible sequence.
Newest returns to the beginning. The preview shows up to 150 scalars
with line breaks flattened. Insert and edit use the full original bytes.
`catalog_test.py` exercises restart, project isolation, selection, two
competing edits, save as copy, removal, Undo, Forget, a 128 KiB draft
and paging at 480 by 360 and 1600 by 1200.

Event 112 resolves a catalog action against the current page. Put the
project ID in bytes 8 through 15 of the packet in little-endian order.
The text is the action, a space and its decimal argument. Use -1 for
no argument. The reply gives the store operation, optional target and
payload byte count separated by spaces, then LF and the exact text.
A header starting with `!` reports a refusal with zero payload bytes.

An edit reads the active draft version and the current editor bytes
together. Remove returns only the ID of a visible row. Undo and Forget
use the page's recovery ID. A resize or a new search can invalidate
the previous paging cursor. The renderer refuses stale requests
without changing the editor. The store still checks the version
under its own lock before writing.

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

`recovery_test.py` exercises the compiled tasks and the GTK adapter
offscreen. It races identity creation, reserves two slots,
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
editor rows for recovery. Event 104 accepts the
[desktop editor block](../recovery/README.md#desktop-editor-block).
Success returns `ok` and a newline followed by one frame. A rejected
block returns one error line and leaves the existing frame intact.
Event 31 restores one empty editor and permits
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

The GTK adapter uses [query 87](src/pointer.kn) for divider and task cursors
and event 93 for presses and scrolling. The task checks painted fields in reverse order,
using the actual Cairo clip. A stale field is left out until it is drawn
again. The task selects native placement or a Pango byte lookup, requests
word selection on an unmodified double click and clamps prompt scrolling
in 48-point steps. A scrollable prompt consumes the wheel even at an end.
Search and rewind pages handle the wheel before any prompt.

Send five little-endian u32 values `(87, mode, flags, 0, payload_bytes)`.
Mode 0 checks hover, 1 through 3 give the press count capped at three,
4 scrolls up and 5 scrolls down. In mode 0, flags = 1 enables the hand
cursor over the full editable task row. Dividers take precedence. The
checkbox tint still covers only the box. For presses bit 0 extends a selection.
The next two bits give the page (ordinary, search, rewind or picker).
The payload starts with two binary64 coordinates in logical points.
Up to four 48-byte prompt records follow in paint order. Each holds
the node index, scroll and text height in 64ths, and native geometry
flag as four u32 values, then left, top, right and bottom as binary64.

The reply contains four u32 values. The first is the event or action,
the second its argument, and the third the one-based prompt slot or
zero. Event 21 reports the cursor in the fourth word (0 default,
1 column resize, 2 row resize, 3 task pointer in hover mode only). For placement events 19, 20, 38 and 39 the fourth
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
For a linked run use zero trailing scalars. The result is the one-based
link ordinal at the glyph. Zero means a miss, including an index inside a
UTF-8 scalar. This query leaves the selection and frame unchanged.

For Pango hits on a marked run, query 117 takes the same fields with
zero trailing scalars and a byte offset in the marked text. It returns
the corresponding logical link ordinal. A stale node or an offset inside
a multibyte character misses.

Query 129 uses five little-endian u32 values
`(129, node_index, byte_offset, marked, 0)`. Supply 1 for marked
text or 0 for logical text. Node 0xffffffff clears hover. The response
is two little-endian u16 values. The first is the one-based link index
or zero. Bit 0 of the second requests a leave, then bit 1 requests an
enter. SlopLang compares the keyed node path, link index and destination
across frames. Query 149 computes the hit line box from the painted
layout's Pango measurements.

Query 149 takes `(149, mode, node_index, marked, bytes)` followed by at
most 1 MiB. All fields are little-endian. Text offsets count UTF-8 bytes
in the same logical or marked run as query 129. Measurements use signed
32-bit units of 1/1024 point. The query leaves hover state unchanged.

* Mode 0 tests a collapsed space. Supply a u32 byte offset, pointer x
  and y relative to the layout, layout height, glyph x and width, space
  advance and tracking. The u32 reply is the offset plus one on a hit,
  zero otherwise. The right and bottom boundaries are exclusive.
* Mode 1 takes a zero-based link ordinal, hit byte offset, line start
  and length, followed by run start and length pairs, all u32. The
  desktop intersects each run with the link and line. It returns a u32
  pair count and the trailing soft space offset plus one (zero if absent),
  then one pair of first and last scalar offsets per intersection. With
  no intersections the hit offset supplies both endpoints.
* Mode 2 takes line top and bottom, the collapsed space x, advance and
  tracking (three zeros when absent), then signed x and width pairs for
  the requested endpoints. Send zero for node and marked. The reply
  gives four binary64 values in points for x, y, width and height relative
  to the layout. Both edges of right-to-left glyphs contribute. Round
  y and height to whole points with ties to even. The host adds the
  painted layout origin before calling the hover handler.

Query 130 sends `(130, mode, include_tasks, 0, 0)` as five little-endian
u32 values. Use 0 to cancel, 3 or 4 to move forward or backward, 5 for
Space and 6 for Enter. Set include_tasks to 1 for interactive checkboxes.
The four-word reply follows query 120. When bit 3 of the status is set,
the next two words identify a link by node and one-based ordinal.
The last word is zero for links. Focused role 2 nodes append the same
ordinal after the marked byte count (zero bytes for unmarked text).
Focus follows the keyed node and ordinal through edits. If the ordinal
disappears, focus returns to the first remaining link in that node.

Query 133 enables focusable image actions. The low three modifier bits
use the task modes. Bit 3 enables tasks and bit 4 includes keyboard links.
Pointer coordinates use 64ths of a point. Response bit 4 identifies a
picture. The low two bits give 1 for focus or 2 for activation. The next
word holds its node index. The remaining words are zero. As with tasks,
bit 2 requests a new display list. Cursor mode accepts flag bit 1 for
actionable images and returns cursor 4 over a visible picture.
For picture verb 17, a nonzero final word supplies the RGB focus color.
The preceding four words after the corner radius contain the outer
outline bounds in whole points.

The renderer builds a sorted range index on the first link query for a
node. Repeated queries use binary search. Changing nodes, switching between logical and
marked offsets or emitting a frame discards the cached index. Pango still supplies glyph positions
and Cairo supplies the visible clip.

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
  Queries 95 and 96 add the [composition geometry](#input-method-composition)
  to the active replies.
* For a Pango fallback send `(91, node_index, height, midpoint, 0)`.
  Both measurements are whole logical points. The midpoint is the
  vertical center of the caret from the top of the unscrolled layout.
  Send 4294967295 for a passive field. Read a signed decimal line with
  the local origin in 128ths of a point.
* For an active fallback editor send `(91, node_index, height, 0, 48)`.
  The payload gives signed x, y and caret height in 1/1024-point units,
  a reserved zero word and four binary64 clip edges in logical points.
  The renderer uses the caret midpoint for reveal and clips the result
  against the visible field. Read five binary64 values for the absolute
  text top and the caret x, y, width and height. An invisible caret
  returns four zero coordinates. Manual scroll stays in effect.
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
The desktop tests compare published trees and drawing commands against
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
arrives. The desktop stores four independent 2 MiB reply slices above
the 1 MiB styled text arena. The [Markdown renderer](#markdown-blocks-and-code-spans)
formats replies up to 64 KiB regardless of line count. Larger replies
use one plain text run in their own slice. Event 47 retains its 64 KiB
limit and can hold three bytes of a pending scalar. A full buffer or
insufficient layout space shows “Preview limit”. [Tool events](#live-tool-activity) and permission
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
The Markdown tests compare saved and live trees with coordinates relative
to each reply. They also check the shared frame budget, a 2,048-row
history during resize and repeated measurements of link-heavy rows.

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
