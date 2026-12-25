# Desktop Rune checks

Run `kern/rune-needs/check` from P3. It uses [the build guard](../../bin/guard)
and [the shared Kern checkout](../env.sh). It needs `slop-cross` or `kern-cross`, its solver,
Python 3.11 or later and qemu-aarch64-static. The Rust product and the
existing [desktop implementation](../desktop) stay in place.

`kern/rune-needs/check --rust` first recaptures the reference answers without
changing any fixtures. It needs the locked Rune source under Cargo's Git
checkouts. Cargo builds the desktop tests offline and identifies the exact
libraries to link, even if the target contains several versions. To reuse
a separate build, set `P3_DESKTOP_DEPS` to a debug/deps directory with a
single build of each dependency. The check uses synthetic inputs and opens
no windows.

### Check the desktop inventory

The replay compares the [survey](survey.py) with [usage.txt](usage.txt)
after checking the Rune revision in Cargo.lock and the local checkout.
To review changes, set `RUNE_ROOT` to that checkout and run the following
from the repository root.

```sh
python3 -B kern/rune-needs/survey.py "$RUNE_ROOT" | diff -u kern/rune-needs/usage.txt -
```

Review the sample and other desktop counts separately. A new reference
probe can exercise a method that the application never calls. Update the
[feature mapping](../rune-needs.md) for new application requirements before
regenerating the inventory.

## Results on both CPUs

The [replay](replay.py) ran on Linux x86-64 and ARM64 under QEMU. Public
Kern pins Rune 6310d14246e7dc3955f74990ef5604388c18e086 and Taffy 0.15.0.
The Rust desktop locks Rune 30b9bd61eef04f10d510a97c65446ed38aa895b8
and Taffy 0.15.1. The seven layout and font captures matched at both pins
on these inputs. Grapheme targets differ with the Unicode dependencies.
The pins also differ in [other behaviors](../rune-needs.md).

| Shared Kern commit | Rust reference and frozen coverage | Extra cases per CPU |
| --- | --- | --- |
| ce2410c, rune/line | rune-taffy LayoutStore, 3000 lines with 13563 child sizes and origins, exact binary32 digest | 4 boundary rows, 14 malformed requests |
| 4074c5e, rune/font | rune-text layout_rich, 32 runs with exact cluster ends, glyph IDs and binary32 advances, 286 greedy paragraphs | 7 synthetic runs, 37 invalid requests, 1089 single glyphs, 107811 pairs and 697 labels |
| eb958ce, rune/font/unicode.kn | 48 shaped runs across two family orders, 22 combining-mark wraps | 12 synthetic runs, 18 invalid requests and a missing fallback control |
| 5f912a7, rune/greedy | rune-text layout_rich_with, 14 strings at 11 widths in each wrap mode, 308 paragraphs | 4 boundary paragraphs, 9 malformed requests |
| a5c1fd5, rune/linebreak | 122867 scalar flags, 1044 wraps, 450 also measured from Inter | 8 boundary paragraphs, 26 rejections and 2 shaping errors |
| 8e85897, rune/grapheme | rune-edit, 28742 caret positions under Unicode 17 and 29047 under 18, 1368 TextEdit results per version | 13 boundaries and 20 rejections |
| 57e1ddd, rune/bidi | Parley Analyzer and Rune layout_rich_with, 7601 paragraphs, 315 measured layouts and 534 visual lines per pin | 12 controls, 27 rejections, 4 mutations and 20000 optional stress cases per pin |
| 5dd91ec, rune/bidi_hit | both pins, 2624 carets, 24707 hits, 15456 directed selections | 49 refusals, 4 mutations and 400 optional stress layouts per pin |
| ac6cb04, rune/rtl | both pins, 15024 exact glyph layouts plus 1060 symbol fallbacks per pin | 15 malformed cases, 6 mutations, 338 geometry queries per profile and 49656 optional stress layouts per pin |
| 7b08811 and 9b32e59, rune/rtl_wrap | both pins, 714 measured layouts, 1623 rows and 153064 editing queries per pin | 20 malformed requests, 19 fallback controls, 13 mutations, Hebrew controls and optional stress with 600 editing layouts and 14001 punctuation layouts |
| e187492, rune/rtl_nav | both pins, 103 layout requests, 41318 key sequences and 125740 transitions per pin | 28 refusals, 5 fallback cases, 9 mutations, signed x restore and 110269 optional stress transitions per pin |
| 9059061, rune/rtl_nav hard breaks | frozen Kern results for both profiles, 441 layouts and 315534 transitions per profile | optional stress replay checks x86-64 against emulated ARM64, including empty paragraphs |
| 87a4417, rune/visual | 78012 steps per pin with the measured layout, 62664 also from native Inter measurement and wrapping | 8 controls, 40 rejections, 4 mutations and 8 unsupported shaping inputs per pin |
| be20e7c, rune/word | both pins, 34640 positions and 14976 chords by default, 77652 positions and 39728 chords with the dictionary and ICU corpus | 10 boundary controls, 26 rejections and 3 law mutations |
| 8dd0cb57, rune/word | both pins across Linux, macOS and Windows key rules, 103920 positions and 44928 chords per CPU with the default fixtures | 15 boundary controls, 29 rejections and 3 law mutations |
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

## Unicode line breaks

Use the opt-in `rune/linebreak` path for paragraphs that currently pass
through [shaped_span and wrap_lines](../desktop/src/text.kn). It leaves
existing font and greedy records unchanged. Both Rust pins use strict
Parley line analysis with the Chromium override. P3's icu_segmenter 2.4.0
and the public pin's 2.3.0 returned identical V1 data, soft flags and
wrapped ends on the checked inputs. Unlike caret motion, line analysis
needs no Unicode version argument.

1. Use the include order from `rune/linebreak/linebreak.kn`. The desktop
   already includes greedy. Omit the stream driver and its two buffers.
   For plain text, copy the complete paragraph from `ar[s,s+n)` into
   `lb_text`. Preserve paragraph context across font and cache boundaries.
2. After `shape`, set `lb_atoms[i].end = atoms[i].stop - s` and copy
   `atoms[i].advance`. Keep whole graphemes, ligatures and CRLF together.
   Use the same 16384 units per pixel as the current width limit.
3. Call `lb_analyze(n)`. A negative result means the paragraph requires
   dictionary segmentation. Otherwise pass its return value as the
   second argument to `lb_project(n,scalar_count,atom_count)`. Copy
   `lb_softs[i]` and `lb_kinds[i]` over the provisional atom flags.
   This replaces the per-run space, hyphen and Han heuristics in the
   plain-text path. Keep computed flags out of the reusable run cache.
4. Keep the existing greedy loop and `note_line` for line extents. Use
   mode 1 when the source requests emergency wrapping. If only byte ends
   are needed, `lb_paragraph(n,atom_count,limit,mode)` runs all three
   steps and returns a count. Add `s` to each `lb_ends[i].stop`.
   Keep the current path for inline boxes and synthetic padding atoms
   that have no distinct range in the original text.

