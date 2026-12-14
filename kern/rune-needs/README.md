# Desktop Rune checks

Run `kern/rune-needs/check` from P3. It uses [the build guard](../../bin/guard)
and [the shared Kern checkout](../env.sh). It needs kern-cross, its solver,
Python 3.11 or later and qemu-aarch64-static. The Rust product and the
existing [desktop implementation](../desktop) stay in place.

`kern/rune-needs/check --rust` first recaptures the reference answers without
changing any fixtures. It needs the locked Rune source under Cargo's Git
checkouts. Cargo builds the desktop tests offline and identifies the exact
libraries to link, even if the target contains several versions. To reuse
a separate build, set `P3_DESKTOP_DEPS` to a debug/deps directory with a
single build of each dependency. The check uses synthetic inputs and opens
no windows.

## Results on both CPUs

The [replay](replay.py) ran on Linux x86-64 and ARM64 under QEMU. Public
Kern pins Rune 6310d14246e7dc3955f74990ef5604388c18e086 and Taffy 0.15.0.
The Rust desktop locks Rune 30b9bd61eef04f10d510a97c65446ed38aa895b8
and Taffy 0.15.1. The five public captures matched at both pins. This
comparison covers only the inputs below. The two pins still differ in
[other behaviors](../rune-needs.md).

| Shared Kern commit | Rust reference and frozen coverage | Extra cases per CPU |
| --- | --- | --- |
| ce2410c, rune/line | rune-taffy LayoutStore, 3000 lines with 13563 child sizes and origins, exact binary32 digest | 4 boundary rows, 14 malformed requests |
| 4074c5e, rune/font | rune-text layout_rich, 32 runs with exact cluster ends, glyph IDs and binary32 advances, 286 greedy paragraphs | 7 synthetic runs, 37 invalid requests, 891 single glyphs, 88209 pairs and 697 labels |
| 5f912a7, rune/greedy | rune-text layout_rich_with, 14 strings at 11 widths in each wrap mode, 308 paragraphs | 4 boundary paragraphs, 9 malformed requests |
| 49d700e and 76da79e, rune/field_scroll | runtime/commit/text_layout.rs and runtime/scroll/edge.rs, 240 shifts and 120 deltas | 11 invalid requests |
| de65d6f, rune/virtual | el/virtual_list/window.rs and RowExtentIndex, 240 windows across 5 lists | 4 boundaries, 14 malformed requests |

Each suite checks external strict laws over the pure decisions. Task loops,
record I/O and floating-point results rely on differential tests. Invalid
records test the Kern boundary. In a separate negative control, changing
the flex freeze sign test, exact text fit, caret margin or inclusive row
end made the corresponding strict law fail with E34. Replacing the last
horizontal metric index with the metric count also failed with E34.

The private [pane table](reference/panes.kn) stores both binary32 fields for
36 children in 12 synthetic lines. The Rust LayoutStore probe used
[grid.rs](../../desktop/src/grid.rs) grow shares, four parent widths, a
six-point gap and synthetic bounds. The check also compares 17 x positions
and widths against the existing Rust [scene boxes](../desktop/reference),
rounded with the desktop's 1/64 point rule. It covers the workspace in
`chat-black`, `chat-light` and `compact-black` plus the title and quick
actions rows in both wide scenes.
It derives the brand widths from [the asset dimensions](../../assets/brand.rs)
and the row insets and gaps from [sidebar.rs](../../desktop/src/sidebar.rs).

## Native font measurements

The normal check uses Inter Regular, Medium and SemiBold from the locked
Rune checkout under Cargo's Git checkouts. It reads Liberation Mono Regular
from `/usr/share/fonts/liberation/LiberationMono-Regular.ttf`. Set
`P3_RUNE_MONO` to the same file elsewhere. [fonts.py](fonts.py) verifies
the four SHA-256 hashes before the desktop comparison. No font files are
vendored. The sample measurements use these static faces because the
desktop drops its bundled font guard before measuring the sample scenes.

