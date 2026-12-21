# What P3's desktop needs from Rune in Kern

The desktop crate (`desktop/src`, 103 Rust files) is built on Rune at
`30b9bd61eef04f10d510a97c65446ed38aa895b8` with the features svg, accessibility,
embedded-fonts, dbus, metal-backend and native-file-dialog, plus rune-kit-core with
markdown. Kern's Rune port in the shared Kern checkout (`rune/`) is pinned to the newer
upstream revision `6310d14246e7dc3955f74990ef5604388c18e086`. The P3 pin is 6,208
commits behind it on a separate history line (P3's pin is a dated commit from
2026-12-12, Kern's from 2026-12-14). Pieces below note where the two differ.

The host owns the element tree, unsupported scripts and drawing. Rune in Kern supplies
pure decisions with external laws and bounded tasks for rows, paragraphs and
windows. Each public interface lives in its own Rune README. The
[desktop mapping and checks](rune-needs/README.md) stay here.

The [inventory](rune-needs/usage.txt) counts files that mention Rune paths
or methods with names found in Rune. Of the 103 files, 99 are outside
the samples module. The other four are `samples.rs` and the files under
`samples/`, including the Rust reference probes. The [survey](rune-needs/survey.py)
counts each file once per name. It scans source text, so a method name can
also match an unrelated type. The [replay](rune-needs/replay.py) checks the
inventory against the pinned desktop checkout before running the layout tests.

## Priorities

P0 blocks a usable window. P1 is needed by the main screens (conversation, composer,
sidebar, panels). P2 is secondary or host-only.

| Need | Where P3 uses it | Kern `rune/` today | Priority |
| --- | --- | --- | --- |
| Element tree, row and column with gap, padding, fixed, minimum and maximum sizes, grow and shrink | 59 files outside samples mention `El`; `grid.rs` splits panes with grow shares | `line` resolves a forward line with bounds, margins, gaps and fractional factors | P0, integrate with tree measurement |
| Text runs with style (size, weight, line height, mono), wrapping, wrap anywhere, truncation, selectable text | 56 files outside samples mention `rune::text`; `controls.rs` styles; `view.rs` message bodies use `wrap_anywhere` and `selectable` | `font` measures static faces and supports ordered fallback for selected Latin, Greek and Cyrillic clusters, `linebreak` computes Unicode opportunities and wraps shaped atoms through `greedy`, `text` maps caret offsets and `justify` fits lines | P0, integrate Unicode fallback and selection |
| Text field and editor (`TextEdit`, `text_input`): caret moves, selection, deletion, single line, placeholder, max length, submit, paste, copy, undo, pills and marks | 18 files; the composer in `view.rs`, every form field (`panels.rs`, `settings.rs`, `find/view.rs`, `profiles.rs`), pills in `references.rs` | `field` handles keys and edits, `grapheme` and `word` supply byte targets, `field_scroll` shifts text and reveals the caret | P0, wire into focus and IME |
| Scroll containers: default and stick to bottom, scroll anchoring, scroll to an offset or a key with a margin, center a highlighted row, tail gap, scroll source | `reading.rs` (conversation), `find.rs`, `citations/jump.rs`, `minimap.rs`, 7 lists with `ScrollSpec::default()` | `scroll` reveals and centers a row, `stick` handles settling and anchoring | P0, spring transitions remain |
| Pointer and keyboard routing: press, secondary press, drag with phases and click count, hover, cursor, focus order, key events with modifiers | `grid.rs` dividers, `sidebar.rs`, `presets`, `minimap/controls.rs`, every button | `routing` (press cancel, capture, gestures), `focus`, `controls` | P1: double click count and drag deltas need a check |
| Overlays: pinned layers, popovers placed against an anchor with side, alignment, gap and fit, modal layers, tooltips (`help`) | `references.rs`, `models/browse.rs`, `view.rs` dialogs, `experiments.rs`, 36 files use `help` | `anchor` handles placement and fit | P0, host layers remain |
| Virtualized list with variable row heights | Not called directly at P3's pin; the conversation stream is a scroll column. Long threads need it for speed | `virtual` selects visible and overscan rows with spacers | P1, integrate measured heights |
| SVG icons: path data with M L H V Q C S A Z, absolute and relative, stroked 1.65 wide with round caps on a 24 unit box | `controls.rs` (63 icons), `identity.rs` provider marks | `rune/svg` parses commands, converts arcs and flattens curves | P1: exact monochrome and color coverage remain open |
| Markdown documents (`rune_kit_core::Markdown`, `MarkdownStyle`, `markdown::find`, highlights, folding search) | `view.rs` prose, `find/index.rs`, `find/view.rs`, `citations/selection.rs` | `markdown` blocks and inline code | P1: remaining containers, inline markup, highlights and search |
| Color: sRGB from an integer, hex, alpha, mix, luminance | `theme.rs`, `identity.rs`, `statistics.rs`, 17 files | `color` parses hex and interpolates in linear light | P1: luminance check |
| Motion: curves, easing, transitions, spring off, group opacity, settle | `sidebar.rs`, `picker`, `presets` | `motion` (critically damped spring), Todo's eased tables | P1: cubic Bezier easing |
| Accessibility: role, label, polite live region, announcements, values | 12 files set `role`; 3 use `LiveRegion::Polite` | `a11y` resolved control properties | P1 |
| Intersection reports (minimap visibility) | `minimap.rs` | none | P2 |
| Canvas shapes for charts and meters (`canvas_with`, `Shape`, `LineCap`) | `statistics/chart.rs`, `meters.rs` | `paint` strokes and fills | P2 |
| App shell: runtime, window spec, titlebar and chrome insets, close and quit deferral, app id, waker, file dialog, clipboard, font smoothing, embedded Inter | `main.rs`, `frame.rs`, `files.rs` | host code in `hello` and `todo` | P2: host work for the desktop agent |
| Offscreen rendering to PNG for tests | `tests.rs`, `check.rs` | `paint` CPU renderer and replays | P2 |

## Upstream differences between the two revisions

| Piece | Files that differ (30b9bd6 to 6310d14) | What changes for P3 |
| --- | --- | --- |
| Text editing (`crates/rune-edit/src`) | 22 files, including `input.rs`, `caret_motion.rs`, `drag.rs`, `model.rs` | At Kern's pin Cmd+Left and Cmd+Right go to the line edge (with caret affinity) before any visual step; P3's pin tried the visual step first. Ctrl+K at the end of a line deletes only a following newline at Kern's pin and any next character at P3's. The plain grapheme functions match in source. Unicode 18 in P3 and 17 in Kern give different motion and Backspace targets for some inputs. See [field examples](rune-needs/README.md#field-editing) |
| Element builders (`crates/rune/src/el`) | 62 files | Anchoring (`el/anchor.rs`) and virtual lists gained fields; the builder calls P3 makes keep their meaning |
| Scrolling (`crates/rune/src/runtime/scroll`) | 23 files | Bottom slack and glide tuning differ; the reveal rules Kern ported are unchanged |
| Overlays (`crates/rune/src/overlay`) | 33 files | Fit and boundary tests were added at Kern's pin |
| Markdown (`crates/rune-kit-core/src/markdown`) | 49 files | Streaming growth and justification changed; block parsing still goes through pulldown-cmark 0.13 |
| Text (`crates/rune-text/src`) | 76 files | Shaping internals; caret offset rules ported in `text` are unchanged |
| Color (`crates/rune-core/src/color.rs`) | none | Identical |

## Status

Each row names the Kern commit that landed the piece. The desktop agent reads the
interface in the piece's README in the Kern tree.

| Need | State | Kern piece | Kern commit |
| --- | --- | --- | --- |
| Text field key step | done: keys, caret and word motion, Backspace clusters, single-caret edits | `rune/field` | 4acfdab |
| Grapheme stops | logical Left, Right, Backspace and Delete for plain UTF-8 fields up to 65536 bytes, use Unicode 18 in P3 | `rune/grapheme` | 8e85897 |
| Word stops | logical Ctrl and Ctrl+Shift movement and deletion, Select Word, optional ICU dictionary, [desktop mapping](rune-needs/README.md#word-editing) | `rune/word` | be20e7c |
| Field scrolling | single-line shift and per-axis reveal | `rune/field_scroll` | 49d700e, 76da79e |
| Popover placement | done: `anchored`, `anchored_fit`, `anchored_round`, margin | `rune/anchor` | ef205a9 |
| Stick to bottom and anchoring | done: settle offset, follow bit, anchor scan, tail gap; spring-decided shrinks flagged | `rune/stick` | 32937f8 |
| N-child flex line | one forward line, up to 4096 children | `rune/line` | ce2410c |
| Native font measurement | static TrueType, Latin clusters, kerning and contextual substitutions for the eleven sample styles | `rune/font` | 4074c5e |
| Unicode measurement | optional cluster fallback, glyph zero or strict rejection, combining marks and glyph offsets, adopted at 69819b0 | `rune/font/unicode.kn` | eb958ce |
| Greedy line breaking | shaped atoms with regular, explicit and emergency breaks | `rune/greedy` | 5f912a7 |
| Unicode line breaks | strict Rune opportunities on UTF-8 paragraphs, opt-in [desktop mapping](rune-needs/README.md#unicode-line-breaks) | `rune/linebreak` | a5c1fd5 |
| SVG path data | Partial. SlopLang compiles 63 controls and 19 provider files, blurs alpha and premultiplies brand pixels. SlopLang renders solid and gradient fills, samples masks and packs device rasters. SlopLang draws round control strokes and hairlines. Cairo presents the color surfaces and tints alpha masks. | `rune/svg` | local |
| Markdown blocks | Partial. Paragraphs, headings, rules, code, nested quotes, tables, lists and read-only task states in saved messages and live replies. List items support additional paragraphs, ATX headings, nested lists and code. List padding and code indentation use physical tab stops through quote prefixes. Quotes and tables inside items and bidirectional tables remain open. | `rune/markdown` | local |
| Virtualized list window | flat visible and overscan ranges and spacers | `rune/virtual` | de65d6f |