For example, `漢字、` with three equal advances and room for two atoms
breaks at local bytes 3 and 9. The closing comma stays with the second
ideograph. Run the shared `rune/linebreak/shape.kn` example for a single
family or use separate shaped atoms for scripts the font path cannot
measure.

The checks use 58 inputs, nine widths and both modes. They cover CJK
punctuation, ASCII punctuation, spaces, negative numbers, hyphens, marks,
CRLF, explicit separators, zero width spaces, joiners, flags and emoji.
The 450 native Inter layouts are a subset of the 1044 comparisons. They
include missing Han using glyph zero. A marked Han base missing from
Inter and emoji outside the supported shaper both reject. A separate
`rune/linebreak/corpus.py` replay checked 533027 flags from local ICU
test strings and seeded mixtures on both targets against both probes.
Changing the space, hyphen-digit, U+2029 or combining-mark rule caused
E34 on each CPU.

Bound each request to 65536 UTF-8 bytes and at most that many atoms.
Malformed records and splits inside a scalar, CRLF or mandatory line
atom fail the task. The stream also rejects dictionary runs. The
single-family shaping example accepts at most 4096 bytes. This work
does not add font coverage, discretionary hyphen rendering, bidi,
pretty wrapping, mixed wrapping policies or desktop wiring.

## Field editing

The [live editor](../desktop/src/input.kn) uses `gb_seek(size,focus,18)`.
Use the same version for the form
fields. P3 locks unicode-segmentation 1.14.0 and icu_properties 2.4.0.
Kern's Rune checkout uses 1.13.3 and 2.3.0, so its reference uses 17.
For example, after a Devanagari virama and ka (U+094D U+0915), Left
moves from byte 6 to 0 in P3 and to 3 at the shared pin.

Follow `rune/grapheme/keys.kn` for the includes and buffers. Copy the
whole UTF-8 field to `gb_text`. Use a scalar boundary for the focus.
After the call, pass `gb_stops[0].previous` or `.following` to
`field_move` for Left or Right. Preserve the anchor and Shift flag.
For an empty selection, pass `.backspace` or `.following` to
`field_edit` for Backspace or Delete. For example, after an ASCII
letter with a combining acute accent, Left crosses both scalars and
Backspace removes just the accent. Use the edit range to change the
buffer. Font clusters can span several editing stops.

The check replays frozen targets for both versions. With `--rust` it
also links the shared probe against P3's locked rune-edit and rune-text.
It checks every scalar's pictographic flag and all Unicode 18 targets,
then runs Left, Right, both Shift variants, Backspace and Delete from
228 collapsed carets on Linux without layout. The shared pin was also
recaptured separately with its own locked dependencies. Inputs include
CRLF, flags, emoji sequences, combining marks, Indic conjuncts, Thai,
Hangul, Arabic and Hebrew. Flipping regional indicator parity, changing
the CRLF rule and removing the Unicode 18 linker rule each failed a
strict law with E34 on both targets.

Each request validates up to 65536 bytes and scans the prefix. Larger
fields need a different buffer strategy. Splitting at arbitrary offsets
can change the result. The stream rejects malformed UTF-8, carets inside
a scalar, invalid versions, truncated input and requests beyond 131072.
Visual bidi movement, pills, multiple carets and IME composition remain separate.

## Bidirectional plain fields

Use shared `rune/bidi` with **version 18** for the desktop pin. This is
a new analysis and visual-order interface. The existing editor still
uses its current navigation and rendering. For one field layout, keep
the original logical UTF-8 bytes and the editor's byte offsets.

1. Use the shared `rune/bidi/bidi.kn` include order. Reuse the current
   field cluster imports, grapheme scanner, `gb_text` and `gb_stops`.
   Add the data, rules, layouts, storage and procedures. Skip the replay
   header, request buffer and main.
2. Before measuring the plain field, check `0 <= n <= 65536`, copy
   `ar[s,s+n)` with `copybytes(gb_text,0,ar,s,n)`, then call
   `bd_analyze(n,0,18)`. This supplies automatic base direction. Modes
   1 and 2 force LTR and RTL. Keep a single analysis across soft wraps.
   A single Parley layout uses one base even through a newline. Submit
   separate slices for independent paragraphs, rebasing offsets by `s`.
3. Read `bd_size[0].base` and the logical scalar levels in `bd_levels`.
   Use them for direction-aware shaping. Until that exists, keep the
   current fallback for runs the font path cannot shape. Do not pass
   a reversed string into [shape](../desktop/src/text.kn).
4. Use the untrimmed ends at `note_line` in the same
   [text pass](../desktop/src/text.kn). Set `bd_lines[row].stop` to
   `atoms[stop-1].stop - s` when stop is positive, otherwise zero.
   Preserve trailing spaces and hard breaks. Keep CRLF together. Use
   `wrap_stop` to land on shared font and grapheme edges. After the
   final line call `bd_order(lines)` with the number of rows returned by
   `wrap_mode`. A final newline can repeat the last end for its empty row.
