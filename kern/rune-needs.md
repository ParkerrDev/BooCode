# What P3's desktop needs from Rune in Kern

The desktop crate (`desktop/src`, 101 Rust files) is built on Rune at
`30b9bd61eef04f10d510a97c65446ed38aa895b8` with the features svg, accessibility,
embedded-fonts, dbus, metal-backend and native-file-dialog, plus rune-kit-core with
markdown. Kern's Rune port in the shared Kern checkout (`rune/`) is pinned to the newer
upstream revision `6310d14246e7dc3955f74990ef5604388c18e086`. The P3 pin is 6,208
commits behind it on a separate history line (P3's pin is a dated commit from
2026-12-12, Kern's from 2026-12-14). Pieces below note where the two differ.

Kern Rune pieces are pure i64 functions with external laws. A host (C on GTK, AppKit or
Win32) owns the element tree, text buffers and drawing, and calls a Kern module for
decisions. Each piece's interface is documented in its `rune/<piece>/README.md` in the
Kern tree. Library sources are joined into one module source; function names carry the
piece's prefix so they do not collide.

The survey script is [rune-needs/survey.py](rune-needs/survey.py). It counts every
`rune::` and `rune_kit_core::` path and every builder method of Rune's element type that
the desktop calls. Its output is [rune-needs/usage.txt](rune-needs/usage.txt).

## Priorities

P0 blocks a usable window. P1 is needed by the main screens (conversation, composer,
sidebar, panels). P2 is secondary or host-only.

| Need | Where P3 uses it | Kern `rune/` today | Priority |
| --- | --- | --- | --- |
| Element tree, row and column with gap, padding, fixed, minimum and maximum sizes, grow and shrink | Every view: 59 files build `El` trees with `row`, `col`, `el`; `grid.rs` splits panes with grow shares | `flex` resolves two children, `layout` centers a pair, `aspect` transfers a ratio | P0: an N-child line is missing |
| Text runs with style (size, weight, line height, mono), wrapping, wrap anywhere, truncation, selectable text | 56 files call `text`; `controls.rs` styles; `view.rs` message bodies use `wrap_anywhere` and `selectable` | `text` maps caret offsets; `justify` fits lines; shaping and measuring stay with the host | P0: greedy line breaking is missing |
| Text field and editor (`TextEdit`, `text_input`): caret moves, selection, deletion, single line, placeholder, max length, submit, paste, copy, undo, pills and marks | 18 files; the composer in `view.rs`, every form field (`panels.rs`, `settings.rs`, `find/view.rs`, `profiles.rs`), pills in `references.rs` | `edit` (two carets, snapping), `ime`, `clipboard`, `text` offsets | P0: the key to caret and deletion step and field scrolling are missing |
| Scroll containers: default and stick to bottom, scroll anchoring, scroll to an offset or a key with a margin, center a highlighted row, tail gap, scroll source | `reading.rs` (conversation), `find.rs`, `citations/jump.rs`, `minimap.rs`, 7 lists with `ScrollSpec::default()` | `scroll` reveals and centers one row; `damage` copies regions | P0: stick to bottom and anchoring are missing |
| Pointer and keyboard routing: press, secondary press, drag with phases and click count, hover, cursor, focus order, key events with modifiers | `grid.rs` dividers, `sidebar.rs`, `presets`, `minimap/controls.rs`, every button | `routing` (press cancel, capture, gestures), `clicks` (click runs), `focus`, `controls` | P1: done for click counts; `Drag::dx` is the host's pointer travel since the press |
| Overlays: pinned layers, popovers placed against an anchor with side, alignment, gap and fit, modal layers, tooltips (`help`) | `references.rs`, `models/browse.rs`, `view.rs` dialogs, `experiments.rs`, 36 files use `help` | `anchor` (placement), `help` (tooltip timing) | P0: modal layers and focus trapping |
| Virtualized list with variable row heights | Not called directly at P3's pin; the conversation stream is a scroll column. Long threads need it for speed | none | P1 |
| SVG icons: path data with M L H V Q C S A Z, absolute and relative, stroked 1.65 wide with round caps on a 24 unit box | `controls.rs` (63 icons), `identity.rs` provider marks | `paint` draws strokes; the compiler's `icon` form reads straight outlines | P1: path parsing, arcs and curve flattening are missing |
| Markdown documents (`rune_kit_core::Markdown`, `MarkdownStyle`, `markdown::find`, highlights, folding search) | `view.rs` prose, `find/index.rs`, `find/view.rs`, `citations/selection.rs` | none | P1: block scanning first, inline spans later |
| Color: sRGB from an integer, hex, alpha, mix, luminance | `theme.rs`, `identity.rs`, `statistics.rs`, 17 files | `color` parses hex and interpolates in linear light | P1: luminance check |
| Motion: curves, easing, transitions, spring off, group opacity, settle | `sidebar.rs`, `picker`, `presets` | `motion` (critically damped spring), `easing` (cubic Bezier, steps, tween layers), Todo's eased tables | P1: transitions and group opacity |
| Accessibility: role, label, polite live region, announcements, values | 12 files set `role`; 3 use `LiveRegion::Polite` | `a11y` resolved control properties | P1 |
| Intersection reports (minimap visibility) | `minimap.rs` | `intersect` (reports and threshold buckets) | P2: done |
| Canvas shapes for charts and meters (`canvas_with`, `Shape`, `LineCap`) | `statistics/chart.rs`, `meters.rs` | `paint` strokes and fills | P2 |
| App shell: runtime, window spec, titlebar and chrome insets, close and quit deferral, app id, waker, file dialog, clipboard, font smoothing, embedded Inter | `main.rs`, `frame.rs`, `files.rs` | host code in `hello` and `todo` | P2: host work for the desktop agent |
| Offscreen rendering to PNG for tests | `tests.rs`, `check.rs` | `paint` CPU renderer and replays | P2 |

## Upstream differences between the two revisions

| Piece | Files that differ (30b9bd6 to 6310d14) | What changes for P3 |
| --- | --- | --- |
| Text editing (`crates/rune-edit/src`) | 22 files, including `input.rs`, `caret_motion.rs`, `drag.rs`, `model.rs` | At Kern's pin Cmd+Left and Cmd+Right go to the line edge (with caret affinity) before any visual step; P3's pin tried the visual step first. Ctrl+K at the end of a line deletes only a following newline at Kern's pin and any next character at P3's. Plain caret, word motion and Backspace agree |
| Element builders (`crates/rune/src/el`) | 62 files | Anchoring (`el/anchor.rs`) and virtual lists gained fields; the builder calls P3 makes keep their meaning |
| Scrolling (`crates/rune/src/runtime/scroll`) | 23 files | Bottom slack and glide tuning differ; the reveal rules Kern ported are unchanged |
| Overlays (`crates/rune/src/overlay`) | 33 files | Fit and boundary tests were added at Kern's pin |
| Markdown (`crates/rune-kit-core/src/markdown`) | 49 files | Streaming growth and justification changed; block parsing still goes through pulldown-cmark 0.13 |
| Text (`crates/rune-text/src`) | 76 files | Shaping internals; caret offset rules ported in `text` are unchanged |
| Color (`crates/rune-core/src/color.rs`) | none | Identical |

## Status

Each row names the Kern commit that landed the piece. The desktop agent reads the
interface in the piece's README in the Kern tree. The Kern tree's language was renamed
`metal` on 2026-12-15; `kern` and `kern-cross` are the same binaries as `metal` and
`metal-cross`.

| Need | State | Kern piece | Kern commit |
| --- | --- | --- | --- |
| Text field key step | done: keys, caret and word motion, Backspace clusters, single-caret edits | `rune/field` | 4acfdab |
| Field scrolling | done by another agent: caret kept in view across focus and flow changes | `rune/field_scroll` | 76da79ee |
| Popover placement | done: `anchored`, `anchored_fit`, `anchored_round`, margin | `rune/anchor` | ef205a9 |
| Stick to bottom and anchoring | done: settle offset, follow bit, anchor scan, tail gap; spring-decided shrinks flagged | `rune/stick` | 32937f8 |
| N-child flex line | done by another agent: replayed against taffy 0.15.0 | `rune/line` | ce2410c0 |
| Greedy line breaking | done by another agent: Unicode opportunities plus greedy wrapping of shaped atoms | `rune/linebreak`, `rune/greedy` | a5c1fd53 |
| SVG path data | in progress by another agent, not yet committed | `rune/svg` | |
| Markdown blocks | in progress by another agent, not yet committed | `rune/markdown` | |
| Virtualized list window | done by another agent: visible and overscan ranges for variable rows | `rune/virtual` | de65d6fa |
| Word stops and selection | done by another agent | `rune/word` | 8dd0cb57 |
| Color contrast and legibility | done by another agent | `rune/color` | 400e9086 |
| Cubic Bezier easing and tweens | done: `ease_cubic`, `ease_steps`, `ease_tween` for `Curve::tween(0.15, Easing::EASE_OUT)` and the appearance fade, with Rune's f32 end progress | `rune/easing` | 200a9bf4 |
| Double click count | done: `click_count` and `click_moved` for divider double clicks (`d.clicks == 2`), replayed through the upstream runtime | `rune/clicks` | bcf7d98a |
| Tooltip timing | done: `tip_step` for `help` (open delay, rest slop, skip delay, dismissal, covered and held-open elements), replayed through the upstream runtime | `rune/help` | 80712dd2 |
| Intersection reports | done: `isect` and `isect_meets` for the minimap's `on_intersection` with the default spec, replayed through the upstream runtime | `rune/intersect` | de3bd963 |
