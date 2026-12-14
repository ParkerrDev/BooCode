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
and Taffy 0.15.1. The four public captures matched at both pins. This
comparison covers only the inputs below. The two pins still differ in
[other behaviors](../rune-needs.md).

| Shared Kern commit | Rust reference and frozen coverage | Extra cases per CPU |
| --- | --- | --- |
| ce2410c, rune/line | rune-taffy LayoutStore, 3000 lines with 13563 child sizes and origins, exact binary32 digest | 4 boundary rows, 14 malformed requests |
| 5f912a7, rune/greedy | rune-text layout_rich_with, 14 strings at 11 widths in each wrap mode, 308 paragraphs | 4 boundary paragraphs, 9 malformed requests |
| 49d700e and 76da79e, rune/field_scroll | runtime/commit/text_layout.rs and runtime/scroll/edge.rs, 240 shifts and 120 deltas | 11 invalid requests |
| de65d6f, rune/virtual | el/virtual_list/window.rs and RowExtentIndex, 240 windows across 5 lists | 4 boundaries, 14 malformed requests |

Each suite checks external strict laws over the pure decisions. Task loops,
record I/O and floating-point results rely on differential tests. Invalid
records test the Kern boundary. In a separate negative control, changing
the flex freeze sign test, exact text fit, caret margin or inclusive row
end made the corresponding strict law fail with E34.

The private [pane table](reference/panes.kn) stores both binary32 fields for
36 children in 12 synthetic lines. The Rust LayoutStore probe used
[grid.rs](../../desktop/src/grid.rs) grow shares, four parent widths, a
six-point gap and synthetic bounds. The check also compares 17 x positions
and widths against the existing Rust [scene boxes](../desktop/reference),
rounded with the desktop's 1/64 point rule. It covers the workspace in all
three scenes plus the title and quick actions rows in both wide scenes.
It derives the brand widths from [the asset dimensions](../../assets/brand.rs)
and the row insets and gaps from [sidebar.rs](../../desktop/src/sidebar.rs).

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
