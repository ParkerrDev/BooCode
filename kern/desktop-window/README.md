# kern/desktop

> An earlier desktop window with its own GTK 4 host, beside [desktop](../desktop). Merged
> from `t3/port-desktop-window`. `rust/` holds the code that recorded
> its references. It is kept to read and is not built.

The P3 desktop window in Kern. The Rust desktop (`desktop/src`) stays the
reference: it builds the window with Rune, and a reference generator freezes
what Rune laid out for fixed sample states. The Kern window reads the same
states and must lay out the same boxes, to the thousandth of a point.

Run `./check`. It builds the Kern task and compares every box of the
window, the widest line of every wrapping text, the element that takes
pointer input at each point of a grid and every rect the window paints,
for each sample scene, and for scenes pressed once, after the press. With `P3_KERN_FRAMES` set to the folder the generator wrote, it also draws
each scene through Kern's CPU renderer (see Rendering).

## This branch and kern-port

This folder was forked at `b97e7dd`, after the sidebar, toolbar,
conversation, minimap and composer layouts. `kern-port` carries a much
larger `kern/desktop` from that point: seventeen scenes, split panes, the
picker, the welcome page, editing, input methods and a Python GTK host.
Its README says it does not check color, opacity, rich text or glyph
placement, and that its hit tests treat targets as rectangles.

What this branch adds that `kern-port` lacks:

- every rect Rune paints, with its fill, border, radii, ring bands and
  clip (`color.kn`, `paint.kn`), and frames drawn through Kern's CPU
  renderer within 2 of Rune's in linear light (`render.py`);
- the color of every text and icon (`inked`, `luminance`,
  `ink_on_accent`);
- presses that change state (hiding the sidebar, folding a project, the
  blur a press causes) and the state written back after a frame;
- a C GTK 4 host that draws Kern's rects and text runs (`host/window.c`).

The theme palette is ported twice. `kern/core` on `kern-port` has
`palette`, checked against 1,315 cases from the Rust code; `theme.kn` here
is checked against 20 theme files built to probe the edges (the 64 KiB
cut through a character, the 512th line, Unicode spaces around keys, a
vertical tab, a raw byte). Run through `kern/core`'s `palette`, all 20
files and the three built-in names give the same colors as Rust. When the
two trees merge, keep one of them; the 20 files in `reference/themes.kn`
can join `kern/core/reference/palette.in`.

## How it works

`desktop.kn` includes the declarations in `reference/fonts.kn` and, inside
one task, the fragments in `src/`. `build.py` writes `build/faces.kn`, the
proc that loads the faces into the task's arrays, and compiles the task
with `$KERN build desktop.kn --include . --io`; an error names the fragment
and line it is in. The task reads a state file named on its command
line and prints one line per element: parent, role, key, the rounded box in
64ths of a point and, for a wrapping text, its widest line. `compare.py`
rebuilds Rune's element paths from those lines and compares the boxes and
widths with the reference. The same task runs the window (see Running
window).