5. Iterate `bd_runs[0..bd_size[0].runs)` in visual order and read
   `row,first,last,level`. For each offset from zero to `last-first-1`,
   `bd_index(first,last,level,offset)` returns a logical index into
   **bd_atoms**, separate from the desktop's measured atoms. Join by
   byte range `[s+start,s+stop)`. Keep each shaped cluster intact.
   Odd levels traverse from the high logical end. The
   [pointer path](#mixed-direction-pointer-and-selection-geometry)
   also resolves the leading and trailing edges. The
   [visual line](#visual-line-navigation) x helpers
   still require LTR geometry.

The limits are 65536 bytes, 65537 rows, 125 explicit levels, bracket
depth 63 and 262144 sequence visits. Validate the size before copying.
A grapheme takes its first scalar's level for the visual walk. Scalars
retain independent levels for shaping. This check covers logical
ordering and direction. See the separate checks for [glyphs](#mirroring-and-arabic-joining)
and [geometry](#mixed-direction-pointer-and-selection-geometry).
Desktop wiring, pills and IME remain open.

The [replay](replay.py) links the desktop's Parley engine, rune-text,
rune-core, ICU properties and unicode-segmentation for `--rust`.
The public probe also ran against Rune 6310d14. Both engines use
parley_data 0.12.0 for bidi classes. A first pass using ICU's own class
map failed on U+05C8. In `X\u05C8Y` both analyzers give levels 0, 1, 0,
but the desktop grapheme starts are bytes 0 and 3 and the older version
also starts one at byte 1. The shared test freezes each profile separately.
Rune's measured line and visual cluster captures use embedded Inter at
16 px, scale one, system fonts off, no pretty wrapping, and unwrapped,
44 px and 80 px widths. They compare actual byte intervals and direction
from each line's visual clusters. The analyzer-only cases compare base,
all scalar levels and grapheme starts. Every walk checks coverage and
maximal same-level runs per row.

For a longer comparison, pass both pinned probe paths to the shared
`rune/bidi/test_bidi.py --rust17 EXE17 --rust18 EXE18 --stress` with the
Kern root on PYTHONPATH. This adds 20000 seeded separator and formatting
control cases per version. Both targets matched all of them. The first
stack-based pairing missed 246 cases per pin. Parley joins a run ending
in an isolate to the next same-level run starting with PDI, even after
a separator clears the stack. The shared regression and the visit
limit cover this behavior.
The ten solver laws cover the pure decisions. Four changed decisions
must each produce E34. The task loops rely on differential testing.

The seven upstream tests selected by `cargo test --locked --offline
-p rune-text --lib --no-default-features --features embedded-fonts
-- bidi` passed on the shared pin. For that test build the source export
needs the pinned Geist files from www and site. The probe itself only
needs the embedded fonts.

## Mixed-direction pointer and selection geometry

Use `rune/bidi_hit` with version **18** when measured plain text is
available. The host still owns focus, editing, scroll offsets and clip
rectangles. This milestone leaves the current desktop path in place.

1. Follow `rune/bidi_hit/hit.kn` for imports, reusing the existing
   grapheme and bidi scratch once per task. Omit the stream driver.
   [visual_atoms and visual_lines](../desktop/src/navigation.kn)
   already describe the units and untrimmed stops the adapter needs.
   Supply `bh_atoms[i].stop` and `.width` from the logical grapheme end
   and binary32 advance bits. A ligature needs its measured shares.
   The source slice starts at `ntext_s[hit]`. Keep all bytes relative
   to this slice including both bytes of CRLF.
2. For each `bh_lines[row]` set `stop` and the binary32 bits of
   `origin,advance,top,bottom,y0,y1,newline`. Use the aligned left
   edge, full untrimmed width, block bounds, enclosing content bounds
   and explicit newline width (one quarter of ascent plus descent).
   Include the empty row after a terminal break. Use zero newline
   width for other rows. Copy the original bytes to `gb_text` before
   calling `bh_prepare(n,mode,18,count,lines)`. Mode 0 is automatic,
   1 is LTR, 2 is RTL. Reflow after changes to direction, shaping,
   width or the shared buffers. Do not reuse the LTR cache as a bidi
   geometry cache.
3. In [pointer_byte](../desktop/src/geometry.kn) retain picking,
   clipping and `field_frame`. Pass local pixel coordinates directly to
   `bh_hit` before rounding to a row. For the existing 64ths input use
   `f32(x-snap(nfx[hit]))/f32(64)` and
   `f32(y-snap(nfy[hit])-field_origin)/f32(64)`. Include the horizontal
   inset once in the row origin. Pass the caret stroke as f32 pixels.
4. Use `bh_result[0].at` and `.side` for the return byte and `hit_side`.
   [place_caret](../desktop/src/live.kn) already preserves the anchor
   on extension and resets the preferred column. A double click can
   use `.before` when nonnegative for [word_stops](../desktop/src/input.kn).
   That cluster can differ from the insertion byte at a direction seam.
5. For painting call `bh_caret(carets[r],visual_side[r],stroke)`.
   Use the returned row and rectangle. The same-row visual neighbors
   include affinity and return -1 at either edge. Call
   `bh_select(anchors[r],carets[r])` and paint exactly that many
   `bh_boxes`, translating each rectangle back into the clipped frame.
   A contiguous logical selection can have gaps on screen.

Validate measurement support before entering the task. The limit is
65536 bytes, 65537 rows and one measured advance per grapheme. Keep
the existing long-field and unsupported-font handling. The API refuses
interior grapheme bytes, invalid geometry and inconsistent layouts.
Valid scalar offsets inside a grapheme need a caller policy before
placement. This geometry assumes contiguous visual advances. It does
not implement Arabic shaping, new font coverage, inline objects,
justification, cross-row arrow policy, IME or live pointer delivery.

### Mixed-direction replay

`kern/rune-needs/check --rust` builds the probe against the desktop pin
and replays both frozen profiles. The public test also ran with both
fresh probes using `rune/bidi_hit/test_hit.py --rust17 EXE17 --rust18
EXE18 --stress` and the Kern root on PYTHONPATH. Both pins returned
identical bytes on the default corpus. The inputs store logical
measurements from Rune's embedded Inter path, never visual ordering
or hit answers. TextFlow caret, hit and visual_line, visual_step and
range_boxes provide the answers. Rectangle coordinates compare as
binary32. Each profile checks 134 layouts and 213 rows on both CPUs.

The seeded extension first found 28 mismatching layouts involving
tabs. Rune shapes each tab as a space before bidi resolution. Applying
the substitution during preparation preserves the source offsets.
Of 400 layouts per pin, 398 matched all 7852 placements, 68238 hits and
48148 selections. Two layouts split a trailing space and U+200C into
separate shaping clusters. The test requires refusal because the split
would expose an interior grapheme byte. The nine strict laws cover
integer decisions and all four mutants returned E34. The task loops
and floating-point arithmetic rely on differential replay.

## Mirroring and Arabic joining

Use the opt-in shared `rune/rtl/rtl.kn` for **one unwrapped plain
paragraph**. The desktop still uses its current faces and text path.
The reference explicitly registers Noto Sans Arabic Regular and Inter
Regular in that order. It measures Rune with these faces, without
system discovery. This does not imply that a stock desktop loads Noto.

1. Select this path before [shape](../desktop/src/text.kn) splits a
   paragraph into cached spans. Start with regular weight 400, integer
   sizes 1 through 1024 pixels and 1 through 4096 valid UTF-8 bytes.
   Keep a separate two-face bank. The standalone task uses local slots
   0 and 1 and shares names with the existing font reader. For an
   in-process adapter, reuse the reader once and remap **all** slot
   references, including the GPOS indices. Leave the four desktop slots
   intact. Check both font hashes before enabling this path.
2. Copy the original bytes from `ar[s,s+n)` to `gb_text`. Call
   `rt_shape(n,mode,18,pixels)` with mode 0 auto, 1 LTR or 2 RTL.
   Handle any nonzero result by retaining the existing whole-paragraph
   fallback. Status 1 means unsupported text, 2 a missing or unsupported
   symbol, 3 an unsupported cluster and 4 a shaping or font limitation.
   Never stitch a partially shaped run back into a joining sequence.
3. On success, read `rt_result[0].clusters` visual records and
   `rt_result[0].glyphs` glyphs. Each cluster consumes `count` glyphs.
   Keep its face, source range and all glyphs including dots and
   zero-advance marks. Draw at pen+x and baseline+y, advancing by the
   glyph width. Offsets and advances are binary32 bits. Add `s` to the
   source byte offsets only when indexing the desktop arena.
4. For [pointer geometry](#mixed-direction-pointer-and-selection-geometry)
   sort by start, then copy each relative `stop,width` pair to
   `bh_atoms`. Supply the actual aligned origin, band and full advance
   for one line with zero newline width. Call
   `bh_prepare(n,mode,18,rt_result[0].clusters,1)`. Recompute on edits
   or changes to the faces, size, direction or profile. The test checks
   338 caret and hit queries per profile against the grapheme boundaries.
   It uses a synthetic band. The earlier pointer replay remains the
   independent coordinate comparison.

### Glyph replay and limits

The comparison needs the static font at
`/usr/share/fonts/noto/NotoSansArabic-Regular.ttf` or `RUNE_RTL_FACE`
pointing at identical bytes. Its SHA-256 is
`bdff3e5659d67e67def05b33f749683b9376ae819d65d3dd62ac4640b3aaef48`.
Inter Regular comes from each Rune pin. No font is vendored here.
`kern/rune-needs/check --rust` links a new probe to the desktop pin and
checks the frozen results on both targets. The shared README describes
the first probe build. For the extended comparison run from P3 with
both executables, using the same font and the source export for Inter.

```sh
. kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export RUNE_ROOT="$HOME/.cache/p3-agents/rune/r6310"
probes="$HOME/.cache/p3-agents/rune/work/rtl"
PYTHONPATH="$KERN_TREE" bin/guard python3 -B -m rune.rtl.test_rtl \
  --rust17 "$probes/ref17" --rust18 "$probes/ref18" --stress
```

The two Rust pins agree on the tested glyph records, including signed
zero. For each pin and CPU, the 15024 exact default results comprise
36 bases, all 1296 pairs, 10368 single-mark pairs, 2592 pairs with ZWJ
or ZWNJ, 432 edge controls, 252 layouts and 48 symbol cases. Stress
adds 46656 triples and 3000 mixed layouts. The 554 mirrored scalars
share 428 scalar replacements. Of 1108 requests across two directions,
1060 explicitly fall back. The two faces cover both directions of ten
pairs and eight further even-direction symbols. The newer ICU data
adds 16 mirrored scalars and changes U+221D. These differences are
outside the common substitution set.

The Arabic path accepts U+0621 through U+063A and U+0641 through
U+064A with one U+064B through U+0652 mark and an optional joining
control. It handles Noto's decomposed dots, lam with alef, and paired
advance and x adjustments after reh or zain. Tatweel changed ordering
in isolated tests. Mixed mathematical operators changed run spacing.
Both remain on fallback, as do arbitrary mark stacks, Latin or Hebrew
letters, Persian extensions, isolates and hard breaks. Other fonts,
rich spans, rasterization and real desktop delivery
remain open. Twelve strict laws check integer decisions. Four law
mutants failed with E34. Two task mutants changed a mark anchor and
a contextual form. Font parsing, loops and floating-point operations
are tested by replay.

## Latin accents and hard breaks in mixed fields

Shared Rune `9cf92a7` adds flag 8 to the existing two-face field
preparation. It builds on hard-break support in `d72d156`, `9059061`
and `becc818`. Keep the verified read-only Noto Sans Arabic Regular
and Inter Regular bank. No new assets, system font discovery or
text normalization are needed.

| Last argument to `rw_prepare` or `nv_prepare` | Hard breaks | Latin accents |
| --- | --- | --- |
| 0 or 1 | LF | Off |
| 4 or 5 | LF, CR, CRLF, U+2028, U+2029 and empty text | Off |
| 8 or 9 | LF | On |
| 12 or 13 | All five and empty text | On |

The odd choice in each row enables emergency wrapping. On the
desktop mixed-field path using `nv_prepare(n,0,18,14,width_,5)`,
use 13 to enable accents. Keep the original field eligibility checks
and invalidate cached geometry when flags change. All paint, click,
selection and key operations must use this one preparation. Respect
the 4096-byte field and 512-grapheme Inter run limits. Discard the
entire result on nonzero status.

For `ب e\u0301\r\nx\u0301` the valid stops are 0, 2, 3, 6, 8 and 11.
A composed e acute uses one glyph spanning the original three bytes.
The x and acute use two glyphs and one editing atom. Draw the mark
from the pen after the base advance. Keep the supplied signed offsets.
End on the first hard row stops at byte 6. The CRLF is one zero-width
atom. No operation may place focus inside that pair. Empty fields
keep Rune's space metrics with a single editable position at zero.

The accent path covers 205 precomposed letters and 177 canonical
pairs on ASCII letters. Inter's mark anchors handle a single remaining
grave or acute, including dotless j. U+0149 has no reviewed glyph.
Other uncomposed Latin marks, stacked accents, Hebrew, tabs, isolates
and substitutions spanning editing atoms still require fallback.
These checks cover plain layout and editing geometry. They do not
exercise a desktop window, raster output, IME or text transfer.

### Reproduce the comparison

The [replay](replay.py) runs both frozen profiles on x86-64 and
emulated ARM64. `--rust` rebuilds the desktop probes. Adding
`--rtl-stress` runs the neighboring-letter sweep. The verified
command used the existing desktop dependency cache.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
P3_DESKTOP_DEPS="$HOME/.cache/p3-agents/desktop/target/debug/deps" \
  kern/rune-needs/check --rust --rtl-stress
```

For direct full-record comparisons use the hit and visual probes built
at both pins as described in the wrapped layout and keyboard sections.
The hit executable goes first. The original bytes go to each Rust
probe with only the emergency wrapping bit. The native tasks receive
all flags. The two editors keep separate soft End results.

```sh
. kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export RUNE_ROOT="$HOME/.cache/p3-agents/rune/r6310"
export PYTHONPATH="$KERN_TREE"
work="$HOME/.cache/p3-agents/rune/work"
probes=(--rust17 "$work/rtl_wrap/ref17" "$work/rtl_nav/ref17"
        --rust18 "$work/rtl_wrap/ref18" "$work/rtl_nav/ref18")
bin/guard python3 -B -m rune.rtl_nav.test_accents "${probes[@]}" --pairs
bin/guard python3 -B -m rune.rtl_nav.test_hard "${probes[@]}"
```

Each version on each target matched 872 accent layouts, then 340
fields with 713 rows, 4928 caret placements, 37464 pointer hits,
18776 directed selections and 184140 keys in 66528 sequences. The
sweep checked 11960 more layouts. The hard-break suite separately
matched 441 layouts and 315534 keys per version and target. The 36
strict wrap laws include seven new flag and letter rules. Five rule
mutations failed with E34. Replay detected two glyph mutations,
13 whole-field fallbacks and 24 invalid positions in the query and
keyboard interfaces.

## Wrapped RTL fields

Use shared `rune/rtl_wrap/wrap.kn` for plain multiline fields with the
[checked face pair](#glyph-replay-and-limits). It prepares painting and
editing in one call. The desktop has not switched to it. Enable only
where the entire field can use weight 400, scale one, start alignment
and Rune's default line height of 1.25 times the pixel size.

1. Branch before [shape](../desktop/src/text.kn) divides the text into
   spans. Initialize the separate two-face bank as above. Keep font
   bytes read-only and verify both hashes. The Inter substitution pass
   uses its own scratch records. Include the shared font reader,
   `FontCluster` and `font_clusters` only once. Never repurpose a live
   desktop face slot or discover extra system fonts. Copy `ntext_n[hit]` UTF-8 bytes
   from `ar` at `ntext_s[hit]` to `gb_text`. Keep editing positions
   relative to the slice. Use `rw_prepare(n,mode,18,pixels,width,1)` for
   wrap-anywhere, or 0 for ordinary wrapping. Use mode 0 auto, 1 LTR or
   2 RTL. Require integral size 1 through 128 and content width 1 through
   65535 pixels after subtracting left and right padding. Fall back
   before calling if these conditions fail or the text exceeds 4096 bytes.
2. A nonzero status invalidates the whole result. Codes 1 through 4
   match the single-line shaper. Code 5 covers empty text and missing
   line geometry. Keep the existing whole-field path for unsupported
   input. Do not draw a prefix, merge runs from separate layouts or
   reuse a stale caret index. Use separate preparations for independent
   paragraph directions.
3. On success `rw_reply[0].lines` includes an empty row after a final LF.
   Use `bh_lines` for byte stops, press bands and enclosing paint bounds.
   Update the field's height from the layout before computing scroll
   limits. For each row iterate `rw_order[first,last)` using the bounds
   and baseline from `rw_rows[row]`. Start each slot at its own x. Read
   `rt_clusters[slot.atom]` for the face, original byte range and count
   and draw consecutive `rt_glyphs` from `slot.glyph`. Decode coordinates,
   advances and offsets from binary32 bits. These clusters are logical.
   The slot sequence gives their visual order. Keep the original bytes
   and the entire index together or prepare again after scratch reuse.
   Reflow on edits, size, font, direction, width or wrapping changes.
4. In [pointer_byte](../desktop/src/geometry.kn) keep picking, clipping,
   scroll and short-field centering. Translate to the same content
   origin used for painting. With the horizontal inset in 64ths pass
   `f32(x-snap(nfx[hit])-inset)/f32(64)` and
   `f32(y-snap(nfy[hit])-field_origin)/f32(64)` directly to `bh_hit`
   with a pixel stroke. Skip the fixed-step row division and any
   second call to `bh_prepare`. Quantized row bands can have a pixel
   of overlap or gap. Keep `bh_result[0].at` and `.side` together,
   and use `.before` for the clicked cluster when present.
5. Preserve the selection anchor during a drag. Use `bh_caret` with the
   stored byte and affinity. Paint every box from `bh_select(anchor,focus)`
   translated and clipped in the same frame. Copy the active results
   before the next query. For [keyboard movement](#mixed-field-keyboard-movement)
   prepare this same layout through the navigation entry point.

With `بب بب بب` at 16 px, auto direction and width 40 the stops are 5,
10 and 14. Byte 5 upstream is near x = 14.048 on row 0. Downstream
it is at x = 40 on row 1. A hit at (16,23) returns byte 10 upstream
and cluster byte 9. Selecting [0,10) gives two boxes meeting at y = 20.
The integration check replays both affinities and every pair of
selection endpoints for each default layout.

### Mixed Arabic and Latin

Use the same multiline call for identifiers, paths and filenames.
Preserve punctuation, spaces and digits in the input. The shaper
groups by script, face and resolved level. In `سَلام AV.txt` the letters
of the filename come from Inter but Noto supplies the period. The
Arabic letter and its mark have one editing range. A change to the
filename can affect the entire line, including its RTL origin.

At 17 px, width 72, auto direction and wrap-anywhere, the two lines
end at bytes 11 and 17. A one-pixel caret at byte 11 upstream lands
near x = 35.841 on row 0. Downstream it lands at x = 72 on row 1.
A hit at (45,30) gives byte 13 downstream and clicked byte 12.
Selecting [0,13) paints x = 35.841 to 72 from y = -8 to 21 and
x = 24.413 to 46.709 from y = 21 to 49, rounded to three decimals.

The extension accepts printable ASCII, U+060C, U+061B, U+061F and
U+066A through U+066C alongside the existing Arabic subset. It leaves
isolates, tabs and stacked marks on fallback. For accented Latin and
CRLF use the [additional flags](#latin-accents-and-hard-breaks-in-mixed-fields).
Neither reviewed face covers the 27 Hebrew letters U+05D0 through
U+05EA. Both Rust probes returned glyph zero even though the advances
were positive. Inter runs longer than 512 graphemes and substitutions
combining multiple graphemes, such as the arrow in `a=>b`, return
status 4. The run bound limits substitution work before wrapping.
The unwrapped `rt_shape` entry point keeps its original repertoire.

### Multiline comparison

`kern/rune-needs/check --rust` builds the desktop probe from shared
`rune/bidi_hit/oracle.rs` and compares the new path against that pin
and frozen captures on both CPUs. Add `--rtl-stress` for the seeded
and punctuation batches against the desktop pin. The checked run
used these offline dependencies and the default guard slot.

```sh
P3_DESKTOP_DEPS="$HOME/.cache/p3-agents/desktop/target/debug/deps" \
  kern/rune-needs/check --rust --rtl-stress
```

For both fresh pins build the same probe as in shared
`rune/bidi_hit/README.md` for the first pin and with the desktop
`rune_text`, `rune_core` and `parley` libraries as in [replay.py](replay.py)
for the second. With those two executables in the local cache run

```sh
. kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export RUNE_ROOT="$HOME/.cache/p3-agents/rune/r6310"
probes="$HOME/.cache/p3-agents/rune/work/rtl_wrap"
PYTHONPATH="$KERN_TREE" bin/guard python3 -B -m rune.rtl_wrap.test_wrap \
  --rust17 "$probes/ref17" --rust18 "$probes/ref18" --stress
```

Per Rust pin and CPU the original and mixed batches matched 1314
layouts, 3152 rows and 340420 editing queries. The 754 new mixed cases
include 480 multiline layouts, 14536 carets, 98511 hits and 76940
directed selections. Rust measures line metrics, glyphs, visual origins
and editing results independently. Kern receives only fonts, input
bytes, options and queries.

The additional sweep covers all 10201 pairs of printable ASCII and six
Arabic punctuation characters after an Arabic prefix, then 3800 seeded
fields. Of these 13985 match the complete Rust layout. For the other
16 Rust shared an advance between graphemes. Each returned status 4
with zero counts. The replay identifies those cases from the Rust
glyphs. Twenty-three strict laws check the integer decisions. Ten pure
mutations failed with E34. Removing Inter kerning or changing the
aligned origin or paint bounds changed both layout and geometry.
Capacity checks cover 4096 LFs, 2048 wrapped Arabic letters, the 512
grapheme Inter limit and oversized runs. A short skipped query fails
even on fallback. Rasterization and desktop dispatch remain untested.

## Mixed field keyboard movement

Enable shared `rune/rtl_nav` only for the [reviewed wrapped fields](#wrapped-rtl-fields).
The Rust reference is Linux `TextEdit::key_in_on` on a single plain layout.
Keep **profile 18** for this desktop. Both profiles move horizontally
through the primary visual stops. At a row edge, step one grapheme in
the paragraph direction for the forward arrow. This can skip a shared
wrap byte when the caret already occupies it.

1. Include the navigation rules and layouts from `rtl_nav/nav.kn`
   above the task, plus its storage and motion procedures inside.
   Keep one copy of the field, visual and wrapped font helpers.
   Call `nv_prepare(n,mode,18,pixels,width,1)` in place of `rw_prepare`
   on the opt-in path. This builds the same paint and hit buffers.
   Respect every nonzero status before touching the editor. Do not
   remeasure an unsupported suffix or reuse another field's layout.
2. In [edit_key](../desktop/src/input.kn) keep word dispatch first.
   Route action 1 units 0, 1 and 4 through 13 to this path **before**
   the existing split between `adjacent` and `visual_key`. Restore
   `nv_set(anchors[r],carets[r],visual_side[r],goal)`. Pass grapheme
   boundaries relative to the current field. Call
   `nv_move(unit,code%10)`. Copy all four fields from `nv_state[0]`
   together and end the typing run. No text or history change is needed.
3. Store goal as unsigned binary32 bits. Convert the desktop free value
   -1 to 4294967295 on entry and back on exit. Preserve the sign bit
   of negative x values on overwide RTL lines. The desktop
   [handover](../desktop/src/editor_transfer.kn) now preserves the sign
   separately from the magnitude. Do not truncate the bit pattern or
   treat every negative x as free. Clear the goal after pointer
   placement, edits or changes to the coordinate frame.
4. In [visual_query](../desktop/src/navigation.kn) save the result of
   `bh_caret(focus,side,f32(0))` for actual row and x, then call
   `nv_strict(0)` and `nv_strict(1)`. Each overwrites the hit scratch.
   Read `nv_landing[0]` after each call. A missing neighbor is
   (-1,-1,free). These queries observe affinity. Normal vertical keys
   start from downstream, preserve preferred x through short rows and
   keep the prior side only with Shift. Paint the updated focus and
   every rectangle from `bh_select(anchor,focus)` in the field frame.

The [desktop adapter](../desktop/README.md#mixed-arabic-and-latin-fields)
handles dispatch, signed transfer, selection painting and pointer hits.
Run its desktop check separately. Mixed preedit, multiple carets and
cross-field movement remain outside this check. The single-direction
path retains its original interface.

### Reference differences and replay

At 17 px, auto direction, width 72 and wrap-anywhere, start
`سَلام AV.txt` at byte 0. End and then Home give these results.

| Rust pin | End | Home |
| --- | --- | --- |
| 6310d142, profile 17 | byte 11 upstream on row 0 | byte 0 |
| 30b9bd61, profile 18 | byte 11 downstream on row 1 | byte 11 |

The first uses the current affinity to choose the source row and
preserves a soft End upstream. The second always uses downstream
for these line edges. Their fixed captures differ after 8672 keys,
including 3035 changes to selection geometry. Keep both digests.

The [guarded replay](check) runs the frozen comparisons for both pins.
Use `kern/rune-needs/check --rust --rtl-stress` for a fresh desktop
capture with all seeded cases. The hard-break comparison needs the
selection fix and probe arguments from shared Kern `becc818` or later.
The runner links the hit and visual probes against the locked desktop
Rune revision `30b9bd61eef04f10d510a97c65446ed38aa895b8`. It invokes
the following command from the Kern root with `RUNE_ROOT` pointing
to that Rust checkout and the two temporary executables in order.

```sh
python3 -B -m rune.rtl_nav.test_hard --rust18 "$bidi_hit" "$visual"
```

Kern sets flag 4 to split at CRLF, CR, LF, U+2028 and U+2029, including
an empty final row. Rust takes the original UTF-8 and emergency wrap
setting. Each Linux target compares layout records, carets, pointer
hits, directed selections and key sequences directly with profile 18.
Profile 17 uses the shared Rune captures. Both profiles also check the
record counts and digests. This catches a selection extending to the
wrong edge of a line between Arabic runs even if the line widths and
keyboard positions agree. The private runner requires an `18 live`
result because older versions can ignore the probe arguments.

For two fresh navigation captures build shared `rune/visual/oracle.rs`
as the locked example in
`rune/visual/README.md` at 6310d142 and link it as the visual probe
in [replay.py](replay.py) at 30b9bd61. Store the executables as
`ref17` and `ref18` in the directory below. The test passes both
reviewed font paths to each executable in its optional `--rtl` mode.

```sh
. kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export RUNE_ROOT="$HOME/.cache/p3-agents/rune/r6310"
probes="$HOME/.cache/p3-agents/rune/work/rtl_nav"
PYTHONPATH="$KERN_TREE" bin/guard python3 -B -m rune.rtl_nav.test_nav \
  --rust17 "$probes/ref17" --rust18 "$probes/ref18" --stress
```

On x86-64 and emulated ARM64 each pin matched 236009 transitions
in 92838 traces. This includes 300 seeded layouts and all accepted
chords on both sides of the shared byte. The probe observes the
editor's anchor, focus and affinity. It tracks the private preferred
column independently via `TextFlow::move_line` and checks subsequent
landings. It also compares row, actual x, both strict neighbors and
all selection boxes after every event. The fixed cases emitted 53086
boxes on profile 17 and 53413 on profile 18.

The 18 strict laws cover integer decisions. Six pure mutations must
fail with E34. Replay detects three changes to visual movement, goal
retention and soft End. Controls include truncated fallback input,
invalid UTF-8, invalid grapheme boundaries, nonfinite coordinates,
unsupported keys, restoring an overflowing RTL column and the limits
of 4096 LFs, 4096 traces per field and 64 keys per trace.

## Visual line navigation

Use shared `rune/visual` with policy **18** for the plain Linux editor.
The Rust desktop pin and the shared pin disagree at soft boundaries.
For `alpha beta gamma delta` in Inter Regular at 16 px, width 54 px,
End from byte zero lands at byte 6. The desktop pin uses downstream
affinity, so the caret draws on row 1 and Home stays at byte 6. The
shared pin keeps upstream affinity on row 0 and Home returns to zero.
Do not infer the policy from the font or from the byte offset.

1. Keep the shared field and grapheme imports in [build.py](../desktop/build.py).
   Add `visual/rules` and `visual/layout` above the task and
   `visual/storage` with the buffers. Include `visual/prepare`,
   `visual/geometry` and `visual/move` after the grapheme scanner.
   Include `visual/strict` for a nonmutating neighbor query. Omit this
   include in callers that only move the editor. The streams and
   reference files are for the check.
2. Capture the active draft's measured rows during
   [wrap_mode](../desktop/src/text.kn) at the same width, style, scale
   and wrap policy used for painting. Preserve the text in `gb_text`
   from `copybytes(gb_text,0,ar,s,n)`. For each cluster copy
   `atoms[i].stop - s` to `vl_atoms[i].stop` and `atoms[i].width`
   to `vl_atoms[i].advance`. The latter takes binary32 **bits**.
   The integer `atoms[i].advance` is for wrapping in 1/16384 px units.
3. Use the untrimmed stop passed to `note_line`. For each line copy
   `atoms[stop-1].stop - s` or zero if stop is zero to `vl_lines[j].stop`.
   Set `.origin` to the binary32 x offset in the field, normally zero.
   Include the empty final row after a hard break. Keep trailing spaces
   even when they hang outside the painted width. Never reconstruct
   cursor columns from the trimmed line width or the rounded paint log.
4. Before any other measurement reuses those buffers, call
   `vl_prepare(n,atom_count,lines)` once per reflow. Restore the draft's
   state with `vl_set(anchors[r],carets[r],side,goal)`. Store side and
   goal per field. Use 0 for downstream and 1 for upstream. A free
   column is -1 and a retained x is its binary32 bits. A pointer
   placement supplies its hit side and clears the column. Clear it on
   edits, word motion, select all and nonvertical keys too.
5. In [window.py](../desktop/window.py) send Up, Down, Home and End as
   keys 2, 3, 4 and 5 when the field owns navigation. Use the existing
   Shift bit. Route Ctrl+Home and Ctrl+End with modifiers 10 or 11
   before other Ctrl shortcuts. Keep popup and application commands
   ahead of field navigation. In [edit_key](../desktop/src/input.kn)
   pass action 1's motion and extension bit to `vl_move(unit,code%10,18)`,
   leaving units 2 and 3 to word editing. Read anchor, focus, side and
   goal together from `vl_caret[0]`, close the typing run, then reveal
   `vl_row(focus,side)` using the measured row heights. The caret's
   actual x from `vl_x(focus,side)` can differ from its goal. Movement
   does not write draft bytes or append an undo edit.
6. Use `vl_strict(0)` or `vl_strict(1)` for the separate affinity-aware
   layout query. A hit at -1 signals no neighbor. The editor's Up and
   Down use downstream geometry even with upstream affinity. At the top
   Up goes to zero and keeps x. Past the bottom Down goes to the end and
   releases x. Shift keeps the old anchor and vertical affinity.

The opt-in task validates at most 65536 UTF-8 bytes. The desktop's
larger arena needs a checked fallback for longer drafts. Reflow and
restore after any other user of the shared grapheme scratch space.
The replay uses a single left-to-right flow without pills, display
transforms or IME. Pointer routing, scroll integration and live window
behavior are outside this check.

Run `kern/rune-needs/check --rust` to recapture the desktop pin and
replay both profiles on both CPUs. The public `rune/visual/test_visual.py`
also accepts `--rust17` and `--rust18` for independent fresh probes. Both
pins used Parley 0.12.0 with embedded Inter, system fonts and pretty
wrapping off. The shared pin passed seven upstream Home and End tests.
The two fresh captures matched the same 31 measured layouts and their
respective frozen outputs from 26302 sequences each. The probe observes
the actual editor's selection and affinity, gets the rendered row and x
from TextFlow, and checks both strict neighbors after every event. Since
the preferred x is private, it tracks the expected value separately with
TextFlow's move_line and checks the editor's later landings. The first
replay caught a strict affinity mismatch on the empty row after a final
newline. Both pins land downstream there.

The direct native path uses one family and 4096 input bytes at most.
It matched 23 layouts. CR and CRLF, Unicode separators, tabs, emoji,
a zero-width control sequence and an Indic sequence are rejection cases
for this shaper. The measured layout path covers them. All eleven pure
laws passed. Changing soft line ownership, the version policy, Shift
affinity or column retention failed with E34 on both targets. The loops
and floating-point positions use differential checks.

## Word editing

Use the opt-in shared `rune/word` task for a plain, unmasked Linux field.
Its inputs and outputs are UTF-8 byte offsets in logical order. With the
caret at byte 2 in `foo.bar`, Ctrl+Right lands at 3, Ctrl+Shift+Right
selects 2 through 3, Ctrl+Delete removes that byte and Select Word
selects 0 through 7. Movement uses ICU, including Rune's tailoring for
periods and colons. Select Word uses unicode-segmentation. Pass **18**
for the desktop, including dictionary handling. Kern's own pin uses 17.

1. In [build.py](../desktop/build.py) keep the existing field key and move
   imports. Add `field/word`, `word/data`, `word/rules` and `word/layout`.
   Inside the task include the storage and procedures in the order in
   `rune/word/word.kn`, omitting its request, result and stream driver.
   The shipped storage accepts 65536 bytes. The desktop grapheme buffer
   is 1048576 bytes. Check before copying. For larger drafts, fall back
   to Rust or explicitly decline the chord until the word text, character
   (one extra sentinel) and run buffers have all been sized and tested
   together. Never cut at an arbitrary byte or word.
2. At initialization load the checked, sorted vocabulary once into
   `wd_lexicon` and call `wd_index(bytes)`. The shared offline export
   reads the locked ICU data. The check keeps it in disposable storage.
   Without a lexicon, adjacent complex-script scalars return -1 from
   `wd_seek`. Preserve the draft and selection on that result. Do not
   substitute a grapheme deletion. Select Word alone remains available.
3. In [window.py](../desktop/window.py) route Ctrl with Left, Right,
   BackSpace and Delete to `dispatch(key, 10 + shift)` with keys 0, 1,
   6 and 7 and no payload. Match before the Ctrl shortcut branches,
   after rejecting Alt and Super. Apply the same whitelist to the
   in-flight editor guard if input should continue while saving. Keep
   focus and popup ownership intact. The live packet already passes
   modifiers through. Raw 10 means cmd and ctrl, 11 also sets Shift.
   Raw 2 alone can mean line edge. The [Rust sample helper](../../desktop/src/samples/kern_reference.rs)
   maps only 0 through 3, so extend that mapping for 10 and 11 before
   using it for a window trace. These captures use real Rune KeyEvents.
4. In [edit_key](../desktop/src/input.kn) take one snapshot before mutation.
   Copy `copybytes(wd_text, 0, ar, ca[cell], size_)` and bind the result
   of `wd_seek(size_, b, 18)` where `b = carets[r]`. For action 1, units
   2 and 3 take `wd_stops[0].previous` and `.following` respectively.
   Clear `edit_run[r]` and pass the original anchor, focus, unit,
   `code % 10` and target to both existing `field_move` calls. Shift
   holds the anchor. Without Shift an existing selection collapses to
   its ordered edge. Select Word explicitly sets anchor and caret to
   `.start` and `.stop` at the hit position.
5. For actions 2 and 3 with unit 1, pass previous and following respectively
   as the destination into `replace_draft` instead of calling `adjacent`.
   Keep all four `field_edit` calls, arena bounds and `record_edit`.
   Both Shift variants delete the same range. A selection wins and needs
   no segmentation. With a collapsed caret and a nonempty deletion, Rune
   uses DeleteRun. Clear the old run before recording kind 2 to open a new
   deleting run. Ordinary grapheme edits keep their existing path.

The default check replays frozen answers for both versions. With `--rust`
it also rebuilds the desktop probe and checks the actual ICU property
export, dictionary and local test data. This needs the test data shipped
in the local icu_segmenter 2.4.0 crate. The two freshly linked probes
matched the frozen digests for 38826 positions and 19864 key results
each. Cases include decimals, paths, whitespace, CRLF, Hebrew quotes,
combining marks, flags, emoji with ZWJ, reversed selections and incomplete
Thai, Khmer, Lao, Myanmar, Chinese and Japanese dictionary prefixes.
The ICU dictionaries exported the same 495045 entries. Their iterators
can give different results. From byte zero of `ตามที่กล่าวมาแล้ว`,
Ctrl+Right lands at byte 15 with the shared pin and byte 9 with P3.
All eleven pure laws passed. Changing the decimal rule, flag pairing
or whitespace affinity failed with E34 on both CPUs.

Word commands are independent
one-step comparisons without layout. The Rust probe verifies the retained
prefix and suffix as well as the reported caret. No window routing,
undo trace, transformed display, protected fields or inline objects are
covered here. The public README gives the standalone two-pin replay.

## Native font measurements

The normal check uses Inter Regular, Medium and SemiBold from the locked
Rune checkout under Cargo's Git checkouts. It reads Liberation Mono Regular
from `/usr/share/fonts/liberation/LiberationMono-Regular.ttf`. Set
`P3_RUNE_MONO` to the same file elsewhere. [fonts.py](fonts.py) verifies
the four SHA-256 hashes before the desktop comparison. No font files are
vendored. The sample measurements use these static faces because the
desktop drops its bundled font guard before measuring the sample scenes.

[The desktop sampler](../../desktop/src/samples/kern_reference.rs) defines
eleven styles and 99 characters. For each style the check shapes the alphabet
and all ordered pairs from font bytes. It compares single advances bit for
bit and reconstructs the frozen [pair adjustments](../desktop/reference/fonts.kn)
with the sampler's two binary32 subtractions and 0.0001 cutoff. With
`--rust`, [desktop_fonts.rs](desktop_fonts.rs) also measures all 108900 runs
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
that order. Call `font_measure(4)` for each contiguous style run. For example, request
`(first=0, faces=3, weight=500, pixels=14.0, mono=0)` for a project name
and `(3, 1, 400, 13.0, 1)` for a code block. Supply binary32 pixel bits,
the byte count and the UTF-8 bytes. Mono inline code uses the original
binary32 product of 14 and 0.9. Weights 670 and 700 select SemiBold here.
Split hard lines for widest-line measurements and keep the desktop's own
`run_width` rounding. Carry cluster byte offsets back into the arena.
For regular wrapping use the [paragraph adapter](#unicode-line-breaks)
to derive the break flags across the whole text. Keep inline padding separate.

### Unicode and fallback

The [desktop](../desktop/src/faces.kn) adopted the Unicode path at
`69819b0`. See the shared `rune/font/unicode.md` for the additional
includes, initialization order and a runnable example.

* Initialize `unicode_mark_features()` once for each loaded face.
  For sans text, select the primary from slots 0 through 2 and the
  fallback from slot 3. Reverse that order for code. Record the selected
  indices in `unicode_faces` and select the primary last. Use
  `unicode_measure(4, 2, 0)` for a replacement glyph on an unmapped
  scalar, or 1 as the last argument to reject it. These family choices
  are an integration suggestion. The pinned Unicode test uses the two
  upstream font files described below.
* Keep caching the original byte range, width and greedy fields. Include
  font bank identity, family order and missing policy in the cache key.
  Retain `unicode_sources` and `unicode_glyphs` when drawing or recording
  fallback. Their glyph offsets are relative to the pen, with positive y
  down. A missing flag distinguishes glyph zero from LF.
* Bound requests to 4096 UTF-8 bytes, up to seven marks per base and eight
  static TrueType faces totaling 8 MiB. Preserve cluster boundaries when
  splitting runs. An incomplete base and mark combination rejects the
  request. Validate the supported subset before entering the task since
  a rejected stream terminates.

The [replay](replay.py) compiles the shared Unicode probe against the
locked rune-text, rune-core and Parley builds. Both pins produced identical
records with system discovery disabled and the same SHA-256 checked
Inter and IBM Plex Mono files. In each family order we compare 24 runs
including Latin marks, reordered and stacked marks, Greek, Cyrillic, a
standalone accent and missing Han glyphs. The comparisons cover UTF-8
cluster ends, selected face, glyph IDs, advances, total width and x/y
offsets. Signed zeros compare equal. Removing the only face with a double
acute makes the marked x fail. The combining-mark paragraph now matches
the other 22 greedy cases, bringing coverage through both font paths to
308 paragraphs. Mutations allowing partial coverage, ignoring strict mode
or composing across an equal combining class each failed a strict law
with E34 on both targets.

This covers a bounded left-to-right subset. The host still needs system
font discovery, full normalization, bidi, joining scripts, emoji sequences,
dictionary breaks, font variation, wide mono cells, rasterization
and atlas upload. Kerning across uncomposed mark boundaries and per-script
OpenType features remain open.

## Wiring still needed

* Feed measured bases and resolved bounds from [flex.kn](../desktop/src/flex.kn)
  to line_solve after subtracting parent insets. Lengths are in 64ths of a
  point, factors in 1024ths. One forward line accepts up to 4096 children.
  Keep cross-axis sizing, absolute positioning and alignment in the desktop.
* Adopt the [Unicode line break path](#unicode-line-breaks) after comparing
  wrapped heights and byte ranges in the desktop scenes. Keep the existing
  layout for inline boxes until their boundaries are mapped.
* Store field_shift per focused input. Pass the downstream cursor and a
  pixel-rounded stroke in 64ths of a device pixel. Apply field_reveal in
  128ths on each clipped scroll axis. Focus routing, preedit geometry,
  snapping and animated offsets still belong to the host.
* Replace the full conversation column only after checking scroll anchoring
  during streamed height changes. The flat index holds 262144 rows and
  rebuilds on height edits. It returns visible and overscan ranges and
  spacers. Key retention, sticky headers and deferred mounting remain open.
