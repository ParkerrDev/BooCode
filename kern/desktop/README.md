# kern/desktop

The P3 desktop window in Kern. The Rust desktop (`desktop/src`) stays the
reference: it builds the window with Rune, and a reference generator freezes
what Rune laid out for fixed sample states. The Kern window reads the same
states and must lay out the same boxes, to the thousandth of a point.

Run `./check` to build the Kern task and compare every element's path,
role, box, tree order and every measured text width in all three scenes.
It rejects duplicate paths and text ids, malformed inputs and excess history.

## How it works

`build.py` joins the fragments in `src/` into one Kern task (Kern has no
imports yet) after the declarations in `reference/fonts.kn`, and compiles it
with `$KERN build --io`. The task reads a state file named on its command
line and prints one line per element: parent, role, key and the rounded box
in 64ths of a point. `compare.py` rebuilds Rune's element paths from those
lines and compares the boxes with the reference.

| Fragment | Ported from | What it does |
| --- | --- | --- |
| `store.kn` | | Globals: the text arena, state tables, faces, the node arrays |
| `forms.kn` | | Reads forms tables in text (integers, JSON strings, `~`) at run time |
| `state.kn` | | Looks up the state tables and their cells by name |
| `text.kn` | rune-text `measure`, `text_width` | Run widths from frozen advances and pair adjustments, greedy line breaking |
| `tree.kn` | `rune::El` builders | The element tree in preorder arrays, setters, text styles |
| `flex.kn` | rune-taffy (Taffy 0.15 flexbox) | Four passes over the preorder arrays in place of recursive layout |
| `emit.kn` | Rune element rects | Rounds each box to a 64th of a point and prints it |
| `controls.kn` | `controls.rs` | `button`, `small`, `named`, `scroll` |
| `identity.kn` | `identity.rs` | Monograms and provider marks |
| `sidebar.kn` | `sidebar.rs`, `assets/brand.rs`, `grid.rs` edge | The project rail |
| `toolbar.kn` | `view.rs` `toolbar`, `toolbar_actions`, `folder_button` | The bar above the panes |
| `pane.kn` | `grid.rs`, `view.rs` | One conversation pane, its prompt editor and tools |
| `messages.kn` | `view.rs` | Message bubbles, provider labels and actions |
| `markdown.kn` | rune-kit Markdown | Paragraphs, bold runs, inline code and fenced code blocks |
| `minimap.kn` | `minimap.rs` | Positions the turn map using visible messages from the first layout pass |
| `window.kn` | `view.rs` workspace, `frame.rs` | The workspace row, the main column, the window edge |

## Reference

`desktop/src/samples/kern_reference.rs` writes the reference (ignored tests,
nothing changes how the desktop runs):

```sh
P3_KERN_REFERENCE="$PWD/kern/desktop/build/reference" bin/guard cargo test -p omarchycode-desktop kern_ -- --ignored --test-threads 1
```

| File | Contents |
| --- | --- |
| `SCENE.kn` | The sample state as forms tables: window, palette, projects, threads, providers, panes, messages |
| `SCENE.boxes.kn` | Every element Rune laid out: path, key, role, box, opacity, text; then the text elements' resolved styles |
| `fonts.kn` | Advances and pair adjustments per face, Kern lists of binary32 bits, and the faces table |

Scenes: `chat-black` and `chat-light` (1420 by 900, the sample conversation)
and `compact-black` (680 by 640, no sidebar). The samples lay out with
Rune's own faces: `check::open` drops its fonts guard before the first
layout, so `fonts.kn` is measured without one as well.

Rune keeps a text run's width up to a 64th of a point less 0.001
(`text_width`), rounds element positions and sizes to the nearest 64th, and
lays out with flexbox defaults except that items do not shrink unless asked.
Taffy scales a shrinking item by its inner flex basis, without padding.

## Ported

| Region | Rust source replaced | Check |
| --- | --- | --- |
| Workspace row, main column, window edge | `view.rs` `workspace`, `window_header`; `frame.rs` `finish` | `./check`, 3 boxes a scene |
| Project sidebar | `sidebar.rs`, `assets/brand.rs`, `grid.rs` `edge`, `identity.rs` | `./check`, 155 boxes in the chat scenes |
| Toolbar | `view.rs` `toolbar`, `toolbar_actions`, `thread_controls`, `details_toggle`, `split_control`, `folder_button` | `./check`, 26 to 29 boxes a scene |
| Single pane, history, turn map and composer | `grid.rs`, `view.rs`, `minimap.rs` | Whole scenes total 691 boxes and 112 text widths |

The layout task accepts one populated pane with up to 128 messages and
4,096 elements. It rejects longer histories before emitting any layout.
The state file, decoded strings and labels share a 1 MiB arena. The font
metrics cover the sample characters. A full shaper, split panes, welcome
and draft views, edit history, attachments, quotes, inspector, pages,
popups, hit testing, actions, rendering and a running window remain open.

## Kern gaps

| Gap | Workaround here | Status |
| --- | --- | --- |
| Lists and native tables hold at most 256 rows | Pair adjustments split into `face_N_pairs_K` lists; `build.py` generates the loader | Open |
| No floor or round for floats in tasks | `floor64` adds and subtracts 2^52 | Open |
| No imports between Kern files | `build.py` joins fragments into one task | Open |
| No text cells in native tables | `forms.kn` reads the state file at run time | The store agent is making forms tables native; read from its work when it lands |
| No text shaping or font files | Advances and pairs frozen from Rune | Rune agent |
| A reserved word used as a name (`open`, `number`, `target`, `table`, `icon`, `layout`) reports only `E03 expected a name` | Renamed | Open |

Design notes for Kern: a procedure called as a statement must return zero,
so builders return 0 and leave the node in `cur` (open) or `made` (just
closed); an unused procedure is an error, so helpers land with their first
caller.