| Fragment | Ported from | What it does |
| --- | --- | --- |
| `store.kn` | | Globals: the text arena, state tables, faces, the node arrays |
| `forms.kn` | | Reads forms tables in text (integers, JSON strings, `~`) at run time, and writes them back |
| `state.kn` | | Looks up the state tables and their cells by name |
| `text.kn` | rune-text `measure`, `text_width` | Run widths from frozen advances and pair adjustments, rich runs, greedy line breaking |
| `tree.kn` | `rune::El` builders | The element tree in preorder arrays, setters, text styles |
| `flex.kn` | rune-taffy (Taffy 0.15 flexbox) | Four passes over the preorder arrays in place of recursive layout; top margins, absolute children, columns scrolled to their end |
| `emit.kn` | Rune element rects | Rounds each box to a 64th of a point and prints it |
| `theme.kn` | `appearance.rs` `palette` and its theme file parser | The built-in palettes, and the palette of an Omarchy `colors.toml` the state carries in a `theme_file` table |
| `color.kn` | rune-core `Color` (`srgb`, `alpha`, `mix`, sRGB transfer), `theme.rs` `Colors::current` | Color slots in linear light and the palette's |
| `paint.kn` | rune `paint/build/primitives.rs` (fill and border), `bands.rs` (rings), `helpers.rs` (caret), rune-text `decorations.rs` (inline code chips) | The rect instances of every box that fills or strokes and of every inline code chip, in paint order, with their clips |
| `draw.kn` | rune paint's text pass, up to the glyphs | Each text's laid out lines as runs of one face, for a host to draw |
| `hit.kn` | rune `pick.rs` `element_at_with` with `Pick::interactive` | The topmost element taking pointer input at each point of the grid |
| `press.kn` | `main.rs` `Action::ToggleSidebar` and `Action::Fold`; `sidebar.rs` `fold_project`; rune `press.rs` `apply_press_focus` | Picks a state's press, applies its action and the focus change, and the view is built again |
| `controls.kn` | `controls.rs` | `button`, `small`, `named`, `scroll` |
| `identity.kn` | `identity.rs` | Monograms and provider marks |
| `sidebar.kn` | `sidebar.rs`, `assets/brand.rs`, `grid.rs` edge | The project rail |
| `toolbar.kn` | `view.rs` `toolbar`, `toolbar_actions`, `folder_button` | The bar above the panes |
| `markdown.kn` | rune-kit `Markdown` (the part messages use) | Paragraphs with strong and inline code runs, fenced code blocks, collapsed margins |
| `messages.kn` | `view.rs` `bubble`, `user_bubble`, `prose`, `message_actions`; `controls.rs` `tool` | Prompts and replies with their action rows |
| `minimap.kn` | `minimap.rs`, `minimap/controls.rs` | The turn map beside the timeline |
| `pane.kn` | `grid.rs` `grid`, `pane_row`; `view.rs` `pane_view`, `history`, `composer`, `prompt_editor`, `prompt_tools`, `model_trigger`, `idle_send_button`, `insert_tools`; `drafts.rs` `save_for_later` | The tiles, the pane, its timeline and its composer |
| `window.kn` | `view.rs` workspace, `frame.rs` | The workspace row, the main column, the window edge; two builds when a timeline shows |

## Reference

`desktop/src/samples/kern_reference.rs` and `kern_themes.rs` write the
reference (ignored tests, nothing changes how the desktop runs; the theme
files are read by a child run of the test binary with `XDG_STATE_HOME` set
to a temporary folder):

```sh
P3_KERN_REFERENCE=kern/desktop/reference cargo test -p omarchycode-desktop kern_ -- --ignored --test-threads 1
```