[The desktop sampler](../../desktop/src/samples/kern_reference.rs) defines
nine styles and 99 characters. For each style the check shapes the alphabet
and all ordered pairs from font bytes. It compares single advances bit for
bit and reconstructs the frozen [pair adjustments](../desktop/reference/fonts.kn)
with the sampler's two binary32 subtractions and 0.0001 cutoff. With
`--rust`, [desktop_fonts.rs](desktop_fonts.rs) also measures all 89100 runs
using the locked rune-text and explicit font bytes with system discovery off.
Every complete width matched bit for bit before applying the cutoff.
The Rust replay used the P3_DESKTOP_DEPS override with the locked build.

The 17 [scene references](../desktop/reference) have 697 single-line labels
with wrapping disabled. The check compares all their text widths after Rune's
1/64 point ceiling and thousandth rounding. Of these, 41 truncate. For those labels
the adapter shapes shorter prefixes with trailing blanks removed and an
ellipsis, using the half-pixel fit allowance in Rune's
`runtime/commit/text_layout/elision/fitting.rs`. Two provider labels in
`clamped-light` have zero available width. Both keep the measured advance
of the ellipsis even when completely clipped. This exercises measurement
on the sample labels. General grapheme truncation and rich text remain open.

### Example for the desktop text pass

After sourcing [env.sh](../env.sh), run this from the P3 root to measure a
paragraph and print the exclusive byte ends 6 and 10.

```sh
. kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
font=$(printf '%s' "$HOME"/.cargo/git/checkouts/rune-*/30b9bd6/crates/rune/assets/Inter-Regular.ttf)
PYTHONPATH="$KERN_TREE" bin/guard python3 -B "$KERN_TREE/rune/font/wrap.py" \
  "$font" 16 40 "a red kite"
```

For [text.kn](../desktop/src/text.kn), load the four faces above once in
that order. Replace the advance and pair sum in `span` with one
`font_measure(4)` per contiguous style run. For example, request
`(first=0, faces=3, weight=500, pixels=14.0, mono=0)` for a project name
and `(3, 1, 400, 13.0, 1)` for a code block. Supply binary32 pixel bits,
the byte count and the UTF-8 bytes. Mono inline code uses the original
binary32 product of 14 and 0.9. Weights 670 and 700 select SemiBold here.
Split hard lines for widest-line measurements and keep the desktop's own
`run_width` rounding. Carry cluster byte offsets back into the arena.
For wrapping, pass the last three cluster fields to greedy with the width
in 16384ths of a pixel. Keep inline padding separate.

The task accepts up to eight static TrueType faces totaling 8 MiB and
4096 bytes per request. It handles Latin text, selected punctuation,
ligatures, contextual alternates and pair positioning. Reject or hand
unsupported runs to the Rust path, including missing glyphs, combining
sequences, bidi, variable fonts and unsupported scripts. Full Unicode
breaking, fallback selection, rasterization and atlas upload remain open.
The desktop still uses its frozen table pending integration by its owner.

## Wiring still needed

* Feed measured bases and resolved bounds from [flex.kn](../desktop/src/flex.kn)
  to line_solve after subtracting parent insets. Lengths are in 64ths of a
  point, factors in 1024ths. One forward line accepts up to 4096 children.
  Keep cross-axis sizing, absolute positioning and alignment in the desktop.
* Pass shaped atoms and real Unicode break opportunities from the desktop
  text pass to greedy_mark and greedy_break. Preserve byte ranges and group
  ligatures. The task handles up to 65536 atoms. Pretty wrapping, truncation,
  selection and shaping remain separate.
* Store field_shift per focused input. Pass the downstream cursor and a
  pixel-rounded stroke in 64ths of a device pixel. Apply field_reveal in
  128ths on each clipped scroll axis. Focus routing, preedit geometry,
  snapping and animated offsets still belong to the host.
* Replace the full conversation column only after checking scroll anchoring
  during streamed height changes. The flat index holds 262144 rows and
  rebuilds on height edits. It returns visible and overscan ranges and
  spacers. Key retention, sticky headers and deferred mounting remain open.