| File | Contents |
| --- | --- |
| `SCENE.kn` | The sample state as forms tables: window (with the theme's name), projects, threads, providers, panes, messages; a pressed scene adds a press table, the point pressed |
| `SCENE.boxes.kn` | Every element Rune laid out: path, key, role, box, opacity, text; then the text elements' resolved styles; then the color each text and icon draws in; then the element taking pointer input at each point of a grid 8 points apart (offset 4), as runs along each row; then the theme's palette |
| `SCENE.rects.kn` | Rune's rect instances in paint order, every field in millionths |
| `themes.kn` | From `kern_themes.rs`: the built-in palettes, and the palette of 20 theme files that try each rule of the parser (quotes, comments, three digit colors, light mode, white space, the 512 line and 64 KiB limits, bytes that are not UTF-8), each file written as a head, a comment line, empty lines, a tail and a raw byte |
| `fonts.kn` | Advances and pair adjustments per face, Kern lists of binary32 bits, the faces table, and for a message line holding inline code its height and where the chip behind the code goes |

Scenes: `chat-black` and `chat-light` (1420 by 900, the sample conversation)
and `compact-black` (680 by 640, no sidebar). `press-sidebar` and
`press-fold` are `chat-black` pressed once, at the center of the sidebar
button and of the first project's fold button: Rune moves the pointer there,
presses, releases, leaves and settles every transition, and the boxes,
hits and rects are those after the press. The samples lay out with the
desktop's families (Inter, Liberation Mono) but not its bundled font:
`check::open` drops its fonts guard before the scenes lay out. `fonts.kn`
is measured the same way, under a runtime that sets the families
(`rune::text::choose_families` alone does not change which mono font
`advance` measures).

Rune keeps a text run's width up to a 64th of a point less 0.001
(`text_width`), rounds element positions and sizes to the nearest 64th, and
lays out with flexbox defaults except that items do not shrink unless asked.
Taffy scales a shrinking item by its inner flex basis, without padding. A
column scrolled to its end moves up by what its last child reaches past
its bottom, counting the top padding but not the bottom one.

Message text: rune-kit pads inline code with two U+202F each side, sized to
3.5 points a side, sets code at 0.9 of the body size in the mono family and
strong runs at weight 670. Parley sizes a line from the inline boxes of its
runs, so a body line holding inline code is 23.797 high, not 22; the Kern
window takes that height from `fonts.kn` (`markdown_code_line`), which the
generator measures from a probe paragraph, instead of modelling the boxes.

Rune paints the chip behind inline code (rune-text `decorations.rs`) from
the run's place on its line, 3.5 points past each end, and from the run's
baseline rounded to a pixel, up by the mono font's rounded ascent and down
by its rounded descent. Rune does not report a baseline, so the generator
moves the probe paragraph down by fractions of a point until its chip
first moves: that gives the baseline's offset modulo one point
(`code_shift`), and the chip's top and bottom from the rounded baseline
(`code_top`, `code_bottom`).

The turn map reads the timeline's size and the shown messages from the
frame before (`on_layout_tx`, intersection observers). The Kern window lays
out once without the map, reads both, and lays out again with it.

## Rendering

The generator also writes, outside the repository (the atlases are large),
each scene's paint instances, its glyph atlas, the used rows of its image
atlas, its clear color and Rune's GPU frame, once blended as the desktop
blends and once in linear light (`SCENE.linear.*`):

```sh
P3_KERN_REFERENCE=$HOME/.cache/p3-agents/desktop/ref cargo test -p omarchycode-desktop kern_reference -- --ignored
```

`render.py` packs them into a stream for Kern's CPU renderer (`rune/paint`
in the Kern tree, tag `KRI3`), draws the frame in 128 point tiles because
the renderer bounds its work at width times height times records, and
compares the pixels with Rune's frame.

| Frame | Pixels that differ from Rune's GPU frame |
| --- | --- |
| Linear light, all three scenes | Under 0.4%, none by more than 2 of 255 |
| As the desktop blends (encoded sRGB) | About 5.6%, by up to 74: glyph edges, antialiased borders, translucent fills |

So Kern's renderer draws P3's frames as Rune does in linear light. The
desktop's 8-bit targets blend in encoded sRGB (Rune's `default_srgb_blend`),
which Kern's renderer does not offer yet; `render.py` moves the colors into
linear light, so solid areas match and only blended pixels differ.

The Kern window paints its own rects: after the element lines it prints
one `P` line per Rune instance, the 28 binary32 fields as bits. Fills and
borders come from the ported views and the palette, premultiplied in
encoded sRGB as Rune does for 8-bit targets; boxes snap to whole pixels, a
clipping element clips its own paint and its subtree, a box wholly outside
its clip draws nothing, and a border with nothing inside it splits into
four bands once its middle is 96 pixels both ways. `compare.py` matches
each record to the next of Rune's rects in order: geometry exactly, colors
within 3 millionths (Kern computes the sRGB transfer with Newton roots
where Rune calls `powf`). `compare.py --paint OUT` writes the records for
`render.py --records`. Glyphs and icons are not the window's yet: Kern has
no glyph rasterizer, so a frame of the window's own records shows its boxes
only.

## Running window

```sh
python3 build.py --window
build/window build/desktop reference/chat-black.kn ../../desktop/assets/InterVariable.ttf
```

`host/window.c` is a GTK 4 window, trusted and thin (about 280 lines of C).
For each frame it runs `build/desktop STATE NEXT WIDTH HEIGHT`: Kern lays
out the window at the window's size, applies a press if the state holds
one, prints its rect records (`P`) and text runs (`T`: place, face, color,
clip and bytes), and writes the state back to `NEXT`, which becomes the
state. The host fills and strokes the rects with Cairo, draws the runs with
Pango in the desktop's own Inter, and turns a click into a press table
appended to the state. A run takes about 9 ms. The host copies the state
file it is given into a temporary folder and never changes the original.

Run on a desk, it showed the chat sample laid out at the desk's size,
folded and unfolded a project and hid and showed the sidebar, with the
composer losing focus on each press as Rune's does. `./check` covers what
the host relies on: the boxes, colors and rects, and the state written
back (unchanged without a press; after a press, a state that lays out as
Rune did after it). The host draws no icons or brand mark (Kern does not
know yet which icon a node shows), no ellipsis on truncated text, no
placeholder in an empty composer, no hover or pressed looks, and takes no
keyboard input; its glyphs are Pango's, not Rune's.

## Ported

| Region | Rust source replaced | Check |
| --- | --- | --- |
| Workspace row, main column, window edge | `view.rs` `workspace`, `window_header`; `frame.rs` `finish` | `./check`, 3 boxes a scene |
| Project sidebar | `sidebar.rs`, `assets/brand.rs`, `grid.rs` `edge`, `identity.rs` | `./check`, 155 boxes in the chat scenes |
| Toolbar | `view.rs` `toolbar`, `toolbar_actions`, `thread_controls`, `details_toggle`, `split_control`, `folder_button` | `./check`, 26 to 29 boxes a scene |
| Tiles, one pane, timeline, composer | `grid.rs` `grid`, `pane_row`; `view.rs` `pane_view`, `history`, `composer` and its parts | `./check`, part of 98 boxes (chat) and 95 (compact) under `tiles` |
| Messages: prompts, replies, action rows | `view.rs` `bubble`, `turn_actions`, `message_actions`, `user_bubble`, `prose`; `citations` `selectable_reply` key | `./check`, with all 8 wrapped text widths a scene |
| Markdown in replies (subset) | rune-kit `Markdown::render` for paragraphs, `**strong**`, `` `code` `` and fenced code | `./check` |
| Turn map | `minimap.rs` `Strip`, `with_minimap`; `minimap/controls.rs` `minimap`, `marks`, `track`, `turn_arrow` | `./check` |
| Drawing a frame from Rune's paint instances | the GPU renderer, through Kern's `rune/paint` | `P3_KERN_FRAMES=... ./check`, every pixel within 2 in linear light |
| Hit testing | rune `pick.rs` interactive picking; the presses, drags, focus and selectable text the ported views attach | `./check`, all 19,824 grid points (chat) and 6,800 (compact) |
| Text and icon colors | the `.color` of each ported text and `Icon::draw`; `identity.rs` monogram foreground; `theme.rs` `Colors::ink`; rune-core `Color::luminance` | `./check`, 116 of 116 (chat), 51 of 51 (compact), 53 and 95 (pressed) |
| A running window | the desktop's window loop: Rune's frame, paint and press handling, and the state it keeps | `./check` for the state written back; by hand on a desk for the window |
| Themes: the built-in palettes and Omarchy theme files | `appearance.rs` `palette`, `parse` | `./check`, 3 of 3 built-in palettes, 20 of 20 theme files, and each scene's palette |
| Rect paint: fills, borders, radii, ring bands, clips, the caret, inline code chips | the `.fill`, `.border` and `.radius` of the ported views; rune paint `primitives.rs`, `bands.rs`, `helpers.rs` caret; rune-text `decorations.rs`; rune-core `Color`; `theme.rs` | `./check`, every rect: 27 of 27 (chat) and 14 of 14 (compact) |
| Actions: hiding the sidebar, folding a project, the blur a press causes | `main.rs` `Action::ToggleSidebar`, `Action::Fold`; `sidebar.rs` `fold_project`, `projects`; rune `press.rs` `apply_press_focus` | `./check`, `press-sidebar` (133 boxes, 16 of 16 rects) and `press-fold` (234 boxes, 24 of 24 rects), all hit points |

All five scenes match in full: 282, 282, 127, 133 and 234 boxes, and every rect Rune paints in each.

Not yet: split panes, tabs and pane headers, the blank draft and welcome
views, edited and redone messages, saved work, attachments and quotes,
markdown beyond the subset (headings, lists, quotes, links, emphasis,
tables), the inspector, pages and popups, actions other than the two
above (a press on a text box, a link or a control that keeps focus changes
nothing yet), hover and pressed looks, the caret past a draft's start, which icon each
icon node shows, glyph placement within a line (Kern has no glyph
rasterizer; text colors are checked, positions only as boxes), and in the
running window icons, ellipses, placeholders, hover and keyboard input.
Text wraps at spaces only, where Rune's `wrap_anywhere` also breaks inside
a word too wide for its line.

## Kern gaps

| Gap | Workaround here | Status |
| --- | --- | --- |
| Lists and native tables hold at most 256 rows | Pair adjustments split into `face_N_pairs_K` lists; `build.py` generates the loader | Open |
| No floor or round for floats in tasks | `floor64` adds and subtracts 2^52 | Open |
| No imports between Kern files | `build.py` joined the fragments into one task | Closed in Kern: `include` (`docs/include.md`) |
| No text cells in native tables | `forms.kn` reads the state file at run time | The store agent is making forms tables native; read from its work when it lands |
| No text shaping or font files | Advances and pairs frozen from Rune | Rune agent |
| No glyph rasterizer, so the window cannot draw its own text or icons | The host draws Kern's text runs with Pango; icons are not drawn; render checks use Rune's frames | Rune agent |
| Stream and session tasks (`--stream`, native `--session`) reject `put`, `putnum`, `cmpbytes`, `findbyte`, `countbyte`, `parse64` and `fail` (E70), so the desktop task cannot stay alive across frames | The host runs the `--io --files` task once a frame and the task writes its state back to a file | Core agent (byte strings) |
| No `pow`, `exp` or `log` for floats in tasks | `color.kn` takes fifth and cube roots by Newton's method, which can differ from `powf` in the last bits | Open |
| A reserved word used as a name (`open`, `number`, `target`, `table`, `icon`, `layout`, `close`) reports only `E03 expected a name` | Renamed | Open |
| A procedure call standing as a statement that returns nonzero compiles, then fails at run time with no location (now `procedure called as a statement returned nonzero`) | Assign the result or test it | Open: the message is clearer, the location still missing |
| Run-time failures name no procedure or line | `warn` markers in a scratch copy | Open |
| The CPU renderer blends in linear light only; the desktop blends in encoded sRGB | `render.py` moves colors into linear light; blended pixels differ | Rune agent (`rune/paint`, listed as open in its README) |
| The CPU renderer rejects a frame when width times height times records passes 2^26 (a 1420 by 900 frame, 52 records) | `render.py` draws 128 point tiles | Open |

Design notes for Kern: a procedure called as a statement must return zero,
so builders return 0 and leave the node in `cur` (open) or `made` (just
closed); an unused procedure is an error, so helpers land with their first
caller.
