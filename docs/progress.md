<a id="pbraincode-verification-record"></a>

# BooCode verification record

Earlier entries use the product and command names from the tested builds.
The [Rust goal](goal.md) continues on `rust-branch`. The [Slop port](../kern/README.md)
has a separate owner and branch, `slop-branch`. Both start at `ab312aa`
on the private remote. The original checkout was `9e51313`.
The [completion rule](goal.md#completion-rule) targets 100% with a minimum
of 99.5% overall and in each category. Completion is currently unknown
while the workflow inventory is being reconciled.
Checks refer to strixy on December 11, 2026 unless otherwise stated. This
inventory is still expanding. Only rows with a reproducible pass count.

As of December 14 the tables below list 42 top-level checks. After
checking the recorded inputs, `bin/goal` counts four verified, 37 partial
and one stale. The tables group many workflows together. They do not
measure a percentage of effort.

## C1. Account response limits, December 16

Rust revision `473b5ad` checks each account command pipe as soon as it
reaches byte 65,537. Either stream can now trigger the response limit
and the existing process group cleanup. The previous code waited for
both reads before checking the sizes. A writer that kept the other
pipe open caused the status request to time out after 15 seconds.

Run `bin/build-quiet provider-test`. On strixy the new fixture reproduced
the timeout with the cached library from `bb7d338`. The fixed version
accepted a valid status padded to 65,536 bytes alongside 65,536 bytes
of diagnostics. Sending one extra byte on either stream returned the
response limit error while the other pipe was still open. Normal sign-in
and sign-out then passed. The test uses a temporary home, a cleared
environment and a search path containing only the fixtures and Python.

All five provider session tests passed. The cached quiet run took 0.63 s
for Cargo and 3.06 s for the tests. Clippy with warnings denied, workspace
formatting, ShellCheck and the file inventory passed. Live provider and
Mac checks remain open. The separate port's `claude_status_flood` case
records the earlier timeout and needs a new comparison before integration.

## G13-statistics. Model charts and period totals, December 16

On strixy, Rust revision `863f4c3` adds an hourly or daily chart inside
each expanded model. Switching between Cost and Tokens keeps the same
model open when its position changes. An unpriced model shows processed
tokens. Cost charts leave gaps where activity has no price, and a reported
zero stays visible. Hover shows the period and the selected model's value.

The Day and Hour tables show cost and tokens together on both tabs.
Each period lists the active providers below the total. Previously only
the first six providers contributed to that total. The report reads the
provider and model series in one database snapshot. A partial cost counts
only priced reports.

Run `bin/build-quiet usage-test` on Omarchy. All eight checks passed.
The store fixture covers four ranges, seven active providers, two models
in one reply, identical names across providers, a missing report, an
unpriced day, a reported zero and a future reply. Offscreen Rune clicks
at 680 and 1420 pixels verified model selection through a change in order,
separate hover targets and the cost column on Tokens. A separate SQLite
check used one token per model per day for 257 models over 90 days.
All 256 displayed models had 90 points and each provider total included
all 257 tokens for its day.

Clippy with warnings denied passed for the core library and desktop test
target. Workspace formatting and the file inventory passed. The job used
idle scheduling, half a CPU, a 6 GiB memory limit and no swap. No installed
apps, public files or live accounts changed. The full suite and native Mac
checks remain open. Price estimates, cache savings, imported history and
live provider comparisons still need evidence. D4-C stays stale.

## Rust desktop Usage and the website, December 15

The desktop in `d375bc6` switches between Cost, Tokens and Limits with
C, T and L. On Cost and Tokens, Ctrl+Shift+1 through 4 change the period.
Use Command on Mac. The private window session saves only the chosen
metric and period for Usage. Older sessions default to Limits and 30 days.
The page reads the report again when opened.

`bin/build-quiet usage-test` passed five focused tests, including switching
periods in a split workspace, retaining the draft and selection through
a restart, and leaving search and reset confirmation alone. Verified the
running job's idle scheduler, half-CPU quota, 5 GiB memory pressure
threshold, 6 GiB hard cap and zero swap allowance. The Rust checks were
offscreen. Native Mac keyboard dispatch remains to be verified. The
installed Mac build predates the shortcut update.

The [sample Usage report](https://pbraincode.netlify.app/#usage) and
[guide](https://pbraincode.netlify.app/docs#usage) at `89efdc1` use
illustrative data. The offline website check exercised all three tabs,
arrow navigation, both links and the guide at 320, 390, 768 and 1280
pixels. Reviewed 90 static files and checked the release on the existing
Netlify site. The published pages matched after accounting for Netlify's
link rewriting and host additions. The stylesheet, script and selected
images matched byte for byte.

Separately, the installed Mac build and its backup passed
`bin/check-preferences --models --parallel` on loopback with disposable
profiles. Both gateway roles retained the theme, merged favorites and
parallel edits, deletion and Undo. This leaves D4-C open for interrupted
sync between two physical hosts. G13-statistics still needs per-model
charts, price coverage and daily cost details.

## Rust Rune and BooCode on Apple Silicon, December 15

Private revision `8da9af0` adds [bin/build-quiet](../bin/build-quiet)
on strixy. One Cargo job runs at idle I/O priority with a quota of one
logical CPU, a 5 GiB memory pressure threshold, a 6 GiB limit and no swap.
The first development build took 4 minutes 31 seconds. The cache used
2.3 GiB with incremental compilation and debug symbols disabled. Cargo
took 22 seconds to rebuild after the Rust text changes and 0.20 seconds
with unchanged inputs. Existing build directories were retained.

The [Mac build](apple.md) reused the Apple Silicon release cache. Cargo
took 2 minutes 50 seconds for the app. Only the Mac package and its
checks were staged. The installer backed up the previous P3 Code bundle,
retained the existing browser host and registered BooCode under the
existing app identifier. Strict signature verification passed for both
bundles. The installed icon matched the build. The Mac smoke run passed
the CLI, remote help, Rune layout and terminal paint checks. No GUI
window, live account or personal workspace was used for verification.

Local checks covered formatting, ShellCheck, repository inventory, CLI
help, invalid options, Rune layout, terminal painting and synthetic
provider permission decisions. The Rust prompt now says `boocode
permission`. The separate Slop replay still expects `tasto permission`
and needs a fixture refresh by its owner. The full suite was skipped.
Paired recovery still needs fresh evidence on disposable workspaces.

## Kern integration, December 14

The [saved goal](goal.md) includes the Kern rewrite on `kern-port`.
The Rust product remains the working reference. Master remains the final
target. At `be0dbaa`, `kern/verify` regenerated the Rust inputs and
passed all seven suites on strixy. Formatting, ShellCheck, the file
inventory and Clippy with warnings denied for the desktop, library,
tests and affected examples also passed. The shared Kern checkout
had local changes. Its compiler SHA-256 was
`e9c41264b6a21acf9b1e2f54e985933274aeed47a103fa42129fe624506b8b58`.

* [Core](../kern/core/README.md) matched 21,226 cases. The expanded
  [branch trace](../kern/branch/README.md) matched 32 commits and 37
  refusals. All 18 branch tables compacted separately and together.
  Reopening and retrying after 76 forced stops preserved every expected
  table byte, including binary attachments. [Storage](../kern/store/README.md) matched
  the 25 query cases, 20 compaction checkpoints across 87 tables and
  recovery after 48 interrupted replacements. The store also matched 19
  pane layout calls and 15 thread creation calls. After a parent and child
  were created and saved in reverse order, the desktop opened both in
  the correct positions after compaction.
* [Desktop](../kern/desktop/README.md#offline-window) matched 7,079 boxes,
  985 text widths and 5,010 pointer picks in 17 scenes. The separate
  [Rune font check](../kern/rune-needs/README.md#native-font-measurements)
  matched 697 labels on Linux x86-64 and emulated ARM64, including two
  clipped to zero width. On an isolated Wayland desk, resizing two imported
  panes by 180 points and toggling zoom retained both drafts and the split.
  The live task now reads four static font faces. It matched 77 Rust labels
  and 108,900 advances and pairs. The median of 20 warm resizes was
  11.32 ms including pipe transport and Python decoding, excluding painting.
  At `4bc5bcc`, `kern/rune-needs/check --rust` also matched 48 Unicode
  runs, 22 combining-mark paragraphs, 108,900 widths and 697 labels on
  both CPU targets. The [opt-in fallback interface](../kern/rune-needs/README.md#unicode-and-fallback)
  needs Kern `eb958ce`. The live window adopted it in `69819b0`.
  Bidirectional text, joining scripts, emoji shaping and full normalization
  remain open. See the later pointer checks below.
* [Providers](../kern/provider/README.md) matched 79 stream and 57 launch
  traces across Claude, Codex and Grok using offline fixtures. The
  [Grok review API](../kern/provider/README.md#desktop-api-for-grok-review)
  matched 16 Rust cases, plus eight failure and expiry checks and seven
  invalid launches. Ordinary launches deny requests. Opt-in review uses
  a single-use ticket for one thread and turn. Ambiguous IDs cancel the
  review. No live account or desktop approval flow was exercised.

### Writable desktop and drafts

These are partial outcomes on Linux x86-64. Reproduce them with
`kern/verify` on a machine with the [Kern prerequisites](../kern/README.md#build-and-check).

* **B1 and B3, local panes.** [Workspace writes](../kern/desktop/README.md#local-workspace)
  at `7207cb9` create, split, delegate, close, switch and fork in one
  transaction per action. Two competing windows could not commit the
  same change twice. An edited fork target, rejected preview and closed
  pipe preserved the original window. Four interrupted child writes
  recovered the previous order and retried to identical bytes.
* **B3, private typing.** [Recovery](../kern/recovery/README.md)
  matched seven Rust histories and 37 timer observations. Five forced
  stops tested publication. The [desktop integration](../kern/desktop/README.md#private-recovery)
  at `138b2e1` restored text and directed selections by project, thread
  and parent. The automated check covers four reversed panes, blocked
  saves, competing slots and typing while a save is pending. On an
  isolated Wayland desk, type in both panes, select the final character,
  wait for autosave, kill the GTK host, reverse the saved layout with
  `save-layout 11 2` and reopen the same private slot. Both drafts
  followed their threads. The next character replaced the selection.
  Splitting and quitting retained both drafts. Recovery is opt-in and
  unencrypted. Changes since the last checkpoint, attachments, rich
  editor metadata and import of older sessions remain outside this pass.
* **B3, explicit saves.** The [project draft store](../kern/store/README.md#explicit-project-drafts)
  matched 41 Rust calls, including immutable versions, discard, undo
  and conflicts. Its clock uses local file timestamps. Peer exchange
  and project-name hashing remain open.
  The first combined run exposed a changed error after a short random
  read. `a5d0afe` restores the original draft error and checks that the
  same failure cannot publish a workspace ID.
* **B3-drafts, desktop reuse.** Run `bin/guard kern/desktop/check`.
  The [catalog](../kern/desktop/README.md#project-drafts) at `0fb07d7`
  passed project isolation, selection replacement, 17 saved prompts
  across narrow and wide pages, 128 KiB bodies, stale edits, saving a
  copy, remove, Undo and Forget. In the isolated GTK window, Ctrl+S
  saved the active pane and Ctrl+P reopened the list. An edit from a
  second process left the local editor intact and Save a copy retained
  both versions. Undo restored the removed copy, which reopened as
  private text after insertion and quit. At `02df9d9` a 1.1 second
  delay before the store edit let us type while saving. The earlier
  text committed and the newer text remained editable. Saving that
  copy left the original conversation's private checkpoint unchanged.
  Rich references, peer sync, native Mac and physical phone checks remain open.
* **Desktop text.** The live renderer matched 95 Unicode runs. At
  `32572d1` the editor matched 1,368 keyboard actions at 228 carets
  against the Unicode 18 Rust capture. Shared Rune uses Unicode 17 by
  default. [Both sets of boundaries](../kern/rune-needs/README.md#field-editing)
  passed on x86-64 and emulated ARM64 with Kern `8e85897`. Visual bidi
  movement, IME and soft-line navigation remain open.
* **B1 and B3, editor history.** At `ebb2d38` the
  [per-thread stack](../kern/desktop/README.md#undo-and-redo) follows
  surviving threads across pane changes. All 60 Rust fixtures regenerated
  byte for byte. `kern/desktop/check` matched 86 undo snapshots, rejected
  damaged handovers and isolated identical edits in separate catalog rows.
  Desktop Clippy, formatting, ShellCheck and inventory passed.
  On an isolated GTK desk, type
  a phrase, undo and redo it, split and type in the third pane. Return
  with Ctrl+1 and undo the first phrase. The third pane retained its
  text. Ctrl+Shift+Z restored the phrase. Editing the saved project copy
  used a separate stack. After quit the private checkpoint contained
  the two original drafts and the project store held the edited copy.
  History is limited to 128 changes and 1 MiB per editor. A closed pane
  or a process restart discards that history. Real concurrent agent
  streams and the other clients still need equivalent checks.

* **B3, saved messages.** At `8c39ebc`, [the editor](../kern/desktop/README.md#edit-a-message)
  opens a prompt, reply or error on its saved version. Each edit, undo
  and redo matched the ordinary native store byte for byte, including
  after compaction. The tests cover earlier versions, editing on a branch,
  running threads, competing writers, a changed pane order, corrupt input
  and disconnects before acknowledgement. One of two simultaneous writes
  committed. The loser left the store unchanged. In an isolated GTK
  window, Ctrl+S saved a reply. Older and Escape restored an unsaved edit
  with its backwards selection. Typing replaced the selected character.
  Ctrl+Z restored it, and saved undo and redo survived reopening the message.
  Edits require an idle, stopped or failed thread. Unsaved transcript edits
  are window-local. The editor cannot open a reply over 256 KiB.
* **B3, sent prompts.** At `9c218c7`, [16 searches](../kern/desktop/sent_test.py)
  matched Rust's SQL on the same imported rows. The check covers results
  past the first 500, literal wildcards, newlines, mixed case, Unicode,
  a 128 KiB body, duplicate reuse, isolation and pagination at 480 by 360.
  On the same GTK desk, save a prompt edit, press Ctrl+P, select Sent
  prompts, enter a mixed-case substring and press Enter. Clicking the
  matching result inserted it after the private text. Ctrl+Z removed
  only the insertion and Ctrl+Shift+Z restored it. Queries are limited
  to 512 UTF-8 bytes and use SQLite's default ASCII case folding.
* **Integrated desktop and turns.** At `31fa097` all eight then-registered
  suites passed `kern/verify`, as did three Rust catalog tests, formatting,
  strict Clippy for the affected packages and examples, and inventory.
  The line break check matched 386 layouts and 1,936 line endings and
  widths. The native store matched six Rust text turns, all 16 receipt
  outcomes, 200 truncated prefixes and 57 malformed packets.
  The volatile send controller matched 53 Rust snapshots. The live
  desktop had no release path to the controller in this build.
* **B1 and G13, provider delivery.** The [native watcher](../kern/watch/README.md)
  at `da624b8` joins the store, runner and reducer over private pipes.
  `bin/guard kern/watch/check` exercised the 16 Rust outcomes end to end
  with synthetic children, including first context and measured zero,
  missing usage, per-model totals, tools, launch mode and terminal states.
  A mode change during a turn retained the original mode. After replacing
  a running turn, the old completion failed and left the new log unchanged.
  Reopening after compaction retained the elapsed duration. Cancellation
  released a child-held lock. Closing the reader before acknowledgement
  stopped the saved turn. No real accounts or external providers ran.
* **B1, queued text.** At `5bcf802` the [private controller](../kern/send/README.md#durable-window-api)
  matched 53 Rust snapshots and five private recovery cases. Ten forced
  stops during release and confirmation recovered a complete snapshot.
  Checks covered 36 recovered entries and 26 damaged files. Restart does
  not resend. The later bound watcher check covers releases with no
  confirmed outcome.
* **G13, launch and usage.** At `ac2db6f` the [store commands](../kern/store/README.md#first-requests-and-launch-settings)
  distinguish a missing measurement from zero, return first context by
  reply and reject a changed launch setting or reply version. A setting
  applies to future launches. The check covered 42 torn prefixes and
  eight interrupted compactions. The [statistics reader](../kern/statistics/README.md)
  matched 12 Rust reports and 30 additional local-time comparisons,
  including clock changes. Combining the store and statistics exposed
  colliding names. `1730ebf` separated them and the same comparisons passed.
  See the desktop checks below for the usage page, per-reply captions
  and settings. Custom profiles, live savings and linked account reset
  credits still need evidence.
* **Desktop input.** At `1cc7c00` [pointer placement](../kern/desktop/README.md#native-pointer-geometry)
  matched 1,276 positions and eight split-pane presses. GTK uses native
  positions when available and Pango for unsupported layouts. A scroll
  test caught a partially hidden first line. Reveal now includes the
  full 22-point line. [Word editing](../kern/desktop/README.md#word-editing-and-clipboard)
  matched 10,264 Ctrl actions and 453 selections using Unicode 18.
  On an isolated GTK desk, type `hello foo.bar`, select back one word
  with Ctrl+Shift+Left, copy, switch panes with Ctrl+2 and paste. Only
  `bar` appeared. Ctrl+Backspace in the first pane removed `bar`, and
  Ctrl+Z restored it. Double-click, cut and paste restored `hello`.
  Delaying the clipboard callback by 1.1 seconds and switching panes
  rejected the paste. Staying in the original editor inserted the text,
  and Ctrl+Z removed it. The delayed callback used a temporary test
  wrapper. All data was synthetic.
* **Integration at `bc4bc60`.** `kern/verify` passed all ten registered
  suites. All 63 desktop reference files matched regeneration. Three
  Rust catalog tests, formatting, strict Clippy for the desktop, library,
  tests and affected examples, and inventory passed. The shared Kern
  checkout changed during the run. The compiler SHA-256 observed near
  the start was `c9fba433a5f5d29682a0ba99f2bcdc58c85e949766b1b962dca7e66fa1113239`
  and at the end was `99dbc5536fdf75d0cc43c35cad162ffa94b46676d71447c0218b24b7c4a916fd`.
  Repeat with a fixed compiler before using this as release evidence.

### Crash drafts, usage and launch choices

These checks cover the writable Linux desktop through `56ec063`. The GTK
trial ran in an isolated Wayland session with disposable tables. No
installed launcher, real provider or account was changed.

* **G13-diagnose.** At `ead03da` the [notification adapter](../omarchy/crash/omarchy-notification-send)
  can open [an unsent draft](../kern/desktop/README.md#crash-diagnosis)
  with the PID and crash details. Set both absolute paths in the adapter
  guide to opt in. Rust remains the default and still records incidents.
  The Kern window can also read a single imported report by ID. Each
  journal command has a three-second deadline and a 1 MiB limit. The
  draft includes up to 120 complete log lines within 16 KiB.
  `diagnose_test.py` checked 15 Rust prompts, missing and invalid input,
  an occupied four-pane layout and rollback on insufficient editor space.
  A successful preview saved only the thread and layout in the workspace.
  The prompt stayed private. The native inbox list and automatic report
  exchange remain open.
* **G13-statistics, context and launch.** `d095f8a` and `e3a31c9` connect
  [Usage and launch choices](../kern/desktop/README.md#usage-and-launch-choices).
  Ctrl+U opens totals, providers, models and a timeline for four ranges.
  Ctrl+H opens the launch settings. Each measured reply retains its
  original first-request count and mode. The switch next to it checks the
  reply version and prior setting before changing future launches.
  A missing measurement has no caption. A measured zero stays visible.
  GTK clipped a provider name during the first trial. At `56ec063` the
  paint check examines Pango's actual ellipsis flag for labels at
  1,420 by 900, 480 by 360 and 320 by 240. The repeated window trial
  showed both provider names and both launch choices in full.
* **Replaying the window trial.** Copy `kern/store/reference/store` and
  overlay `kern/store/reference/harness/*.ktb`. Save layout `1 2`, opt
  into private recovery and use a synthetic `coredumpctl` for PID 843.
  The diagnosis opened directly in a third pane. Append ` edited` to
  the prompt. Open the empty Usage report and return. In launch settings,
  Ctrl+1 changed Codex from lean to default. Ctrl+Z in the draft removed
  only the appended text. Append usage rows for the last six hours with
  `(message, input, cached, output, cost in millionths)` equal to
  `(1,230,11,27,155050)`, `(3,900,140,230,220000)` and
  `(4,500,220,10,70000)`. The 30-day and 24-hour reports showed three
  replies in two threads, 2,268 tokens and $0.44505. The breakdown was
  371 cached, 1,630 uncached and 267 output tokens. The day chart had
  three bars. Cache savings remained unreported and the lean first
  request average was zero. Click the Claude reply switch and reopen
  slot 1. Both choices and the unsent crash draft survived restart.
  These totals do not measure savings with live providers.
* **B1, release recovery.** At `24cde2d` the [bound watcher](../kern/send/README.md#bound-watcher)
  records a ticket, destination, predecessor, exact prompt and turn in
  one store transaction. Checks covered competing watchers, stop before
  dispatch, interrupted acknowledgements, compaction and a late launch
  after confirmed absence. Uncertain evidence blocks a retry. Recovery
  never starts a provider. An interrupted accepted turn can still need
  explicit recovery. GTK dispatch, ticket pruning and physical power
  loss remain open.
* **Caret geometry.** `7c764cc` matched 369 Rust replies covering 1,022
  visible lines and retained 1,276 pointer comparisons. At `bd07a5c`
  GTK paints [native line spans, caret and selection](../kern/desktop/README.md#native-caret-and-selection-geometry)
  on Rune baselines. Manual scrolling suppresses reveal until the next
  edit or caret move. Pango handles unsupported layouts. The separate
  [visual navigation check](../kern/rune-needs/README.md#visual-line-navigation)
  at `054b2c5` matched 156,024 transitions and 125,328 more with font
  measurement across both pins on each of x86-64 and emulated ARM64.
  Desktop visual navigation, bidi, IME and pixel parity remain open.

At `56ec063`, `kern/verify` passed all ten suites. All 64 frozen desktop
files matched fresh Rust generation. Three catalog tests, the crash route
test, 14 activation tests, ShellCheck, formatting, strict Clippy for the
desktop, library, tests and affected examples, and inventory passed.
This rerun used a fixed copy of the shared Kern tools and Rune sources
with the `87a4417` visual API. SHA-256 fingerprints for the copied tools
were

| Tool | SHA-256 |
| --- | --- |
| Kern | `99dbc5536fdf75d0cc43c35cad162ffa94b46676d71447c0218b24b7c4a916fd` |
| Kern cross compiler | `125a0f10735f9b4351f93b5b7432ed962d45682eafb3b45e983b66c49956533a` |
| Z3 | `da6ff4e0768c4deb4fff02b9feb77d7f0a300fcef85dccb96dff896330e874fa` |

### Reports, profile visibility and keyboard navigation

* **G13-diagnose, local inbox.** At `47ed442`, Ctrl+I and the sidebar
  Reports icon open [the same inbox](../kern/desktop/README.md#crash-diagnosis).
  `reports_test.py` inserts 153 disposable incidents and compares the
  newest 100 with Rust's `inbox list`. It also compares a PID-less
  provider draft with `inbox draft`. The test pages forward and back at
  1,420 by 900, 480 by 360 and 320 by 240. It rejects a changed
  occurrence, timestamp, PID or status, a disappearing record during
  journal capture and a stale pane layout. Only thread and pane changes
  reached the shared log. Existing editor text and undo history survived.
  The earlier missing inbox list is now present for imported reports.
  Direct capture into Kern and local dismissal remain open.
* **G13-limits, storage.** `09b3d5c` integrates [provider profiles](../kern/accounts/README.md).
  Six frozen Rust snapshots and 13 exact errors cover ordering, visibility
  and selection by name, version and command. Checks include 64 profiles,
  Unicode duplicates, three competing writer pairs and 24 interrupted
  replacements. These tables hold nonsecret configuration. They do not
  discover signed-in accounts.
* **G13-limits, view.** At `82cc580`, Ctrl+L shows [Usage limits](../kern/limits/README.md).
  The explicit snapshot path covers pooled windows, account bars, pace,
  countdowns, restore shares, banked credits and cards for signed-out and
  hidden accounts. Without readings the page reports unknown usage.
  Only the isolated test backend can approve a synthetic reset. Tests
  exercised cancellation, stale review responses, repeated confirmation and
  provider errors. Live account management, readings and credit redemption
  are unverified. The local profiles and limit cards still need connecting.
* **Editor.** At `00d8352`, [visual navigation](../kern/desktop/README.md#visual-line-navigation)
  matched 955 Rust steps in 190 traces. `514263d` connects GTK movement,
  selection, soft-wrap pointer affinity and private checkpoints.
  [Bidirectional analysis](../kern/rune-needs/README.md#bidirectional-plain-fields)
  at `d028ea6` matched 7,601 paragraphs, 315 measured layouts and
  534 visual lines per pin on both x86-64 and emulated ARM64. Joining,
  mirroring and mixed-direction editing in GTK remain open.

On an isolated Linux Wayland desk, start with the two saved fixture panes
and the [limits sample](../kern/limits/reference/sample.kn). Add a
synthetic crash for PID 843 and a provider report. Type in pane 1, press
Ctrl+I and choose **Diagnose with AI** for the crash. The complete prompt
opened in pane 3 without an intermediate page. Ctrl+Home then Shift+Down
selected the first line. Ctrl+End, Home and Shift+End selected the final
journal line. Visit limits, usage and launch settings. After a clean
restart with the same private slot, the original draft and the selected
journal line were intact. Clicking the sidebar icon and diagnosing the
provider report also opened a private draft in pane 4. No request was sent.

The first window trial clipped a countdown, two short labels and the
prompt `a #11.36`. A Pango measurement of 91 pixels in a 90.8125-pixel
box produced an ellipsis. The host now rounds display widths up to the
next pixel and keeps the original clip. Wrapped message text uses
fractional advances. The editor keeps its native hit-test width.
Repeating the trial showed all four strings in full. A long thread title
still truncated within the sidebar as intended.

The guarded `kern/verify` run passed all 12 suites, including fresh Rust
profile, inbox, limits and visual navigation references. It also passed
three Rust catalog tests, 14 activation tests, the crash route check,
ShellCheck, formatting, file inventory and Clippy with warnings denied for
the desktop, library, tests and affected examples. After the final label
fix at `514263d`, the full `bin/guard kern/desktop/check` passed again,
including the new Pango regressions, and the inventory covered 1,645
tracked files outside Rust. The tool snapshot for this run included Rune
`57e1ddd` and used the same Z3 binary as above.

| Tool | SHA-256 |
| --- | --- |
| Kern | `d7f5ceee48de117a2c41f475809ccf5f11c9bca2f0e0a5aa5a0c14bd4e8b3996` |
| Kern cross compiler | `08394182a916df00229956b1cb50e5489c57c39a680fc23ed2986be946b5f956` |

### Sending, local accounts and reports, December 14

These trials used two saved top-level threads on strixy and a private
recovery directory outside the store. Delivery requires explicit opt-in.
No live provider, account, journal or system notification was used.

* **B1 and B3.** `11c7f28` connects the [desktop send controls](../kern/desktop/README.md#sending-a-prompt)
  to the bound watcher. `91bde85` clears the exact submitted draft without
  moving focus. `455b12e` keeps the pane open while Stop is pending.
  Run `bin/guard kern/desktop/check` to reproduce the
  [transport](../kern/desktop/delivery_test.py) and
  [window](../kern/desktop/outbox_test.py) trials. They cover cancellation,
  competing sends, lost receipts, private conflicts, paused follow-ups,
  an external layout change, stale text and a 128 KiB submission.
  Ctrl+R and automatic transcript refresh preserve newer typing.
  The [Reply control](../kern/desktop/README.md#reply-to-a-message)
  at `a405269` matched 11 Rust histories and 17 prefix cases. Reply
  prepends the visible quotation to the private draft after checking the
  message version and contents. It never submits it.
* **G13-limits.** `4b90ba5` connects [Usage limits](../kern/limits/README.md)
  to versioned local profiles. With no feed, Ctrl+L shows the configured
  Codex profiles and leaves quota unknown. In an isolated GTK window,
  add `Studio`, hide it, close the page, reopen it and show the profile.
  The native list showed enabled 0 at version 2 and enabled 1 at version 3.
  Snapshot-only readings never authorize changes. Sign-in, live collection
  and real credit use remain open.
* **G13-diagnose.** `e2f8932`, `17d68a7` and `327c4c9` add [native capture
  and local dismissal](../kern/desktop/README.md#crash-diagnosis). The
  opt-in adapter recorded a crash before the click without Rust installed
  in the disposable home. A click opened one unsent draft. The store
  checks include 356 torn prefixes and eight interrupted replacements.
  In GTK, open a synthetic report with Ctrl+I. Repeat
  `store DIR suggest-incident omarchy editor` from another process and
  choose **Dismiss locally** on the old card. The window refused the
  stale dismissal. After Ctrl+R the second attempt closed the report at
  two occurrences. Rust remains the default notification route.
* **Rune.** With shared Kern `5dd91ec`, `a47ba5b` matched 2,624 caret
  placements, 24,707 hits and 15,456 selections for each Rust pin on
  x86-64 and emulated ARM64. In the [extended run](../kern/rune-needs/README.md#mixed-direction-replay)
  398 of 400 layouts matched. Two were refused at shaping splits inside a
  grapheme. Mixed-direction GTK editing, mirroring and joining remain open.

For the send trial, build the desktop and use the disposable two-pane
fixture from `kern/desktop/delivery_test.py`. Run the window on an isolated
Wayland desk with private slot 1 and a synthetic Claude child that reads
stdin, waits 25 seconds for text ending in `hold me` or 550 ms otherwise,
then returns a success result. Use Enter and Escape during the countdown,
then **Send now** and type new text before the reply arrives. Reply and
Ctrl+Z restored the new text. In pane 2, stop a long turn with Escape.
Quit during the next countdown and reopen the same slot. Both drafts
survived and the store still had exactly two turns. On the final build,
pause a follow-up, focus pane 2, stop pane 1 and use **Edit next**.
Sending the restored prompt from pane 1 kept focus and typing in pane 2.
The saved record had one additional stopped turn and one completed turn.

The first integration build failed when the local incident timestamp
shadowed the usage query clock. `3326473` gives the two values distinct
names. Both modules now compile in the combined statistics command.

The rerun used a fixed copy of the shared tools and Rune through
`5dd91ec`, with the same compiler fingerprints as the previous trial.
All 12 suites in `kern/verify` passed, including the 17 desktop scenes,
7,079 boxes, 985 text widths and 5,010 pointer picks. The standalone
incident regeneration, `kern/send/check --rust`, three Rust catalog tests,
14 activation checks, the crash route, formatting, ShellCheck, strict
Clippy for the desktop, library, tests and affected examples, and the
1,662-file inventory passed. After the Stop guard changed, seven window
tests and eight delivery scenarios passed again. Running the Reply test
from the repository root initially missed its fixtures. It now locates
them relative to the desktop and passes from the root too.

At `4b7aefd`, the [read-only terminal](../kern/terminal/README.md)
joined the local workspace. On the same fixed build,
`bin/guard kern/terminal/check --rust` matched 96 pane rectangles,
11 transcript views and all 60 thread labels. A disposable pseudo-terminal
exercised search, resize, zoom, history paging and paste isolation.
Termios, screen, cursor and paste modes were restored on normal exit,
signals, invalid startup and failed reload. Both original Rust terminal
tests, rustfmt, ShellCheck and the 1,678-file inventory passed. This
suite ran separately after the twelve above.

### Local projects, provider changes and usage reports

These are December 14 results on strixy using synthetic accounts, local
folders, disposable stores and private sessions.

* **Projects and delivery.** `12b277b` and `4fb6cc0` connect
  [Ctrl+O](../kern/desktop/README.md#new-local-project) to the
  [project writer](../kern/projects/README.md). In an isolated GTK window
  with panes 2 and 11, typing in pane 1 and opening two copies of the
  same folder left the form editable. Replacing the duplicate opened
  thread 61 in pane 3 with the old draft intact. Discarding a second
  form kept that layout. Opening a single folder with no name took its
  basename and added pane 4. Compaction left the four-byte log header.
  `kern/projects/check` covered 12 Rust cases and 319 torn prefixes.
  The shared compactor rejected deletion, replacement and unordered keys.
  The first watched send failed because the registration helper returned
  a positive cell number as its status. Returning zero fixed it.
  [The desktop replay](../kern/desktop/project_test.py) now passes a
  synthetic Claude child 1, 2 and 32 directories. It checks the working
  directory, arguments, prompt prefix, environment and saved reply.
  Reordering secondary folders recovered the held text without a launch.
  Missing and replaced folders failed before dispatch. Imported projects
  still require one supported root. No live provider was exercised.
* **Provider choice.** `6318498` and `48c1106` add versioned
  [profile changes](../kern/accounts/README.md) and a
  [picker](../kern/desktop/README.md#choose-a-provider). The checks
  include 15 Rust tables, 64 profiles, competing choices, returning to
  the sender and preserving the original conversation. In the GTK trial
  above, reopen the saved session, select pane 3, type a draft, select
  its last character and press Ctrl+M. Choosing Claude and pressing
  Enter left the review open. Clicking Done switched the empty thread
  and kept the selection. Custom profiles remain save-only.
* **G13-limits.** `082b6b4` and `fc74c65` add
  [direct report input](../kern/limits/README.md#read-reports-in-the-desktop).
  `kern/limits/check --rust` compared 53 readings and checked stale
  reports, duplicate choices, credit counts and a failed refresh.
  Supply two rows of the shared fixture with selectors `id:north` and
  `active`. In GTK, replacing the file and pressing Ctrl+R changed
  the first account from 50% left and two credits to 75% left and one
  credit. The second account retained its weekly reading. No automatic
  account discovery, sign-in, live polling or redemption was tested.
* **Terminal.** At `e0611fb` the [optional editor](../kern/terminal/README.md#private-editor)
  matched 18 fresh Rust snapshots. Disposable PTYs exercised multiline
  text, selection, resize, per-thread drafts, oversized paste and
  recovery after conflicting or interrupted writes. The default remains
  read-only. Physical terminals and terminal delivery remain open.
* **Preview and layout.** `99c5a07` adds the [preview renderer](../kern/desktop/README.md#in-progress-assistant-text).
  The offscreen tests cover 2,048-row histories, split UTF-8, cancellation,
  stale turns, final refresh and draft isolation. It retains at most
  64 KiB per pane. Live watcher transport and GTK wiring remain open.
  With shared Kern `ac6cb04`, `a4cfe5d` checks
  [mirroring and Arabic joining](../kern/rune-needs/README.md#mirroring-and-arabic-joining)
  against two Rust pins on x86-64 and emulated ARM64. The ordinary suite
  matched 15,024 glyph layouts per pin and target, with 1,060 explicit
  symbol fallbacks. Multiline shaping and mixed-direction GTK editing
  remain open.

The first integrated run lacked Z3 in the isolated compiler directory.
The desktop and limits builds failed with E40. After restoring the
checkout's Z3 5.5.0, all 14 suites in `bin/guard kern/verify` passed at
`5223267`. The run used a fixed copy of shared Kern through `ac6cb04`,
with local compiler changes. The compiler SHA-256 was
`1fefc0c35d7dc7000bdb1955aaa8472e4cc0b46ae57ea3f5c847cb0c1a447533`.
ShellCheck, formatting, Clippy with warnings denied, three catalog tests,
the additional Rust send and incident comparisons, 14 activation checks,
the notification route and the 1,717-file inventory passed.

In the GTK provider trial, Inter resolved to Liberation Sans in the
system font map. The highlight for the last letter of
`preserve this selection` landed past the text. At `e62a347` both
editor states use the measured font bank on hosts with Pango font file
support. Reopening the private session put the highlight over the
selected letter. The regression checks each edge within half a pixel.
The offscreen paint, project, picker, preview, limits, profile, usage,
harness and Reply tests passed again. Older font maps still need
separate verification. The goal counts and the nine unavailable
benchmark groups below are unchanged.

### First launch, live replies and private typing, December 14

At `4422e8a` all 14 suites in `bin/guard kern/verify` passed with
the same compiler as `5223267`. The additional send and incident
comparisons, three catalog tests, the crash notification route,
14 activation checks, ShellCheck, formatting and strict Clippy also
passed. Later checks used the same compiler and added the shared
`bidi_hit`, `rtl` and `rtl_wrap` sources from `7b08811` for Rune.
These are partial Linux results. The desktop trials used isolated
Wayland desks, disposable directories and offline provider children.

* **First launch.** `84bb8e0` and `0bc14e6` connect
  [native initialization](../kern/projects/README.md#first-workspace)
  to the [desktop](../kern/desktop/README.md#local-workspace).
  The project check compared 87 empty schemas to a new Rust import.
  It exercised simultaneous creators, interrupted publication, rejected
  previews, path changes, restart and compaction. In GTK, start with
  `--new-workspace`, a separate recovery directory and a new slot.
  Enter a name and an existing absolute folder and press Ctrl+Enter.
  The first pane opened on an idle Codex thread without a Rust database.
  A crash after acknowledgement can reserve an incomplete directory.
  Inspect it before trying another path. Existing paths are never reused.
* **B1, concurrent replies.** `3fdec09` and `82a5c22` connect the
  [watcher](../kern/watch/README.md#live-assistant-preview) to the
  [sending pane](../kern/desktop/README.md#in-progress-assistant-text).
  In the fresh workspace choose Claude, send `first` to a synthetic child,
  type a private draft during the run and reload. The GTK preview included
  a kiwi emoji. The child's different final answer replaced it. The
  workspace contained only the prompt and final answer, with one release
  ticket, one reply and no live turn. The draft was in private recovery.
  Seven inspected tables matched after compaction. At `6df06ab`
  [the replay](../kern/desktop/preview_test.py) ran four concurrent
  children, stopped the second, checked the other three prefixes and
  replies, and retained all four editor snapshots. Real concurrent
  providers, tool activity and physical power loss remain unverified.
* **Composition.** `44e370e` and `14d6043` connect
  [input method composition](../kern/desktop/README.md#input-method-composition)
  to GTK. In the reopened workspace split with Ctrl+T. Use the acute dead
  key then e in one pane and the circumflex dead key then o in the other.
  Start another mark, press Enter and Escape, reload and close. The
  private table held `é` and `ô` with no new ticket or turn. The automated
  check covers 43 pinned Rune states, preedit end before commit, late
  callbacks, focus loss, rejected marks, empty commits, Undo, Redo and candidate
  positioning. External candidate services and detached forms remain open.
* **Right-to-left geometry.** At `cea2dbf` the ordinary
  [multiline replay](../kern/rune-needs/README.md#multiline-comparison)
  matched 260 layouts including 212 multiline, 4,552 carets, 37,177 hits
  and 22,236 selections per pin and CPU on x86-64 and emulated ARM64.
  The separate stress run reports 560 layouts total per pin and CPU.
  Desktop adoption, mixed Latin and Arabic letters and additional faces
  remain open.
* **Terminal.** `099ead6` and `940d4bb` add
  [direct delivery](../kern/terminal/README.md#opt-in-direct-text-turns)
  and [queued follow-ups](../kern/terminal/README.md#queued-follow-ups).
  Disposable PTYs exercised private typing, eight queued prompts,
  reordering, explicit resume, rejected stale destinations, Stop and
  interrupted acknowledgements without duplicate sends. The Claude
  fixture covered the queue. Codex and Grok each completed one direct
  offline turn. The default viewer remains read-only. Physical terminals,
  attachments and incremental replies in the terminal remain open.
* **Grok review.** `44100fb` and `dd7a6d0` add the opt-in
  [review dialog](../kern/desktop/README.md#grok-permission-requests).
  In two GTK trials with the synthetic `repeat` child, choose Allow once
  for the first request and Deny for the second. The second trial used
  pane 2, closed the first dialog with Escape, reopened it with Ctrl+G
  and used Enter on the initially focused Deny button for the next
  request. Both final replies were `denied`. The fixture's input wait
  was extended from six to forty seconds for manual interaction.
  No live account or real permission was used. Default delivery still
  denies requests.

After integrating the queue and review controls, the guarded desktop,
watcher, provider, send, terminal and Rune checks passed again. The
provider, terminal and Rune checks used `--rust`. The desktop check used
`P3_VERIFY_GUARDED=1` inside `bin/guard`. ShellCheck and the 1,740-file
inventory passed. `bin/goal` still reports four verified, 37 partial and
one stale. These checks provide no overall completion percentage.

### Two local draft catalogs, December 14

`1c137d7` adds [offline exchange](../kern/sync/README.md) for explicitly
saved project drafts. On strixy, `P3_VERIFY_GUARDED=1 bin/guard kern/sync/check`
recreated the Rust references. The CLI matched 216 imports, including
182 refusals, and 30 export selections. The tests also covered 251
torn log prefixes, simultaneous writers, lost responses, replay,
stale cursors, duplicate project names and compaction.

At `023a5ed` [the desktop check](../kern/desktop/draft_peer_test.py)
created two workspaces with different local folders. Both approved the
same frozen project digest. An explicit save arrived with Unicode and
whitespace intact. Independent changes produced two parallel versions
in each catalog. A stale editor kept its text. Each side could insert
a version and undo the insertion over the restored selection. Removing
one version converged on the other, and replay preserved the workspace
bytes. Neither private draft nor queued prompt entered the exchange.
The paused queue files matched byte for byte. Catalog, recovery,
ShellCheck and the 1,753-file inventory passed.

This trial used two local stores and a trusted test driver. It did not
exercise discovery, authentication, the network, a Mac or a phone.
The project digest covers the exact name only. Unrelated projects can
share a name. Explicit scope approval and durable peer checkpoints
remain necessary for device integration. D4-C stays stale.

### Search and queued prompts, December 14

In `4b27cef`, `a9e13c6` and `6cd12b9` the writable Linux desktop can
[move, edit or withdraw a queued prompt](../kern/desktop/README.md#queued-follow-ups)
without replacing newer typing. The row shows one prompt at a time.
The GTK host checks the last painted row and the worker checks its
thread, pane, queue version and contents. Starting an edit pauses the
queue. A pending follow-up countdown returns to the front. Saving
does not resume delivery. At `46b9316` typing during a successful save
keeps the editor open against the acknowledged queue version. Replaying
the same acknowledgement fails. The separate editor survives a stale save
while the window is open. Its unsaved changes do not survive a restart.

* Run `bin/guard cargo test --locked --offline -p omarchycode-desktop outbox::tests`
  for 22 Rust reference tests. After the desktop build, source `kern/env.sh`
  and run `bin/guard python3 -B kern/desktop/queue_test.py`. The Kern cases
  cover 480 and 1420 pixel layouts, two equal prompts, a held follow-up,
  128 KiB text, rejection of local commands, reopening, independent
  drafts and private history. The original composer undo stack can
  contain text typed before submission. Neither the separate queue edit
  nor the normalized preview changes that stack.
* [Workspace search](../kern/desktop/README.md#workspace-search)
  in `0f1b625` and `a9e13c6` checks the query, rank, thread ID and current
  pane order. A result already visible focuses its pane. An active send
  prevents replacement of its pane. Returning through Search or a sidebar
  click restores a parked editor and its directed selection and undo
  history. Run `bin/guard python3 -B kern/desktop/search_test.py` for 17
  reference cases, three viewport sizes, stale results, competing writes,
  private recovery and refused previews. The limit is 500 results over
  4096 recent threads and a 512-byte query. Query and pane updates have
  separate locks. Search holds up to 64 displaced editors in memory.
* For the GTK trial use an isolated Wayland desk, a fresh
  [delivery fixture](../kern/desktop/delivery_test.py) with two Claude
  panes, its `preview_child` executable, private slot 1, the simple GTK
  input method and Cairo. Extend only the test child's marker wait to
  55 seconds. Send `initial`, queue two follow-ups, type a new unsent
  draft, move the second prompt earlier with Ctrl+J and Ctrl+Shift+Up,
  edit with Ctrl+E and save with Ctrl+S. Release the fixture's two
  markers. The first trial found that Ctrl+Shift+F sent a lowercase
  key symbol on this desk. The automation typed into the composer and
  submitted a second synthetic prompt, which was stopped. The fix
  accepts both letter cases. It also aligns the detached editor's
  caret and first line at the top.
* On retest, Ctrl+Shift+F opened Search. Find `alpha search`, press
  Down and Enter, search for `initial` and return to the original pane.
  The draft and paused queue survived. Ctrl+Shift+E refused to overwrite
  that draft. After clearing the composer and withdrawing the selected
  item, quit and reopen the same slot. The withdrawn text returned
  in the composer and the remaining item stayed paused. A second
  isolated desk verified editing, Search, Escape and **Edit next**
  with the painted version check enabled. No real account was used.

**A1-T10 stays open.** The desktop path covers text only.
[Rewind after a completed reply](#rewind-and-opencode-delivery-december-14)
now has a GTK trial. Attachments, actual provider interruption and
matching phone behavior need separate evidence.

### Watchers, terminal and offline sync, December 14

* In `ad73237` the standalone [OpenCode runner](../kern/provider/README.md#opencode)
  matched 27 fresh Rust streams, 14 launches and 13 stored turn
  measurements under `bin/guard kern/provider/check --rust`. The
  fixtures exercise malformed and split UTF-8, cancellation, process
  cleanup and missing versus zero usage. This revision has no bound
  OpenCode watcher or desktop preset. It does not verify sign-in,
  resuming a remote session or live model behavior.
* `d5cc1b1` adds [terminal previews](../kern/terminal/README.md#live-assistant-text)
  for direct and queued text turns. The host accepts only the bound
  turn's provisional text, at most 64 KiB or 512 records. The final
  transcript still comes from the store. `d5b51cc` adds
  [Grok review](../kern/terminal/README.md#grok-permission-review).
  Review needs an explicit flag and a trusted executable. Ordinary
  delivery still denies requests. Ctrl+L and then Ctrl+T can confirm
  one request on its last page. Stop, expiry and a pane change cancel
  pending confirmation. A decision already delivered cannot be recalled.
  Use `bin/guard kern/terminal/check --rust` for synthetic PTY coverage.
  Physical terminals and live providers remain unverified.
* `2c303af` adds [approved local pairs](../kern/sync/README.md#checkpointed-offline-draft-exchange).
  Two private workspaces share an explicit project manifest and keep
  separate evidence of their cursors. `P3_VERIFY_GUARDED=1 bin/guard kern/sync/check`
  exercised interrupted acknowledgements, repeated pages, stale
  generations, workspace rollback, identity swaps, private permissions
  and the 4096-record limit. A trusted caller must keep its last
  accepted epoch and generation outside the pair to detect a rollback
  of both stores. This is local exchange. Transport, discovery,
  authentication and device approval still need work. D4-C stays stale.
* At `a633953` run `bin/guard python3 -B kern/desktop/draft_peer_test.py`
  after the desktop build. It repeats the two-catalog trial above
  with explicit approval of Alpha, distinct workspace identities,
  pinned generations, both exchange directions and a second pass with
  no changes. Both independent versions survived compaction and restart.
  Deleting one left the same surviving version on both sides. Neither
  paused send file changed and neither private draft entered a page.

### Mixed direction text and build inputs, December 14

At `4b33891` the ordinary [multiline Rune replay](../kern/rune-needs/README.md#mixed-arabic-and-latin)
matched 454 mixed Arabic and Latin layouts per Rust pin on both x86-64
and emulated ARM64. Each comparison covered 274 multiline layouts,
7176 carets, 51851 pointer hits and 30072 selections, alongside the
260 earlier layouts. Both targets detected 13 mutations and passed 20
refusal cases. Run `bin/guard kern/rune-needs/check --rust`. The larger
`--rtl-stress` comparison is a separate run. These comparisons
exercise the library in isolation.
Hebrew lacks a reviewed face. Accented Latin, unsupported ligatures,
Inter spans above 512 graphemes and live desktop adoption remain open.

The first integration run failed with E17 in the wrapped RTL laws.
The temporary copy had the newer wrapping library and older shaping
helpers. For the rerun, extract `rune forms native text` together from
shared Kern `9b32e59`. All 828 regular files in those directories
matched the archive byte for byte. Set `KERN_TREE` to that directory
and `KERN` to its native compiler. Keep the cross compiler and Z3
available there. The compiler binaries came from the shared checkout
with local changes. Their SHA-256 values were
`8915c453052433919f5b4d03db902eb9cc7f06fafd5c1ee3613bbd515ea89da4`
and `f9bae59c532ff0a6ae13ae0162b7094a4f8dd7482219edfc90c00314c421a175`
for native and cross respectively. A clean compiler rebuild from
the library revision alone has not been verified.

For the product sources through `a633953`, the complete rerun passed
all 15 suites in `bin/guard kern/verify`. It regenerated the Rust
references on strixy with `TMPDIR=/var/tmp`, `CARGO_NET_OFFLINE=true`,
`CARGO_BUILD_JOBS=2` and `RUST_TEST_THREADS=2`. The terminal replay
included all seven preview scenarios and nine Grok review scenarios.
The desktop replay included all 17 original scenes, 7079 layout boxes,
985 widths and 5010 pointer hits. The incident and send references,
three Rust catalog tests, 22 Rust outbox tests, the crash-to-draft
route, 14 activation tests, ShellCheck, formatting, strict Clippy
and the 1833-file non-Rust inventory also passed.

`bin/goal` reports four verified, 37 partial and one stale top-level
check. `bin/goal --benchmarks` still flags nine groups with changed or
missing inputs. These are Rewind, installed builds, uploads, sync,
choices, retries, skills, countdown and phone agents. No category or
overall completion percentage follows from the new results.

### Rewind and OpenCode delivery, December 14

* In `e6bdf04` and `dbec6c1` the writable desktop accepts the
  [OpenCode preset](../kern/desktop/README.md#opencode-offline-delivery)
  with a trusted executable and one registered project folder. The
  first focused test started before the watcher rebuild and used the
  previous binary, which declined the preset. After rebuilding, all
  ten [outbox tests](../kern/desktop/outbox_test.py) passed. These cover
  the four OpenCode outcomes, a moved pane and an absent mapping.
  Measured usage survived compaction. Unreported values stayed absent.
  Split UTF-8, a malformed reply, stopping a preview and reopening
  the saved slot each left a single ticket and a single saved turn.
* In `dba644d` and `96c6ce2` [Rewind](../kern/desktop/README.md#reviewing-a-rewind)
  previews the original prompt and opens a branch before it after a
  confirmation click. The prior transcript stays in history. The
  eight focused tests include closing the review, refusing a changed
  turn, interrupting publication, replacing an inactive pane, returning
  to the original and preserving private editor state. The review
  explains that file changes and external actions remain.
* To reproduce the manual test, use the
  [workspace helper](../kern/desktop/delivery_test.py) in a disposable
  directory with `provider="OpenCode"`. Set private slot 1, use
  `kern/provider/opencode_fixture.py` as the only executable and
  open an isolated 1600 by 1000 Wayland desk with Cairo and the simple
  GTK input method. Seed the two private composers with the exact
  `usage` and `stopmeta` prompts in the desktop guide. Submit pane 1,
  wait for `final`, type `keep this draft` and press Ctrl+Shift+R.
  Enter and typing left the review unchanged. Escape returned to the draft.
* Submit pane 2 and wait for `waiting`. Click **Rewind** in pane 1,
  then **Create branch**. Pane 1 opened thread 63, leaving pane 2's
  preview visible. Stop pane 2 with Escape. Use Ctrl+Shift+F, type
  `usage` and press Enter twice. Undo, redo, quit and reopen the
  same slot. The original text and private draft returned in pane 2.
  The stored order was 63, 61. The branch pointed to prompt 1189 in
  thread 61. The original reply recorded 9 input, 12 cached, 4 cache
  writes, 16 output, 9 reasoning and 187500 microdollars of synthetic
  usage. Thread 62 recorded `Stopped`. There were two turns and no
  live turn. No real account, service or permission was used.

`02e37a5` extends the idle assistant path to stopped and failed text
turns with a saved result. Run the [final turn tests](../kern/desktop/rewind_final_test.py)
after the desktop build. The 13 combined checks include late events,
stale work records and a second active pane. Pending queues, live
replies, files and citations still block Rewind. Stopping a different
pane in the GTK trial does not establish rewind of a live request.
Live OpenCode sign-in, model overrides and remote resumption remain open.

### Desktop Rewind timing, December 14

On strixy, confirming a branch with 1000 earlier messages spent over
two seconds laying out the transcript again. In `27ad40f` the old
renderer can pass its measured heights to the new renderer in memory.
Each reused row must match by position, role, body bytes, provider and
width. The renderer measures rows with first-request captions again.
The [layout check](../kern/desktop/history_transfer_test.py) compared
the resulting trees, coordinates, editor transfers and scroll positions
with a cold render. It also changed one input at a time, rejected six
malformed blocks and checked a real branch. The GTK trial above preceded
this optimization. The new tests ran offscreen.

The [driver](../kern/desktop/measure_rewind.py) prepared a fresh
SQLite history for each pair, submitted one local Echo request, then
copied the store into native tables. It alternated program order and
history length. Each run checked both complete transcripts and exactly
one provider invocation. The PTY clock ran from Enter to the saved
notice. The desktop measured opening the review separately from clicking
**Create branch** through publication and replacement layout. Neither
desktop interval includes the first load, reading time or GTK painting.

Each cell gives median / nearest-rank p95 in milliseconds. Each group
has 20 measured pairs per history length after excluding pair zero.
The [earlier samples](kern-rewind-before.kn) used the desktop through
`96c6ce2` with Rune from `9b32e59`. The [later samples](kern-rewind-after.kn)
used `27ad40f` with Rune from `e187492`. Both tables include binary
hashes. The Rust release, importer, terminal driver and native store
were identical. The desktop and Rewind binaries changed, including
the extra stopped and failed reply checks. This compares two builds
under ordinary machine load, without isolating the effect of each change.

| Build | Group | Earlier messages | Rust terminal | Kern review | Kern confirmation |
| --- | ---: | ---: | ---: | ---: | ---: |
| Earlier | 1 | 2 | 11.520 / 28.642 | 4.844 / 5.235 | 12.367 / 14.660 |
| Earlier | 2 | 2 | 10.769 / 12.778 | 4.414 / 5.234 | 10.908 / 13.671 |
| Earlier | 1 | 1000 | 15.224 / 25.348 | 8.062 / 8.637 | 2425.057 / 2706.683 |
| Earlier | 2 | 1000 | 15.007 / 16.105 | 7.029 / 8.425 | 2261.771 / 2376.588 |
| Later | 1 | 2 | 11.141 / 27.217 | 4.745 / 5.023 | 11.189 / 14.068 |
| Later | 2 | 2 | 9.840 / 31.291 | 4.702 / 5.384 | 12.210 / 14.384 |
| Later | 1 | 1000 | 18.594 / 36.354 | 12.947 / 16.800 | 35.029 / 68.528 |
| Later | 2 | 1000 | 15.862 / 35.977 | 15.322 / 17.854 | 41.736 / 68.497 |

Long confirmations improved in both groups. Opening the long review
slowed in both. The short confirmation got slower in group two.
The Rust PTY had lower median confirmation times in every row. The
interfaces finish different work. The [terminal target](rewind-latency.md)
and the separate loaded benchmark still need their own evidence.
Large histories still pay the full initial layout cost. Next measure
that cold path and isolate review cost from rendering and storage.

Use the compiler setup below and the same resource limits. The earlier
build needs the driver from `85ccedb`. Run from the repository root.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$PWD/target"
bin/guard cargo build --locked --offline --release --bin omarchycode
bin/guard cargo build --locked --offline --example store_import
bin/guard kern/desktop/check
bin/guard python3 -B kern/desktop/measure_rewind.py
```

### Two-way draft runs and startup compatibility, December 14

In `6a3264a` and `bc2768e` the [native pair command](../kern/sync/README.md#run-both-directions)
accepts an approved scope, both saved workspace IDs, the epoch and the
last trusted generation. The first one-round desktop test expected
`complete` after simultaneous edits. It correctly got `resume`. The
test now requires progress before another bounded run, verifies each
returned position independently, then repeats insertion, undo, deletion,
compaction, reopening and a no-change exchange. Both paused private
queues kept their exact bytes in all three exchange modes.

`2eec9f7` adds an independent [private approval record](../kern/sync/README.md#private-caller-pin).
The host checks identity, scope, generation and the checkpoint digest
before continuing. Lost replies, divergent proofs, concurrent callers
and interrupted publication are covered by the native sync suite.
Exchange stops for review after an inconsistent write. Restoring the pin
and both workspaces together defeats rollback detection. These checks
require locally accessible workspaces. They do not close D4-C.

At `30a8b65` the [desktop startup check](../kern/projects/format.kn)
reads headers before workspace identity creation, diagnosis or a private
session. A build during development rejected a standalone Kern buffer
expression. Keeping the returned prefix offset fixed that build.
Run `bin/guard kern/projects/check` and `bin/guard kern/desktop/check`.
The disposable cases cover all 87 known tables with newer versions and
changed widths, an incomplete first log header, a writer replacing the
log, and a nonregular log. Opening a future log or a future usage table
through each of the three desktop entry paths exited once with status 2
and an update message. The file set and bytes stayed unchanged.
This does not detect every possible schema change, protect other entry
points or prove service restart behavior. G13-recovery remains partial.

In `236a08f` the [terminal editor](../kern/terminal/README.md) uses
Unicode 18 graphemes for editing and queue changes. Backspace removes
an entire cluster where the reference terminal can remove one scalar.
Oversized clusters display as an ellipsis while retaining their bytes.
Physical terminals and bidirectional terminal navigation remain open.
`497c569` adds [explicit OpenCode delivery](../kern/terminal/README.md#offline-opencode).
Use a synthetic peer and one registered folder. Only Grok offers
permission review.

### Integrated desktop and terminal checks, December 14

The rerun used the same compiler hashes and resource limits as the
earlier full replay. This time the four shared source directories
matched all 852 regular files from Kern `e187492`. The new navigation
probe exposed an assumption in the desktop fixture reader about the
Rust source surrounding the probe. In `85ccedb` the reader accepts both
source layouts. The frozen answers did not change.

Run `bin/guard kern/projects/check`, then the guarded checks for
`desktop`, `sync`, `watch`, `send`, `store`, `provider`, `terminal` and
`rune-needs` in order. Use `--rust` on the provider and Rune commands.
All passed, along with 14 activation checks, repository inventory,
Cargo formatting and ShellCheck on the affected check scripts.
The terminal tests used disposable PTYs. They verified a saved
OpenCode reply, failure and cancellation against Rust receipts,
two previews, a changed queued grapheme, restart and one saved
receipt following an interrupted acknowledgement.

The [mixed-direction replay](../kern/rune-needs/README.md#mixed-field-keyboard-movement)
in `a0e804e` checked 125740 keyboard transitions per profile and CPU
across 103 layouts on x86-64 and emulated ARM64. The fresh Rust capture
used desktop profile 18. The separate extended run documented there
includes 300 more seeded layouts. The integrated run used the smaller
fixed set. Before enabling this in the desktop, support negative
preferred columns in editor transfers and verify reflow, selection
painting and IME together.

### Provider shares in Usage, December 14

In `9142e47` and `a35fb7d`, open **Usage** with Ctrl+U and choose
**Providers**. The percentages refer to all retained providers in the
selected range, including those on other pages. The report retains at
most 64 providers in name order before ranking. The narrow layout puts
the shares below the counts. An unknown amount stays blank. A recorded
zero gets a zero share when the corresponding total is positive.
Costs and tokens are independent. No prices or savings were inferred.

Both `bin/guard kern/statistics/check --rust` and
`bin/guard kern/desktop/check` passed together. The first compared 98
share labels against the Rust desktop helpers, 12 complete reports and
30 local-time cases. The second checked range changes, paging, resize,
draft undo, all 17 original scenes and the measured history transfer.
The [statistics notes](../kern/statistics/README.md#provider-shares)
explain where exact integer arithmetic can differ from the Rust
floating-point display. These offscreen checks used synthetic data.
Live account collection and reset redemption remain open.

### Linked Codex accounts and the desktop host, December 14

**G13-limits remains partial.** At `a5724b2` the [Kern desktop](../kern/limits/README.md#read-linked-codex-accounts)
can check linked folders with an explicitly selected executable. Ctrl+L
opens Usage limits, including hidden profiles. The desktop can add,
link, hide, show and unlink profiles. It checks sign-in, displays remaining
usage, banked credits and the next expiry, and labels incomplete totals.
The first results can appear while slower accounts are still checking.

The [Rust desktop](../desktop/src/accounts.rs#L650) schedules checks
for up to 64 signed-in profiles with assigned caches every five minutes.
The [client](../src/provider/discovery.rs#L43) starts an app-server and
[reads account status](../src/provider/discovery.rs#L158). The
[quota projection](../src/provider/discovery/limits.rs#L16) and
[account display](../src/accounts/usage/codex.rs#L43) supply the reference
values. [Redemption](../desktop/src/limits.rs#L317) is a separate operation.
The Kern desktop checks status before querying usage, retains results in
memory and checks again five minutes after completion while the page is
open. It does not initiate sign-in or redeem credits. A linked profile
counts as custom and cannot send through the current preset launcher.

On strixy, run these checks serially with the cached Rust dependencies
and the Kern checkout available. The run used shared sources at
`2ecd7483823fbab3c4d757c4cb6b6b0da4f7e413` and a local compiler with SHA-256
`4bbceb6c75a877fcc958607d61d164e81fe50fe433b29692a72cd66400f8c5cb`.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard kern/accounts/check --check-rust
bin/guard kern/accounts/check
bin/guard kern/limits/check --rust
P3_VERIFY_GUARDED=1 bin/guard kern/desktop/check
bin/guard python3 -B tests/boundaries.py
```

The [profile tests](../kern/accounts/links_test.py) matched six Rust
projections and rejected conflicting writers. The [projection tests](../kern/limits/reading_test.py)
matched 111 synthetic results against freshly compiled Rust helpers.
The [transport tests](../kern/limits/probe_test.py) covered interrupted
notifications, missing accounts, timeouts, cancellation and cleanup.
The [desktop tests](../kern/desktop/live_limits_test.py) exercised both
viewports, 64 linked folders, hidden and signed-out profiles, partial
responses, stale results, restart of the timer and parked undo. All
17 desktop scenes passed. Formatting, ShellCheck, Clippy on the libraries
and the two new Rust reference programs, and the file inventory passed.

On an isolated Omarchy desk the running GTK window opened a disposable
two-pane workspace. Ctrl+L showed two quota windows for two synthetic
accounts. A third profile was signed out. Opening a card, cancelling
Unlink and pressing Ctrl+R kept the association and repeated the checks.
No real accounts, login, reset, delivery or external service were tested.
The folder chooser still needs a platform test.

**Source counts at `8fead79`.** The [inventory](boundaries.md#kern-port)
previously classified the Python hosts as development tools. The check
now follows local imports from both entry points. It counts 30,082
nonblank lines in 165 Kern files (85.3%) and 5,177 in 29 Python host files
(14.7%). The running desktop used Python, GTK 4, Pango, Cairo and a native
Kern task. The count excludes the Rust reference, external dependencies,
reference fixtures and work with no implementation. The
[completion rule](goal.md#completion-rule) still has an incomplete
workflow inventory. Four of 42 aggregate checks are verified, 37 are
partial and one is stale. Nine benchmark groups remain unverified.

All five parallel runs stopped on the provider quota. This integration
recovered the unfinished profile and quota work without changing their
checkouts. Resume terminal Rewind, desktop startup measurement and
mixed-direction editing from the existing work. Confirm real account
behavior separately and preserve explicit approval for any credit use.

### Terminal Rewind transaction and history timing, December 14

At `e419691` the [terminal build](../kern/terminal/build.py) produces a separate
[Rewind command](../kern/terminal/README.md#rewind-transaction). It
checks the workspace identity and locks the 32 private send slots for
the supplied directory before reusing the desktop branch transaction.
The [test](../kern/terminal/rewind_test.py) on strixy used the Rust
reference prompts for completed, stopped and failed text turns.
Two competing confirmations published one branch and one replacement
pane. The original messages and private draft snapshots survived.
Locked sessions, paused queues, unresolved sends, a corrupt snapshot,
a wrong identity, a shortened proof and cancelled acknowledgements
all prevented publication.

`bin/guard kern/terminal/check --rust` passed with the local Kern
compiler SHA-256
`c386ed49633f000330bfbfc04e52d252dfdef7a9861dcc49e58f752985fedc78`.
The check also replayed terminal rendering, editing, queues, delivery,
previews, Grok reviews and OpenCode against disposable terminals and
synthetic children. ShellCheck and the file inventory passed. The
inventory now counts 30,181 nonblank Kern lines and 5,177 Python host
lines. The new transaction contributes to source size before UI adoption.

At this checkpoint **A1-T10 was partial**. The [terminal integration
below](#terminal-rewind-and-shared-rune-december-14) adds keyboard
review, editor recovery and coordination with the delivery controller.

At `c9c91ba`, the [history comparison](../kern/desktop/measure_history.py)
ran the same desktop binary on both sides to test reproducibility.
With `kern/env.sh` sourced and the desktop built, run
`bin/guard python3 -B kern/desktop/measure_history.py kern/desktop/build/desktop --pairs 1 --rows 1000`.
The executable had SHA-256
`394d09c28f3876b35bc2589b1db33efa6fddd5444ca30773bb094a550de23cee`.
The ASCII and mixed text pairs each produced identical frames, including
the draft, selection and measured history. Across the four runs,
opening took 2.20 to 2.37 seconds and resizing took 1.81 to 2.21 seconds.
These observations exclude GTK and establish no speed advantage.
Reduce cold measurement and reflow cost before comparing two revisions.

### Terminal Rewind and shared Rune, December 14

Private `8d494f6` and `34af55e` on `kern-port` were checked against
shared Kern master `7f138ba73cdc53751e71ff4cb99920560d285b03`,
a descendant of `5980465`. The earlier Rune stress and desktop runs also
passed at `5980465`. For the second run I exported the pinned commit
from the shared checkout to a private directory under `/var/tmp`,
ran `make -j2 kern kern-cross`, verified `packaging/kern.lock` and
used the shared Z3 environment. The local SHA-256 values were
`315b6b267e1babfcabcd12f3e585ea65d7f06c9e340927564e1cde7d57b50a39`
for the compiler and
`fc239da6b880657c545a33a0f04620c176b324e963b77af1587e945ed1d1bd12`
for the cross compiler. The builds include debug paths.

* [Rune replay](../kern/rune-needs/README.md#reference-differences-and-replay)
  passed on Linux x86-64 and emulated ARM64. New hard-break coverage
  matched 441 layouts and 315,534 key transitions per text profile
  across CPU targets. These are Kern regression results. The Rust
  probe only supports the default mode.
* The [desktop](../kern/desktop/README.md) matched all 17 reference
  scenes, 7,079 boxes, 985 text widths and 5,010 pointer picks. The
  median warm split resize was 2.46 ms over 20 samples including the
  pipe and Python decoding. This excludes GTK and painting. There was
  no matched speed comparison.
* [Terminal Rewind](../kern/terminal/README.md#rewind-transaction)
  now opens from Ctrl+K or Ctrl+B then r in an editor. Ctrl+R after
  the last page commits the branch and saved pane replacement together.
  The original draft and directed selection survived restart. The
  [disposable terminal tests](../kern/terminal/rewind_test.py) covered
  stopped and failed turns, a completed offline send, a full four-pane
  layout, a 128 KiB prompt, stale replies, competing locks and an
  incorrect pane proposal. Losing the final status after publication
  initially displayed a cancellation. The corrected terminal reports
  uncertainty and blocks sends and further rewinds until restart.

Reproduce with `KERN_TREE` set to the built tree, `KERN` set to its
`kern` executable and the two-job offline settings in the
[terminal guide](../kern/terminal/README.md). Run each command separately.

```sh
bin/guard kern/rune-needs/check --rust --rtl-stress
P3_VERIFY_GUARDED=1 bin/guard kern/desktop/check
bin/guard kern/terminal/check --rust
bin/guard kern/branch/check
bin/guard kern/send/check --rust
bin/guard python3 -B tests/boundaries.py
```

The terminal matched 96 Rust pane rectangles, 11 transcript views and
17 screens from 18 editor snapshots. The branch suite passed 69
persistent calls and 76 interrupted replacements. The send suite
matched 27 desktop and 26 terminal snapshots. Six Rust terminal tests,
rustfmt and ShellCheck passed.
The inventory counted 30,490 nonblank Kern lines and 5,187 Python
host lines. This measures source mix only. The completion percentage
remains unknown.

**A1-T10 remains partial.** This path requires Linux x86-64, one trusted
private directory, matching saved pane order and finished text turns.
It replaces the selected pane, while the Rust terminal adds a pane.
Exercise attachments and citations next, then check a late reply after
Stop. No live provider or physical device was exercised.

#### x86 runtime follow-up

The same private code at `34af55e` was rebuilt with shared Kern
`7680533280cdf4302723c424a33fc0cfd7ed4a89` after the x86 byte
operation change. The rebuilt compiler SHA-256 was
`b6b1c7972f041f7d223e68aab0d490ab8345dc67f9298c80446935fdd0edd45f`.
The compiler input manifest and guarded desktop check above passed,
including all 17 scenes and 5,010 pointer picks. In a fresh private
directory the three terminal tests below passed, including 265 Rust
edge and deletion checks and 853 Unicode 18 break cases. There are
16 known Backspace differences where the Kern terminal deletes a
whole grapheme and the Rust terminal removes a scalar.

Keep the earlier desktop renderer with its adjacent `.faces` and
`.words` files as `$baseline` before rebuilding the desktop.

```sh
work=$(mktemp -d /var/tmp/p3-runtime.XXXXXXXX)
bin/guard python3 -B kern/terminal/build.py "$work/.build/terminal"
for check in rewind_test compare grapheme_test; do
  bin/guard python3 -B "kern/terminal/$check.py" "$work"
done
bin/guard python3 -B kern/desktop/measure_history.py "$baseline" --pairs 2 --rows 1000
```

Both alternating pairs produced identical frames, selections and
branches for each 1,000-row history. Medians in milliseconds exclude
GTK. Only the renderer changed between runs.

| Text | Kern | Open | Resize | Review | Confirm |
| --- | --- | ---: | ---: | ---: | ---: |
| ASCII | `7f138ba` | 2387.92 | 2053.32 | 23.42 | 158.20 |
| ASCII | `7680533` | 2244.74 | 1920.01 | 22.35 | 139.79 |
| Mixed | `7f138ba` | 1978.87 | 2052.47 | 83.77 | 27.15 |
| Mixed | `7680533` | 1881.25 | 1957.18 | 88.46 | 34.24 |

Mixed-text review and confirmation were slower. Two pairs with
variable process and storage costs cannot establish a speed advantage.

### Rewind with saved files and quotes, December 14

Private `bf84dfdc510a8a6da480f7aabb4e794424c82607` on `kern-port`
passed the guarded desktop, terminal and branch suites with shared
Kern `c101cc471e118d25aa06b2ca3f7e2df9faec5168`. I built both compilers
from an export in `/var/tmp` using `make -j2 kern kern-cross` and checked
`packaging/kern.lock`. The original shared checkout stayed untouched.

The [desktop](../kern/desktop/README.md#reviewing-a-rewind) and
[terminal](../kern/terminal/README.md#rewind-transaction) now show how
many files and visible quotes copy to the branch and how many stay
only with the last turn. Both matched the [eight Rust attachment
rows](../kern/desktop/reference/rewind_material.kn), including binary
bytes, an unavailable import, an empty file and the original citation
sources. The tests changed bytes on both sides of a 128 KiB boundary
and changed file and citation metadata during review. Each stale
confirmation left the workspace unchanged. A stopped turn with files
rejected late assistant, failure and stop callbacks before and after
publication. The terminal also exercised one visible prompt row at
56 columns by eight rows.

The Rust generators reproduced all 67 top-level desktop reference files.
The desktop matched 17 scenes, 7,079 boxes, 985 text widths and 5,010
pointer picks. The 18 focused desktop Rewind tests passed. Terminal
checks included 96 Rust pane rectangles and 853 Unicode break cases.
The branch suite checked 69 persistent calls, five compactions and 76
interrupted replacements. Five focused Rust tests, strict probe Clippy,
rustfmt, ShellCheck and the repository inventory passed. Use the
two-job offline environment above and the [desktop regeneration
steps](../kern/desktop/README.md#reference).

```sh
P3_VERIFY_GUARDED=1 bin/guard kern/desktop/check
bin/guard kern/terminal/check --rust
bin/guard kern/branch/check
bin/guard cargo test --locked --offline -p omarchycode --lib --test workspace --test attachments -- rewind_ citation::tests::
bin/guard python3 -B kern/desktop/measure_rewind_files.py
bin/guard python3 -B tests/boundaries.py
bin/guard bin/goal
```

The [file timing check](../kern/desktop/measure_rewind_files.py) changed
one retained blob in the same fixture. Each size had one warmup and
five measurements in alternating order. Medians include process startup,
review or checked publication and pipe transport. They exclude GTK
and painting. These are local costs without a matched Rust timing.

| Blob bytes | Review ms | Confirm ms | Review bytes |
| ---: | ---: | ---: | ---: |
| 0 | 1.337 | 4.653 | 369 |
| 131073 | 5.943 | 11.309 | 369 |
| 1048576 | 29.058 | 34.047 | 369 |

**A1-T10 remains partial.** These checks used offscreen renderers,
disposable terminals and synthetic providers on Linux x86-64. A saved
final result is required. Stop a running turn separately. Copied records
must fit in a 16 MiB transaction. Sending new files and structured
citations, live cross-device interruption and iPhone checks remain open.

### Direct Rune hard-break comparison, December 14

Private `89cd15024d7bcd81e337e2bc8e441dea87010a0f` uses public Kern
`f89404d985150207383a686c8268ee3d450ba61d`, verified on `origin/master`
with selection fix `becc8181a9c3c542dc63889f6e1a6e0f18a2ec95`.
Both compilers were built from that export and the compiler input
manifest passed. This supersedes the earlier frozen-only hard-break
evidence for the desktop editor profile.

The guarded [Rune replay](../kern/rune-needs/replay.py) passed with
`kern/rune-needs/check --rust --rtl-stress`. Profile 18 used live hit
and visual probes linked against the locked Rust editor
`30b9bd61eef04f10d510a97c65446ed38aa895b8`. Rust received the original
UTF-8. Only Kern used flag 4. Profile 17 used frozen Rune records.
Each profile passed the following comparisons on both Linux x86-64 and
emulated ARM64. Counts are per target.

| Layouts | Lines | Carets | Pointer hits | Directed selections | Key transitions |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 441 | 1579 | 8106 | 68577 | 49431 | 315534 |

Older runners can silently ignore the probe arguments. After the full
replay I required the `18 live` result and reran the hard-break check
with freshly linked probes. It passed again. Simulated legacy output
and frozen profile 18 output both failed as intended. The separate
punctuation stress cases kept 16 explicit ligature fallbacks.

I rebuilt the private renderer, Rewind readers and terminal against
the same export. The desktop navigation reference regenerated exactly.
The geometry, caret, navigation, hit and both Rewind tests passed with
1,276 pointer positions, 369 geometry replies, 955 navigation steps,
5,010 hits and 18 Rewind tests. The terminal Rewind, comparison and
grapheme checks above passed, including the 16 known differences in
Backspace behavior. Repository inventory and `bin/goal` passed.

These comparisons cover the shared text implementation. The desktop
still uses its existing visual navigation path. Integrating mixed
direction selection into that path and testing actual pointer and
keyboard input on devices remain open.

### Slop compiler discovery and mixed desktop editing, December 14

Private `18aae111928beffd375cd8aa34a99358acdb5293` adds
[compiler discovery](../kern/README.md#slop-compiler-compatibility).
Private `ee27877785af6f86e56a389a493146d5c0192d7b` integrates
[mixed fields](../kern/desktop/README.md#mixed-arabic-and-latin-fields).
P3 Code keeps its name, private remote, `kern-port` branch and existing
command paths. No fonts or app sources went into the public checkout.

I used isolated exports of three pushed public revisions. All compiler
input manifests passed. The shared Rune code was identical.

| Public master revision | Verification |
| --- | --- |
| `8ada99d423eac21a71216eaee20f3140bc60a7a2` | Initial desktop integration and full guarded Rust and Rune stress replay |
| `484f6d0bd48e41a1e256959764e3a83f344d29f3` | Updated native compiler, full Rune stress replay, private desktop, core and terminal checks |
| `d399a684ebf1289bff7fa6768aa949b8d7aac8a8` | Published Slop toolchain and compatibility links |

`kern/rune-needs/check --rust --rtl-stress` passed on the first two exports.
Both revisions ran the live hard-break comparison against Rust profile
18 and frozen profile 17 on Linux x86-64 and emulated ARM64. Each
profile and CPU matched 441 layouts, 8,106 carets, 68,577 pointer hits,
49,431 directed selections and 315,534 key transitions. The punctuation
stress set still had 16 explicit ligature fallbacks.

The second export built `kern` and `kern-cross`. I gave the same builds
local `slop` and `slop-cross` names in that export. The discovery test
ran the Rust body validation cases under each executable name, including
a path with spaces. It also rejected a missing explicit path and ignored
an unrelated command named `slop`. For each name I sourced
`kern/env.sh` in the export with the corresponding relative path,
changed back to P3 Code, compiled the assembled desktop and ran
`kern/terminal/build.py` into a fresh directory. The desktop, terminal,
durable controller, provider, receipt, Rewind, session, store and watcher
matched byte for byte across all nine outputs. These were same-build
aliases in a private staging directory.

After the [Slop rename](https://github.com/ParkerrDev/slop-lang/commit/d399a684ebf1289bff7fa6768aa949b8d7aac8a8)
reached public master I ran `make -j2 slop slop-cross` in its export.
The official build created both pairs of names as hard links. Discovery
and the two core smoke replays passed again. Fresh builds through
`SLOP=./slop` and `KERN=./kern` matched each other and the previous
nine binaries byte for byte. This includes the actual desktop binary
used in the full offscreen suite. The public change touched only the
README inside Rune. On this final revision I reran the full core
check, both targets' desktop and pane layout checks, the hard-break
replay with freshly linked Rust probes and the mixed desktop comparison.
All passed. The full terminal suite and the full Rune stress set ran on
the preceding revision.

`P3_VERIFY_GUARDED=1 bin/guard kern/desktop/check` passed all 17 scenes,
7,079 boxes, 985 text widths and 5,010 picks. The first run exposed
a fractional width conversion and a difference between logical and visual
arrow movement. I rounded the native wrap limit down before integer
conversion. The four-face replay still matches all 1,368 original logical
actions. With the reviewed Arabic font, 1,340 actions stayed identical.
The remaining 28 matched the pinned Rust editor's visual arrow behavior,
including host offsets inside marked graphemes.

[The mixed editor replay](../kern/desktop/mixed_test.py) compared 28
wide and narrow layouts with the original Rust probes at
`30b9bd61eef04f10d510a97c65446ed38aa895b8`. All 828 visible glyph
placements, 720 pointer hits, 1,372 key transitions and 553 selection
rectangles matched. Offscreen checks covered disjoint highlights, the
rightmost caret, split-pane focus changes, width changes, aborting a
bad signed column transfer, undo and fallback. The ordinary split
fixture measured 15.79 ms median for startup and layout over five runs,
and 1.34 ms for warm resize including pipe transfer and Python decoding
over 20 runs. These timings exclude GTK and do not establish a speed
advantage over another app.

`bin/guard kern/core/check` passed 21,226 cases and all 69 branch
operations. `bin/guard kern/terminal/check --rust` passed with disposable
PTYs and offline providers. It covered 96 Rust rectangles, 11 transcript
views, 18 composer snapshots, 853 grapheme cases, Rewind, restart,
queues, previews, review and OpenCode. The 16 known differences from
Rust's scalar Backspace remain. ShellCheck and the repository inventory
passed.

This closes part of the desktop integration gap above. The native mixed
path requires the reviewed faces and a supported regular field up to
4,096 UTF-8 bytes. Hebrew, unsupported combinations, mixed preedit and
longer drafts still need fallback. Test actual GTK input, display scaling
and Arabic input methods on devices next. The desktop and terminal still
use Python hosts. `bin/goal` reports four verified rows, 37 partial and
one stale. Overall completion remains unknown.

### Saved tool history in Slop, December 14

Private `389a5424821e9ba83a71f465e2e58a7092b0acef` adds the
[store reader](../kern/store/README.md#saved-tool-activity) for
[A1-T9](#a1-t9-live-and-saved-tool-calls). I built both compiler targets
from a clean export of [Slop f5abde5](https://github.com/ParkerrDev/slop-lang/commit/f5abde57677b2c99563fc339f414b225633c4e10)
with two jobs. The lockfile check passed. The workspace carries counts,
elapsed time and the saved turn identity. Only an explicit request reads
the latest 64 tool labels for one versioned reply.

On strixy, `bin/guard python3 -B kern/store/activity_test.py kern/desktop/build/store --rust`
matched 12 disposable Rust histories including 1,024 calls, mixed states,
control filtering, missing timings and the largest response. The reader
waited for a writer, ignored a torn suffix and refused stale versions.
`bin/guard kern/store/check` compared 29 saved results before and after
compaction. It passed alongside `bin/guard kern/branch/check`,
`P3_VERIFY_GUARDED=1 bin/guard kern/desktop/check` with all 17 original
scenes, three Rust work tests, example Clippy, ShellCheck and the boundary
inventory. The next step is to show these details in the writable desktop.
Live tool updates, per-call timings from the native provider and actual
device interaction remain open. No real provider or account was used.

### Expand saved calls in a reply, December 14

Private `7049b06cccc90eee83bf1995eb888d0e72cfaa89` connects the
[desktop](../kern/desktop/README.md#saved-tool-activity) to that reader.
Click the call count to see four rows at a time. Older and Newer reach
the latest 64. The selected reply stays visible, with one expansion per
pane. Reload closes the lists. The original Rust view uses a scrolling
list with icons.

On strixy the guarded desktop suite ran through `slop` at `f5abde5`.
All 17 scenes matched, including 7,079 boxes, 985 text widths and 5,010
picks. The mixed editor replay matched 828 glyphs, 720 pointer hits,
1,372 key transitions and 553 highlights. The terminal suite with
`--rust` passed through the same build's `kern` alias, including delivery,
queue recovery, previews, reviews and OpenCode. The boundary inventory
and ShellCheck passed. No live provider or user session was involved.

On [Slop 8bcecea](https://github.com/ParkerrDev/slop-lang/commit/8bcecea364aaa914cb34c48eae6e9ef7f671145b)
the two compiler names built identical native desktop and standalone
store binaries, also byte-identical to the versions built at `f5abde5`.
The 12 Rust store comparisons passed again. On x86-64 and emulated ARM64,
`python3 -B -m rune.rtl_nav.test_hard --rust18 BIDI_HIT VISUAL` passed
the frozen profile and live Rune `30b9bd61eef04f10d510a97c65446ed38aa895b8`.
The replay covered 441 layouts, 8,106 carets, 68,577 hits, 49,431
selections and 315,534 key transitions per profile and target.

`bin/guard python3 -B kern/desktop/work_test.py --rust` covered 15 sets
of Rust duration and count labels, the largest 132,688-byte packet,
132 damaged packets, seven invalid summaries, a damaged activity table
and an offline watched Claude fixture. Offscreen paint exposed clipped
durations and counts at 320 pixels. The corrected layout also passed
at 480 and 1,420 pixels. The full suite measured 3.67 ms median for six
expansions in 8, 40 and 2,048-message histories including pipe reads,
native layout and Python decoding. The focused rerun measured 4.24 ms.
Both exclude GTK paint.

**Measured cost.** The [paired reader test](../kern/desktop/work_test.py)
used four panes, 8,192 messages and 4,096 replies with both captions.
Across 20 alternating pairs the prior `5ac2772` standalone store returned
314,263 bytes in 4.081 ms median. The new reader returned 533,850 bytes
in 6.985 ms. All other snapshot bytes matched. The extra 219,587 bytes
and 2.904 ms matter near the 1 MiB limit. Reduce transfer overhead and
measure again. Live tool updates, timings for native calls and GTK
interaction remain open. The Python host still carries events. Overall
feature completion remains unknown.

### Saved history performance and GTK, December 14

At `fbd56265479ce4ea741097f7afb02144d6976310` the reader copies already
validated roles and hexadecimal turn keys. It checks a candidate row
before falling back to ordered lookup for sparse message IDs. Ordinary
text still uses JSON escaping. The store replay now covers out-of-order
turns, gaps within the predicted range, missing replies, the largest
signed ID, malformed roles and quoted multiline text.

On strixy with Slop `8bcecea364aaa914cb34c48eae6e9ef7f671145b` the
[paired comparison](../kern/desktop/README.md#saved-tool-activity) produced
the following median times. Each run includes startup and pipes. Compare
within each row. A separate exploratory run had different absolute
timings. These are local measurements of the reader alone.

| Workspace with 8,192 messages | Pairs | Earlier reader | New reader |
| --- | ---: | ---: | ---: |
| No issues, identical bytes against `e319787` | 100 | 6.011 ms | 4.811 ms |
| Issues on one in five replies, identical bytes against `e319787` | 100 | 5.824 ms | 4.913 ms |
| Before saved activity at `5ac2772`, equal outside the new table | 20 | 4.147 ms | 5.612 ms |

Both current snapshots still use 533,850 bytes. The cost over the old
reader without activity was 1.465 ms and 219,587 bytes in the final
comparison. The 1 MiB window limit still applies. Next measure paging
larger histories and the cost of live tool updates. No comparison with
another application has been made here.

The guarded store, branch and desktop suites passed on this revision
including the 17 scenes, 7,079 boxes, 985 widths and 5,010 picks.
Six expansions took 3.70 ms median. The `kern` alias built the same
standalone store and desktop bytes as `slop`. The 12 Rust activity
comparisons, terminal rebuild, terminal Rewind, 96 terminal rectangles,
11 transcript views and the 1,897-file boundary inventory passed.
The full terminal run preceded this snapshot optimization.

I opened the GTK workspace on an isolated 1,600 by 1,000 agent desk
using the two-pane synthetic history and private recovery. I typed an
unsent draft, opened both lists, paged to older calls and back, then
collapsed both and undid the draft. The unchanged second list, restored
first page and emptied editor each matched the corresponding screen
region pixel for pixel. Changing the saved reply version while the window
was open produced the refresh notice. Reload restored the correct list.
The test desk is closed. Delivery was disabled. This verifies saved
history on Linux. Running calls, native per-call timing, accessibility
and other platforms remain open.

### Timed tool calls, December 14

Private `4063dc1` adds [turn-bound tool previews](../kern/watch/README.md#live-tool-activity)
and saves durations under the existing reply transaction. I used a clean
export of published Slop `9902cf3e00486549f3beea3b163cf337e563dcfb` and
checked both compiler targets against the packaging lock. No changes
were needed in the shared checkout.

* `bin/guard kern/provider/check --rust` matched the synthetic streams.
  The additional `receipt.py` replay checked six timed turns across
  Claude, Codex, Grok and OpenCode against the original event labels.
  It covered out-of-order results, failure, cancellation, unfinished
  calls and results without starts.
* Guarded store, watcher, send and branch checks passed, including 28 Rust
  watcher outcomes. The new receipt test caught and corrected a version
  check that skipped timed rows. Zero, absent and interrupted durations
  survived compaction. Truncated, repeated and unpaired times were refused.
  All 1,024 measurements in the largest 4,220,984-byte receipt matched.
* The new channel is opt-in. Pipes can drop previews and the original
  untimed path remains available. No live accounts or real providers were
  used. Next, connect these updates to the writable desktop and check that
  only the matching saved reply inherits an open list.

### Live activity in the Slop desktop, December 14

At private `593b3779c57075daf86141c2fb05b4fb8f8f3cb8` the writable
[desktop](../kern/desktop/README.md#live-tool-activity) displays the newest
running tool and pages through the latest 64. It validates the entire
batch against the pane, thread, ticket, turn and byte offset. Expanding
the count during a send carries the choice into the matching stored
reply on completion, failure or Stop. Only the saved rows survive restart.

* The full `P3_VERIFY_GUARDED=1 bin/guard kern/desktop/check` passed
  on public Slop `9902cf3e00486549f3beea3b163cf337e563dcfb`. All 17
  scenes, 7,079 boxes, 985 text widths, 5,010 pointer picks and 15 Rust
  work captions matched. Provider and repository checks passed. The
  `kern` alias produced identical desktop, store, provider, watcher and
  receipt binaries. No shared edits were needed.
* Split streams, a closed reader, independent permission decisions,
  rejected identities and malformed batches preserved the saved reply.
  The two-pane tests covered late results, cancellation, 480 and 1,420
  pixel paint and editor isolation. The 8,192-event replay took 0.87 ms
  median per batch of 256 updates across 32 batches on strixy. This
  includes the renderer pipe, layout and Python decoding. A separate run
  took 1.12 ms. Both exclude provider time, GTK, drawing and polling.
  Six saved list loads and layouts took 2.69 ms median in the full run.
  No external application was benchmarked here.
* On an isolated 1,600 by 1,000 GTK desk, I sent a synthetic two-call
  turn, typed another draft and expanded the running list. One call
  failed and one completed. Both displayed 3.9s and saved 3,915 ms.
  The final reply replaced the text preview with the list open. I closed
  the desk and reopened the workspace and private session with delivery
  disabled. The draft and both saved durations were intact. Both desks
  are closed.

Tool previews are best effort and bounded to 512 KiB per turn. The
provider can supply a result without a start, leaving time unknown.
The host still uses Python for pipes, scheduling and GTK. Live provider
accounts, other platforms, running time in the heading, progress notes
and terminal display remain unverified or open.

### Live hard breaks and the x86 runtime, December 14

I verified the published compiler revisions in clean exports on strixy.
Both builds used at most two jobs under the guard with scratch data in
`/var/tmp`. The compiler input manifests passed.

* `kern/rune-needs/check --rust --rtl-stress` passed against Slop
  `9902cf3e00486549f3beea3b163cf337e563dcfb`. Profile 18 compared the
  actual Rust editor `30b9bd61eef04f10d510a97c65446ed38aa895b8` with
  both Linux targets. Profile 17 used the frozen reference. The hard-break
  run matched 441 layouts, 8,106 carets, 68,577 hits, 49,431 selections
  and 315,534 keyboard transitions per profile and target. The larger
  punctuation test retained 16 explicit fallbacks. ARM64 used emulation.
* The later x86 runtime in Slop `478360b4bcad20aae4d0cac1415de31de7ed3cf1`
  contained the same Rune source. I rebuilt the desktop, watcher, runner,
  reducer and store using both `slop` and `kern`. Each pair matched
  byte for byte. The full guarded desktop check with fresh Rust comparisons,
  provider checks and 28 watcher outcomes passed. The x86 compiler digest
  was `f96745d5ee02bc08873437adef91b20d142ceb14cfb01493b9f684123551736b`.
  The cross compiler digest was `880ed2017753a289667f25e198c71449ec1d7d465d4881c512f9dd65b0a52fee`.
  I did not repeat the entire cross-target stress run on the x86 change.

### Live desktop status, December 14

Private `1893d667008dbf827a74736462fb288325094b3e` matches the Rust
`working_status` clock and waiting text in 15 comparisons, including minute
and hour boundaries. The host samples the monotonic clock at watcher
startup and sends only changes in elapsed seconds or approval state. The
renderer binds updates to the current turn. A stale time, invalid flag,
different pane or late callback cannot change the heading. Polling may
skip elapsed seconds. Stop still removes the preview and uses the existing
stop control. Final elapsed time comes from the saved reply.

I verified a synthetic Grok review in an isolated GTK session on strixy.
Ctrl+G opened the request for pane one while its header said “Waiting for
approval”. I chose Deny. The heading cleared, the reply said “denied” and
the saved list showed the separate Lookup call. No real account, provider
or external action was involved. The desk is closed.

### Paired live activity measurements, December 14

Private `a039acdca066715595440e37e96a5946d6ab9ded` adds the
[paired replay](../kern/desktop/README.md#live-tool-activity).
I used the same desktop source, Rune includes, fonts and synthetic
messages for every build. Here A is Slop `9902cf3`, B is `478360b`.
Each cell gives the first and second process medians in milliseconds
for 64 pairs. Each process received identical events. The timed section
covers pipe transfer, layout and decoding. Startup, the watcher, the
125 ms poll interval and GTK paint are excluded.

| First / second | Status, 1 message | 126 events, 1 message | Status, 2,048 messages | 126 events, 2,048 messages |
| --- | ---: | ---: | ---: | ---: |
| A / B | 1.062 / 1.027 | 1.080 / 1.054 | 1.562 / 1.775 | 1.541 / 1.810 |
| B / A | 1.008 / 1.024 | 1.041 / 1.051 | 1.513 / 1.500 | 1.501 / 1.501 |
| Optimized A / optimized B | 1.191 / 1.196 | 1.208 / 1.182 | 1.407 / 1.404 | 1.419 / 1.411 |
| Optimized B / optimized A | 0.958 / 0.941 | 0.968 / 0.957 | 2.230 / 2.227 | 2.245 / 2.235 |
| B / optimized B | 0.980 / 0.997 | 1.032 / 1.001 | 1.418 / 1.462 | 1.466 / 1.485 |

Every compared tree, scroll position and selection matched. Both default
builds emitted the same 958,952-byte binary. The longer-history difference
in the first pair disappeared on reversal for tool updates. The x86
change applies to optimized tasks. Those builds differed in bytes and
both measured 927,720 bytes. On B the optimized binary saved 31,232
bytes and lost three of four latency comparisons against its default.
This replay establishes no consistent speed lead. I left the build
flags unchanged.

The guarded `kern/terminal/check --rust` also passed on B with the
shared adapter. It covered 96 rectangles, 11 transcript views, eight
streaming views, grapheme edits, interrupted sends, queue recovery,
Grok review and OpenCode. The terminal still uses the original text
preview protocol. Native live tool display there, matched comparisons
against other products and cross-device checks remain open. The inventory
covered all 1,898 tracked non-Rust files. The goal audit still reports
four verified rows, 37 partial and one stale. Source counts cannot
establish a completion percentage.

### Ordered terminal activity, December 14

Private `ef5bc22ae46d3801aa63047086630616defa27b3` uses the [ordered activity channel](../kern/terminal/README.md#live-assistant-text-and-tool-calls)
for explicitly requested terminal previews. The provider name stays on
the first line, which can now be a tool start. Stops clear the preview.
A saved assistant answer still contains only the final text.

I built against a clean export of published Slop
`5379aca93e3447b667fdfbaf564be25be56aa811`. Both compiler targets
matched the packaging lock. The `kern` alias rebuilt all terminal
executables byte for byte. The guarded desktop checks passed, including
17 scenes. I ran the terminal checks in groups after the combined command
stopped during preview testing. Rust regeneration matched, including
six tool lines, 96 rectangles and 11 transcript views. Rewind, viewer,
editing, graphemes, delivery, queue, preview, activity, Grok review and
OpenCode passed on disposable PTYs. The OpenCode stop fixture now
requires the read start before its waiting text and removal of both.
Tests also covered 125 stream splits, repeated and malformed events,
a missing text offset, the 512 KiB limit and private draft isolation.
ShellCheck, rustfmt, the file inventory and the goal audit ran locally.

For the same 512 frames and 65,536 assistant bytes, the
[adapter benchmark](../kern/terminal/preview_bench.py) measured these
medians on strixy over 100 alternating pairs per row. Bytes include the
turn binding. Times cover framing and serialization alone.

| Polls | Cumulative bytes | Ordered bytes | Cumulative ms | Ordered ms |
| ---: | ---: | ---: | ---: | ---: |
| 512 | 16,859,136 | 120,832 | 13.083 | 0.883 |
| 32 | 1,084,416 | 72,832 | 0.671 | 0.315 |
| 8 | 295,680 | 70,432 | 0.403 | 0.305 |

This measures no end-to-end speed lead. Live delivery remains opt-in
and best effort. No live accounts were used. The combined terminal
preview stops at 64 KiB. Next expose saved tool results independently
of a running process and verify restart, stale data and paging.

### Saved terminal tool history, December 14

Private `9043e5d8ae6e03488ab3d4568cb859d15fe4c68a` adds [Saved tools](../kern/terminal/README.md#saved-tools)
in the terminal viewer and editor. Ctrl+B then t opens the latest reply
with calls. Left and Right change replies. The store and terminal share
the native selection and label reader. The screen holds a consistent
snapshot without retaining the lock. Reopening or Ctrl+R refreshes it.

The guarded terminal suite passed in three consecutive groups using the
same generated binaries and fresh Rust references. The tests matched
64 retained rows out of 70. They covered 132,608 bytes of maximum-size
records, duplicate links, stale data, narrow wraps, missing versus zero
timers, control filtering, paste isolation and a backward selection after
restart. The synthetic Claude case went from live text to saved calls,
through compaction and back into a read-only viewer with identical
results. A stopped run reopened with two interrupted calls. A new
50-open run at 120 by 22 measured 0.113 ms median for the 70-call
fixture on strixy. The first run measured 0.198 ms. Both include the
locked read, rendering, pipe and test decoder. Neither measures a real
emulator or a live provider.

The native store matched 12 fresh Rust activity cases. The full store,
branch and desktop suites passed. The desktop covered all 17 existing
scenes, live approvals and saved calls. I verified Slop
`56dce30dc600e76215ca1dbdb23a0569faf455dc` on public master after
the first build at `5379aca`. Both targets matched the packaging lock.
All eight Linux terminal binaries matched across the two Slop revisions
and the latest `kern` alias, including the watcher. The public checkout
had concurrent changes and was left alone.

The inspector opens while delivery is idle. It shows the latest 64
retained calls per reply. Tool-only and text previews are still optional.
The goal audit remains at four verified, 37 partial and one stale row.
Terminal attachments, account switching, live-provider evidence and
a matched comparison with other products remain open.

### Terminal history costs and Rune replay, December 14

The [paired viewer check](../kern/terminal/measure_history.py) ran with
the native x86-64 terminal from `ef5bc22` and `9043e5d`. Both used Slop
`5379aca`. The latter binary also matched a new build on `56dce30`.
The table shows median milliseconds before and after adding Saved tools.
The second run reversed process startup order. All 800 paired screen
comparisons matched. Each pair included pipe transfer and decoding.
The tests used disposable stores and two persistent readers on strixy.

| Messages | Action | Before | After | Before, reversed | After, reversed |
| ---: | --- | ---: | ---: | ---: | ---: |
| 128 | Reload | 0.178 | 0.175 | 0.117 | 0.114 |
| 128 | Scroll | 0.120 | 0.119 | 0.097 | 0.095 |
| 8,192 | Reload | 2.118 | 2.082 | 1.517 | 1.565 |
| 8,192 | Scroll | 0.198 | 0.198 | 0.141 | 0.118 |

Large reloads were slower by 0.048 ms in the reversed run and faster
by 0.036 ms in the first. This does not establish a speed lead. The
viewer grew by 19,904 bytes, from 220,515 to 240,419. The comparison
covers neither another application nor real terminal paint.

I ran `kern/rune-needs/check --rust --rtl-stress` on published Slop
`56dce30dc600e76215ca1dbdb23a0569faf455dc` against the locked Rust
editor `30b9bd61eef04f10d510a97c65446ed38aa895b8`. Native x86-64 and
emulated ARM64 passed. The live profile 18 hard-break comparisons
matched 441 layouts, 8,106 carets, 68,577 hits, 49,431 selections and
315,534 keyboard transitions per target. Profile 17 used frozen data.
Both targets matched 17 desktop and 36 pane layouts. The extra 14,001
punctuation cases still include 16 explicit ligature fallbacks. Broader
script coverage and real hardware checks remain open.

### Terminal first requests and launch settings, December 14

At `a685216`, the [Slop terminal](../kern/terminal/README.md#first-request-and-launch-settings)
shows the first measured request beneath its saved reply. Zero stays
visible. Missing values stay blank. Ctrl+B then h selects the last
visible measurement. Ctrl+K lists Launch settings for the workspace.
An editor can set Codex and Claude Code separately. Enter confirms
the displayed choice for future turns. From a reply, the store also
checks its owner, revision, measurement and resolved profile under the
write lock. The viewer remains read-only.

I tested on strixy with the published Slop revision
`78561c04dc146bdb7d0bfef77874c441f4d3a380`. I exported that revision
without local changes, built with two jobs and checked the package
manifest. The `slop` and `kern` commands produced eight identical
executables. I ran the following offline with `bin/guard` and large
temporary files under `/var/tmp`.

- `kern/store/refresh --check-harness`, `kern/provider/check --rust`
  and `kern/terminal/check --rust` passed. The terminal reproduced the
  six saved Rust measurements and the four synthetic launches
  described below. I isolated the launch fixtures after a directory name collided
  with the delivery tests. The full rerun passed, including Rewind,
  draft recovery, queues, streaming, tool activity and Grok reviews.
- The [new checks](../kern/terminal/launch_test.py) cover 300 messages,
  stale versions and modes, 11 invalid bindings, changed measurements,
  competing editors, hidden profiles, control filtering, paste, resize
  and a lost acknowledgement. A lost response required a reload and
  left exactly one change on disk.
- `kern/store/check`, `kern/watch/check`, `kern/send/check --rust`,
  six Rust terminal tests, ShellCheck, rustfmt and the boundary inventory
  passed. The goal audit still lists four verified, 37 partial and one
  stale check. There is no verified completion percentage.

Four disposable terminals sent the same prompt to synthetic programs
that check the arguments and supply known token counts. Codex reported
10 for default and 3 for lean. Claude Code reported 23 and 0. The counts
survived a setting change, compaction and restart. The differences of
7 and 23 test reporting only. Real token savings and installed provider
behavior remain unverified.

I rebuilt `f6873ca` with the same compiler and ran
[paired history tests](../kern/terminal/measure_history.py) in both
startup orders. All 800 pairs of ordinary screens matched. Medians
below are milliseconds per decoded frame, including pipe transport.
The second pair of columns reverses startup order.

| Messages | Action | Before | After | Before, reversed | After, reversed |
| ---: | --- | ---: | ---: | ---: | ---: |
| 128 | Reload | 0.214 | 0.217 | 0.264 | 0.266 |
| 128 | Scroll | 0.185 | 0.190 | 0.171 | 0.172 |
| 8,192 | Reload | 1.838 | 1.887 | 1.940 | 1.979 |
| 8,192 | Scroll | 0.151 | 0.138 | 0.189 | 0.188 |

Reload was slower in both orders. The terminal grew from 240,419
to 264,867 bytes and its write helper from 352,819 to 355,531.
With `--captions`, 100 panel opens took a median 0.091 ms for
64 measured replies and 2.228 ms for 4,096. Previous and next took
0.033 and 0.029 ms at 4,096. The benchmark excludes emulator painting,
startup and other products. The next comparison needs independent
provider measurements on matched prompts. Terminal provider selection,
attachments and custom execution remain open.

### Directory runtime integration, December 14

I rebuilt private `a685216` with published Slop
`84811cb1a71003702d7f8673311206bbe4f4555f`. Both compiler names
produced the same eight executables. Six changed from the previous
compiler. The terminal grew by 40 bytes. The package manifest matched.

The terminal viewer, Saved tools, Rewind, launch controls and all
28 watcher outcomes passed. For the desktop I exported the private
code, controls and assets at that revision and ran the scene, font,
geometry, caret, navigation, mixed text, hit and harness checks from
`kern/desktop/check`. All 17 scenes matched 7,079 boxes, 985 widths and
5,010 hits. The 955 navigation steps, 1,276 pointer positions, 369
caret replies and setting changes across restarts passed offscreen.

The same terminal sources on both compilers matched all 800 paired
history screens. At 8,192 messages, median reload went from 2.084 to
2.205 ms, then from 1.543 to 1.556 ms with startup order reversed.
Scroll went from 0.220 to 0.224 ms and from 0.110 to 0.118 ms.
The new compiler did not improve this workload consistently. These
were targeted checks after the runtime change. The full terminal
suite above used `78561c0`.

### Reply excerpt boundaries in Slop, December 14

Slop revision `eef00cd918614d02f8662c52cc9bb34d204c512a` changes
byte comparison and search on x86-64. I rebuilt the same private
`a685216` terminal with both compiler names from a clean export.
The package manifest passed. The aliases matched on all eight outputs.
The terminal grew from 264,907 to 264,995 bytes.

Commit `a0538ab` adds [44 excerpt checks](../kern/terminal/launch_test.py) for
first lines, including breaks around powers of two from 16 through
2,048 bytes and a partial UTF-8 character at the cutoff. It passed
with both `84811cb` and `eef00cd`. On the new runtime the viewer,
Saved tools and private editor passed on disk.

Two disk-backed Rewind runs timed out, first after a turn was accepted
and then when saving a draft. Other applications were waiting on Btrfs
writes at the time. Rewind and the complete launch tests passed on
both runtimes with disposable fixtures under `$XDG_RUNTIME_DIR`,
without changing any timeouts. Reproduce by linking `.build` in an
empty private directory there to the absolute terminal build directory,
then passing the private directory to `rewind_test.py` and
`launch_test.py`. The small, memory-backed fixtures exercise recovery
logic but cannot verify disk durability.

I repeated the [history comparison](../kern/terminal/measure_history.py)
with those two compilers and memory-backed fixtures in both orders.
All 800 pairs matched. At 8,192 messages, median reload changed from
1.500 to 1.481 ms and from 1.511 to 1.446 ms. Median scroll changed from
0.131 to 0.114 ms and from 0.112 to 0.100 ms. These figures are specific
to the paired runs. Storage conditions differed from the earlier tests.

The desktop compiler failed to publish the executable on disk during
the same period of high write latency. I rebuilt the generated source
to a private runtime directory. Its 959,200 bytes matched the compiler's
unpublished file exactly. All 17 desktop scenes matched 7,079 boxes
and 985 text widths. The cause of the publication failure remains
unconfirmed. Before claiming disk coverage for this runtime, rerun
`bin/guard kern/terminal/check --rust` and `bin/guard kern/desktop/check`
on disk after the write stalls clear.

### Terminal provider handoffs in Slop, December 14

At `bbb7cbacfecb1c0bd11d3d52c110d3854f89565c`, open
[Providers](../kern/terminal/README.md#change-providers) with Ctrl+B then p
in an editor. Review the selected command's launch setting with h.
Enter previews a change and Ctrl+P confirms it separately. The picker
shows the local branch size and how much text a subsequent send would
use. It keeps private drafts out of the shared transaction.

For A1-T11 and G13-harness, [the new tests](../kern/terminal/providers_test.py)
matched five Rust provider changes across 15 tables. They preserved
selections, attachments, citations and original history through
compaction and restart. Two simultaneous choices created one branch.
Stale choices, a locked delivery slot, an occupied successor draft and
46 single-byte changes to the 4,736-byte selection record all stopped
publication. A lost acknowledgement blocked sending until restart.

Two separate 45-message handoffs kept the file locally. After an
explicit send, the captured offline Claude requests matched the
preview and saved transfer counts exactly. One used 32 history messages
(848 bytes) and one used 29 (96,205 bytes). Both sent zero files.
The terminal refused to use an unrelated executable for another
preset or a custom profile.

On strixy I built public Slop `28a399b04e3cabcb7b8c2f4d91c353fdc1c608fb`
and `00ab5ee9848df2f39ccaa03012e55b1d923cfeec` from published sources.
The Rune, forms and text inputs were unchanged from `eef00cd`. Each
revision produced identical sets of nine terminal executables under
`slop` and `kern`. The first revision matched the freshly generated Rust
terminal fixtures and passed all 14 suites from
[kern/terminal/check](../kern/terminal/check) individually. I used a
separate private directory under `$XDG_RUNTIME_DIR` per suite, with
`.build` linked to the on-disk binaries. The second revision passed the
provider, launch, Rewind and viewer suites with the same setup.
I repeated provider selection, launch and Rewind on disk with the
second revision. All three passed with the original timeouts. This
does not establish physical power-loss durability.
Six Rust terminal tests, rustfmt, ShellCheck and the file inventory
passed. The account reference check initially ran out of storage.
`bin/guard kern/accounts/check --check-rust` later matched all three
references on disk.

On `00ab5ee`, the [50-open check](../kern/terminal/README.md#reproduction-and-results)
with disk fixtures measured 3.085 ms median for four choices and
3.099 ms for 64. Moving down took 0.118 and 0.131 ms respectively.
On `28a399b`, I compared `4d1b977` and the new build in both orders
with [measure_history.py](../kern/terminal/measure_history.py) on
memory-backed fixtures. All 800 paired frames matched. At 8,192
messages median reload changed from 1.424 to 1.418 ms in one run and
2.073 to 2.080 ms in the other. Scrolling went from 0.166 to 0.168 ms
and 0.246 to 0.243 ms. There is no consistent speedup. The viewer grew
from 264,995 to 285,763 bytes and the new helper adds 492,355 bytes.

Both requirements remain partial. The configured executable stays
fixed for the session. Account sign-in, custom profile execution and
live token comparisons remain open. The store commits before the
successor's private draft checkpoint. After interruption, check both
panes and recover from the original thread if necessary. Next, test
interruption between those writes and surface the recovery choice on
reopen.

### Recovering a private handoff draft in the terminal, December 14

At `61c13a74ee5e93cc38fbbc81f6b1a8b45987e2c1`, a reopened terminal offers
[explicit recovery](../kern/terminal/README.md#recover-a-draft-after-a-handoff)
when a provider branch is saved but its draft is missing. Check the
source thread in Providers and press Ctrl+Y to copy the text and
directed selection. The original stays in the same private slot.
The terminal never sends the copy or writes it to shared history.

A synthetic PTY lost the acknowledgement after the real store committed.
On restart the new branch had an empty composer. Ctrl+Y restored the
original without a second handoff or delivery ticket. A separate
test stopped after the shared transaction, copied a reversed selection
over a multibyte character and reopened it after compaction. A changed
message, later typing, returning to the sender, a second slot and a
paused follow-up in a sibling pane all prevented a copy.
The terminal copied exactly 128 KiB and left a 131,073-byte original
intact without offering it.

On published Slop `00ab5ee9848df2f39ccaa03012e55b1d923cfeec`,
both compiler names matched across all nine terminal executables.
The fresh Rust terminal references matched and all 14 guarded suites
passed individually with the private fixture setup above. The expanded
provider suite also passed on disk.
With 64 choices and disk fixtures, median open took 3.009 ms and
moving down took 0.122 ms. The viewer grew by 7,120 bytes. Against
`cea6391` on the same compiler, all 800 history frames matched.
At 8,192 messages, median reload slowed from 1.400 to 1.440 ms and
from 1.362 to 1.372 ms in the reversed run. Scroll changed from
0.155 to 0.167 ms and from 0.101 to 0.096 ms. These are paired
viewer timings with memory-backed fixtures. They exclude startup.
The file inventory and ShellCheck passed.

A1-T11 remains partial. Recovery offers the original thread's latest
saved text, which can change after handoff. An intentional clear can leave
a branch eligible, so copying always requires an explicit choice. The
two stores still commit separately. Next, compare handoff counts on
the desktop and terminal using the same long histories and attachments.

### What crosses a provider handoff, December 14

At `c04449c09bc88abd4f014482f1f18c1d3c1a8e6e`, the desktop and terminal
use the [same Slop code](../kern/accounts/transfer.kn) to count branch
messages and files, preview text context and read the launch setting.
The desktop rechecks the counts, mode and prior selection before changing
panes. A changed file count, launch setting or profile prevented a stale
choice. The desktop now offers the stock OpenCode preset. A synthetic
child received the preserved draft. Adding a usage file made that
preset save only and prevented delivery.

The [four Rust captures](../kern/accounts/reference/transfer.out) each
used 45 messages, an attached file and a two-line private draft. Both
interfaces matched every full request digest and saved the same transfer
counts. Neither sent a file. Each branch retained its own file record.
Byte counts below cover the history portion of the text request.

| History | Messages shared | Bytes shared |
| --- | ---: | ---: |
| Short messages | 32 | 848 |
| Long messages | 29 | 96,205 |
| Last message with 40,000 four-byte characters | 1 | 98,301 |
| Errors only | 0 | 0 |

On published Slop `7790686d2a5d858bc051ba5b19024f2956132db1`,
`slop` and `kern` produced identical renderers, desktop pickers and
nine terminal executables. The guarded desktop suite, account suite,
fresh Rust account captures and terminal provider PTYs passed. The
terminal binaries matched those tested on `54e79ac`. Clippy for the
new example, formatting, ShellCheck and inventory passed. GTK, real
providers and devices were outside this run.

In [50 alternating pairs](../kern/desktop/README.md#choose-a-provider)
against `7b5d861` with the same compiler, median desktop picker reads
in ms were 0.528 to 0.521 for short messages, 1.665 to 1.855 for long
messages, 1.691 to 2.014 for the oversized message and 0.547 to 0.542
for errors. Timings include process startup and pipes, excluding paint.
On disk the terminal median for 50 opens with 64 choices was 3.189 ms.
Moving down took 0.126 ms.

A1-T11 remains partial. The new preview still builds a request to count
history. Next, avoid this extra work and repeat the matched timings.
Private and shared commits remain separate. Sending attachments, live
Grok results, multiple Codex launches and official sign-in from the
picker still need evidence.

### Measuring handoff history without copying it, December 14

At `40b8cf3c8bc41f9b5279f193f35f7b5bf092254f`, both pickers count
branch messages during the [store history scan](../kern/store/store.kn).
They use the same UTF-8 cut points as the text writer without building
a request. For bodies up to 32,768 bytes the byte length alone proves
that the scalar limit is satisfied. Larger inputs still need a scan.
The first replay caught a nonzero count treated as a failed Slop call.
The writer now checks that count against the number of messages shared.

Published Slop `7790686d2a5d858bc051ba5b19024f2956132db1` and
`f044f8636b2a8f31c23ab22080b9005939283065` produced byte-identical
desktop renderers, desktop pickers, standalone stores and nine terminal
executables with both compiler names. Rune, forms and text inputs were
unchanged. The guarded store, branch, watcher, send and desktop suites
passed. The watcher matched 28 Rust outcomes. All 14 terminal suites
passed individually with fresh Rust references and the timeouts from
`kern/terminal/check`. Provider, Rewind, launch and delivery fixtures ran
on disk. Other terminal suites used small private per-suite directories
under `$XDG_RUNTIME_DIR` with builds on disk.

The four Rust workspace handoff tests, fresh account captures, both
interfaces' four request digests, inventory and [14 boundary cases](../kern/store/turns.py)
passed. A separate local comparison used seed 7790686 for 128 mixed
Unicode histories around the 8,192, 24,576 and 32,768 scalar thresholds
and beyond. The old and new terminal picker packets matched. Each store
also matched an independently constructed text request.

Median [picker reads](../kern/desktop/README.md#choose-a-provider) in ms
from two separate comparisons, each with 50 alternating pairs per row.
The first compares to the new preview before optimization. The second
compares to the original picker with no history counts.

| History | `e5e24d3` | Optimized | `7b5d861` | Optimized |
| --- | ---: | ---: | ---: | ---: |
| Short | 0.465 | 0.472 | 0.498 | 0.496 |
| Long | 1.574 | 1.485 | 1.521 | 1.391 |
| Oversized | 1.837 | 1.805 | 1.517 | 1.646 |
| Errors only | 0.497 | 0.492 | 0.499 | 0.510 |

The long-history median improved in both runs. The oversized preview
still cost 0.129 ms over the original picker. The terminal median on
disk with 64 choices was 2.296 ms to open and 0.035 ms to move down.
These measurements exclude GTK and network activity. They do not
establish a lead over other products.

A1-T11 remains partial. Next, test interrupted desktop handoffs at the
boundary between the shared pane change and the private editor save.
Keep recovery explicit so a cleared draft cannot silently reappear.
The live provider and attachment gaps above remain open.

### Interrupted desktop provider handoffs, December 14

At `5a72470`, ending the desktop after the new pane committed but before
the private editor checkpoint left thread 63 empty. The original 17 bytes
were still saved on thread 62. The user had no recovery action in the
new pane. Private commit `c41857a955a611fd479cf38187e6e6e897fa00b9`
adds [explicit copy in Ctrl+M](../kern/desktop/README.md#recover-a-private-draft-after-a-handoff).
Slop records the intended fork privately and checks the actual shared
branch. Python carries the request, switches the display and waits for
the new private checkpoint. The original stays parked. No action sends
a prompt.

On strixy, a real GTK window on an isolated Wayland desk exposed a
second issue. Focusing the empty pane checkpointed an unchanged editor
and invalidated the offer. The final build kept the offer after a click
and a one-second wait. Selecting it wrote private revision 2 once. Both
threads held the same 17 UTF-8 bytes with anchor 17 and caret 14. The
neighbor kept its 19 bytes. Clearing the copy saved revision 3, retained
both earlier drafts and removed the offer. All 93 shared files kept
their checksums. The separate 176-byte private record was mode 0600 and
contained no draft body.

The compiler was built from published Slop
`f044f8636b2a8f31c23ab22080b9005939283065`. Its compiler, runtime,
forms, Rune and text inputs matched published `cedfee3`. Both `./slop`
and `./kern` produced byte-identical desktop renderers, face packs,
desktop pickers and all nine terminal executables. The desktop and
terminal session executables also matched. No public files changed.

* Guarded `kern/desktop/check` passed the 17 scenes and 5,010 pointer
  picks. The [new cases](../kern/desktop/handoff_test.py) exercise an
  abrupt process exit, lost acknowledgement, cancelled fork, exact
  262,144-byte limit, compaction, damaged record, blocked competing
  writer, stale transcript, recipient, pane order and newer typing.
* `kern/recovery/check --rust` passed seven histories, 37 deadlines,
  damaged snapshots, size limits and five interrupted writes.
  `kern/accounts/check`, its `--check-rust` replay and the terminal
  provider PTY tests passed, including four offline history deliveries.
  ShellCheck and the inventory of 1,918 tracked non-Rust files passed.
* With `TMPDIR=/var/tmp`, two build jobs and offline Cargo,
  `bin/guard python3 -B kern/desktop/handoff_test.py --measure` measured
  20 alternating pairs after three warmups. The median fork rose from
  12.993 ms to 15.555 ms with private recording, a 2.562 ms cost.
  The separate offer check took 2.716 ms median. These local timings
  exclude GTK painting and provider execution.

A1-T11 remains partial. Only the latest recorded fork in a private
slot qualifies, and any later editor checkpoint expires the offer.
Older sessions have no record. Physical power loss, live sign-in,
custom execution and sending attachments remain unverified here.
Next, check the cost of opening an ordinary workspace with no pending
handoff and reduce duplicate reads if needed. The port inventory is
85.6% native by nonblank lines. It measures code volume. `bin/goal`
still reports four verified, 37 partial and one stale top-level check.
Feature completion is unknown.

### Desktop handoff lookup cost, December 14

Private `f3ccb04abebec207eba3d2e4bb6bfa651cf6e177` uses a
[Slop probe](../kern/recovery/README.md#interrupted-desktop-handoffs)
to decide whether a window or provider picker should show the recovery
action. Previously every check reread all the parked editors. The probe
reads at most the 1,024-byte record for a missing or expired offer.
A matching record still triggers a fresh editor read, a second record
check and shared branch validation. Copy still requires the full check.

On strixy, `bin/guard python3 -B kern/desktop/handoff_test.py --measure-opens`
compared the full and advisory paths in the same executable. The test
alternated order over 20 pairs after three warmups. Times in milliseconds
include private session startup, pane restore and offer lookup. The
lookup alone includes reading the open panes. Renderer startup, shared
branch verification, GTK painting and shutdown are excluded.

| Record | Snapshot bytes | Full reopen | Probe reopen | Full lookup | Probe lookup |
| --- | ---: | ---: | ---: | ---: | ---: |
| Absent | 205 | 1.790 | 1.591 | 0.222 | 0.149 |
| Absent | 262,323 | 6.872 | 5.129 | 1.942 | 0.269 |
| Absent | 1,048,758 | 21.977 | 14.718 | 6.897 | 0.418 |
| Expired | 1,048,812 | 23.909 | 17.128 | 6.884 | 0.491 |
| Current | 220 | 3.789 | 3.783 | 0.313 | 0.344 |

At 1 MiB the absent case saved 7.259 ms median on reopen. The current
record cost 0.031 ms extra on lookup. Its end-to-end difference is too
small to claim a win. Linux process read counters confirmed that both
negative cases skipped the large snapshot. A damaged editor table
still stopped a positive lookup and the full check.

The native compiler and runtime came from published Slop
`924a8fa7081f69aa6be4068435daa023404a06c9`. Both compiler names produced
identical desktop, face pack, picker and nine terminal binaries. Only
the session helper changed from the prior terminal build. The desktop
suite passed all 17 scenes and 5,010 picks. The guarded recovery suite
with fresh Rust histories and both terminal editor and provider PTY
suites passed. The final desktop interruption test also checked the
checksum diagnostic. All data and providers were synthetic. Source
inventory and goal counts are unchanged at the displayed precision.

A1-T11 is still partial. A normal start reads the full editor table on
slot reservation and again on pane restore. Measure those two reads
before considering a combined operation. Preserve stale revision checks
and the separate confirmation read. Live provider and attachment gaps
from the preceding entry remain open.

### One private read for the opening panes, December 14

Private `424ed99c143d0be79e943d8e9be3aaee22e16389` changes both clients to use the
[Slop opening request](../kern/recovery/README.md#opening-all-panes-together).
The slot locks immediately. The first pane batch establishes the
revision from one validated snapshot. The old desktop read each saved
editor twice. A four-pane terminal read the same table five times.
Subsequent loads, provider handoff checks, reconnects and saves still
read current state. The snapshot schema and the original session
protocol are unchanged.

On strixy, the initial 4,194,486-byte fixture showed 4,194,854 bytes
read at reservation and a further 4,194,526 bytes during pane restore.
The paired benchmarks below ran the old and new protocols in the same
binaries. Each size used three warmup pairs and 20 timed pairs with
alternating order. Results are medians in milliseconds. Process read
counts include control messages and runtime overhead.

| Client | Open panes | Snapshot bytes | Separate reads | Single read |
| --- | ---: | ---: | ---: | ---: |
| Desktop | 2 | 205 | 1.861 | 1.811 |
| Desktop | 2 | 262,323 | 4.987 | 3.330 |
| Desktop | 2 | 1,048,758 | 13.253 | 5.939 |
| Desktop | 2 | 4,194,486 | 51.819 | 16.331 |
| Terminal | 1 | 227 | 1.456 | 1.358 |
| Terminal | 2 | 227 | 1.492 | 1.457 |
| Terminal | 4 | 227 | 1.510 | 1.497 |
| Terminal | 1 | 262,382 | 4.193 | 3.067 |
| Terminal | 2 | 262,382 | 5.464 | 3.194 |
| Terminal | 4 | 262,382 | 9.173 | 3.247 |
| Terminal | 1 | 1,048,815 | 8.356 | 7.728 |
| Terminal | 2 | 1,048,815 | 12.570 | 7.902 |
| Terminal | 4 | 1,048,815 | 21.557 | 7.993 |

The [desktop run](../kern/desktop/README.md#private-recovery) times
the private session, timer and restore with an existing renderer.
At 1 MiB the session read 1,049,162 bytes, down from 2,097,923.
The [terminal run](../kern/terminal/README.md) times the session and
terminal processes through receipt of the first frame. With four panes
at 1 MiB the session read 1,049,249 bytes, down from 5,244,494. Every
first frame matched byte for byte, including a directed multibyte
selection. Differences for tiny snapshots are too small to establish
a consistent speedup. Neither test times display painting or measures
a lead over another product.

The native compiler and runtime came from published Slop
`17a804818aad012c787dbd61f881d962d4605202`. The compiler, runtime,
forms, text and Rune inputs matched published `4592a4b`.
`./slop` and `./kern` produced identical desktop renderers, face packs,
pickers and all nine terminal executables. The private session executable
also matched between clients. All work stayed in the private checkout
and disposable directories.

* `bin/guard kern/recovery/check --rust` passed both opening modes,
  competing slots, a replaced snapshot before open, a stale write after
  open, malformed requests, saved Rust histories, 16 MiB limits and
  interrupted writes. A local mutation that reread the editor table
  before matching panes failed both clients' read count assertions.
* `bin/guard kern/desktop/check` passed all 17 scenes and 5,010 pointer
  checks. On an isolated Wayland desk I reopened an interrupted handoff,
  copied from thread 62 using Ctrl+M, closed the desktop, reopened the
  same slot and pressed Ctrl+2. The original and recovered 17-byte
  drafts retained anchor 17 and caret 14. The neighboring pane kept
  its 19 bytes. Neither private table changed on reopen. All 93 shared
  files retained their checksums. The desk was closed.
* `bin/guard kern/terminal/check --rust` passed all 14 suites against
  the fresh fixtures, including 16 malformed opening responses, PTY
  restoration, interrupted delivery, queued edits, previews and review.
  These were local synthetic children. No live provider or real account
  was used. The editor table remains unencrypted and owner-only.

Reproduce timings with `bin/guard python3 -B kern/desktop/recovery_test.py --measure`
and the [terminal benchmark instructions](../kern/terminal/README.md).
The guarded inventory reports 33,516 nonblank Slop lines and 5,659 host
lines. `bin/goal` remains at four verified, 37 partial and one stale row.
A1-T11 remains partial. Next, profile the extra private lookups for
pending handoffs in several panes. They still revalidate the source
separately from the opening read. Live sign-in and provider execution
remain separate checks.

### Terminal recovery after a provider handoff, December 14

Private `eece8798f65c1163ad3edbe306243988aa5b8c09` checks pending
handoffs while restoring the opening panes. The [session](../kern/recovery/README.md#terminal-handoff-queries)
returns one bit per candidate. Opening Providers rechecks availability.
Only Ctrl+Y in that list requests the source text for copying. An
independently opened editor still loads its own draft. The terminal
holds the workspace read lock from the final check through the private
save acknowledgement and releases it before the next key.

On strixy I compared `a8c0b5b` and the new build after four provider
changes committed before the private copy. Each [benchmark](../kern/terminal/README.md#measure-terminal-handoff-recovery)
used three warmup pairs and 20 timed pairs in alternating order.
Medians in milliseconds include both process starts and reading the
first complete frame. They exclude emulator painting and shutdown.
Every pair produced identical frames and preserved the editor snapshot
and workspace log.

| Bytes per original draft | Unrelated draft bytes | Visible panes | Previous ms | Current ms | Previous session bytes written | Current bytes written |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 1,048,576 | 1 | 8.349 | 5.010 | 29 | 31 |
| 0 | 1,048,576 | 2 | 11.776 | 5.023 | 38 | 31 |
| 0 | 1,048,576 | 4 | 19.319 | 5.229 | 56 | 31 |
| 128 | 0 | 1 | 1.502 | 1.447 | 178 | 31 |
| 128 | 0 | 2 | 1.602 | 1.421 | 336 | 31 |
| 128 | 0 | 4 | 1.602 | 1.506 | 652 | 32 |
| 131,072 | 1,048,576 | 1 | 12.375 | 7.096 | 131,131 | 31 |
| 131,072 | 1,048,576 | 2 | 17.904 | 6.992 | 262,242 | 31 |
| 131,072 | 1,048,576 | 4 | 30.209 | 7.211 | 524,464 | 32 |

For four maximum-size sources the session read 1,573,546 bytes, down
from 7,865,942, including protocol overhead for a 1,573,091-byte file.
A clean replay from the archived baseline measured 28.619 and 7.192 ms
with the same byte counts. A single absent source costs two extra
response bytes. The terminal executable grew by 1,752 bytes and the
session by 3,196. Tiny timings are sensitive to scheduling. This
comparison gives no evidence of a lead over another product.

Both builds used published Slop `5d68251a6b57d13545c7948e4613058eba742356`.
The compiler, native runtime, forms, Rune and text inputs matched
`17a8048`. The later compiler change at `b700700` affects WebAssembly.
Building through `./slop` and `./kern` produced identical desktop
renderers, face packs, pickers and all nine terminal executables.
The two clients use the same session binary.

* `bin/guard kern/terminal/check --rust` passed all 14 suites. A
  separate provider replay rejected eight malformed or contradictory
  replies before the first frame. The copy test checked the exact
  source and directed selection, unchanged siblings and original, and
  exclusion of a competing writer through acknowledgement. The previous
  build failed the read bound. An early unlock mutation let the writer in
  and failed the lock check.
* `bin/guard kern/recovery/check --rust` passed seven Rust histories,
  37 deadlines, mixed offers, private revision conflicts, empty and
  oversized destinations, interrupted saves and client isolation.
  `bin/guard kern/desktop/check` passed 17 scenes and 5,010 hit tests.
  All provider tests used synthetic children. No live accounts,
  physical power loss or display painting were tested here.
* The guarded inventory passed for 1,918 files outside Rust. It counts
  33,622 nonblank Slop lines and 5,659 host lines. The feature audit
  still has four verified rows, 37 partial and one stale.

A1-T11 remains partial. A saved empty destination blocks a copy.
Normal clearing removes that row, so the terminal can still suggest
the original thread's current draft after an intentional clear.
Next, distinguish that case from interrupted copies with durable
private evidence while preserving older drafts. Live account and
Mac sign-in checks also remain open.

### Remembering deliberate terminal clears, December 14

On `bff2c24` I copied the draft from thread 62 to 63, closed the
terminal, reopened it and cleared 63. Opening Providers immediately
offered the same copy again. Private `247bd3899264cf8a7af1cd3bcaa8abc903278797` fixes this for
new clears of recognized handoffs.

A direct edit that leaves the destination empty records a
[private dismissal](../kern/recovery/README.md#deliberate-clears-in-the-terminal).
The file has zero bytes and mode 0600. Its name identifies the
workspace, slot, project and two threads. Marker creation does not
change the workspace, the source draft or the editor table format.
It consumes no editor slot. Sending, editing a queue and replacing
text within one input batch do not record a dismissal. A new draft
on that branch restores normally.

* The [terminal regression](../kern/terminal/providers_test.py) failed
  on the old executable and passed on the current one. It exercises
  regular and interrupted handoffs, compaction, a new editor opened
  through Conversations, pane movement, simultaneous clears, replacing
  text and an unaffected fourth source.
* `bin/guard kern/recovery/check --rust` passed seven Rust histories
  and 37 save deadlines, all 68 occupied slots, other workspaces and
  windows, stale revisions, bad requests and protected paths. Five
  forced exits during a clear retained exactly the old or new editor
  snapshot. All five earlier interrupted save tests also passed.
* I ran all 14 groups from `kern/terminal/check` through `bin/guard`
  one at a time, discarding each group's temporary directory on exit.
  I ran `kern/terminal/freeze.py` separately and compared its output
  with `kern/terminal/reference`. The fresh Rust fixtures matched byte
  for byte. Two earlier attempts stopped during fixture generation
  under filesystem metadata pressure. The first exceeded the 30-second
  limit. The final run passed with the original timeout. No filesystem
  settings changed.
* `bin/guard kern/desktop/check` passed all 17 scenes, 5,010 hit tests
  and handoff recovery. The desktop and terminal session binaries match.
  Verification used disposable data, synthetic providers and offscreen
  frames on x86-64 Linux.
* The guarded inventory passed for 1,918 files outside Rust. Slop now
  accounts for 33,716 nonblank lines of the port and the Python host
  for 5,659. The goal still has four verified rows, 37 partial and one
  stale. The line counts cannot establish feature completion.

The suites ran on published Slop
`c52dbd725488abeed0644326c9c4d7228fe3299f`. I built the desktop
renderer, picker, font pack and all nine terminal binaries through both
`./slop` and `./kern` on that revision and on published
`ac460f11bff937bf21c063c7837da2daee7dc247`. All four sets matched
byte for byte. The terminal grew by 1,328 bytes and the session by
3,264 compared with `bff2c24`.

The [same first-frame benchmark](../kern/terminal/README.md#measure-terminal-handoff-recovery)
compared this build with the earlier `a8c0b5b` baseline. Four maximum
drafts took 8.630 ms versus 32.506 ms. One small draft took 1.545 ms
versus 1.512 ms. The new clear check had mixed results against the
immediate predecessor `bff2c24`. The first four-pane maximum case
went from 7.661 to 11.174 ms. Five repeats had new medians between
7.515 and 8.944 ms. The table includes all six runs with three warmup
pairs and 20 measured pairs per case per run. Values are medians of
the six run medians in milliseconds. Losses count runs where this
build was slower. Both versions read and wrote equal byte counts
throughout and produced identical frames.

| Source bytes | Panes | Previous ms | Current ms | Losses in six runs |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 1 | 6.3320 | 6.1580 | 2 |
| 0 | 2 | 6.3325 | 6.1110 | 3 |
| 0 | 4 | 5.7830 | 6.4675 | 4 |
| 128 | 1 | 1.4625 | 1.4560 | 2 |
| 128 | 2 | 1.5570 | 1.5180 | 3 |
| 128 | 4 | 1.4475 | 1.4500 | 3 |
| 131072 | 1 | 8.4605 | 8.0850 | 4 |
| 131072 | 2 | 7.6440 | 7.7410 | 4 |
| 131072 | 4 | 8.0570 | 8.1965 | 3 |

The largest median loss was 0.6845 ms for four absent sources.
Those opens skip marker lookup. These measurements do not establish
a consistent speed advantage for either of the last two builds. They
exclude painting, shutdown and the cost of saving a clear.

A1-T11 remains partial. Each dismissed pair leaves one private file.
Earlier clears have no record. Losing the file can restore a hint.
An interruption can leave some or all dismissals in place while the
previous editor snapshot still holds the draft. The terminal never
copies automatically. Physical power loss, live account consent and
Mac sign-in remain unverified. Next, check how handoff suggestions
behave when multiple windows open the same branch in different slots
and the original draft changes while the chooser is open.

### Terminal handoff review across windows, December 14

At `040fc9e` one window could confirm a copy after a second window
changed the recipient from Codex to OpenCode and back. Restoring a
different private revision under the open window could also close the
terminal. At `26393f0`, Providers shows the private slot. Opening and
confirming a copy compares the choice and history revisions of both
conversations under the workspace lock. A changed offer requires a
fresh review. A replaced private session pauses editing and keeps the
visible panes available.

* `bin/guard kern/terminal/check --rust` passed, including two simultaneous
  terminal slots, independent copies and dismissals, directed selections,
  a change back to the original recipient and six history edits followed
  by undo. Three private replacements stopped before showing an offer,
  copying a draft or publishing a handoff. The suite also checked five
  Rust provider transitions across 15 tables, 96 pane layouts, 18 editor
  snapshots, queue recovery, review and all four offline providers.
* `bin/guard kern/recovery/check --rust` passed with private slot
  conflicts, 16 MiB snapshots and ten interrupted saves and clears.
  The offscreen desktop `handoff_test.py` and `picker_test.py` passed
  against the existing desktop build. Both compiler names on published
  Slop `ac460f11bff937bf21c063c7837da2daee7dc247` built nine identical
  terminal binaries. The terminal grew from 298,635 to 302,307 bytes.
* The [provider benchmark](../kern/terminal/providers_test.py) used
  `--measure`, a 29-message history of 96,205 bytes and 50 opens and
  moves per profile count. The two runs reversed build order. At four
  choices the previous opening medians were 2.399 and 2.659 ms, versus
  2.362 and 2.426 ms here. At 64 choices they were 2.567 and 2.921 ms,
  versus 2.893 and 2.701 ms. The first large run lost 0.326 ms opening
  and 0.055 ms moving. This does not establish a consistent speedup.

A1-T11 remains partial. A rollback to the same private revision can
escape detection. These checks used disposable Linux sessions. Physical
power loss, live account consent and Mac sign-in remain open. Next,
bring saved prompt search and draft reuse to the terminal for B3.

### Reuse a saved prompt in the terminal, December 14

At `c91576d`, Ctrl+P in an idle Slop editor opens
[Saved prompts](../kern/terminal/README.md#reuse-a-saved-prompt).
Search by substring, press Right to preview, then Enter separately to
append the exact text. The selected range survives cancellation and
its text stays in place on append. The catalog and conversation stay
unchanged. Ctrl+P still confirms a reviewed provider change and opens
a pending Grok review in their respective contexts.

* `bin/guard kern/terminal/check --rust` passed on x86-64 Linux. All
  15 searches and 1,013 ordered results matched the Rust store. The
  Rust terminal's append produced identical bytes, including spaces,
  CRLF, emoji and a tab. The suite included private recovery, editor
  navigation, four offline providers, queued sends and Grok review.
* The [targeted catalog checks](../kern/terminal/catalog_test.py) also
  sent one synthetic turn, compacted the workspace, read the desktop's
  catalog page and reused the prompt in a second conversation. One
  ticket remained. Project drafts and private typing stayed separate.
  Tests covered two slots, termination during preview, a 512-byte query,
  a 128 KiB draft, pasted controls, changed and deleted rows and a held
  acknowledgement. A competing writer stayed out until the renderer
  finished. Losing the acknowledgement reopened exactly one copy.
  Removing the byte comparison let a same-length change through and
  failed the test.
* On published Slop `86120b71818bbb3d7fe0e98b2728d976c6ff91f3`, the
  two compiler names produced nine identical terminal binaries. The
  terminal grew by 15,544 bytes to 317,851. The regenerated fixtures,
  standalone Rust reference Clippy with warnings denied, rustfmt and
  ShellCheck passed. The isolated inventory covered 1,921 files outside
  Rust. Slop accounted for 34,070 nonblank lines and Python for 5,659.
  The goal still has four verified rows, 37 partial and one stale.

The [reproduction commands](../kern/terminal/README.md#reuse-a-saved-prompt)
generate identical prompt bodies for the two builds. These are median
milliseconds after three warmups and 20 samples.

| Prompts | Rust unfiltered | Slop open | Rust miss | Slop miss |
| ---: | ---: | ---: | ---: | ---: |
| 50 | 1.120 | 0.486 | 1.097 | 0.027 |
| 5,000 | 1.801 | 4.574 | 5.105 | 1.636 |

The large open took 2.773 ms longer. Slop loads the workspace on open,
then searches its snapshot. Its numbers include the frame, pipe and
Python decoder. Rust times the development build's store calls alone.
These numbers cannot rank the complete clients. B3 remains partial.
Cross-device sharing, revision browsing and terminal undo of a saved
message remain open. Next, isolate the cost of reopening a large catalog
while keeping the identity and byte checks at insertion.

### Reopening the terminal prompt catalog, December 14

At `9b9a221`, an unchanged transaction log and prompts table can keep
their decoded rows between opens. The reader compares every file byte
and both ends under the shared lock. It still checks workspace identity,
refreshes the other tables and revalidates the selected ID and prompt
before appending. A change in either file triggers normal parsing,
checksum validation and replay. A noncatalog snapshot drops the cache.
The comparison uses the existing 128 KiB search buffer. The terminal
grew by 1,264 bytes to 319,115.

The [paired check](../kern/terminal/README.md#reopening-a-catalog)
compared `1a2b94b` with this terminal on strixy. Every pair started
fresh processes, alternated the order of the builds and checked that
the frames matched on both opens. Five runs each discarded three
warmup pairs and measured 20 pairs per size. Values are the median
of the five run medians in milliseconds. Losses count runs where the
new build took longer.

| Prompts | Operation | Previous ms | Current ms | Losses |
| ---: | --- | ---: | ---: | ---: |
| 50 | First open | 0.800 | 0.803 | 3 |
| 50 | Reopen | 0.773 | 0.725 | 0 |
| 5,000 | First open | 6.710 | 6.485 | 1 |
| 5,000 | Reopen | 4.277 | 0.751 | 0 |

The largest first-open loss was 0.969 ms at 5,000 prompts. The repeated
opens improved in all five runs. The tests include the host pipe and
decoder. They exclude startup and painting, and the filesystem may
already hold the bytes. The previous Rust store timing used a different
boundary and cannot establish which terminal opens faster.

* The guarded `kern/terminal/check --rust` passed at published Slop
  `b3096c6ca02527209bbcc4b5fa253b7c5f1b8c9b`. I also built all nine
  terminal programs and ran the catalog tests at
  `206ca56610e524a79f407b6db88b6c03b744dd4e`. Both compiler names on
  both revisions produced identical programs. They also matched the
  terminal build used for timing at `86120b7`.
* The [catalog regressions](../kern/terminal/catalog_test.py) covered
  unchanged files and same-size replacements past 128 KiB with the same
  modification time, file growth and truncation, torn transactions,
  compaction, unrelated thread updates, workspace replacement and a
  damaged checksum. A build comparing only the first block failed
  on a changed prompt. The file inventory passed for 1,921 tracked
  files outside Rust.
* On both published revisions, `python3 -B -m rune.rtl_nav.test_hard`
  with `--rust18` and freshly compiled `bidi_hit` and `visual` probes
  matched the locked Rune `30b9bd61eef04f10d510a97c65446ed38aa895b8`.
  Native x86-64 and emulated ARM64 each passed 441 layouts, 8,106
  carets, 68,577 hits, 49,431 selections and 315,534 key transitions.
  Profile 17 used frozen references.

B3 remains partial. Every reopen still reads both files and the first
open still decodes them. This covers cooperating local writers. Device
sync and physical ARM hardware remain unverified. Next, compare the
Rust terminal's saved message picker, revision history and undo against
the existing Slop store before exposing revision controls.

### Editing saved messages in the Slop terminal, December 14

B3 advanced on the private `kern-port` branch. At `4b06b83`,
[Ctrl+E](../kern/terminal/README.md#edit-a-saved-message) searches the
focused conversation by speaker or text. Enter opens a detached editor.
Ctrl+R shows earlier versions. From the list, Ctrl+U and Ctrl+Y preview
Undo and Redo. Each change needs a separate Enter. It updates future
context without rerunning a tool or touching the private composer.
User edits update the prompt catalog. Assistant edits leave it alone.

The [helper](../kern/terminal/revision_store.kn) checks the workspace,
project, thread, speaker, version, current text and any chosen restore
text before committing through the original store planner. A competing
edit leaves the attempted replacement visible. If the final answer is
lost, the session blocks further edits and sends until reopened. The
[tests](../kern/terminal/revision_test.py) interrupted the writer before
confirmation and dropped a successful reply. They found zero changes
in the first case and one in the second.

**Local verification on strixy**

* Started with the published private tree `512cdbf` and built published
  Slop `8af2d57` in separate directories. The guarded
  `kern/terminal/check --rust` regenerated all Rust references. The new
  [recording](../kern/terminal/reference/revision.out) matched 1,677 hits
  over 13 pages and 12 saved changes for both speakers, including history,
  versions, redo eligibility and complete catalog order.
* The native store suite passed, including 19 revision commits, 17
  refusals and three stale writer races. Seven focused Rust workspace
  tests, standalone reference Clippy with warnings denied, rustfmt and
  ShellCheck passed. Disposable terminals covered competing editors,
  a held send, SIGTERM, selection recovery, undo after compaction and
  both size limits. Additional checks held desktop and terminal delivery
  locks and edited past an exact 32 MiB search page built from 16 log
  records. The Python table writer caps a single snapshot at 8 MiB.
* On published Slop `1af0371`, the live hard-break comparison used
  `python3 -B -m rune.rtl_nav.test_hard --rust18` with freshly linked
  `bidi_hit` and `visual` from Rune `30b9bd61`. Native x86-64 and
  emulated ARM64 each matched 441 layouts, 8,106 carets, 68,577 hits,
  49,431 selections and 315,534 key transitions. Profile 17 used frozen
  references.

**Codex and compiler integration**

The first fresh provider replay failed because the Codex double expected
the former display title. The published Rust client at `512cdbf` sends
`BooCode`. At `3cd5b25` the private Slop client and double use that same
title. The client ID is still `tasto`. Only the title changed in the 11
affected launch records. No public source changed.

* On Slop `1af03714f76751c17779774f0787a7b02b72defc`, the guarded
  `kern/provider/check --rust` reproduced the Rust fixtures, including
  79 streams, 57 launches, 16 reviews and 16 receipts. OpenCode added
  27 streams, 14 launches and 13 measurements. `kern/watch/check`
  passed 28 outcomes plus cancellation, exclusion and pressure tests.
  After the title fix, the terminal revision, launch and delivery tests
  passed again with the updated provider. The full terminal run above
  preceded that fix. All provider children were synthetic.
* All nine final terminal binaries matched byte for byte between
  `./slop` and `./kern` on that revision and on published Slop
  `e8b6d51d473a9c201d92b08bfa04739d360fde61`. The earlier full terminal
  run used `8af2d5788bb0721995e6825865321c4efdbb5903`. The only final
  binary difference from that run was the provider executable.
  The repository inventory passed for 1,935 tracked files outside Rust.

**Measurements**

The [measurement commands](../kern/terminal/README.md#measure-saved-messages)
used 523 synthetic messages and an independent store per build.
These are medians of three run medians in milliseconds, with three
warmups followed by 20 samples per run. Rust times the locked debug
store calls. Slop includes the terminal pipes, rendering and host frame
decoder. Saving includes the transcript refresh in Slop. These scopes
differ and neither includes screen painting.

| Operation | Rust store | Slop terminal |
| --- | ---: | ---: |
| First page | 2.390 | 0.348 |
| Query with no match | 1.936 | 0.112 |
| Edit the latest reply | 17.315 | 2.417 |

The Rust save medians ranged from 5.061 to 18.387 ms. For a 2 MiB
ASCII reply the original Rune scanner took 104.126 ms to open the
editor and 32.486 ms to replace the last byte. Skipping the property
lookup for adjacent ASCII except after CR and using direct widths for
printable ASCII reduced those to 24.890 and 20.286 ms. Both improved in
all three runs of ten samples each. The short save was slower in two
of the three runs, by up to 0.175 ms. That comparison used the same
Slop compiler and two local builds before and after the shortcut.

Five timed builds after one warmup each alternated `512cdbf` and
`4b06b83` with Slop `8af2d57`. Median time to build all nine terminal
executables increased from 179.241 to 183.261 ms. Their combined size
grew from 1,918,275 to 1,948,963 bytes. On the same 523-message store,
ten alternating launches after three warmups took 1.577 and 1.496 ms
to the first frame through the Python host. The viewer's median Linux
resident high water mark at that frame rose from 642 to 676 KiB.
That excludes the host and helper processes.

B3 remains partial. Unsaved message edits are window-local. Movement is
logical. The editor changes text only. It cannot branch or retry directly
from the selected message. Cross-device reuse, physical terminals and
file rollback remain unverified here. Next, compare Rust branches and
retries from either speaker with the existing Slop branch transaction.

### Branching and retrying saved terminal messages, December 14

B3 advanced in private commit `84b83fd`. In the
[message editor](../kern/terminal/README.md#branch-or-retry-a-message),
Ctrl+B previews a branch through a prompt or reply. Ctrl+S previews a
resend from a prompt or regeneration from an unchanged reply. Enter
confirms on the last page. The new pane opens beside the original.
The source keeps its draft and selection. The review warns when this will save
a locally changed pane order. A retry opens a private draft. Sending it
requires a separate Ctrl+S in a delivery-enabled composer.

The [helper](../kern/terminal/fork_store.kn) compares the exact request
and planned transaction under the workspace write lock. This covers
the private retry text, the prefix copied to the new branch, settings,
attachments and pane order. Publication writes the branch and panes
in a single log frame. The [tests](../kern/terminal/fork_test.py) killed
the writer before the final acknowledgement. No branch appeared. A
dropped success reply left one branch, the reviewed text available to
copy, and no send ticket. Repeated Enter after a conflict left the
original intact.

**Checks on strixy**

* The guarded terminal suite with fresh Rust references passed on
  published Slop `087d2fe40b401793c419bb1f379e7b6ed711e738`. All nine executables
  matched byte for byte between `./slop` and `./kern`.
  Rebuilding against public master
  `f83040911b3de1ff33c8f05a88fc13277bb17290` produced those same
  nine binaries under both names. The branch tests passed again.
  All builds used the low-priority guard, two jobs at most and
  disposable directories under `/var/tmp`.
* The ten [Rust cases](../kern/terminal/reference/fork.out) matched
  branch titles, source and version, model choice, copied history,
  catalog and retry text. The guarded branch suite passed 69 operations,
  18 separate schema compactions and 76 interrupted replacements. Six
  Rust workspace tests, reference Clippy with warnings denied, rustfmt,
  ShellCheck and the private file inventory passed.
* Separate terminal sessions competed for the same branch. Only one
  succeeded. Coverage includes nested branches, a recovered draft already
  using the proposed ID, closing and reopening by ID, Unicode, 128 KiB
  prompts, 2 MiB replies and binary files. An offline PTY cancelled the
  countdown, reopened and explicitly sent the same prompt once. There
  was one bound ticket and one synthetic reply. No live accounts ran.
* The live Rune replay against Rust `30b9bd61` passed on Linux x86-64
  and emulated ARM64. Both the frozen and live profiles covered 441
  layouts, 8,106 carets, 68,577 hits, 49,431 selections and 315,534
  keyboard transitions per target.

One additional test initially failed. Reading an idle delivery snapshot
cleared the request bytes needed by the next slot. The
[slot check](../kern/terminal/rewind_guard.kn) now restores the request
boundary after each read. Two idle files passed. Inserting a queued job
before confirmation cancelled the transaction. The full suite above
includes this correction.

**Local measurements**

The [regeneration measurement](../kern/terminal/README.md#check-branch-behavior-and-timing)
used the same six messages and earlier edit. Over three runs with ten
samples each after three warmups, the median of the Rust store medians
was 6.060 ms. The Slop terminal medians were 1.309 ms for review and
3.440 ms for confirmation, reload and private checkpoint. The terminal
timers include the pipes and frame decoder. The Rust timer covers the
store call. These different scopes cannot establish an end-to-end lead.

On Slop `087d2fe`, three paired runs alternated the private `670f00f`
baseline and `84b83fd`. Each measured five builds after one warmup,
then ten launches after three warmups. The workload was the same
523-message store, 120 by 22 cells and identical first transcript. The
table gives the median of the three run medians. Launch was slower
in two runs and faster in one. Build time and peak viewer memory grew
in all three. No measurement includes emulator painting.

| Local measurement | `670f00f` | `84b83fd` |
| --- | ---: | ---: |
| Build nine executables, ms | 220.531 | 232.655 |
| Combined bytes | 1,949,971 | 1,975,155 |
| First frame, ms | 1.537 | 1.572 |
| Viewer high-water mark, KiB | 674 | 698 |

B3 remains partial. A retry with attached files is refused. The private
checkpoint follows the shared write. Interruption between them can
leave a branch without its draft. Restart does not send it. Conversation
branches leave working files untouched. Physical terminals, cross-device
reuse and separate file rollback remain unverified here. Next, recover
interrupted draft transfers without attaching text to a reused thread ID
and compare attachment-bearing retries against the reference.

### Recovering interrupted terminal retries, December 14

Private commit `d52d762` closes the gap recorded above for text retries.
I reproduced it on `832213f` by dropping the final confirmation.
The shared store had thread 63 and the session still contained only
thread 62. The same test now compacts the shared log and reopens the
terminal. Both drafts survive and there is no send ticket.

The [session](../kern/recovery/README.md#terminal-retry-recovery)
preflights the complete private editor checkpoint and syncs a pending
record before the terminal authorizes the branch. The
[store](../kern/store/README.md#terminal-retry-receipts) publishes
the branch, pane order and a fresh 128-bit receipt in one frame.
The new shared row records the thread, provider, last copied message
and receipt. It contains neither the retry text nor a hash of it.

On reopen the [terminal](../kern/terminal/retry.kn) checks the evidence
under the workspace lock. It restores a matching draft once, including
when the pane is closed. The [review](../kern/terminal/README.md#recover-an-interrupted-retry)
keeps unverified text separate. Ctrl+K then Enter saves a new private
UTF-8 file. Ctrl+D then Enter on the last review page discards the
pending record. Ctrl+Q leaves it for the next open. None sends a prompt.

**Verification on strixy**

* The [interruption tests](../kern/terminal/retry_test.py) killed a
  disposable instrumented session at five private staging steps and six
  checkpoint or cleanup steps. An identical second attempt on the same
  thread number received a different receipt. A changed provider, new
  tip, revised prefix, newer private editor, absent branch and wrong
  receipt all kept the prompt separate.
* Tests covered the 128 KiB limit, compaction, hidden destinations,
  another private slot, corrupt records, unsafe permissions and a
  replacement between review and acceptance. All 48 incomplete branch frames
  kept the draft separate. Restoring the complete frame recovered it
  once. A disposable PTY with delivery enabled saved a private copy
  and returned to editing without sending.
* Guarded `kern/terminal/check --rust`, `kern/recovery/check --rust`,
  `kern/store/check`, `kern/branch/check`, `kern/send/check --rust`,
  ShellCheck and the repository inventory passed. The full suites used
  published Slop `a82f15482c2bbfc9b326cd086ab62b3a65065f22`.
  At `4e96a44010b42eeedbd7069207c8c514db36fa76` both `./slop` and
  `./kern` produced all nine terminal executables byte for byte as
  tested. The branch and recovery tests passed again on this build.
* The Rune hard-break replay on Linux x86-64 and emulated ARM64
  matched live Rust `30b9bd61` and the frozen profile. Each covered
  441 layouts, 8,106 carets, 68,577 hits, 49,431 selections and
  315,534 keyboard transitions.

**Local timing**

The [retry timer](../kern/terminal/README.md#check-branch-behavior-and-timing)
ran three paired trials in alternating order on disposable workspaces.
Each cell gives the median of three run medians in milliseconds, with
ten samples after three warmups per run. The first retry creates the
receipt table. The second reuses it. The timers include pipes and
frame decoding and exclude provider work and emulator painting.

| Retry and prompt | Preview `832213f` | Preview `d52d762` | Confirm `832213f` | Confirm `d52d762` |
| --- | ---: | ---: | ---: | ---: |
| First, 12 bytes | 1.103 | 1.184 | 3.495 | 7.110 |
| First, 128 KiB | 10.615 | 11.076 | 15.597 | 22.655 |
| Second, 12 bytes | 0.869 | 0.908 | 3.531 | 5.467 |
| Second, 128 KiB | 10.631 | 12.275 | 17.273 | 22.323 |

All four confirmation medians grew. Confirmation now includes syncing
the private retry before branch publication and clearing it after
the private checkpoint. Preview also measured slower in all four cases.
These timings do not isolate the cost of each operation.

B3 remains partial. Recovery uses the original private directory and
slot. A failure before private staging can lose the unsaved edit without
committing a branch. A stop during export can leave a partial file and
the pending original. Receipt rows are retained. Coordinated rollback
of both directories, physical power loss, cross-device recovery and
physical terminal behavior remain unverified. Retry still refuses prompts
with files. Next, compare the Rust retry attachment manifest and native
branch output, then carry the verified bytes through private recovery
and bound delivery.

### Retrying archived files in the terminal, December 14

On `2f6e965` a valid ten-file retry stopped at the branch preview.
Private commit `9a2da0f` lets the [terminal](../kern/terminal/README.md#retry-with-archived-files)
open an edited resend or a regenerated reply as a private draft. No
send starts on branch creation or restart. With delivery enabled,
Ctrl+S opens a separate file review. Enter on its last page starts
the three-second countdown. Only that first turn carries the files.

The [receipt](../kern/store/README.md#terminal-retry-receipts) binds
the saved prompt and ordered file metadata to the archived bytes.
The store rechecks the bytes under the write lock. It commits the
copies, prompt, turn and ticket together. The private edit stays
out of shared history until acceptance. The [watcher](../kern/watch/README.md#reviewed-retry-files)
uses a private directory for the copies. The terminal removes it
when the watcher exits.

**Verification on strixy**

* The [file tests](../kern/terminal/files_test.py) compared ten files
  after the original disk sources were removed. Offline Codex, Claude,
  Grok and OpenCode children matched the Rust resend manifest and
  exact bytes. Claude also matched the regeneration manifest. Later
  text turns carried no files.
* Same-size replacements after preview, restart and during countdown
  blocked release. Cases included 100 files, rejection at 101, partial
  staging, a preexisting destination, five torn transaction prefixes,
  a duplicate ticket, lost acknowledgement and compaction. Stopping
  after acceptance of 131,073 bytes cleared the staging directory and
  preserved newer typing.
* With published Slop `9409fc2f17dcc5d423ee357d5b89eb38d5715b25`,
  guarded `kern/terminal/check --rust`, `kern/watch/check`,
  `kern/send/check --rust`, `kern/branch/check`, `kern/store/check` and
  the headless desktop delivery test passed. Both `./slop` and `./kern`
  produced the same nine executables as `4e96a44`, byte for byte.
  The four Rust attachment tests, reference lint and formatting,
  ShellCheck and repository inventory passed. The final expanded
  file tests passed separately.

**Local timing**

The [file timer](../kern/terminal/README.md#check-branch-behavior-and-timing)
used a six-message history, a 120 by 22 terminal and the same edited
prompt on disposable stores. Each cell gives minimum, median and maximum
milliseconds over seven samples after two warmups. Preview and confirmation
include pipes and frame decoding. Target capture starts a separate store
process. The timers exclude countdown, provider time and emulator painting.

| Payload | Preview | Confirm draft | Capture target |
| --- | ---: | ---: | ---: |
| No file | 1.226 / 1.259 / 1.418 | 4.994 / 6.627 / 8.765 | 3.127 / 3.366 / 3.544 |
| 4 KiB | 1.051 / 1.475 / 1.752 | 5.927 / 6.372 / 9.472 | 2.799 / 3.868 / 4.903 |
| 131,073 bytes | 8.362 / 10.450 / 12.898 | 14.786 / 17.328 / 19.206 | 6.956 / 7.895 / 10.947 |
| 1 MiB | 52.631 / 55.753 / 69.220 | 68.735 / 135.059 / 147.277 | 39.532 / 68.538 / 78.346 |

Confirmation reached a 135 ms median at 1 MiB. CPU throttling increased
during the run. Process visibility was incomplete and energy was
unavailable. These local timings establish no comparative speed lead.

A1 and B3 remain partial. The whole transaction must fit 16 MiB and
each image must fit 10 MiB. Rust allows larger non-image files and
larger totals. Missing bytes or noncanonical file tokens block a
native retry. Killing the host can leave its staging directory behind.
Physical power loss, live providers and cross-device restoration remain
untested. Next, reduce repeated reads during confirmation while retaining
the byte checks, and cover adding, removing and queuing files.

### Checking large retry files faster, December 14

Private commit `3145ddb` changes how the [native hash](../kern/send/digest.kn)
reads each 64-byte block. It prepares the seven BLAKE3 word orders
once per process and reads each word directly. The compressor keeps
intermediate sums and rotations local. Each retry still checks the full
archive at every previous verification point. Receipt formats, launch
rules and size limits stay the same.

**Paired measurements on strixy**

The [retry timer](../kern/terminal/README.md#check-branch-behavior-and-timing)
ran on disposable copies of the same six-message conversation as above.
The baseline was `5f506e4`. Four pairs alternated which executable ran
first. Each entry gives the median of four run medians in milliseconds,
with two warmups and seven observations per run and payload. The
baseline was measured again because the earlier single trial varied
substantially.

| Payload | Preview before | Preview after | Confirm before | Confirm after | Target before | Target after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| No file | 1.17 | 1.29 | 22.83 | 15.88 | 4.23 | 4.12 |
| 4 KiB | 1.46 | 1.29 | 7.34 | 6.76 | 3.64 | 3.62 |
| 131,073 bytes | 9.08 | 4.99 | 15.65 | 12.23 | 9.41 | 6.97 |
| 1 MiB | 61.81 | 33.69 | 73.95 | 45.59 | 42.68 | 26.58 |

All three 1 MiB measurements improved in each pair. The text-only
preview slowed in all four pairs. Small confirmations and target
captures varied considerably. CPU throttling increased in all eight
runs and some showed CPU or I/O pressure. This comparison covers
only the two private builds on this host. The four changed executables
grew by 612 bytes in total and each declares 96 additional table words
and one flag.

**Checks and limits**

* All 34 [Rust digests](../kern/send/reference/digests.out) matched
  on Linux x86-64 and emulated ARM64. Changing the permutation,
  shifting one bit too few or skipping the last permutation row
  failed the comparison.
* A separate local comparison exercised the larger sync digest
  limit on both targets. All 576 spans per target matched Rust.
  It used zeros, bytes set to 255 and seeded random bytes, with
  variable offsets and lengths from one byte through 1 MiB. The
  temporary harness used seed 9409. Only the 34 vectors above are
  checked into this repository.
* Guarded `kern/send/check --rust`, `kern/terminal/check --rust`,
  `kern/watch/check`, `kern/branch/check` and
  `P3_VERIFY_GUARDED=1 bin/guard kern/sync/check` passed.
  Offscreen desktop delivery, 18 Rewind cases and draft exchange
  passed. Clippy, rustfmt, ShellCheck and the tracked file inventory
  passed. Both `./slop` and `./kern` at
  `9409fc2f17dcc5d423ee357d5b89eb38d5715b25`
  produced the same nine terminal executables byte for byte.
* I rebuilt private checkpoint `87360a6` against published Slop
  `3dc3bfb642e017fc3d70bb1b2728981e9aad35a1`. Both compiler names
  produced the same nine terminal executables as the full test run.
  The ARM64 digest executable also matched byte for byte. The fresh
  Rust send replay and all 34 emulated ARM64 digests passed again.
  The locally installed terminal passed the complete archived file
  replay. Unpublished shared edits were excluded.

A1 and B3 remain partial. The measurements exclude live providers
and terminal painting. Hardware ARM64 timings and energy use are
unknown. Next, isolate the text preview cost and cover new files,
individual removal and queued attachments.

### Attaching files to new terminal prompts, December 14

Private `6152b18` adds [terminal attachments](../kern/terminal/README.md#attach-files-to-a-draft).
In an idle editor, Ctrl+F opens the file list. Enter saves an individual
copy. Ctrl+D then Enter removes a copy. Ctrl+S shows the prompt,
destination and file details before the user starts the three-second
countdown. Closing the editor or cancelling a send preserves the copies.
The first full replay caught a conflict with Grok permission confirmation.
Ctrl+T is reserved for that confirmation.

Slop builds the scoped KTB1 table, verifies the selection and publishes
the files with the prompt and delivery ticket. The POSIX host reads file
descriptors and replaces the private table under the editor slot lock.
[The watcher](../kern/watch/README.md#newly-selected-files) uses fresh
private filenames and removes the transport table before launch.
If acknowledgement is lost, previously committed source tokens block
a duplicate release.

**Evidence**

* Four Rust attachment tests passed. The [direct Rust reference](../kern/terminal/reference/direct.out)
  records ten files including binary data, an empty file, Unicode and
  seven image types. The [PTY replay](../kern/terminal/picked_test.py)
  matched names, bytes and types after deleting the originals and
  reopening, then checked the compacted store for each of four offline
  provider fixtures. No live provider or personal file was used.
* Tests covered first-folder and thread-specific paths, changed folder
  identity, individual removal, separate panes and slots, changed
  selections during confirmation and countdown, lost acknowledgement,
  five torn transaction prefixes, 100 and 101 files, and the 10 MiB
  image boundary. A build that skipped the reviewed digest comparison
  failed the altered-selection test.
* Guarded `kern/send/check --rust`, `kern/watch/check`,
  `kern/branch/check` and `kern/store/check` passed with published Slop
  `3dc3bfb642e017fc3d70bb1b2728981e9aad35a1`. The final
  `kern/terminal/check --rust`, offscreen desktop delivery, queue and
  preview checks used `8a175eb11110690d4f8048879d9cfea322099456`.
  Slop's current command and legacy alias produced identical copies of
  all nine terminal executables. Compiler discovery, reference Clippy,
  rustfmt, ShellCheck and the source inventory passed.
* The [local timer](../kern/terminal/README.md#check-branch-behavior-and-timing)
  measured one relative path at a time on this Linux machine. After
  two warmups, nine 1 MiB samples had medians of 21.582 ms to attach,
  22.874 ms to read back the review and 25.899 ms to remove the copy.
  The slowest attach took 47.554 ms. These include process and disk
  costs and exclude typing, rendering and provider work. There is no
  matched cross-product timing for this workflow.
* All nine [attachment groups](../kern/terminal/picked_test.py) also
  passed on the local build in the shared application checkout.
  The compiler, Rune, forms and text sources at published Slop
  `e16135b305cf28970436ff27cd385834b39f40c7` were unchanged from
  the final replay. No public files changed in this work.
* Private `6baaf9c` updates the [port guide](../kern/README.md) and
  [source inventory](boundaries.md#slop-port) for the language rename.
  Slop accounts for 36,593 of 42,405 nonblank lines counted in this
  port. The Python host accounts for the other 5,812. This measure
  excludes features that have no implementation. The goal audit still
  has four verified rows, 37 partial and one stale. Overall completion
  remains unknown.

**Limits and next work**

Copies are local and unencrypted. Clearing prompt text keeps them.
An abrupt exit can leave private staging files. Each private table and
final transaction must fit 16 MiB with metadata, below the Rust limits.
The file picker handles direct prompts. Queued file delivery, combining
a new selection with an archived retry, device transfer and physical
power-loss tests remain open. Next, bind files to queue entries so that
reordering, editing and restarting cannot move them to another prompt.

### Queued terminal attachments, December 14

Private `ba4f429` adds [files on queued prompts](../kern/terminal/README.md#files-on-queued-prompts).
After **Accepted**, Ctrl+F attaches files to a new prompt. Ctrl+S
shows the text, destination, names and sizes. Enter on the final page
queues the reviewed prompt. A parent that finishes during review cannot
turn that confirmation into a direct send. Move and amend preserve the
attachment list. Esc withdraws both text and files into an empty composer.

The [Slop controller](../kern/send/README.md#terminal-file-bindings)
persists a count and selection digest with each route. The POSIX host
publishes an owner-only copy before changing ownership in the checkpoint.
A restart leaves the queue paused. Lost acknowledgements require explicit
ticket reconciliation. A missing or changed copy blocks release.

**Evidence**

* Six Rust outbox states cover duplicate text with different attachments,
  reorder, amendment, restart, withdrawal and delivery. A deliberately
  broken reorder that swapped the file identity failed the comparison.
  The [regressions](../kern/terminal/queued_files_test.py) cover four
  interrupted transfers, eight damaged records, sealed absence, lost
  acceptance after compaction and all four offline provider children.
* A full eight-entry queue with two 10 MiB selections used 1,204 bytes
  for the checkpoint. Both private tables matched their original bytes
  on reopen and the rejected ninth prompt retained its draft and files.
  Slop validated those tables. The Python fixture decoder limits expanded
  values below this size, so this test compares whole images.
* Slop `e16135b305cf28970436ff27cd385834b39f40c7` passed the guarded
  terminal and send Rust replays, watcher and branch checks, offscreen
  desktop delivery, queue and preview checks, two Rust outbox tests,
  three Rust destination tests, reference Clippy, rustfmt and ShellCheck.
  The send suite includes 53 Rust state snapshots and five recovery
  snapshots. The watcher suite covers 28 Rust outcomes.
* Private `7c1090d` checks the project and count in the same locked
  store read that validates the selection and resolves its destination.
  The first implementation misclassified Grok because the extra arguments
  bypassed the watched provider check. Both forms now apply that check.
  Replayed send, branch, watcher, direct attachment and queued file cases.
  All nine terminal executables matched byte for byte across both compiler
  names and published Slop `85ce9b3b5bbdee3a6dedbe685cf6f7ec8cfe78bf`.
  The newer revision also passed compiler discovery and a separate replay
  of interrupted transfers, corrupt checkpoints and capacity limits.
  At public `c511e6f` the compiler, Rune, text and forms sources were
  unchanged. The installed terminal passed the six-state flow, transfer,
  corrupt checkpoint and capacity tests.
* In a separate compatibility run, the local desktop excerpt changes
  and this queue format passed four offscreen desktop tests together.
  That run used the matching base renderer and host. An attempt
  to combine the unfinished artwork host with the older renderer failed
  on the paint header. The new artwork also needs unpublished Rune SVG
  sources. Neither the artwork nor the excerpt work is in these commits.

**Local timing in milliseconds**

The [terminal timer](../kern/terminal/queued_files_test.py) used one
paused text entry plus one file on this Linux host. Four paired runs
alternated build order. Each number is the median of four medians,
each based on nine samples after two warmups. Enqueue and withdrawal
include private disk writes. Reopen reads the paused controller state.
File selection, paint and provider execution are outside this timer.

| File bytes | Operation | ba4f429 | 7c1090d |
| ---: | --- | ---: | ---: |
| 0 | Enqueue | 5.8925 | 5.1480 |
| 0 | Reopen | 1.8160 | 1.8550 |
| 0 | Withdraw | 4.8875 | 5.1350 |
| 4,096 | Enqueue | 6.6625 | 5.4740 |
| 4,096 | Reopen | 1.8065 | 1.9170 |
| 4,096 | Withdraw | 5.3390 | 5.1215 |
| 1,048,576 | Enqueue | 43.9220 | 24.4195 |
| 1,048,576 | Reopen | 1.9360 | 1.9765 |
| 1,048,576 | Withdraw | 22.9015 | 26.0940 |

All twelve paired enqueue medians improved. Reopen medians were higher
at every size. Withdrawal was slower for empty and 1 MiB files. Neither
path changed in the optimization. The measurements include host load
and process startup. There is no matched cross-product result here.

**Limits and next work**

Private files stay local and unencrypted. Abrupt cleanup can leave
unreferenced copies. Each selection allows 100 files and 10 MiB per
image. Private tables and turn transactions each have a 16 MiB limit
including metadata. To change a queued file, withdraw the prompt first.
Next, support reviewing individual queued filenames in place and test
interrupted cleanup. Combining new files with archived retries, device
transfer, live providers and power-loss testing remain open. The source
inventory counts 36,720 Slop and 5,929 Python host lines. The goal
audit still has four verified rows, 37 partial and one stale. Overall
completion remains unknown.

### Reviewing queued terminal files in Slop, December 14

In `3bb8324`, **Ctrl+B, then q** pauses the queue and opens the
[review](../kern/terminal/README.md#files-on-queued-prompts) on the selected
entry. Tab switches between the full prompt and its files. Left and
Right move between entries. Ctrl+R checks the saved copy again. Esc
restores the draft and selection and leaves the queue paused. A separate
Ctrl+G resumes delivery. Viewing the list cannot authorize a send.

In `54b2ed5`, reopening a conversation after interrupted cleanup can
retire an accepted private queue copy. While holding the slot lock, the
host asks [the native store](../kern/watch/README.md#interrupted-queue-cleanup)
to prove the ticket binding and match the archived attachment bytes in
order. It rereads the local copy before removal. A pending reference,
uncertain release or missing evidence leaves the file in place.

In `48a41ab`, the host passes the open file to
[Slop](../kern/watch/README.md#review-queued-files) for review. The reader
returns only verified metadata. The host checks the file before and
after the read and matches the returned digest, count and publication
state to the queued entry. Delivery still verifies its own input.

**Local evidence on Linux x86-64**

* On published Slop `c511e6f`, `bin/guard kern/terminal/check --rust`
  passed at the review checkpoint. The cleanup checkpoint passed
  `kern/send/check --rust`, `kern/watch/check`, `kern/store/check`,
  `kern/branch/check` and the queued attachment suite. These checks
  used disposable stores, PTYs and offline provider programs.
* On Slop `c90b0abd4a46fd53271f50f354ad9be00d993349`, compiler discovery,
  two core replays, send, watcher, branch, direct and queued file checks
  passed. All nine terminal executables were byte-identical with
  `./slop` and the old `./kern` name and matched the build on `c9733e0`.
  The watcher replay covered 28 Rust outcomes. The branch replay
  covered 69 persistent calls and five compactions.
* [Queue tests](../kern/terminal/queued_files_test.py) cover six Rust
  queue states, duplicate prompts with distinct files, reordering,
  editing, active and cancelled sends, restart, lost acknowledgements
  and delivery with Claude, Codex, Grok and OpenCode. An initial run
  timed out waiting for acceptance of the first plain Codex turn. The
  separate provider replay and full rerun passed with the same timeout.
  The cause remains unconfirmed.
* A 128 KiB prompt and 100 filenames survived scrolling and resize.
  The list matched the original query byte for byte. A swapped file
  with identical bytes, a partial read, changed data, bad permissions,
  a wrong count and a wrong project all prevented display. Reversing
  the navigation keys broke the test as expected.
* Interrupting removal after acceptance left a copy on the earlier
  build. The new check retired that copy after compaction and refused
  14 mismatched scope or ticket cases. Removing the archived byte
  comparison caused the test with a substituted image to fail.
* The local terminal and store binaries passed the review, descriptor,
  restart cleanup, transfer and malformed input tests alongside the
  other work in progress. ShellCheck and the repository inventory
  passed on the committed sources.

**Review memory and time**

The [test driver](../kern/terminal/queued_files_test.py) compared
`54b2ed5` with `48a41ab` using the same Slop `c90b0ab` build and inputs.
For the earlier build use the newer driver in the earlier terminal test
directory. The [instructions](../kern/terminal/README.md#files-on-queued-prompts)
cover the separate work directories and flags.

`--measure-review-memory` reports peak new Python allocations for
retrieving metadata. These are medians of five calls after one warmup.
The trace excludes existing allocations, process startup, the Slop
child and painting. Small selections cost more in this measurement.
The largest case avoided two host copies of the table.

| File bytes | Host peak bytes at 54b2ed5 | Host peak bytes at 48a41ab |
| ---: | ---: | ---: |
| 0 | 399,481 | 432,236 |
| 4,096 | 407,563 | 432,034 |
| 1,048,576 | 2,496,497 | 431,928 |
| 10,485,760 | 21,370,867 | 431,930 |

`--measure-review` used a 120 by 22 terminal with a paused text prompt
followed by one queued file. Each value is the median of four medians
in milliseconds, alternating build order. Each run took nine samples
after two warmups. Open ends at the first frame. Review starts after
selection and includes the Slop processes, local pipes and frame.
Switch measures Tab to show the prompt. The timer excludes setup,
terminal emulator paint and provider execution.

| File bytes | Operation | 54b2ed5 | 48a41ab |
| ---: | --- | ---: | ---: |
| 0 | Open | 2.7040 | 2.6815 |
| 0 | Review | 2.8735 | 2.7925 |
| 0 | Switch | 0.0165 | 0.0160 |
| 4,096 | Open | 2.6770 | 2.6895 |
| 4,096 | Review | 2.6920 | 2.7780 |
| 4,096 | Switch | 0.0160 | 0.0155 |
| 1,048,576 | Open | 3.3100 | 3.2700 |
| 1,048,576 | Review | 22.2440 | 22.0025 |
| 1,048,576 | Switch | 0.0745 | 0.0520 |

The 4 KiB open and review were slower. The 1 MiB review won two of
four pairs. A prior run on Slop `c9733e0` gave 21.6115 and 19.9655 ms
for that review, with slower switches for empty and 1 MiB files.
An earlier comparison between `3bb8324` and `54b2ed5` lost all four
1 MiB review pairs, from 20.2115 to 22.7540 ms. A separate compiler
optimization trial gave 20.9660 ms by default and 20.9370 ms with
`--opt`. These runs do not establish a consistent speed advantage.

**Limits and next work**

The private copies remain unencrypted and local. Each open checks up
to eight candidates among 4,096 directory entries with a 250 ms proof
budget. Filesystem operations can run longer. Unverified copies can
remain on disk. Changing the attachment list still requires withdrawal.
Next, test merging newly picked files with archived retries while
preserving the original turn. Cross-device transfers, live providers
and physical power-loss recovery remain open. The port inventory counts
36,942 Slop and 5,998 Python host lines. The goal audit still reports
four verified rows, 37 partial and one stale. Completion remains unknown.

### Adding files to a terminal retry in Slop, December 14

At `20580f5`, [Ctrl+F on a retry draft](../kern/terminal/README.md#retry-with-archived-files)
adds local files after the saved originals. Ctrl+D and Enter remove
an addition. Ctrl+S shows the prompt, provider, thread and both groups
in order. Enter on the last page starts the countdown. Cancelling or
reopening keeps the draft and its additions. The original message and
its attachment rows stay intact.

The [store](../kern/watch/README.md#add-files-to-a-retry) binds each
private addition to the full retry receipt. It checks both groups under
one lock before acceptance. Repeated names get distinct numbered paths.
The new turn, ordered files and ticket commit together. A later action
on the branch cannot silently turn the additions into a standalone send.

At `9464fdb`, listing a draft passes the open private table to Slop.
The host verifies the read and current path before displaying metadata.
File changes and dispatch still read complete bytes. The earlier
`pick-files` list command remains available.

**Reproduction and evidence**

* The [Rust capture](../kern/terminal/reference.rs) staged ten originals
  and appended two files to a new retry. One shares a name with an
  original but has different content and type. Regeneration with
  `kern/terminal/freeze.py` preserved the other fixtures. The new
  [manifest](../kern/terminal/reference/files.out) matched both filenames
  and bytes for Claude, Codex, Grok and OpenCode with offline children.
* Run [files_test.py](../kern/terminal/files_test.py) with the
  [private test directory](../kern/terminal/README.md#recover-an-interrupted-retry).
  The `--combined` cases cover a changed archive, a replaced private
  file, changes during the countdown, swapped receipts, stale slots,
  five torn writes and a lost acknowledgement after compaction.
  The store accepted 100 files and refused 101 and a combined body
  over 16 MiB. Removing both additions restored the ten-file review.
* An initial substitution test damaged the KTB1 checksum and missed
  a deliberately weakened ticket check. Re-encoding a valid table
  caught the build that ignored the random part of the receipt. The
  unchanged reader rejected the swapped receipt and changed file
  content. The descriptor test also replaced a table with an identical
  file between the native read and publication of the list.
* Published Slop `2e2722e4a482abdafd43afe102f46e0ae761fc12` built the
  first checkpoint. The send suite with fresh Rust references, watcher,
  branch, store and direct and queued attachment regressions passed.
  On `3a159c29afb084bf917f3223a784734a4f4c7ed8` the optimized build
  produced nine identical terminal binaries with `./slop` and `./kern`.
  They also matched the optimized build on the earlier pin. Compiler
  discovery, send, branch, watcher, direct and queued file replays
  passed. The local binaries also passed the combined retry, queue
  transfer, review and file replacement checks with concurrent work
  present. ShellCheck, Rust formatting and the inventory passed.
* These results cover Linux x86-64. The AArch64 cross compiler at
  `3a159c2` built but rejected Rewind with `E09` before any terminal
  replay. The published target lacks file mutations. At `1a62f5b`
  those compiler inputs were unchanged. Retry the emulated checks
  when that support ships.

**Cost of listing one added file**

Run `files_test.py` with `--measure-additions`. Four paired runs
alternated build order on Slop `2e2722e` with the same ten archived
files. Times are medians of four medians, each with nine calls after
two warmups. The separate allocation traces took five calls per run.
The timer includes the Python host, native reader and transport.
Selection, painting and delivery are excluded. Peak allocation counts
only new Python allocations during a listing, excluding child memory.

| Added bytes | 20580f5 ms | 9464fdb ms | 20580f5 peak bytes | 9464fdb peak bytes |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 0.5375 | 0.6035 | 399,799 | 432,122 |
| 4,096 | 0.6720 | 0.6430 | 407,931 | 431,978 |
| 1,048,576 | 20.4015 | 15.9115 | 2,496,899 | 431,978 |
| 10,485,760 | 182.7620 | 159.2135 | 21,371,267 | 431,978 |

The empty-file median regressed and both small inputs allocated more.
The larger workloads improved in all four timing pairs at 1 MiB and
three of four at 10 MiB. The first benchmark attempt used the old
store and failed on the new command. These results use the rebuilt
store. No comparison with another product is implied.

**Limits and next work**

Only additions can be removed. Next, support choosing which originals
to keep without modifying history. The retry must be the first turn
on its branch. Its additions are local, unencrypted and unavailable
to the queue. Transaction metadata also consumes frame capacity.
Live providers, physical power loss and transfer to another device
remain unverified. The inventory counts 37,070 Slop lines and 6,010
Python host lines. The goal audit has four verified checks, 37 partial
and one stale. Overall completion remains unknown.

### Choosing saved files on a terminal retry in Slop, December 14

At `79e3fab`, press **Ctrl+F**, then **Tab** in a retry draft to
[choose saved files](../kern/terminal/README.md#retry-with-archived-files).
Space toggles one file. Ctrl+D leaves all saved files out. Ctrl+A
restores them. Additions stay separate. Ctrl+S shows what will go to
the selected provider, including an explicit text-only confirmation
when the list is empty. Esc returns to editing and Ctrl+G cancels the
countdown.

The [store](../kern/watch/README.md#add-files-to-a-retry) records
exclusions with the private slot, thread, project and exact branch
receipt. It verifies every original under the same lock before
filtering. The watcher stages included originals in order, followed
by additions. Turning off all saved files requires a reviewed ticket
even when only text remains. Restoring the complete original selection
returns to the existing format. No attachment on the source message
is edited or removed.

**Evidence**

* The [Rust reference](../kern/terminal/reference.rs) now captures six
  [retry manifests](../kern/terminal/reference/files.out). The new
  cases retain eight of ten originals, retain eight and add two, or
  send only text. The four offline provider formats matched the mixed
  manifest. The saved-only subset and text-only case used Claude's
  protocol. All cases checked stored history after compaction.
* Run [files_test.py](../kern/terminal/files_test.py) with
  [a fresh directory](../kern/terminal/README.md#check-branch-behavior-and-timing)
  and `--choices`. The cases cover a restart, cancellation, narrow
  screens, pasted keys, stale changes, mismatched slots, different
  masks on two rows, replacement of item 100 and refusal of item 101.
  Restoring all originals after adding two files reproduced the
  previous private image and digest byte for byte. A deliberately
  weakened build that ignored changed archive bytes for exclusions
  failed the test that changes an unchecked original.
* At `963558e`, `--choice-interruptions` stops the private adapter
  during initial save, replacement and removal. All eleven exits
  preserved the independently edited draft. Reopening displayed the
  old list before the rename or unlink and the new list afterwards.
  No turn started. Pre-rename exits left a private temporary file
  with mode 0600 that the restarted terminal ignored.
* Published Slop `1a62f5b096fea3ed060022b3b0da8a9c32f26d2d` and
  `97023f4ba4ec423d7383b7d1360d3fd739468bb8` produced nine
  byte-identical terminal binaries. On the latter revision, both
  `./slop` and its `./kern` compatibility entry built those same
  files. Compiler discovery, Rust fixture regeneration, rustfmt,
  `kern/send/check --rust`, branch, watcher and store checks passed.
  The attachment suites covered archived, newly attached and queued
  files in disposable terminals. ShellCheck and the repository
  inventory also passed. The locally installed store, watcher and
  terminal passed the selection tests again. The compatibility build
  also passed the eleven additional interruption cases.

**Selection timing**

Use `files_test.py` with `--measure-choices`. Each sample omits and
restores the largest file, with one small file already unchecked.
Both operations include the store process and durable private
replacement. The private record stayed at 293 bytes. The timer excludes
rendering, dispatch and provider work. Each column gives the two
run medians in milliseconds, nine pairs per run after two warmups.
The runs alternated between two builds of this change. The first
verified the archive twice per edit. The second reused the checked row
indices for that edit only, under the same lock.

| Original size | Two checks per edit (ms) | One check per edit (ms) |
| --- | ---: | ---: |
| 4 KiB | 4.493, 6.368 | 5.182, 4.908 |
| 1 MiB | 61.786, 87.778 | 41.936, 37.123 |
| 3 MiB | 219.760, 230.534 | 122.588, 126.881 |

The first 4 KiB pair regressed. Both larger inputs improved in both
runs. The fixture writer rejected larger samples at its expanded
table limit. These results measure one local operation only.

**Limits and next work**

The selection is local and unencrypted. It belongs to the first
direct turn on a retry branch. Missing archive bytes still block
delivery. Live providers, physical power loss and cross-device recovery
remain unverified. Next, check the same selection flow on
ARM64 once the required filesystem operations are available in a
published compiler. Temporary file cleanup after abrupt exit still
needs a safe way to distinguish other active slots. The inventory
counts 37,353 Slop lines and 6,017 Python host lines. The goal audit
has four verified rows, 37 partial and one stale. Overall completion
remains unknown.

### Project drafts in the Slop terminal, December 14

Private revision `5c930d6d3f8b699ec5b2b0cbbd84300da1bd5006` adds
[Project drafts](../kern/terminal/README.md#project-drafts).
Open the list with Ctrl+B then d in an idle private editor. Ctrl+S
offers to save the prompt text in the active project. Enter inserts a
saved version at the caret or replaces the selection. Neither action
sends a message. Attachments stay private. Editing uses a separate
buffer so a conflicting change can be saved as a new copy.

**Verification on strixy**

* The published Slop revision was
  `b17ee46c875fa6495c3c20d51368ad2501e3bf7b`. The compiler discovery
  test passed. All nine Linux x86-64 terminal binaries matched byte
  for byte between `./slop` and its old name, `./kern`. The same
  files also matched the build with `0178c56`.
* `bin/guard kern/terminal/check --rust` passed with `b17ee46`.
  `bin/guard kern/store/refresh --check-drafts` regenerated all three
  Rust draft files exactly. The eight Rust tests in `tests/drafts.rs`,
  the store, branch and offline sync checks passed.
* The [terminal test](../kern/terminal/shelf_test.py) ran against each
  launcher build. It checked 22 Rust result pages, 17 transactions
  and 18 rejected operations. The remaining Rust case returns an empty
  list for a missing project. The terminal refuses that scope. A test
  build that skipped the original text comparison accepted a stale
  edit of the same byte length. The test caught it.
* Two disposable stores exchanged drafts for one approved project.
  Concurrent edits survived as separate versions. Removing one,
  undoing the removal, compacting both stores and reconnecting kept
  both versions. The other project and private typing stayed local.
  Separate checks covered lost replies, truncated lists, pasted
  controls, the 128 KiB limit, changed undo records, restarts and
  replacement of selected Unicode text.

**Local timing**

The [measurement command](../kern/terminal/README.md#project-drafts)
uses 16 saved drafts on a 96 by 24 grid. The original build copied
each entire draft into its list row. The final build copies a bounded
UTF-8 prefix and keeps the full body for preview, editing and reuse.
Both builds used Slop `9f5e26a`. The table gives the median of four
run medians in milliseconds, with alternating order, two warmups and
15 timed samples per run. Times include terminal frame transfer and
decoding. Reload also includes the store process.

| Bytes per draft | Reload, full copy | Reload, prefix | Down, full copy | Down, prefix |
| ---: | ---: | ---: | ---: | ---: |
| 40 | 0.5868 | 0.5905 | 0.0809 | 0.0948 |
| 4,096 | 1.0341 | 1.04755 | 0.09715 | 0.0981 |
| 131,072 | 10.8023 | 10.87795 | 0.19105 | 0.0755 |

Selection improved at the largest size. Both smaller selection medians
and all three reload medians regressed. Run times varied.
No terminal emulator or external product was timed.

**Remaining work**

At `5c930d6`, unsaved edits in the separate project editor lasted
only for that process. [Private recovery](#private-recovery-for-terminal-project-edits-december-14)
now covers restarts. A reconnect between a physical Mac and phone
remains untested for this workflow. These checks used local stores and
synthetic providers. The published compiler still rejects ARM64 file
changes and process operations with E09.

### Rust store compatibility and crash reports, December 14

At private revision `5ef93f2367536246e2ba9e9d2b079293dc5b1690`, the
Slop store recognizes the Rust product's `boocode`, `boocode-desktop`
and `boocode-remote` filenames. It still
accepts older names and the original report destinations. The app's
private repository, launch configuration and stored identifiers did
not change.

* The first full Rust comparison found 20 changed lines in the
  harness, incident and local command references after `512cdbf`.
  The store now returns the current Rust labels and command hints.
  Checking the executable names also found a classification error.
  The old store treated a new executable as a generic application
  or as Omarchy when installed under its directory.
* `bin/guard kern/store/refresh --check` regenerated the full Rust
  reference exactly. No labels are filtered in the comparison.
  `bin/guard kern/store/check` passed, including 30 Rust incident
  rows and 17 exact rejections. The cases include similar filenames,
  application priority inside an Omarchy path and a suggestion
  recorded under three aliases. Existing Tasto, P3 Code and BooCode
  reports kept their IDs, fingerprints and first timestamps through
  another occurrence and compaction. Rust formatting and Clippy
  with warnings denied passed for the incident example.
* `tests/crash_route.py`, `kern/desktop/diagnose_test.py` and
  `kern/desktop/reports_test.py` passed with the Rust CLI, isolated
  notifications and an offline journal. Native capture preceded the
  click, which opened one unsent draft. All 15 prompt comparisons
  passed. The reports list covered 100 rows at three viewport sizes,
  stale selections, dismissal and reload. No system notification,
  real journal or live window was used.
* On `b17ee46`, the store correction changed the terminal build's
  store, picker and rewind helpers. The terminal executable and
  the other five helpers stayed byte-identical. Branch, sync,
  project drafts, Rewind, launch and provider selection ran again
  after the correction. The complete terminal suite above ran at
  `5c930d6`.
* Rebuilding the final private tree on published Slop
  `f68054e3f0a93f8db613afcd5113472d93641e80` through both executable
  names reproduced all nine binaries exactly. Compiler discovery,
  the project draft tests and the offline reports replay passed.
  The draft exchange executable also matched its earlier build.

The shared working directory had a newer, uncommitted terminal
adapter. Its first local delivery test failed at pane binding with
the older compiled send helper. A separate build from the shared
sources passed. Rebuilding just the ignored `durable` helper to match
that adapter also passed the installed draft tests. These local
adapter and protocol edits are outside the published checkpoint.

ShellCheck and the repository inventory passed. The private revision
counts 37,909 nonblank Slop lines and 6,017 Python host lines.
`bin/goal` still reports four verified, 37 partial and one stale
top-level check. Overall completion remains unknown. Next, repeat
the interrupted draft checks with the physical keyboard and touch
clients when their Slop builds can run.

### Private recovery for terminal project edits, December 14

At private revision `160383c5f5fe2249b738addf919608d2df950300`, the
separate project editor survives a restart. With editing enabled, press
Ctrl+W inside a changed draft to return to the conversation. In the
same slot and conversation, Ctrl+B then d restores the text and
selection. Saving to the project requires a new review. If someone
else changed the original, Ctrl+P offers to save a separate copy.
[Controls and recovery files](../kern/terminal/README.md#resume-a-private-edit)
describe what stays local.

**Verification on strixy**

* Slop `c8d9b23ce757dd292e5f2195b35c45e3788d372d` built the nine
  x86-64 terminal programs identically through `./slop` and its
  compatibility name `./kern`. Compiler discovery and both core
  comparisons passed. The published
  `python3 -B -m rune.rtl_nav.test_hard --rust18 <bidi_hit> <visual>`
  replay used Rust Rune `30b9bd61eef04f10d510a97c65446ed38aa895b8`
  for profile 18 and frozen results for profile 17. Each profile
  matched on x86-64 and emulated ARM64 across 441 layouts, 8,106
  caret positions, 68,577 hits, 49,431 selections and 315,534 key
  transitions.
* `bin/guard kern/terminal/check --rust` passed, including 22 draft
  pages, 17 changes, 18 rejections and a separate missing-project
  check. `bin/guard kern/store/refresh --check-drafts`,
  `bin/guard cargo test --locked --test drafts` (eight tests) and
  `bin/guard kern/recovery/check` passed.
* The [recovery replay](../kern/terminal/shelf_recovery_test.py)
  killed the worker at five points in a save and forced a short
  write. It checked both 128 KiB limits, reversed selections, a
  draft that had moved off the first page, competing windows, links,
  malformed rows, a lost reply and replacement of the recovery
  file during confirmation. No interrupted review published itself.
* In the [offscreen desktop and terminal replay](../kern/terminal/shelf_desktop_test.py),
  one approved project synced between two local stores. The private
  edit stayed local through an interrupted review. Both clients
  rejected a stale replacement, preserved the text as a separate
  copy on request and agreed on all three versions after compaction.
  Conversation history and private prompts stayed intact. The test
  found no delivery tickets.
* After rebuilding the terminal and session worker in the local
  checkout, both project draft tests passed again with the other
  in-progress changes present. The isolated revision passed
  ShellCheck and `bin/guard python3 -B tests/boundaries.py` with
  38,229 Slop and 6,017 Python host lines. Those figures measure
  source composition. `bin/guard bin/goal` still reports four verified,
  37 partial and one stale top-level check. Completion is unknown.

**Cost of recovery**

The [timing command](../kern/terminal/README.md#check-project-drafts)
measured inserting one byte and deleting it in an otherwise identical
96 by 24 terminal. Each cell is the median of four run medians in
milliseconds. The run order alternated, with two warmups and 15 timed
pairs per run. Both builds include frame transport and decoding.
Only the new build saves the separate editor before displaying a
change. The baseline was `8baadaa`. Rebuilding it with
the same published Slop revision produced the same nine binaries
as its original timing run with `f68054e`.

| Bytes after insertion | Insert before | Insert with recovery | Backspace before | Backspace with recovery |
| ---: | ---: | ---: | ---: | ---: |
| 40 | 0.01293 | 1.285675 | 0.013005 | 1.267525 |
| 4,096 | 0.16879 | 1.70028 | 0.16875 | 1.696225 |
| 131,072 | 2.110125 | 3.91930 | 2.10234 | 4.035715 |

All six medians regressed at `160383c`. That version wrote and synced
a full private snapshot for each change. The [subsequent comparison](#faster-project-draft-recovery-in-slop-december-14)
measured smaller writes with the same recovery guarantee. No terminal
emulator or competing product was measured.

**Remaining work**

B3-drafts remains partial. The owner-only files are unencrypted.
Restoring through the editor requires the original workspace, project
and conversation. Deleted conversations may leave files for manual
recovery. Process interruptions do not establish physical power-loss
behavior. Test the Mac keyboard, phone touch and reconnect on actual
devices. The ARM64 Rune checks do not cover the full terminal, whose
file changes and process operations still require compiler support.

### Faster project draft recovery in Slop, December 14

Private revision `e44028358d9f32e092036b91d1a87b6f5bee41cb` keeps one complete private row and
appends the changed range or selection for small edits. The terminal
still waits for the edit to sync before showing it. Ctrl+W reduces the
file to the current draft and its original version. That lets the
previous build reopen it. [Recovery and compatibility](../kern/terminal/README.md#how-the-private-file-changes)
cover the format, limits and behavior on interruption.

**Local measurements on strixy**

Both builds used published Slop
`b6633f27ed68ea9f02888782390054474a7f3400`. The baseline at
`72740ef` rewrote the whole snapshot for each edit. The
[executable hashes and all 48 run results](terminal-edit-timings.kn)
include the short tests and a separate 128-edit sequence. The
[reproduction commands](../kern/terminal/README.md#compare-edit-latency)
run the same harness against both builds. Each ran first four times
and second four times. The table gives medians across eight runs
per build in milliseconds, including native editing, disk sync, frame
transport and decoding at 96 columns by 24 rows.

| Draft bytes | Operation | Full snapshot | Change log |
| ---: | --- | ---: | ---: |
| 40 | Insert one byte | 1.27172 | 0.61684 |
| 4,096 | Insert one byte | 1.702435 | 0.835785 |
| 131,072 | Insert one byte | 4.155855 | 2.05445 |
| 40 | Backspace | 1.26709 | 0.64048 |
| 4,096 | Backspace | 1.72559 | 0.820435 |
| 131,072 | Backspace | 3.94135 | 2.070785 |

All six ordinary edit medians improved. For 128 alternating edits to
a 128 KiB draft, the median serialized byte count fell from 33,580,352
to 6,140. The median of each run's 95th percentile fell from 5.946749
to 3.47974 ms. The byte count excludes the first snapshot, metadata
and physical write amplification.

**Losses and limits**

On edit 129 the log is replaced with a full snapshot. That edit took
1.2796105 ms versus 1.2728775 at 40 bytes and 1.7457535 ms versus
1.624933 at 4,096 bytes. Reopening the 40-byte draft after 128 changes
took 1.7086925 ms versus 0.829203. Individual runs varied substantially.
These are single-machine results on Btrfs. They do not establish a lead
over other terminals. A [second eight-run comparison](terminal-edit-repeat.kn)
again reduced all six short test medians and all three 95th percentiles.
Reopen was slower at 40 and 4,096 bytes in the repeat. Rollover was
slower at 131,072 bytes in that comparison. Neither series measured
physical power loss or terminal emulator overhead.

**Checks**

* `bin/guard kern/terminal/check --rust`, `bin/guard kern/recovery/check`
  and the offscreen desktop and terminal draft exchange passed.
  The separate project, recovery and log checks also passed with
  the concurrent checkout changes before and after updating the local
  terminal and session binaries.
* The [log replay](../kern/terminal/shelf_log_test.py) matched all
  320 text and selection states from `72740ef` over eight opens. That
  binary left active logs alone and recovered a parked edit. The
  independent Slop forms reader decoded and re-encoded the records.
  The tests checked 44 incomplete prefixes, four forced short writes,
  four interrupted append stages, 24 damaged files, seven invalid
  changes and compaction after 128 changes. Five deliberately
  incorrect workers failed the tests for checksum chaining, rollover,
  replacement detection, selection order and partial records.
* The project and recovery tests, desktop exchange and compiler
  discovery checks passed on two later published Slop revisions,
  `92c0e3c78f0e4e43af1f300660ea5093ba7451ab` and
  `1e39d921a84f918c5590a1c699a39403d3b4f8c2`. On each of
  the three pins, `./slop` and `./kern` produced identical sets
  of nine terminal binaries. The newest runtime changed the binaries
  relative to the timed pair. The full terminal suite and timings
  above refer to `b6633f2`.
* On Slop `1e39d92`, the Rune hard-break replay matched the frozen
  profile 17 and live profile 18 with Rust Rune `30b9bd61`. Each
  profile passed 441 layouts and 315,534 key transitions on x86-64
  and emulated ARM64.
* ShellCheck and `bin/guard python3 -B tests/boundaries.py` passed
  with 38,481 Slop lines and 6,017 Python host lines. The goal audit
  still has four verified, 37 partial and one stale top-level check.
  The source mix cannot establish feature completion.

B3-drafts remains partial. An active unencrypted file can retain
superseded private text until compaction, Ctrl+W, save or discard.
The worker checks the whole previous file under the terminal slot
lock. Checksums detect damage but cannot authenticate the file.
Physical power loss, the full ARM64 terminal and a real Mac and
iPhone reconnect still need evidence. Measure the reopen and rollover
costs separately before changing the log bound.

### Terminal replies and private draft history in Slop, December 14

Private `kern-port` commit `10a525269495fecf647e4ac7aac8a7641818f791`
adds [Reply](../kern/terminal/README.md#reply-to-an-assistant-message)
and per-pane undo and redo. Commit
`eb156b7394b3f9446e4d77e1814738c4e43db911` adds the portable
comparison and paired timing harness.

Press Ctrl+E, select an assistant response and press Ctrl+P. The
terminal prepends a Markdown quote and keeps the draft and attached
files private. Ctrl+B then u or y undoes or redoes a draft edit.
Ctrl+U and Ctrl+Y in the message list still operate on saved revisions.
Both clients use the same Slop formatter and undo record format.
The terminal uses 32-bit links for its bounded attachment indexes,
freeing 8 MiB of static space. The saved file formats are unchanged.

**Verification on strixy**

* `P3_VERIFY_GUARDED=1 bin/guard kern/terminal/check --rust` passed
  against published Slop `4c83209e9bba6ef741f9ebe375e2c32d550413ac`.
  Rust terminal references regenerated exactly. On published Slop
  `33fa048d776cda4f5275b6a565fa0a2b769ec5ca`, the same nine Linux
  x86-64 programs matched byte for byte with both `slop` and its
  original `kern` command. Compiler discovery and both core replays
  passed. The later public `fa581e0` changes a search utility and
  its evidence, leaving these compiler and Rune inputs unchanged.
* The [focused checks](../kern/terminal/README.md#verify-reply-and-draft-history)
  matched all 11 pinned Rust Reply histories and 86 desktop editor
  states. One Backspace input retyped the base letter after grapheme
  deletion to simulate the desktop's scalar deletion. Reducing the
  excerpt limit from 600 to 599 broke the reference comparison.
* The expanded checks rejected all 16 short reader replies, trailing
  bytes, wrong IDs and versions, a failed reader and seven changed
  sources. A disposable PTY preserved the attachment and prompt through
  restart, undo, redo and countdown cancellation. One reviewed send to
  a synthetic Claude child produced one ticket with the exact prompt.
  The Reply and revision suites also passed against the local build
  with the other workstreams' pending changes.
* The portable Slop probe matched 30 text and selection states in pane
  four on Linux x86-64 and emulated ARM64, using both compiler names.
  It excludes store access and key dispatch. A full ARM64 terminal
  build stopped at Rewind with compiler error E09 on file changes.
* On Slop `33fa048`, the live Rune hard-break replay used
  `python3 -B -m rune.rtl_nav.test_hard --rust18 BIDI_HIT VISUAL`
  with freshly linked probes for `30b9bd61eef04f10d510a97c65446ed38aa895b8`.
  Both Linux targets matched 441 layouts, 8,106 caret positions,
  68,577 hits, 49,431 selections and 315,534 keyboard transitions
  per profile. Profile 17 used frozen expectations.

**Latency**

The [full results](terminal-reply-timings.kn) cover builds `a396459`
and `10a5252` with four runs each. The timer includes the request,
private save and decoded 120 by 22 frame. It excludes display painting.
With the message list open, median Reply took 2.4675 ms for a 64-byte
source and 34.9455 ms for 2 MiB. In the initial sequential runs,
typing was slower in all four cases. The last two runs with undo
showed large delays. The cause is unknown. For a single key in a
64-byte draft, the median went from 1.1885 to 1.5805 ms and the
median of the four p95 values went from 1.577 to 8.718 ms.

The second pass alternated which build received each input first.
All 1,600 measured frame pairs matched, as did the saved drafts and
selections after each block. The table shows medians across four runs
in milliseconds. The last column uses paired differences within each
run. Negative values favor the build with undo.

| Initial bytes | Keys per packet | Before | With undo | Paired change |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 1 | 1.415 | 1.3755 | -0.0185 |
| 64 | 256 | 1.9195 | 1.8835 | +0.015 |
| 65536 | 1 | 3.287 | 3.3565 | +0.0045 |
| 65536 | 256 | 3.8225 | 3.746 | -0.0305 |

These results show no consistent speed advantage. The terminal
executable grew by 14,232 bytes and the picker by 2,288 bytes.
The other seven programs matched the baseline.

A1-T4, B3 and G13 parity remain partial. History is local to each
open composer, limited to 128 steps and 1 MiB of changed text.
The inventory records 38,664 Slop and 6,017 Python host lines.
The goal audit still has four verified, 37 partial and one stale
top-level check. Overall completion remains unknown. Repeat the full
terminal run when a published ARM64 compiler supports the required
file operations. Measure long-response revalidation separately and
compare the same workflow with the other clients before ranking it.

### Terminal Usage in Slop, December 14

Private `d7ca32cfc873bc8de529198acc8c589bd85d451d` adds
[Usage](../kern/terminal/README.md#usage) to both terminal modes.
Ctrl+B then s opens the workspace report. Ctrl+K also lists Usage.
Choose 24 hours, 7 days, 30 days or 90 days. Tab moves through the
overview, provider shares, local timeline and model rankings. The
terminal reads the desktop's five tables under the same store lock.
Slop handles input, validation, formatting and charts. The Python
adapter supplies Unix time. Usage neither queries a provider nor
changes the conversation.

* Published Slop `0f25a1916adc48fe6f57d98041ded76dafc3bcb0`
  built the terminal, desktop renderer and shared statistics reader.
  `bin/guard kern/statistics/check --rust` passed 12 Rust reports, 98
  share labels, 30 additional time comparisons and 25 store queries.
  The offscreen desktop statistics test passed. The full
  `bin/guard kern/terminal/check --rust` passed before the final change
  to reject a backslash followed by a space in a quoted label.
* The [focused suite](../kern/terminal/usage_test.py) passed again
  after that change. It checked 131 provider rows, 404 periods and 338
  model rows against the 12 reports. All 22 malformed or failed reads
  left the last valid view intact. Disposable terminals checked two
  private drafts, selection, undo, a held countdown and cancellation.
  Two synthetic Codex turns measured 10 and 3 first-request tokens
  for Default and Lean. Each recorded 21 processed tokens. Both
  measurements survived compaction and reopen. The fixture supplies
  those values. It cannot establish real token savings.
* Published Slop `624a6fc60ee77a3e131d556029e2c58fd78e11bc`
  passed compiler discovery and both core replays. All ten terminal
  executables matched between `./slop` and its old name `./kern`, and
  between the two published revisions. The focused suite passed again.
  The local workspace also passed with its separately rebuilt statistics
  reader, including the Rust date comparisons. Concurrent store changes
  are outside the private commit.
* [The rendering replay](../kern/terminal/usage_cross.py) matched
  1,350 frames at four widths on Linux x86-64 and emulated ARM64.
  Both rejected 12 truncated reports before emitting a frame. This
  covers the parser and renderer. The host provided the store data.
  Full ARM64 builds of Rewind, the reader and the terminal stopped at
  compiler error E09 for file changes on `0f25a19`.
* On both Slop revisions the Rune hard-break comparison with the
  original `30b9bd61` Rust editor used
  `python3 -B -m rune.rtl_nav.test_hard --rust18 BIDI_HIT VISUAL`.
  The frozen Unicode 17 and live Unicode 18 runs each covered 441
  layouts, 8,106 carets, 68,577 hits, 49,431 selections and 315,534
  key transitions on both Linux targets.

[Raw timings](terminal-usage-timings.kn) come from
[32 alternating pairs](../kern/terminal/measure_usage.py) on strixy,
Linux x86-64, Python 3.14.10 and America/Los_Angeles. Four warmups were
excluded. Both frontends opened the same 30-day fixture at Unix time
1710072900 with byte-identical statistics helpers.

| Operation | Median, ms | p95, ms |
| --- | ---: | ---: |
| Open in a running terminal, 120 by 22 | 0.9324665 | 1.247257 |
| Open a detached desktop renderer | 5.864567 | 6.683875 |
| Refresh terminal data | 0.903453 | 1.141424 |
| Switch to Providers in memory | 0.1383025 | 0.257876 |

The desktop started a new renderer on every open. The terminal reused
its running process. Times end at a decoded frame or layout tree and
exclude painting, shutdown and application launch. The terminal binary
grew by 29,720 bytes from `1d6bc2a`. The additional reader is 302,171
bytes. No comparison with other clients or live accounts was made.

G13-statistics remains partial. Reported cost can be missing and cache
savings have no verified price source. The local reader accepts dates
through 2037. Next, check real provider measurements with authorized
inputs, repeat the complete terminal run when ARM64 file changes are
available and time painted frames against the other clients. Inventory
counts 39,151 nonblank Slop lines and 6,021 Python host lines. The goal
audit still has four verified, 37 partial and one stale top-level check.
Source composition cannot establish a completion percentage.

### Terminal workspace compatibility and project creation, December 14

Private `51a04bfa3c8edaf9f89ea6ea7552d737a4f62ffd` checks [workspace headers](../kern/terminal/README.md#opening-an-existing-workspace)
before opening a terminal session. In a disposable store at `542f836`,
a newer `reply_usage.ktb` still let the viewer create a lock. The editor
also created an identity and private recovery directory. Both now exit
with status 2 and one actionable diagnostic before changing the store
or the terminal. A configured delivery session stops at the same check.

Private `f73154d97eddda4526385df4e2bb3eaa64298f45` adds [New project](../kern/terminal/README.md#start-a-workspace-or-add-a-project).
Use `--new-workspace /absolute/store` for a first workspace or Ctrl+B
then n in an existing editor. Slop resolves up to 32 folders, presents
every page of the proposed change and requires a separate Enter on the
last page. It recomputes the full plan before publishing the project,
idle Codex thread and saved pane order together. The review holds no
store lock. First launch accepts no provider executable.

* Published Slop `098ef52150c5edb3ebaea90f3a92ce05223faeff` passed
  compiler discovery and both core replays. `./slop` and the earlier
  command name `./kern` produced byte-identical sets of 11 terminal
  executables. `bin/guard kern/terminal/check --rust` passed on the
  production sources of both private commits in isolation. The [format tests](../kern/terminal/format_test.py)
  changed all 91 known table versions and widths, exercised partial
  log headers, waited for a competing writer and verified recovery
  bytes and terminal restoration after a version change on reload.
* The [project tests](../kern/terminal/project_test.py) used disposable
  terminals. They checked a first workspace, the viewer, existing panes,
  private selection and undo, compaction, cancelled review, Unicode,
  grouped keys, invalid paste, 32 roots, a full layout and a countdown.
  Replacing a folder, parent or pane order invalidated a pending plan.
  Dropping the success status after publication blocked another save.
  An explicit reopen found exactly one project and one thread.
* `kern/projects/check` fails at the final picker call both on the
  unchanged `542f836` baseline and with the project changes. The tracked
  `init_test.py` passes five too few arguments to `picker-assign`.
  An isolated rerun with the other workstream's pending
  test correction passed fresh Rust schema and project captures, 12 project
  cases, interrupted publication, racing initializers, picker assignment,
  offline turns and compaction. That separate correction remains outside
  these commits.
* Published Slop `bd17bd710b7bc779943cc5cfe82690eb9ceff1c3` reproduced
  all 11 binaries with both command names. The first cross build of
  the Usage probe included project I/O after its source boundary
  moved. Narrowing the probe fixed it. On both Slop revisions,
  [Usage](../kern/terminal/usage_cross.py) matched 1,350 frames
  and [project creation](../kern/terminal/project_cross.py) matched
  94 frames on x86-64 and emulated ARM64. Both targets rejected
  12 truncated reports and four cut plans. The host supplied file
  access and input. These tests cover rendering on ARM64.
* The newer compiler passed both core replays and
  `python3 -B -m rune.rtl_nav.test_hard --rust18 BIDI_HIT VISUAL`.
  The frozen Unicode 17 and live Unicode 18 probes each covered
  441 layouts, 8,106 carets, 68,577 hits, 49,431 selections and
  315,534 key transitions on both Linux targets. The live editor
  used the pinned Rust revision `30b9bd61`.
* The local checkout also passed the project tests with its pending
  store changes. Only the terminal and project executables from the
  verified private revision were installed in the ignored build
  directory. Project, format, Usage and editor tests passed again
  with the other installed helpers unchanged.

[Raw timings](terminal-opening-timings.kn) compare `542f836` and
`f73154d` on the same 87-table fixture with Slop `098ef52`.
[measure_opening.py](../kern/terminal/measure_opening.py) alternated
build order and checked identical frames at 120 by 22. The table uses
32 pairs per mode after four warm-up pairs. First frame starts at the
Python launch call. Reload runs inside the same session. Both include
pipe transfer and exclude process shutdown and terminal painting.

| Operation | Earlier median, ms | New median, ms | Earlier p95, ms | New p95, ms |
| --- | ---: | ---: | ---: | ---: |
| Viewer first frame | 1.159995 | 1.897697 | 1.349083 | 2.167513 |
| Editor first frame | 2.1942465 | 2.999782 | 2.572732 | 3.687027 |
| Viewer reload | 0.665850 | 0.8721625 | 0.769424 | 1.009587 |
| Editor reload | 0.6615255 | 0.830452 | 0.836051 | 0.986547 |

All four medians and p95s regressed. Startup now runs a separate
preflight and snapshots inspect headers under lock. The terminal grew
43,072 bytes and the project helper adds 353,019 bytes. This comparison
covers local Linux builds only.

G13-recovery and G13-t3-parity remain partial. Unknown tables, changes
that preserve column counts and service restart policy need separate
checks. A failed first publication can leave a reserved directory.
Remote project sources, multi-folder delivery and hardware tests remain
open. Next, verify the picker correction after integration and measure
ways to reduce repeated header reads without losing the locked check.
Of 42 top-level checks, the goal audit reports four verified, 37 partial
and one stale. Port inventory counts 39,550 nonblank Slop lines and 6,076
Python host lines. The source split does not measure completion.

### Terminal startup and private recovery, December 15

Private `72a61ab4b989b7e497d59b096240a49094abdfa1` replaces two preliminary processes on editor
launch. The Slop renderer checks file formats in the first locked read.
It obtains the workspace identity there and waits up to five seconds
for the private worker to reserve its slot. The first editor publishes
a missing identity under an exclusive lock. The viewer opens no slot
and creates no identity. [The protocol](../kern/terminal/README.md#opening-an-existing-workspace)
keeps explicit IDs and the standalone format check available. Rebuild
the renderer when updating the adapter.

* [Startup checks](../kern/terminal/format_test.py) passed 91 newer
  headers and 91 changed widths, including optional account and send
  tables. Two simultaneous first editors obtained one identity and
  saved different private drafts. A malformed identity, a stale slot
  response, a stalled greeting and a FIFO replacement all stopped
  safely. No test used a real account or the user's terminal.
* The first full run stopped at an editor test expecting a raw terminal
  transition for an invalid private directory. The launcher now checks
  directory type, ownership and mode first. The updated test requires
  status 2, a diagnostic, no terminal output and no new identity or
  workspace lock for a nested directory, a public directory or a link.
  The complete `bin/guard kern/terminal/check --rust` rerun passed on
  the isolated private tree with Slop `26b4c3bb34f51360ffc66ff38560a6b98b7685a4`.
* Both compiler commands on that published revision and `./slop` at
  `e99bd8376cc9e5879d875d93d564e635e64103da` reproduced all 11 terminal
  executables byte for byte. The newer compiler passed the core checks,
  1,350 Usage frames and 94 project frames on x86-64 and emulated ARM64.
  `python3 -B -m rune.rtl_nav.test_hard --rust18 BIDI_HIT VISUAL` passed
  both targets using the live `30b9bd61` editor and frozen Unicode 17
  reference. Each profile covered 441 layouts, 8,106 carets, 68,577 hits,
  49,431 selections and 315,534 transitions. ARM64 coverage here concerns
  rendering and Rune. The full application ran on Linux x86-64.
* I replaced only the ignored terminal executable after testing it
  with the installed helpers in a disposable copy. The full local
  checkout reproduced the terminal binary. Format, editor and project
  tests passed again with the original helpers. Concurrent source
  changes remain separate from this commit.

See the [launch report](terminal-startup.md) for commands, raw Slop
tables, p95, variation, processor time, memory and losses.
Two 32-pair runs compared `5f8f538` and `72a61ab` through the first
saved edit in a fresh process. Median time fell from 46.05 to 42.84 ms
and from 40.38 to 34.77 ms for one new pane. With four private drafts
it fell from 38.52 to 33.15 ms and from 37.09 to 32.29 ms. First-run
variation was high. Median pane switching and editor reloads regressed
on both runs. These are Linux pseudoterminal timings without display
painting or live providers.

G13-recovery and F3 remain partial. Same-width schema changes, service
restart behavior, hardware painting and external comparisons remain
open. The previously documented `kern/projects/check` picker fixture
still has a separate pending correction. Next, compare first-write
latency under controlled storage load and check an actual supervised
startup against a future workspace. The audit still has four verified
checks out of 42, with 37 partial and one stale. Inventory counts
39,618 Slop and 6,104 Python host lines. Feature completion is unknown.

### Workspace compatibility during draft sync, December 15

I reproduced two writes with the old private build `bfb10a2` in disposable
workspaces. The desktop reader refused a newer reply usage table. Draft
exchange still advanced the receiving log, checkpoints and caller pin.
A separate rescan replaced a proof marked as a later file version.

Private `dcf396fecebff989602247177b3d8218fc587743` checks the [known headers](../kern/store/store.kn)
before replay. [Draft exchange](../kern/sync/README.md#workspace-compatibility)
checks both stores and the selected evidence while holding the locks.
A newer file version or incompatible header exits 78 with one line and
no reply. A busy pair remains a different error. Rescan now validates
the layouts of the files it would replace, including names, order and
types. Keep original files and recover any damaged copies before rescan.
The [direct project commands](../kern/projects/README.md#native-commands)
retain their interactive status and diagnostic.

* `c0f74bf29c77449c0a3b546ad4417c37397595fe` fixes the project
  integration test that stopped at the old picker invocation. It reads
  the rendered transfer counts and candidate launch choice. Each of five
  individual stale values must fail before the real offline handoff.
  I tested this commit in isolation. A separate local edit to the same
  test remains byte-for-byte unchanged in the working directory.
* Published Slop `1edc64352a77a3d90b76624db09005cb1e71eb93` passed
  the project, sync, terminal and desktop suites with fresh Rust references
  on Linux x86-64. The [project cases](../kern/projects/format_test.py)
  include 20 direct calls with and without a lock. The sync checks replay
  216 imports, 30 exports, 251 torn log prefixes and a 4,096-draft run.
  [Refusal checks](../kern/sync/format_test.py) cover 91 newer tables
  and 91 changed widths on each side, private evidence, a concurrent
  writer, malformed files, recovery and compaction. The terminal suite
  used disposable PTYs. The desktop checks ran offscreen.
* [The user service check](../kern/sync/service_test.py) ran the
  native exchange against a newer receiver under the two existing
  Omarchy restart settings. The protected transient unit reported exit
  78, one diagnostic and zero restarts. The control without the exception
  reached its two-start limit. The files stayed unchanged in both cases.
  Restoring the compatible table let the saved drafts converge. No
  installed service changed. This exercises the restart policy and
  native sync executable. The alerts and upstream watchers still run
  the Rust product.

Both compiler names at Slop `58a62399aef452bd7ef9f5804db0351715f84a56`
and `5c000b29035b531b7a0097f211c34be66a6b1e44` reproduced the 12 Linux
x86-64 binaries, including sync and the terminal, byte for byte.
The latest of these also passed the compiler discovery replay and the
full sync check with `--cross --systemd`. The full writable sync build
for ARM64 stopped at compiler error E09 on both `1edc643` and
`5c000b2`. [The read-only test](../kern/sync/format_cross.py) compared
30 Rust exports, 183 incompatible headers and restored log data on
x86-64 and emulated Linux ARM64. The test does not cover ARM64 locks,
writes, native macOS or the iPhone.

The [first run](sync-format.kn) and [repeat](sync-format-repeat.kn)
used Slop `1edc643`. [Run 3](sync-format-reproduction.kn) followed the
[documented commands](../kern/sync/README.md#reproduce-the-exchange-timings)
under `5c000b2` and reproduced both executable hashes.
Each run used two disposable local workspaces. Each row
covers 32 measured pairs after four warm-up pairs with alternating order.
Times include spawning the native process and all syncs. Both replies
and every saved file matched byte for byte. Times are milliseconds.

| Workload | Run | Earlier median | New median | Earlier p95 | New p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Two drafts | 1 | 12.096 | 13.266 | 18.785 | 17.910 |
| Caught up | 1 | 1.525 | 2.077 | 2.291 | 2.514 |
| Two drafts | 2 | 11.406 | 12.570 | 13.358 | 17.393 |
| Caught up | 2 | 1.596 | 2.138 | 1.994 | 2.666 |
| Two drafts | 3 | 12.272 | 12.437 | 36.956 | 18.573 |
| Caught up | 3 | 1.575 | 2.068 | 2.255 | 2.492 |

The first benchmark assertion counted only distinct drafts. I corrected
it to check the two acknowledged rows in each direction, including
echoes, and the exact generation and cursor values. All three runs were slower at
the median. Two saves took an extra 0.17 to 1.17 ms. Already caught up,
the extra time was 0.49 to 0.55 ms. The updated sync binary grew from
141,611 to 162,483 bytes. The productive p95 varied in both directions,
with high variation in the earlier build on the third run.
The next performance check should separate filesystem calls from
process startup under storage load while preserving the locked reads.

Reproduce with `TMPDIR=/var/tmp`, `CARGO_NET_OFFLINE=true`,
`CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=2`, `P3_VERIFY_GUARDED=1`
and the pinned Slop paths. The cross test needs `make cross` in Slop
and `qemu-aarch64-static` on PATH. The service test uses a Linux user
manager. Run these commands one at a time.

```sh
source kern/env.sh
bin/guard kern/projects/check
bin/guard kern/sync/check --cross --systemd
bin/guard kern/terminal/check --rust
bin/guard kern/desktop/check
```

G13-recovery and F3 stay partial. A new table name or a change with the
same width in a table that this client never decodes can escape the
header scan. Additional store entry points, remote peers, physical
devices and comparisons with other products still need evidence.
The goal audit has four verified checks, 37 partial and D4-C stale.
The port inventory has 39,686 nonblank Slop lines and 6,104 lines of
Python host code. This does not measure workflow completion.

### Store compatibility after opening the workspace, December 15

I reproduced a write on private `4e403a9`. Marking an otherwise unused
reply usage table KTB2 stopped the desktop opening check. Running
`store DIR workspace-id` still created a lock and a persistent identity.
All trials used disposable copies of the same synthetic Rust store.

Private `d97020d32e0673a481a5e1be7c2baf9f6179f7b6` puts the [version check](../kern/store/README.md#opening-an-existing-workspace)
at the store lock. A fresh import is checked before creating the lock.
A reader or writer then checks the headers under the lock before using
the log, including after a different writer has finished an upgrade.
This protects direct commands and the store inside the branch, picker,
statistics, rewind, project and send helpers. Standalone Slop builds
keep the widths in the store file. The project builder and store tests
check them against all 87 imported and four optional schemas.

The [watcher](../kern/watch/README.md) asks the store to create a missing
thread lock under the same checks. It opens existing locks without
creating a file. A refusal at start returns before provider launch.
An upgrade during a run can still leave an unfinished turn. Reopen with
a compatible client and inspect that turn before deciding how to recover.

The previous OpenCode malformed-packet test supplied its fake binary
folder as the workspace. A missing database could satisfy the assertion
without exercising the packet reader. The [test](../kern/watch/compare.py)
now supplies the fake executable directory in the correct argument and
verifies the prompt received by the fake store on all four cases.

#### Checks

* The [refusal tests](../kern/store/format_test.py) covered 46 direct
  commands, 18 composed requests and four upgrades while a command waited
  for a writer. Every refusal returned status 2, one diagnostic and empty
  stdout. The directory and file snapshots stayed unchanged. An open
  succeeded after restoring the compatible format. Three deliberately
  broken builds each failed. Omitting the first check left a lock.
  Omitting the locked check or skipping the reply usage table let an
  identity through.
* Slop `d9ff6b2d5648838522c9fc3beac0727a62dbdea9` built the standalone
  store byte for byte through both `./slop` and the compatibility name
  `./kern`. Both compiler discovery and core replays passed. The newer
  public benchmark revision `76e2307` did not change the compiler or Rune.
* The store, branch, project, watcher, send, account and statistics
  checks passed. These include 300 log replay seeds, 76 interrupted
  branch replacements, all 28 watcher comparisons including 12 OpenCode
  turns, synthetic Rust account references and 12 usage reports. A
  separate copy combining the concurrent store and watcher work passed
  the watcher, turn, preview and format tests. Those concurrent changes
  remain outside this revision.
* The full terminal suite regenerated Rust fixtures and exercised
  disposable pseudoterminals, including private recovery, files, interrupted
  sends, previews, queued work and Grok decisions. The desktop suite
  matched all 17 scenes, 7,079 boxes, 985 text widths and 5,010 pointer
  picks offscreen. The first desktop run failed when the tool activity
  fixture destroyed a whole header to simulate a broken row. The
  [split cases](../kern/desktop/work_test.py) now require a refusal for
  the bad header and an intact draft when expanding a damaged payload.
  Both cases passed. The complete rerun passed.
* The fresh Rust store and imported table comparisons passed. The live
  Rune hard-break replay used `python3 -B -m rune.rtl_nav.test_hard`
  with `--rust18 BIDI_HIT VISUAL` against the Rust editor at
  `30b9bd61eef04f10d510a97c65446ed38aa895b8`. The live Unicode 18
  and frozen Unicode 17 profiles each matched 441 layouts, 8,106 carets,
  68,577 pointer hits, 49,431 selections and 315,534 key transitions
  on x86-64 and emulated ARM64.
* Linux x86-64 and emulated Linux ARM64 matched 30 Rust sync exports,
  183 incompatible headers and restored data. The transient Linux user
  service exited 78 once with one diagnostic and zero restarts. The
  control reached its restart limit. The pending exchange completed after
  restoring the compatible files. No installed service changed.

#### What the checks cost

[Run 1](store-format.kn) and [run 2](store-format-repeat.kn) compare
`4e403a9` with the guarded store on Linux x86-64. Both used Slop
`d9ff6b2` and the [same script](../kern/store/README.md#opening-an-existing-workspace).
For each row there were four warm-up pairs followed by 32 measured
pairs, alternating the earlier and newer builds. Each call started a
new process on a fresh copy with an existing lock. Times include process
start and any durable writes. Fixture preparation and verification were
outside the interval. All replies and saved bytes matched. Every saved
four-pane workspace reopened with the frozen Rust result.

| Operation | Run | Earlier median ms | Current median ms | Earlier p95 ms | Current p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Read pane order | 1 | 0.460 | 0.612 | 0.652 | 0.792 |
| Read pane order | 2 | 0.441 | 0.627 | 0.588 | 0.805 |
| Read workspace | 1 | 0.987 | 1.214 | 1.169 | 1.329 |
| Read workspace | 2 | 0.986 | 1.174 | 1.079 | 1.343 |
| Save four panes | 1 | 3.094 | 3.208 | 4.001 | 4.352 |
| Save four panes | 2 | 2.816 | 3.037 | 4.051 | 4.557 |

Both medians and p95 increased in every case. The extra median time
ranged from 0.114 to 0.226 ms. The binary grew from 273,211 to 292,571
bytes. This measures the cost on a warm local filesystem. It does not
isolate filesystem calls from process startup or measure a user-visible
frame. Caching a successful scan across lock releases would miss the
tested upgrade race.

Use the offline environment from the preceding section. Run the
[store timings](../kern/store/README.md#opening-an-existing-workspace)
and the checks separately with the public Slop tree pinned.

```sh
source kern/env.sh
bin/guard python3 -B kern/compiler_test.py
bin/guard kern/store/refresh --check
bin/guard kern/store/check
bin/guard kern/branch/check
bin/guard kern/projects/check
bin/guard kern/accounts/check --check-rust
bin/guard kern/statistics/check --rust
bin/guard kern/watch/check
bin/guard kern/send/check --rust
bin/guard kern/sync/check --cross --systemd
bin/guard kern/terminal/check --rust
bin/guard kern/desktop/check
```

G13-recovery and F3 remain partial. Unknown table names and same-width
schema changes in unread tables are still outside this check. Both
the writable store and sync compiler probes stopped with E09 for Linux
ARM64 on this revision of Slop. Physical phones, Macs, remote peers and
installed product services still need equivalent evidence. Next, test
writable recovery once the ARM64 file operations are published and
separate header I/O from process startup on a busy filesystem.
The audit still has four verified checks out of 42, with 37 partial
and D4-C stale. The port inventory has 39,820 nonblank Slop lines and
6,104 Python host lines. Workflow completion is unknown.

### Workspace column compatibility, December 15

On the previous private revision `e78ab63` I renamed the final column
in a disposable copy of `reply_usage.ktb` and encoded a valid table with
the same width and rows. The project opening check passed, requesting a
workspace identity wrote new files, and exchanging drafts changed both
stores. This also happened with a valid checksum.

Private `de9fe0e9119f59eec4b7d11f230a491273e42d58` checks the [ordered column names](../kern/store/README.md#opening-an-existing-workspace)
in all 87 imported and four optional schemas. With the same incompatible
table, the project check and identity request now return 2. Sync returns
78. Each operation emits one diagnostic and no reply, with no workspace
or sync evidence changes. These measurements use synthetic data.

KTB1 stores column names between encoded values. The Slop reader walks
the lengths and tags leading to each name in 4 KiB pages, processes
short strings in batches and seeks past long literals. It keeps command
input and the store arena untouched. The read-only x86-64 and emulated
ARM64 tests drain bytes instead of seeking because Slop currently gates
seek on writable file support. All three builds use the same checks
for column names, variable-width integers, null bitmaps and run lengths.

#### Recovery evidence

* [Store checks](../kern/store/format_test.py) refused each of 420
  individual same-length name substitutions, 21 malformed layouts with
  valid checksums and 90 direct commands. Eight writers or readers waited
  while a competing writer installed a newer version or renamed field.
  All refused the change after acquiring the lock. Restoring compatibility
  allowed the next open. All 48 mixed layouts opened before their last
  names changed. The corresponding writes were then refused.
* [Project opening](../kern/projects/format_test.py) checked every known
  table and 46 [encoded layouts](../kern/store/schema_cases.py), including
  all column modes, nullable values, split pages and reordered fields.
  Four disposable mutations to name matching, string lengths, seek offsets
  and run counts each caused the corresponding test to fail.
* [Draft exchange](../kern/sync/format_test.py) refused renamed columns on
  either side. The full Linux build and the [read-only probes](../kern/sync/format_cross.py)
  matched 30 Rust exports, 274 version, width and name refusals, 46
  additional layout pairs and the restored log. A transient supervised
  service issued one message and did not restart on either a new version
  or a renamed field. The control hit its two-start limit. Exchange
  completed after restoration. No installed service was modified.
* Published Slop `ada4f0750f39885e08a20c10704a5b2beeb734c7` produced
  identical binaries for the terminal and its helpers, sync, the account
  manager and the standalone store through both `./slop` and `./kern`
  (14 binaries). A separate local snapshot combining the concurrent
  preview edits passed the turn, preview and store compatibility tests.
  The concurrent edits remain outside this revision.
* The complete desktop suite passed all 17 offscreen scenes, 7,079
  boxes, 985 text widths and 5,010 pointer picks. The full terminal
  suite regenerated its Rust fixtures and passed its disposable PTY
  tests. The standalone store, fresh imports, branch, watcher, send,
  account and statistics comparisons also passed. The Rune hard-break
  replay against live Rust `30b9bd61` and the frozen editor matched
  441 layouts and 315,534 key transitions per profile on each CPU.

#### Timing the column checks

I ran the [two measurements](../kern/store/README.md#opening-an-existing-workspace)
on Linux x86-64 using Slop `ada4f07`. Each call includes spawning the
program and acquiring the existing lock. Preparation, reply comparisons
and file verification happen outside the interval. Times are in ms.
The earlier store is `e78ab63`. The new binary grew from 292,571 to
308,507 bytes.

The first measurement reads the pane order on a warm local workspace.
I used the original fixture, a copy with four 1.5 MB reply bodies and
a copy with 65,536 short cache keys. The scalar control uses the same
name checks but handles every string with the single-token fallback.
After one warm-up cycle, each build ran 36 times per workload, evenly
distributed across all six execution orders. Replies and directory
metadata stayed unchanged. See [run 1](column-scan-1.kn) and
[run 2](column-scan-2.kn) for every sample and executable hash.

| Fixture | Run | Earlier median | Scalar median | Current median | Earlier p95 | Scalar p95 | Current p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Pane order | 1 | 0.646 | 0.731 | 0.686 | 0.845 | 0.843 | 0.795 |
| Four large replies | 1 | 0.671 | 0.713 | 0.719 | 0.745 | 0.871 | 0.838 |
| 65,536 cache keys | 1 | 0.681 | 1.713 | 1.020 | 0.759 | 1.892 | 1.156 |
| Pane order | 2 | 0.693 | 0.759 | 0.756 | 0.846 | 0.944 | 0.828 |
| Four large replies | 2 | 0.717 | 0.747 | 0.737 | 0.812 | 0.911 | 0.834 |
| 65,536 cache keys | 2 | 0.728 | 1.831 | 1.144 | 0.911 | 2.077 | 1.299 |

On the dense fixture the page loop saved about 0.69 ms over the scalar
control in both runs. The current reader still cost 0.34 and 0.42 ms
more than the earlier one. With four large replies the extra median time
was 0.05 and 0.02 ms. On the original fixture the median increased by
0.04 and 0.06 ms. The scalar control was slightly faster than the page
loop on the first large-reply run.

The second measurement used fresh copies of the original store with
four warm-up pairs and 32 measured pairs in alternating order. All
replies and saved files matched, and the four-pane result reopened
after every save. See [run 1](column-format-1.kn) and
[run 2](column-format-2.kn).

| Operation | Run | Earlier median | Current median | Earlier p95 | Current p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pane order | 1 | 0.743 | 0.787 | 0.884 | 0.923 |
| Workspace | 1 | 1.394 | 1.372 | 1.556 | 1.609 |
| Save four panes | 1 | 4.021 | 4.005 | 20.875 | 20.676 |
| Pane order | 2 | 0.741 | 0.805 | 0.906 | 1.018 |
| Workspace | 2 | 1.351 | 1.373 | 1.500 | 1.655 |
| Save four panes | 2 | 4.091 | 4.033 | 4.708 | 4.673 |

Reading the pane order cost more in both runs. Workspace medians moved
in opposite directions and p95 increased in both runs. Save medians
fell slightly. Large variation in the first run's durable save times
limits what can be inferred. Neither measurement covers a full frame,
a busy remote filesystem or a competing product.

Use the environment and checks from the preceding section, including
`kern/sync/check --cross --systemd`. The column fixtures require the
Slop checkout's Python forms package. The native programs do not.
The [store instructions](../kern/store/README.md#opening-an-existing-workspace)
give both commands. For the second measurement use `"$work/widths"`
as the earlier executable for `measure_format.py`.

G13-recovery and F3 remain partial. Changes in type or meaning under
unchanged names, unknown tables and a change outside the shared lock
can escape these checks. The complete ARM64 builds for writable store
and sync both stopped at E09 on this Slop revision. The read-only probe
does not establish native ARM64, macOS, iPhone or remote peer recovery.
Next, compare the writable paths after Slop publishes ARM64 file support
and test migrations that add a table or change a column type.
The goal audit still has four verified checks out of 42, with 37 partial
and D4-C stale. The port inventory counts 39,997 Slop lines and 6,104
Python host lines. This measures source composition only.

#### Slop optimizer replay

Slop `5337e2d49f64ee1c9ad57ec631fe9f54fb0a52c4` shortened x86-64
constant masks after the timings above. I rebuilt the standalone store
from private `09494f3` with both published compilers. The default
binary was byte-identical at 308,507 bytes. The optimized build went
from 292,579 bytes on `ada4f07` to 292,507 bytes on `5337e2d`.
The new compiler produced identical optimized binaries through
`./slop` and its `./kern` alias. The terminal and 13 companion programs
also matched byte for byte across both revisions and aliases in their
default builds. These checks establish no speed advantage.

Run `bin/guard kern/store/check` and `bin/guard kern/store/check --opt`
with `SLOP_TREE` pointing to the built checkout and `PYTHONPATH`
including that directory. The flag applies only to the store under
test. Both modes passed the column checks, 25 Rust query comparisons,
300 replay seeds, interrupted writes and compaction, concurrent access,
29 receipt comparisons and the account tests on Linux x86-64. The
default product build is unchanged. ARM64 writes remain unverified.

### Workspace column types and one-time import, December 15

#### Slop workspace checks

I encoded text instead of integer microcosts in a valid `reply_usage`
table without changing its name, width or column order. At private
`c0dfa6b` the project check passed, `workspace-id` created files and
`exchange` changed both stores and their independent pin. At
`f1d8a82fe5cd4bdc4fb49299196106a448aae1c1` the same inputs returned
2, 2 and 78 with one diagnostic each, no stdout and no changes.
The [admission check](../kern/store/README.md#opening-an-existing-workspace)
covers visible type tags, including the last column, and reads no
additional files. The [sync checks](../kern/sync/README.md#workspace-compatibility)
also cover the caller pin and both copies of the checkpoint and proofs.

* The [store test](../kern/store/format_test.py) derives expected types
  from the [Rust schema](../src/schema.sql), importer row IDs and the four
  native tables. It refused all 1,260 substitutions of the other three
  types in 420 columns, with and without nulls. It checked 112 commands,
  12 upgrades while waiting for a writer and 36 calls through composed
  binaries. Converting costs to text in six Rust receipt rows blocked
  reading, compaction and a pane save. Restoring integer costs reopened
  the same pane order.
* [Project checks](../kern/projects/format_test.py) opened all 91 layouts
  with values, mixed nulls and all nulls. The [terminal test](../kern/terminal/format_test.py)
  checked all 91 last-column type changes and stopped the viewer, editor
  and configured delivery before entering raw mode or allocating private
  recovery. No provider ran.
* x86-64 and emulated ARM64 readers matched on 30 Rust exports, 365
  incompatible layouts and 46 more encoding cases. [Service tests](../kern/sync/service_test.py)
  used temporary systemd units. A future version, renamed column, text
  cost and wrongly typed pin each produced one message and zero restarts.
  The unprotected control hit its start limit. Restoration converged and
  reopened after compaction. No installed units were changed.
* The first two suites with old diagnostics expected the error from a
  later decoder. The project and compaction tests now check the earlier
  refusal and unchanged files. Of five incorrect builds, one passed the
  initial tests. It could read a checksum byte as a missing tag. A valid
  checksum starting with zero now exposes it. The suite also detected
  skipping the final kind, ignoring nullable types, allowing binary data
  as text and allowing an integer in a real column.

* I ran the guarded project, branch, sync, store, terminal, desktop,
  watcher, send, account and statistics checks on Linux x86-64. The
  desktop matched 17 offscreen scenes, 7,079 boxes, 985 widths and 5,010
  pointer picks. The terminal ran through disposable PTYs. The watcher
  matched 28 Rust outcomes with synthetic children.
* The first compiler was published Slop `8bdb3d308b35d0db0bc2fbc4a6705d351d00b1d4`.
  On `0f42e33266a16623a1c28454442bf1579e66bd60`, 14 default
  binaries were byte-identical to the first build. The optimized store
  changed and passed the complete store suite again. All 15 outputs
  matched between `./slop` and `./kern` within each revision.

#### SQLite handoff

On the old importer both a negative schema version and a future version
produced output. A storage class error in the final table left the first
file in the destination. The [one-time importer](../examples/store_import.rs)
at `1478fd200618d45f005408fec6314ba92e7e0e88` checks the Rust
application version inside one read transaction. It rejects those
versions with status 78 before staging any output. A directory rename
that refuses replacement publishes all files together.

The [migration tests](../kern/store/import_test.py) observed the first
file in a private staging directory and paused the real process. A
concurrent SQLite writer committed changes to two tables and bumped
the version. Both exported tables came from the earlier snapshot. A
subsequent import refused the new version and preserved the database
and committed WAL bytes. A competing empty directory retained its inode.
Killing the importer during staging left no destination. A fresh retry
read the newer data after version compatibility returned and preserved
the interrupted files. These are disposable test stores.

The first test assumed no side files after a closed WAL database was
reopened. SQLite created its shared-memory index and an empty log.
The test now checks for those two permitted files, unchanged original
bytes and no added WAL frames. The [recovery instructions](../kern/store/README.md#import-and-recovery)
explain how to retry. The 87 Rust tables matched byte for byte, native
opening and the workspace reply matched, and all 21 Rust migration
tests passed. Cargo formatting, Clippy with warnings denied, ShellCheck
and the repository inventory passed.

#### Paired recovery measurements

Each row reports milliseconds for 32 pairs after four warm-up pairs.
The tools alternate order on the same local filesystem. The p95 is
the 31st sorted sample. These are whole process calls, including locks
and any required writes. Fixture preparation, output comparisons and
cleanup happen outside the timed interval. The store and sync used the
default compiler mode on Slop `8bdb3d3`. The importers used the Cargo
development profile. The prior source is `c0dfa6b`. The current source
is `f1d8a82` for store and sync and `1478fd2` for import.

| Operation | Run | Prior median | Current median | Prior p95 | Current p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pane order | 1 | 0.735 | 0.694 | 0.896 | 0.831 |
| Workspace | 1 | 1.245 | 1.313 | 1.347 | 1.487 |
| Save four panes | 1 | 4.094 | 4.852 | 23.039 | 20.158 |
| Pane order | 2 | 0.761 | 0.741 | 0.966 | 0.891 |
| Workspace | 2 | 1.311 | 1.267 | 1.483 | 1.393 |
| Save four panes | 2 | 3.313 | 3.319 | 4.255 | 4.161 |
| Exchange two drafts | 1 | 13.100 | 13.277 | 19.405 | 18.673 |
| No changes | 1 | 2.159 | 2.235 | 2.625 | 2.837 |
| Exchange two drafts | 2 | 13.753 | 13.870 | 19.747 | 18.984 |
| No changes | 2 | 2.441 | 2.535 | 3.652 | 3.008 |
| Import 87 tables | 1 | 71.922 | 72.825 | 104.077 | 81.983 |
| Import 87 tables | 2 | 72.116 | 73.445 | 80.773 | 83.872 |

Pane order reads improved in both runs. Workspace medians moved in
opposite directions. The four-pane save was 0.758 ms slower in one
run and 0.006 ms slower in the other, with large variation in p95.
Median two-draft sync time increased by 0.12 to 0.18 ms and median
import time increased by 0.90 to 1.33 ms. Each measured import matched
every reference table. The importer grew from 2,482,432 to 3,028,608
bytes after stripping the development binaries. No release build,
device transfer or competitor was measured here.

| Raw samples and executable digests | Run 1 | Run 2 |
| --- | --- | --- |
| Pane and workspace operations | [Store 1](typed-store-1.kn) | [Store 2](typed-store-2.kn) |
| Paired draft exchange | [Sync 1](typed-sync-1.kn) | [Sync 2](typed-sync-2.kn) |
| SQLite conversion | [Import 1](typed-import-1.kn) | [Import 2](typed-import-2.kn) |

Repeat the [store](../kern/store/README.md#opening-an-existing-workspace)
and [sync](../kern/sync/README.md#reproduce-the-exchange-timings) commands
with `c0dfa6b` as the prior source. To reproduce the import comparison,
build both [importers](../examples/store_import.rs) and the current Rust
`store_reference` example with `cargo build --locked` under `bin/guard`.
Copy each executable to its own path before switching builds. Run
`bin/guard python3 -B kern/store/measure_import.py PRIOR CURRENT STORE_REFERENCE`
twice. For the compatibility replay, use `bin/guard kern/store/check`
with and without `--opt`, `bin/guard kern/store/refresh --check`,
`bin/guard cargo test --locked --test migration` and
`P3_VERIFY_GUARDED=1 bin/guard kern/sync/check --cross --systemd`.

A2, G13-recovery and F3 remain partial. A type change in an empty or
all-null column is invisible to this check. Additional tables, changes
confined to log records and changes in meaning need separate coverage.
ARM64 writes, physical power loss, remote filesystems and a complete
migration from T3 remain unverified. Next, test added tables and
log-only changes with compatible extension tables and active writers.
The audit still has four verified checks, 37 partial and one stale.
The port inventory counts 40,013 Slop lines and 6,104 Python host lines.

### New tables and committed changes, December 15

At `c6e4cd4` an older client opened a valid new table, a new name
appearing only in the log and changes to the width, key or last cell
type of a committed row. It could allocate an identity, save a layout
and change both workspaces and the caller pin during draft exchange.
A separate probe found a complete frame with both checksums intact and
an unknown cell tag could be lost on a layout save.

At private `8b1d0088f3b75246443c067fd3e739be520a3ce8`, the
[Slop reader](../kern/store/README.md#opening-an-existing-workspace)
checks the directory and every committed put and delete. It handles
87 imported tables and five native tables, including file retry receipts.
The store retains the checked log for replay under the same lock.
A new table name, incompatible committed row or unreadable frame with
valid checksums stops opening with exit 2. Paired sync emits one message
and returns 78. A partial frame still allows recovery.

#### Checks and corrections

* The [store checks](../kern/store/format_test.py) exercise 132 command
  and upgrade combinations before and after lock creation. They check
  424 column names, 1,272 type substitutions, 700 incompatible changes,
  every prefix of a 39-byte append and 20 upgrades while waiting for
  the lock. The [probes](../kern/store/schema_cases.py) include a name
  that collides with the hash of `threads`, an overwritten change, and
  an unknown tag in both a final and an interior record. Refusals leave
  the data, directory entries, identity and lock unchanged.
* The generic [replay test](../kern/store/replay.py) declares its extra
  tables by name. The first test helper passed those declarations to
  unrelated stores, breaking store, watcher and send tests. Scoping them
  to the extra-table fixture fixed those failures. The normal and
  optimized builds each matched 25 Rust queries and 300 replay seeds.
  Watch matched 28 outcomes. The branch suite covered 76 interruptions.
* The first implementation held two copies of a long log on terminal
  refresh. The [terminal test](../kern/terminal/format_test.py) now
  opens and reloads 133,120 changes without exceeding the 262,144
  change limit. Viewer, editor and configured delivery refusals precede
  terminal takeover and private state creation. The [desktop test](../kern/desktop/project_test.py)
  covers viewing, editing and diagnosis without opening a GUI.
* On both workspaces the [sync tests](../kern/sync/format_test.py)
  cover 11 additions or log changes and all 92 versions, widths, column
  names and final types. Temporary [systemd units](../kern/sync/service_test.py)
  gave one diagnostic and zero restarts in six protected cases. Removing
  the policy hit the start limit. Restoring compatible files completed
  the pending exchange and both copies reopened after compaction.
* Five disposable changes to the reader each let `workspace-id` create
  files on an incompatible copy. They ignored a new table, ignored a
  new log name, accepted a longer key, skipped the last cell, or treated
  a complete unknown frame as torn. The original rejected each copy.

#### Reproduction

The guarded Linux checks used Slop `52e64b25096224c05b9eee2f31d8cf03007c25a4`
and local offline dependencies. `bin/guard kern/store/refresh --check`
regenerated the import and matched the reference tables. All 21 Rust
migration tests passed via `bin/guard cargo test --locked --offline --test migration`.
Run `bin/guard kern/store/check`
with and without `--opt`, then the branch, desktop and watch checks under
the same guard. Run `kern/send/check --rust`, `kern/terminal/check --rust`,
`kern/statistics/check --rust` and `kern/accounts/check --check-rust`
under the guard. Set `P3_VERIFY_GUARDED=1` for `kern/projects/check` and
`kern/sync/check --cross --systemd`. The latter uses temporary user
units. Keep `TMPDIR=/var/tmp`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=2`
and `CARGO_NET_OFFLINE=true`.

At published Slop `f4b7c7ea2b1d47ca6d78d93c49bb1d14ae0cc111`,
`./slop` and the legacy `./kern` entry point produced byte-identical
store, projects and sync binaries. Store, project and sync compatibility
checks passed again. The read-only x86-64 and emulated ARM64 probes
matched 30 Rust exports, 380 incompatible inputs and 46 more encoding
cases on both compiler revisions. The [Rune comparison](../kern/rune-needs/README.md) used
`bin/guard kern/rune-needs/check --rust --rtl-stress` with the private
Rust editor pin `30b9bd61eef04f10d510a97c65446ed38aa895b8`. Profile 18
matched 441 live hard-break layouts, 8,106 carets, 68,577 pointer hits,
49,431 selections and 315,534 keyboard transitions on each CPU.
Of 14,001 punctuation layouts, 16 needed explicit ligature fallback.
Profile 17 used saved reference data.

#### Paired measurements

The [store](../kern/store/README.md#opening-an-existing-workspace)
and [sync](../kern/sync/README.md#reproduce-the-exchange-timings)
drivers compared private `c6e4cd4` with this change using the same
Slop `f4b7c7e` compiler. Each run alternated order for four warmups
and 32 measured pairs on local disposable copies with warm file caches.
Timings include process startup and exclude verification. Every pair
matched on reply and file contents. The terminal regression suite ran
at low priority during measurement. Times are milliseconds.

| Operation | Run | Earlier median | Current median | Earlier p95 | Current p95 |
| --- | --- | --- | --- | --- | --- |
| Read pane order | 1 | 0.717 | 0.795 | 0.853 | 0.915 |
| Read pane order | 2 | 0.775 | 0.799 | 0.963 | 0.932 |
| Read after 16,000 changes | 1 | 22.082 | 16.286 | 27.824 | 20.453 |
| Read after 16,000 changes | 2 | 18.798 | 15.042 | 27.601 | 19.254 |
| Open workspace | 1 | 1.357 | 1.437 | 1.507 | 1.629 |
| Open workspace | 2 | 1.307 | 1.370 | 1.453 | 1.623 |
| Save four panes | 1 | 3.786 | 3.822 | 19.232 | 19.612 |
| Save four panes | 2 | 3.487 | 3.709 | 6.071 | 4.568 |
| Exchange two drafts | 1 | 12.122 | 12.677 | 14.314 | 18.387 |
| Exchange two drafts | 2 | 13.261 | 13.357 | 17.217 | 17.740 |
| No changes | 1 | 2.208 | 2.427 | 2.802 | 2.894 |
| No changes | 2 | 2.328 | 2.632 | 2.959 | 4.206 |

The long log contained 3,821,230 bytes. Its median read fell by 5.80
and 3.76 ms. The other medians increased in both runs. Opening a
workspace cost an additional 0.06 to 0.08 ms. Two-draft exchange added
0.10 to 0.56 ms. These results cover local synthetic work only.
[Store 1](compat-store-1.kn), [store 2](compat-store-2.kn),
[sync 1](compat-sync-1.kn) and [sync 2](compat-sync-2.kn) retain all
samples and binary digests.

A2, G13-recovery and F3 remain partial. The checks cannot detect a
declaration change in a column containing no values or a change in
meaning within one type. File names outside the Slop table namespace
have separate rules. ARM64 file writes still fail to build with E09.
Physical power loss, remote filesystems and a complete T3 migration
remain unverified. Next, test changes to declared constraints and
project meanings that preserve the stored column types. The audit has
four verified checks, 37 partial and one stale. The private port counts
40,201 Slop and 6,104 Python host lines. Source composition does not
measure completion.

### SQLite declarations before Slop import, December 15

Private `ceff07c4c3299aa1afbb1967db6173c09eeb710b` uses the [declarations stored by SQLite](../src/store/declarations.rs)
to check 87 tables, 25 indexes and nine triggers. [The build](../build.rs)
derives these from P3's SQL. On `d562263` a change to an empty cost
column, project nullability, a folder default, message roles, parent
trigger logic or an extra table passed both Rust startup and import.
Only the extra table was distinguishable in the resulting Slop data.
The other five changes left no evidence in the table images.

Rust now inspects one read snapshot before opening a healthy workspace.
Migration, first project creation, draft expiry and interrupted turn
recovery share a writer lock and repeat the check inside it.
`Store::write` and the separate preferences transaction also check again.
An early build took the writer lock on every open. With another writer
active, both an idle status read and rejection of version five stalled
past 800 ms. The final probe returned in 7.88 ms and 1.90 ms respectively.
The importer checks the complete current schema in the transaction
that supplies the rows, before it creates the staging directory.

#### Verification

The private build used published Slop `491528ca6aab90ed33f3e455a654b396b34408cf`.
The project command built through either compiler spelling had SHA-256
`987be0c6337b23126844546e2590e05952fb5da44e98d4ff5bca2ca785b8a857`.
It also matched the build with `4e293a6be7824ebff53fe5351edc910d06ccb376`.
Checks used temporary stores on strixy under `bin/guard`, two build jobs,
offline Cargo and disk scratch space under `/var/tmp`.

* [Import checks](../kern/store/import_test.py) exercised 13 altered
  declarations with the same version. Import, status and the alerts
  watcher each returned 78 with one diagnostic. The sources retained
  their original bytes. No destination appeared. Unknown legacy columns
  and trigger bodies blocked upgrade. Three missing objects required
  a compatible upgrade before export. A late incompatible commit stopped
  the waiting writer before first project recovery.
* `kern/store/refresh --check` reproduced the frozen data.
  `kern/store/refresh --check-history` replayed the 29 commits affecting
  the schema or catalog through `d562263`. Each retained its seeded
  project and prompt, exported 87 images and passed Slop's native
  `projects DIR check-format`.
* `kern/store/check` matched all 25 Rust answers and passed the native
  replay, recovery, refusal, compaction and concurrent writer cases.
  `cargo test --locked --lib --test workspace --test migration --test migration_state`
  passed 209 tests. The existing live network check and fixture writer
  stayed ignored. Rustfmt, Clippy for all root targets and features
  with warnings denied, ShellCheck and the file inventory passed.

#### Timing on matched copies

[Run 1](sqlite-declarations-1.kn) and [run 2](sqlite-declarations-2.kn)
compare development builds of `d562263` and this change. Each used four
warmups and 32 alternating pairs per operation with warm caches on the
shared machine. The [driver](../kern/store/measure_import.py) includes
process launch, excludes verification and checks response and database
bytes on each pair. Import compared 87 images against the reference and
checked the unchanged source. Times are milliseconds, with nearest-rank p95.

| Operation | Run | Earlier median | Current median | Earlier p95 | Current p95 |
| --- | --- | --- | --- | --- | --- |
| Recover 15 of 60 threads | 1 | 46.578 | 16.728 | 172.154 | 33.367 |
| Recover 15 of 60 threads | 2 | 59.614 | 16.632 | 82.234 | 33.197 |
| Read idle status | 1 | 8.860 | 7.572 | 11.473 | 10.041 |
| Read idle status | 2 | 10.984 | 9.684 | 12.718 | 11.098 |
| Add one project | 1 | 25.344 | 22.509 | 32.204 | 29.682 |
| Add one project | 2 | 23.883 | 24.464 | 30.055 | 29.508 |
| Import the SQLite store | 1 | 202.076 | 199.894 | 647.975 | 333.513 |
| Import the SQLite store | 2 | 229.226 | 223.776 | 736.392 | 595.836 |

Recovery and idle reads improved in both runs. The median paired
difference for project creation was 0.715 and 0.553 ms slower. Import
was 0.499 ms slower then 1.577 ms faster by the same measure. One new
import took 1,155.150 ms. Storage latency varied considerably. Reproduce
with `bin/guard python3 -B kern/store/measure_import.py OLD_IMPORT NEW_IMPORT STORE_REFERENCE OLD_CLI NEW_CLI`.

A2, G13-recovery and F3 remain partial. Exact SQL comparisons can
refuse an equivalent reformatted declaration. Generic databases with
no recognized workspace names retain generic conversion. Changes in
meaning with identical declarations and data remain undetectable here.
Historical checks used synthetic rows. Live migration, power loss,
remote filesystems and ARM64 file writes remain open. Next, check
whether stored values satisfy the declared domains before conversion
and audit direct writers outside the shared transaction helper.
The goal audit still has four verified rows, 37 partial and one stale.

### Stored values and active writers during upgrades, December 15

#### Import checks

At `b5b039c` the importer accepted eight damaged inputs with the
expected declarations. The Slop format check still admitted five,
including an orphaned reference and a negative context size.
At `0df2468f1b52e8f3f4a5238755753afac5c948a0`, the
[importer](../examples/store_import.rs) checks the committed SQLite
snapshot before publishing any workspace. Ordinary databases without
workspace objects keep their existing conversion path.

The bundled SQLite 3.54.1 returned `ok` for a read-only integrity check
on a launch mode of 3. A writable connection to the same file reported
the failed CHECK. The importer now enforces expressions using the
compiled table definition in memory, discarding each validated row.
It checks references in the source snapshot. It never opens the source
for writing. The [migration tests](../kern/store/import_test.py) cover
20 invalid cases, including NULL primary keys, incorrect roles, fractional
costs and malformed text. Missing cost, zero and the maximum signed
integer survived conversion unchanged.

A writer committed a negative token count while the exporter was paused
during staging. The first export kept the original value. The next
refused the changed row without modifying the database or committed WAL
bytes. The 4 MiB attachment exceeded the Python reader's 8 MiB budget
when expanded as hex. The native store reopened it, preserved all its
bytes through compaction with a second row and removed just the first row
on a subsequent delete. This check uses the binary reader in P3.

#### Writers and background work

Ordinary Rust reads open read-only connections. Writers check the
schema under the same lock as their changes. This includes permission
decisions, turn progress, alerts, review tracking and registration of
older projects' folders. The [turn tests](../src/turn.rs) exercise
a connection retained across an upgrade. The provider reference fixtures
now request an explicit writer when seeding synthetic turns.

Both CLI watchers kept running for 16 seconds after a disposable
workspace changed shape at the earlier revision. Alerts emitted no
warning and upstream emitted five. Each now exits with status 78 and one
diagnostic after the change, leaving the database bytes intact. The test
uses an empty program search path and no real accounts. A request that
was already running can still finish before the next check.

#### Verification

Slop `4b3aa826827cf93eb09b6ce02e2da79b6b79cf75` was on public
`origin/master`. Its current and former command names produced identical
project binaries. The shared checkout and remote were unchanged.

* `kern/store/refresh --check` and `--check-history` passed, including
  all 87 reference images, 29 historical schema and catalog revisions,
  competing writers, interrupted imports and the two running watchers.
* `kern/store/check --opt` passed all 25 Rust queries, 1,272 wrong
  column types across 92 schemas, log replay and interrupted compaction.
* `kern/provider/check --rust` reproduced 79 stream traces, 57 launches,
  16 Grok review cases and 16 receipt comparisons. OpenCode added 27
  stream traces, 14 launches and 13 saved outcomes. All children were
  synthetic.
* Cargo formatting, Clippy with warnings denied, 253 Rust tests including
  23 migration tests, ShellCheck and the repository inventory passed.
  The provider capture ran separately. Live web source checks were
  skipped.

#### Paired timings

[Run 1](import-rows-1.kn) and [run 2](import-rows-2.kn) use the same
[driver](../kern/store/measure_import.py) as the previous checkpoint.
Each compares development builds against `b5b039c` on the shared host
with warm caches, four warmup pairs and 32 measured pairs per operation.
Order alternates. Timings include process launch and exclude the checks
on output and database bytes. Values are milliseconds with nearest-rank
p95.

| Operation | Run | Earlier median | Current median | Earlier p95 | Current p95 |
| --- | --- | --- | --- | --- | --- |
| Recover 15 of 60 threads | 1 | 13.559 | 12.946 | 15.768 | 16.103 |
| Recover 15 of 60 threads | 2 | 14.160 | 13.196 | 18.145 | 16.020 |
| Read idle status | 1 | 8.976 | 7.487 | 9.549 | 9.327 |
| Read idle status | 2 | 9.327 | 9.189 | 12.071 | 10.591 |
| Add one project | 1 | 9.972 | 11.349 | 26.640 | 27.264 |
| Add one project | 2 | 10.878 | 10.300 | 28.085 | 26.792 |
| Import the SQLite store | 1 | 71.370 | 77.644 | 88.693 | 91.037 |
| Import the SQLite store | 2 | 72.898 | 81.313 | 80.708 | 108.380 |

The import checks cost 6.110 and 10.130 ms at the median of paired
differences. One import took 161.476 ms. Median recovery and idle
reads improved in both runs. Recovery p95 rose slightly in the first
run. Project creation was slower in the first run and faster in the
second. These measurements establish no advantage over other products.

A2, G13-recovery and F3 remain partial. Directly constructed KTB1
tables and KTL1 records can still satisfy the format check while
violating application rules. Next, check those values before native
use and measure the extra work. Remote filesystems, physical power
loss, live workspace migration and ARM64 file writes remain open.
The audit still lists four verified rows, 37 partial and one stale.

### Native Slop compaction and stored values, December 15

At `c6402b5`, compaction accepted all 144 placements of invalid
values in a disposable workspace. At `5ce57eca6ac4ac764fd2700e3bcf107381f3ed26`
the [Slop store](../kern/store/store.kn) checks the original rows of
changed tables and every committed Put before replay and publication.
A bad value stops compaction with status 2. The tables and log remain
available for inspection and recovery.

The [recovery tests](../kern/store/recovery.py) classify rows using the
table declarations in [schema.sql](../src/schema.sql) with triggers and
foreign keys excluded. They cover 11 tables in addition to existing
pane tests. All 38 valid boundary cases survived compaction and a
second rewrite. All 48 incorrect rows failed in three placements each.
These were a bad final Put, a Put hidden by a good replacement and
a bad original row with a good replacement. Every rejection retained
the original table and log bytes and inodes. A separate case used
repeated dictionary entries and a bad final literal with identical
byte length. Text limits count scalars, including combining marks.

A deliberately incorrect build compacted a row with 100,000,001
first-request tokens. The SQLite comparison detected it. Both
`kern/store/check` and `kern/store/check --opt` passed along with
`kern/branch/check` and `kern/projects/check`. The branch checks
included 69 persistent calls, 18 separate schema compactions and 76
interrupted replacements. Project tests covered 321 torn prefixes,
competing initializers and restart. The private inventory and
ShellCheck passed.

The published Slop revision was
`c849f938f175eb92b5a302765e7ed7623c3f8cee`. The same store built
through `./slop` and its `./kern` alias had SHA-256
`f98c2338aa3e8d22f0b4a99a3d08b08bd2dfc4a25ea47ac0b5a17d8bb5824569`
with optimization enabled. Public source and website work stayed
separate.

#### Cost of compaction

The [driver](../kern/store/measure_values.py) times one optimized
native process including its file and directory syncs. It restores
identical inputs and compares the changed images and clean log after
each run. [Run 1](compact-values-1.kn) and [run 2](compact-values-2.kn)
each used four warmup pairs and 32 alternating measured pairs against
`c6402b5` per workload on local disk. Times are milliseconds. The
last column gives the median of current minus earlier time for each pair.
The p95 columns use nearest rank.

| Workload | Run | Earlier median | Current median | Earlier p95 | Current p95 | Paired change |
| --- | --- | --- | --- | --- | --- | --- |
| Frozen revision log | 1 | 20.942 | 20.053 | 23.154 | 26.045 | -0.423 |
| Frozen revision log | 2 | 20.937 | 20.569 | 24.966 | 22.098 | -0.440 |
| 32,768 messages | 1 | 17.128 | 16.889 | 22.980 | 23.490 | -0.268 |
| 32,768 messages | 2 | 15.428 | 15.537 | 20.886 | 21.493 | -0.240 |
| 20,000 usage rows | 1 | 12.311 | 12.878 | 17.712 | 18.687 | 0.934 |
| 20,000 usage rows | 2 | 11.844 | 13.177 | 17.638 | 20.404 | 1.147 |
| 4,096 repeated effort labels | 1 | 8.020 | 7.823 | 11.220 | 10.320 | -0.162 |
| 4,096 repeated effort labels | 2 | 6.756 | 6.857 | 9.215 | 9.304 | -0.017 |

Checking all six nullable usage counters cost time in both runs.
Message p95 also rose twice. The other small differences varied with
the workload and shared machine. These measurements cover compaction
only. They do not establish a product-wide performance advantage.

The low-level log writer and generic replay tests permit type-correct
rows outside the application's domain. Unchanged tables and ordinary
reads retain their previous checks. Cross-table references, uniqueness,
full validation before other application writes, physical power loss
and ARM64 publication remain open. Next, exercise damaged native rows
in application workflows before writing and verify that every failure
preserves the original files. A2, G13-recovery and F3 remain partial.
The goal audit lists four verified rows, 37 partial and one stale.

### Checking stored rows before use, December 15

At `a3f18db`, a message with an unknown role, a thread with an
invalid status, a zero message version and an invalid stop flag each
allowed an application write. A negative first-request token count
still produced a 4,313-byte desktop snapshot. Repeating the five cases
on `1f73bbd` returned no output on stdout and left the tables and log
unchanged. The fixtures used disposable workspaces.

The [Slop store](../kern/store/store.kn) checks required fields and
value constraints when it loads any of twelve affected tables. It reads
the original rows and each committed change under the lock before
replay can hide them. A later replacement or deletion cannot make a
bad Put valid. The terminal waits for its first complete snapshot
before acknowledging startup. This keeps a failed open out of raw mode
and avoids allocating private recovery or starting a provider.

[Store recovery checks](../kern/store/recovery.py) compared 38 valid
values and 48 violations in three placements against SQLite. Eleven
application cases each refused four versions of a damaged workspace.
The low-level reader still recovered rows. Restoring the valid data
made the original operations work. In three lock races, the waiting
command rejected an invalid update committed by another writer. Four
deliberately incorrect builds exposed a missing null check, an extra
token above the limit, a skipped first row and a skipped final change.

Branch checks rejected bad ancestry, action, transfer count and effort
before copying. Both usage queries rejected six negative counters even
outside the requested range, including after replacement. The terminal
refused four hidden errors in viewer, editor and delivery modes, then
opened the restored workspace.

The first desktop run caught an invalid fixture. An unedited message
has no version row. The first edit creates version one. The
[Reply test](../kern/desktop/reply_test.py) now checks that distinction,
including a stored zero after a click. The Rust fixture regenerated
byte for byte and all 11 Reply traces passed.

The private build used published Slop
`5f07f5c6b346025d3f628af1f6fe07b5e6d5119a` on Linux x86-64.
Slop was previously named Kern. Compiler discovery and both core
replays passed. The two command names produced identical optimized
store binaries, and the cross compiler aliases also matched. Guarded
checks passed for `kern/store/check --opt`, `kern/branch/check`,
`kern/projects/check`, `kern/statistics/check --rust`,
`kern/sync/check --cross`, `kern/desktop/check` and
`kern/terminal/check --rust`. The 17 offscreen scenes matched all
7,079 boxes and 985 text widths. Read-only sync matched 30 exports and
380 incompatible inputs on native x86-64 and emulated ARM64.

Using the `kern` alias, `kern/watch/check` matched 28 Rust outcomes and
`kern/send/check --rust` matched 53 desktop and terminal snapshots. The
first limits replay selected Cargo's build-only SQLite library. The
[limits probe](../kern/limits/reference.py) now checks declared features
and requires the scalar functions used by the Rust desktop fixture.
Four input orders selected the runtime library. Removing it caused an
explicit refusal. `kern/limits/check --rust` passed through both compiler
names, including the reset credit reports and 111 synthetic quota results.

On those two targets, `rune.rtl_nav.test_hard` compared Slop with the
live Rust editor at `30b9bd61eef04f10d510a97c65446ed38aa895b8` using
`--rust18` and both probes from [the replay](../kern/rune-needs/replay.py).
All 441 layouts, 8,106 carets, 68,577 hits, 49,431 selections and
315,534 keyboard transitions matched. Profile 17 used frozen results.

[Run one](checked-reads-1.kn) and [run two](checked-reads-2.kn) contain
the optimized executable hashes, input log hash and raw nanoseconds.
From the repository root with `kern/env.sh` sourced, run
`bin/guard python3 -B kern/store/measure_format.py /var/tmp EARLIER CURRENT --messages`
with both store paths. Use the same Slop build for each revision.
Each case alternated process order, discarded four warmup pairs and
retained 32 pairs. Times include process startup. Fixture creation,
output and file comparisons, and reopening the four-pane save were
outside the timer. Values are milliseconds. The p95 is the 31st sorted
sample. Paired change is the median of current minus earlier for each
pair.

| Workload | Run | Earlier median | Current median | Earlier p95 | Current p95 | Paired change |
| --- | --- | --- | --- | --- | --- | --- |
| Layout | 1 | 0.884 | 0.880 | 1.055 | 1.009 | -0.001 |
| Layout | 2 | 0.815 | 0.797 | 0.925 | 0.989 | -0.022 |
| Layout with 16,000 changes | 1 | 16.098 | 16.619 | 20.506 | 20.389 | 1.127 |
| Layout with 16,000 changes | 2 | 16.466 | 16.020 | 20.789 | 20.045 | -0.166 |
| Workspace | 1 | 1.406 | 1.433 | 1.547 | 1.586 | 0.011 |
| Workspace | 2 | 1.386 | 1.389 | 1.519 | 1.607 | 0.000 |
| Save four panes | 1 | 18.117 | 5.861 | 23.635 | 20.618 | -6.317 |
| Save four panes | 2 | 3.441 | 3.370 | 4.349 | 4.106 | -0.042 |
| Find in table | 1 | 6.382 | 6.365 | 7.263 | 7.308 | 0.235 |
| Find in table | 2 | 6.705 | 6.336 | 8.425 | 8.828 | 0.093 |
| Find with replay | 1 | 12.458 | 13.108 | 18.111 | 19.474 | 0.682 |
| Find with replay | 2 | 11.877 | 12.696 | 17.955 | 20.618 | 0.696 |

Both searches found the final message among 32,768. The replay case
loaded 16,384 messages from 128 log frames. Its paired median cost rose
by 0.682 and 0.696 ms. Both searches and the workspace read had higher
p95 in both runs. Save times varied widely between runs on this shared
machine. These results do not establish a speed advantage.

Validation covers the tables an operation actually opens. The raw
`append` tool can still write out-of-domain values. Keep original files
for recovery. Physical power loss, native ARM64 writes, live providers
and interactive GTK use remain untested here. Next, test cross-table
references and logical uniqueness before writes and reduce the cost
of checking long message logs. A2, G13-recovery and F3 remain partial.
The goal audit still reports four verified, 37 partial and one stale.

### Checking links before assigning IDs, December 15

On private `66f82ef`, a damaged workspace could contain a message for
a thread that did not exist. Creating a new thread then assigned that
ID to an unrelated conversation. Eight probes on disposable copies
showed successful writes despite missing owners, stale revisions or
stale measurements. All eight changed the log.

Private `ba53e41` adds the native [workspace audit](../kern/store/README.md#checking-workspace-relationships).
`store DIR check-links` checks all 87 imported tables under one shared
lock. While holding the exclusive lock, writers check incoming links
to the project, thread and message IDs in scope, plus logical keys in
the affected tables. A committed repair can resolve a dangling link.
A truncated repair cannot.
Ordinary reads retain their existing scope for diagnosis and recovery.

The [generated plan](../kern/store/relations.py) matches 85 foreign keys and 53
secondary keys from `src/schema.sql`. The [comparison](../kern/store/relations_test.py)
changed each of the 87 referencing fields, including both parts of
compound references. It reproduced all 53 SQLite uniqueness failures.
Eleven write scenarios rejected damage from a base image and a log
without changing data, then succeeded after repair. A reader and an
allocator waiting on a competing writer both saw its committed damage.
Six deliberately incorrect builds failed for missed owners, duplicate
keys, ASCII case, the partial incident index, prompt catalog checks and
repeated search strings.

The new check exposed fixtures that replaced conversations while keeping
old links. The affected tests now install consistent histories. The
Rewind oracle also selects the SQLite library with scalar functions.
Four input orders chose that library. Missing, build-only and ambiguous
inputs failed. The fresh Rust Rewind tables matched, including stopped
and failed turns, attachments and quotations.

#### Integration checks

Slop `8de9f6c31fbe49a3f384078b0888f4ee769144e6` includes the x86
offset optimization at `6281c31`. Its `slop` and compatibility `kern`
entry points produced byte-identical optimized stores. Rune's hard
line breaks matched the live Rust editor at
`30b9bd61eef04f10d510a97c65446ed38aa895b8` on x86-64 and emulated
ARM64. Per CPU, 441 layouts, 8,106 carets, 68,577 hits, 49,431
selections and 315,534 movements matched. Profile 17 used the frozen
reference. The read-only relationship probes matched the locked store's
output and exit status on both CPUs. The probes use quiescent copies
and replace seek with bounded reads.

From the repository root with the Slop checkout and offline Rust
dependencies available, the following checks passed. Build jobs and
Rust test threads were limited to two, with temporary data in
`/var/tmp`.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export P3_VERIFY_GUARDED=1
bin/guard kern/store/check --opt
bin/guard kern/branch/check
bin/guard kern/projects/check
bin/guard kern/watch/check
bin/guard kern/send/check --rust
bin/guard kern/accounts/check --check-rust
bin/guard kern/statistics/check --rust
bin/guard python3 -B kern/compiler_test.py
bin/guard kern/sync/check --cross
bin/guard kern/desktop/check
bin/guard kern/terminal/check --rust
bin/guard python3 -B tests/boundaries.py
```

All 17 offscreen desktop scenes, 7,079 boxes, 985 text widths and
5,010 picks matched. The terminal used disposable PTYs. Separate
checks covered 69 branch transactions, 28 watcher outcomes and 53
desktop and terminal send snapshots. No GUI, real accounts or live
providers were used.

#### Search and write timings

[Run one](workspace-links-1.kn) and [run two](workspace-links-2.kn)
record the optimized executable hashes, log hash and all timings.
Rebuild both revisions with the same compiler using
[these commands](../kern/store/README.md#measuring-the-store) and
`--links`. Each run alternated order, discarded four warmup pairs
and kept 32 pairs per workload. Times in milliseconds include process
startup. The hashes are text, so use Slop Forms to read these tables.
All 22 tables survived a KTB1 round trip. The p95 is the 31st sorted time.
Paired change is the median of current minus earlier within each pair. Preparing independent copies,
checking exact outputs and file bytes, and reopening saves were outside
the timer.

| Workload | Run | Earlier median | Current median | Earlier p95 | Current p95 | Paired change |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Read layout | 1 | 0.764 | 0.760 | 0.951 | 0.888 | -0.008 |
| Read layout | 2 | 0.693 | 0.691 | 0.923 | 0.840 | -0.016 |
| Read layout with unrelated log | 1 | 15.143 | 14.993 | 19.760 | 20.424 | 0.532 |
| Read layout with unrelated log | 2 | 17.728 | 16.945 | 20.801 | 18.772 | -0.273 |
| Open workspace | 1 | 1.220 | 1.263 | 1.509 | 1.499 | -0.031 |
| Open workspace | 2 | 1.231 | 1.277 | 1.550 | 1.447 | 0.036 |
| Save four panes | 1 | 3.378 | 3.496 | 4.224 | 4.642 | -0.066 |
| Save four panes | 2 | 3.397 | 3.409 | 4.490 | 6.708 | 0.081 |
| Find last message in table | 1 | 5.622 | 5.244 | 7.701 | 7.182 | -0.425 |
| Find last message in table | 2 | 5.843 | 6.025 | 7.619 | 6.363 | -0.074 |
| Find last message with replay | 1 | 12.368 | 10.726 | 18.894 | 17.422 | -1.034 |
| Find last message with replay | 2 | 11.949 | 10.534 | 19.290 | 17.108 | -1.147 |
| Find short text with replay | 1 | 12.462 | 11.746 | 19.876 | 19.235 | -0.898 |
| Find short text with replay | 2 | 11.940 | 12.877 | 18.647 | 16.422 | -0.609 |
| Create thread | 1 | 3.356 | 4.372 | 4.513 | 5.862 | 0.871 |
| Create thread | 2 | 3.026 | 4.198 | 3.862 | 5.414 | 1.116 |
| Edit prompt | 1 | 3.951 | 4.929 | 5.100 | 6.803 | 0.999 |
| Edit prompt | 2 | 4.170 | 5.336 | 6.074 | 6.694 | 1.140 |

Search now folds ASCII only in eligible strings. Repeated dictionary
entries have a bounded fallback. Both long searches found the last of
32,768 messages. With half the messages in 128 log frames, the paired
median fell by 1.034 and 1.147 ms. The short query and table-only
search had higher unpaired medians in the second run. Workspace medians
and four-pane save p95 rose in both runs. Creating a thread or editing a
prompt took an extra 0.871 to 1.140 ms at the paired median and had
higher p95 in both runs. These comparisons measure the private revisions on
one shared machine. They do not establish a lead over other products.

The explicit audit excludes five native-only tables. It does not check
every SQL constraint or trigger. Native ARM64 writes and physical power
loss remain untested. Next, measure long histories during writes, avoid
decoding checked tables twice and cover native-only relationships.
A2, G13-recovery and F3 remain partial. The audit still reports four
verified checks, 37 partial and one stale.

### Saving replies beside long conversations, December 15

A small reply failed to save when a different thread held 84 messages
of 1 MiB each. The imported message table took 88,080,861 bytes.
Private `19f38e4` accepted the question, then returned exit 2 and
`ktb: tables exceed memory` on the reply. Its log stayed unchanged.
Private `5f0c6c5` finished that same turn, rejected a second callback and
showed the reply once after reopening. The original message table's
SHA-256 stayed identical.

The [store](../kern/store/README.md#sharing-the-checked-history-within-one-write)
now keeps the checked thread and message rows for the duration of a
locked write. An edit previously decoded both tables twice. The
[regression](../kern/store/reuse_test.py) counted one decode per table
for each of ten commands. A table without changes in the verified
log still gets its field and key checks. It can skip replay for that
snapshot. No on-disk format changed.

The desktop preview initially ran out of space too. The renderer now
replays the proposed transaction over the checked rows. On the same
large workspace, cancellation left the log byte for byte intact.
Confirmation published the previewed text. Reopening showed the edit.
These operations stay within the existing allocation. A larger table,
log or set of replay cells can still exhaust it.

#### Paired write times

[Run 1](history-writes-1.kn) and [run 2](history-writes-2.kn) contain
the input and executable hashes and every recorded pair in nanoseconds.
The earlier and current optimized Linux x86-64 stores were 341,171 and
342,939 bytes. Both used Slop `f97400bf6c7600ab8e474a78ae714be271d18c94`.
The `slop` and compatibility `kern` commands produced identical binaries.

Each run used four warmup pairs and 32 recorded pairs per row, alternating
the order of the binaries. Times include process startup and durable
publication. Setup, byte comparisons and reopening were outside the
timer. Each pair produced identical output and saved files, preserved
the log prefix and passed the current relationship check on reopening.

The original workspace had 1,188 messages. The long table had 32,768.
Replay used 16,384 base rows plus 128 frames of 128 messages each.
Edit changed message 1, Child copied a handoff from thread 1, and Root
created an unrelated thread. All values below are milliseconds. The
p95 is observation 31 in sorted order. Paired change is the median of
current minus earlier for each pair. Negative values mean less time.

| Operation and history | Run | Earlier median | Current median | Earlier p95 | Current p95 | Paired change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Edit, original | 1 | 4.498 | 4.105 | 5.665 | 5.269 | -0.583 |
| Edit, original | 2 | 4.491 | 4.238 | 5.538 | 4.838 | -0.422 |
| Child, original | 1 | 4.634 | 3.995 | 5.610 | 4.864 | -0.664 |
| Child, original | 2 | 4.603 | 4.628 | 6.777 | 6.022 | -0.056 |
| Root, original | 1 | 4.246 | 4.083 | 21.181 | 5.564 | -0.065 |
| Root, original | 2 | 4.747 | 4.645 | 5.523 | 5.684 | 0.080 |
| Edit, long table | 1 | 10.736 | 8.810 | 14.923 | 11.581 | -2.450 |
| Edit, long table | 2 | 12.036 | 7.853 | 15.847 | 11.894 | -3.601 |
| Child, long table | 1 | 10.716 | 8.019 | 15.055 | 10.887 | -2.599 |
| Child, long table | 2 | 11.341 | 8.231 | 15.169 | 11.276 | -2.964 |
| Root, long table | 1 | 8.113 | 8.928 | 12.577 | 18.411 | 0.263 |
| Root, long table | 2 | 9.992 | 10.046 | 12.723 | 12.163 | 0.259 |
| Edit, replay | 1 | 19.674 | 18.236 | 28.459 | 21.685 | -5.313 |
| Edit, replay | 2 | 19.855 | 15.881 | 32.287 | 20.645 | -5.167 |
| Child, replay | 1 | 18.093 | 13.387 | 21.780 | 18.292 | -4.702 |
| Child, replay | 2 | 18.975 | 14.168 | 28.675 | 19.014 | -5.737 |
| Root, replay | 1 | 14.150 | 13.222 | 23.286 | 17.339 | -1.048 |
| Root, replay | 2 | 14.743 | 12.953 | 20.766 | 18.582 | -1.555 |

With replay, paired edits saved 5.313 and 5.167 ms. Child creation saved
4.702 and 5.737 ms. Root creation on the long table cost an additional
0.263 and 0.259 ms. Its p95 rose in the first run. Root on the original
workspace also lost ground in the second run. The unpaired Child median
on the original workspace rose slightly in that run. This comparison
only covers two private builds on a shared machine.

#### Integration and limits

The offscreen desktop matched 17 scenes, 7,079 boxes, 985 text widths
and 5,010 pointer picks. Fresh Rust search and Rewind comparisons
passed. The full terminal suite passed before the last preview change.
After that change, a clean build repeated the Rewind, revision,
provider and fork tests with disposable terminals. Rune's hard-break test
matched the live Rust editor at `30b9bd61eef04f10d510a97c65446ed38aa895b8`
on x86-64 and emulated ARM64. Each target matched 441 layouts, 8,106
carets, 68,577 hits, 49,431 selections and 315,534 key transitions.
Profile 17 used the frozen reference.

Reproduce with the pinned Slop checkout and cached Rust dependencies.
For the paired measurements, build each revision's `kern/store/store.kn`
with `--opt --files --io --include "$SLOP_TREE"`. Set `EARLIER_STORE`
and `CURRENT_STORE` to the absolute paths of those binaries.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export P3_VERIFY_GUARDED=1
bin/guard kern/store/check --opt
bin/guard kern/branch/check
bin/guard kern/projects/check
bin/guard kern/watch/check
bin/guard kern/send/check --rust
bin/guard kern/accounts/check --check-rust
bin/guard kern/statistics/check --rust
bin/guard python3 -B kern/compiler_test.py
bin/guard kern/sync/check --cross
bin/guard kern/desktop/check
bin/guard kern/terminal/check --rust
bin/guard python3 -B kern/store/measure_format.py "$TMPDIR" "$EARLIER_STORE" "$CURRENT_STORE" --writes
```

The cross-platform sync probes read snapshots. Native ARM64 writes,
physical power loss, live providers and interactive window behavior
remain unverified here. The relationship audit still excludes five
native-only tables. A2, G13-recovery and F3 remain partial. The checklist
still has four verified entries, 37 partial and one stale. Next, isolate
the root creation cost and verify relationships in the native-only
tables.

### Checking native send and profile links, December 15

Private `fe6e530` reported `ok` for five damaged workspaces. A provider
choice, retry receipt or accepted ticket could refer to thread 65
before it existed. In all three cases creating a new thread assigned
that ID. Two further cases involved an orphan argument and a profile
without its argument table. The profile loader already refused those
writes, while the general audit missed both problems.

Private `82d867b` now [checks the five optional native tables](../kern/store/README.md#checking-workspace-relationships)
alongside the 87 imported tables. Thread and message allocation checks
the incoming links in the same transaction. A receipt may describe an
older prefix. A sealed absence needs no destination. An accepted ticket
must resolve to a user prompt and a turn in the same thread. Editing
the message leaves its original delivery evidence valid. The audit
does not replace the delivery protocol's digest and count checks.

The [relationship cases](../kern/store/relations_test.py) exercised 21
incomplete and complete repairs, all five missing base images, an
empty profile installation, a sealed absence and two different
references to a later turn. The native x86-64 and emulated ARM64
readers matched the locked store on quiescent copies. Four allocation
cases from both base tables and logs refused stale owners without
changing the workspace. Each succeeded after repair.

Eight deliberately incorrect builds failed the checks. They skipped
version, ownership, absence, turn, duplicate, profile or allocation
checks, or treated a successful nonzero row position as an error.
That last case reproduced a real terminal retry failure during
development. The picker also keeps its existing error when a committed
choice loses its base image.

#### Integration and recovery

Slop `f97400bf6c7600ab8e474a78ae714be271d18c94` produced the same
optimized store through `slop` and `kern`. The newer public revision
`4ededf67844a272e1a32436bc53f9c89b9b0b358` produced that same store through
both entry points. Its compiler discovery, core replays, relationship
tests, large import and staged edit passed. Rune hard breaks matched
the live profile 18 editor at `30b9bd61` on Linux x86-64 and emulated
ARM64, including 315,534 key transitions per target.

The guarded store, branch, project, watcher, send, account, statistics,
compiler, cross-target sync and offscreen desktop checks above passed
on `f97400b`. The desktop matched 17 scenes and 5,010 pointer picks.
With an 84 MiB history in a separate thread, the store still saved
the reply and previewed the edit.

The terminal run reached queued files before a restart retained an
accepted attachment. The precise cause was not captured. Cleanup has
a 250 ms budget. The final build passed the provider, retry, queued files,
preview, activity, review and OpenCode suites. Three
[forced timeouts](../kern/terminal/queued_files_test.py) held the store
lock until the evidence reader timed out. Each retained the exact
private file, verified the claim after unlocking and removed only
the accepted copy on restart. The tests used disposable terminals
and offline providers.
No native ARM64 writes, interactive desktop session or physical power
loss were tested.

#### Paired write times with native checks

[All 2,432 pairs](native-links.kn) include the executable and input
hashes, invocation order and elapsed nanoseconds. Build 0 is
`19f38e4`, build 1 is `fe6e530`, build 2 is the development build before
restoring the missing-table diagnostic, and build 3 is `82d867b`.
The first side is 0 for the earlier binary and 1 for the candidate.
The four extra long-table root runs comparing builds 0 and 1 had
paired medians of -0.081, 0.224, -0.656 and -0.430 ms. The original
slowdown did not repeat consistently.

For builds 1 and 2 one alternating run measured a 9.855 ms penalty
for short edits. Two shuffled runs measured 0.079 and -0.475 ms.
The order alone cannot explain the variation. Run the measurement
above twice with `--writes` and twice with `--writes --shuffle`.
The latter uses seed 1 to give each binary four starts within every
eight recorded pairs. The binaries in each pair produced identical outputs and
saved bytes. All results passed the relationship check on reopening.

The following table compares builds 1 and 3. Each value is the median
paired change in milliseconds over 32 samples after four warmups.

| Operation and history | Alternating 1 | Alternating 2 | Shuffled 1 | Shuffled 2 |
| --- | ---: | ---: | ---: | ---: |
| Edit, original | -2.460 | -5.901 | -3.335 | -1.411 |
| Child, original | -2.954 | -5.628 | -2.800 | 0.121 |
| Root, original | 7.715 | 0.673 | 0.066 | 0.478 |
| Edit, long table | 2.409 | -0.158 | -0.569 | -0.234 |
| Child, long table | -0.005 | -0.680 | 1.308 | 1.004 |
| Root, long table | 0.779 | 0.458 | 0.773 | -1.135 |
| Edit, replay | 0.460 | -0.283 | -1.028 | 0.130 |
| Child, replay | -1.827 | -1.820 | -0.333 | -1.230 |
| Root, replay | -2.261 | -0.406 | -2.017 | 0.362 |

Short edits and child creation with replay had lower paired medians
in all four runs. Creating an unrelated root on the original workspace
was slower in all four. For the long table, child creation had higher
p95 in every run. Nine candidate writes and five baseline writes took
over 250 ms. The largest times were 1,365 and 1,419 ms respectively.
All samples remain in the record. These shared-machine results do not
establish a speed lead.

The audit covers relationships, with some SQL checks and triggers
still outside its scope. Next, separate time waiting for durable writes
from CPU time on a quiet machine and measure workloads with populated
ticket ledgers. A2, G13-recovery and F3 remain partial. The checklist
still reports four verified entries, 37 partial and one stale.

### Checking populated delivery histories, December 15

Private `1c08836` reduces the cost of checking a long delivery history
before saving a message. The [store](../kern/store/store.kn) checks
strictly increasing integer keys in one pass and compares short text
keys in the decoder's existing buffers. Every hit requires equal bytes.
Wide keys and crowded buckets restart the full sort. For a reference
to a message, the store tries the last matching row and the next two
rows before binary search. Locking, stored bytes and sync calls
are unchanged.

#### Paired measurements

The [normal run](ledger-times.kn) and [instrumented run](ledger-probe.kn)
compare `312d801` with `1c08836` on Linux x86-64. Both use Slop
`3ab54e88b88b408f2767c5f8eb431f2c277d44b2`. The optimized store grew
from 348,219 to 350,899 bytes. The [reproduction steps](../kern/store/README.md#delivery-history-costs)
use new processes, four warmups and 32 pairs per row. Each binary
runs first four times in every block of eight. Both produced identical
outputs and log bytes. Every edited history reopened successfully.
Restoration and verification are outside the timer.

Each cell shows earlier and current times in milliseconds. The p95
is observation 31 of 32 in sorted order. CPU adds child user and
system time. The first two sizes keep all tickets in tables. The
8,192-ticket case replays half of them from 32 committed frames.

| Operation | Tickets | Median elapsed | p95 elapsed | Median CPU |
| --- | ---: | ---: | ---: | ---: |
| Check | 32 | 1.902 / 1.785 | 2.148 / 2.076 | 1.744 / 1.597 |
| Edit | 32 | 2.293 / 2.418 | 3.062 / 3.204 | 1.590 / 1.636 |
| Check | 16,384 | 56.238 / 26.390 | 77.978 / 36.598 | 55.855 / 26.049 |
| Edit | 16,384 | 41.513 / 21.399 | 57.365 / 24.735 | 40.145 / 20.207 |
| Check | 8,192 | 38.209 / 23.173 | 42.527 / 27.153 | 37.836 / 22.766 |
| Edit | 8,192 | 32.505 / 22.881 | 46.556 / 31.461 | 30.906 / 21.518 |

The new build finished first in 32 of 32 large edits and 30 of 32
replay edits. It lost 18 of 32 short edits. Their median and p95
rose by 0.125 and 0.142 ms. The short edit result changed direction
with probes enabled, so a short history gain remains unproven.

Temporary probes timed log publication and the sync calls inside it.
The first append has two calls. Appending to the populated log has
one. Each duration includes any pauses while the process was off CPU.

| Tickets | Median publication | Median sync | p95 sync |
| ---: | ---: | ---: | ---: |
| 32 | 0.613 / 0.603 | 0.602 / 0.594 | 1.183 / 1.127 |
| 16,384 | 0.886 / 0.813 | 0.872 / 0.795 | 1.548 / 1.316 |
| 8,192 | 1.234 / 1.158 | 1.215 / 1.142 | 1.898 / 1.863 |

On the larger histories the CPU reduction was much larger than the
change in sync time. These shared-machine workloads use synthetic
rows and placeholder proof strings. They measure the store alone.
They cannot establish end-to-end latency or a lead over another app.

#### Recovery and integration

The [relationship tests](../kern/store/relations_test.py) compare
69 additional histories with SQLite. They exercise 15 and 16 rows,
64 and 65 bytes, 16 and 17 colliding keys, missing references, nulls
and reordered integer keys. The same tests caught
six temporary incorrect builds. They accepted a bucket without
checking bytes, missed duplicate text or integer keys, retained a
partial index after a wide key or long chain, or accepted a nearby
but unequal ID.

The [offline watcher test](../kern/send/handoff.py) sends the same
text 20 times. A disposable child records the actual request including
up to 32 prior messages. The controller exits before
each acceptance and reopens for settlement. Each turn completed and
all proofs still resolved after compaction. The store refused a second
launch for each ticket. It rejected a
duplicate ticket and a turn from another prompt in the same thread
on both audit and edit, leaving the damaged log intact.

The guarded optimized store, branch, project, watcher, send, account,
statistics, cross-target sync, terminal and offscreen desktop checks
passed on Slop `3ab54e8`. The read-only x86-64 and emulated ARM64
snapshots agreed. The branch checks include an 84 MiB history.
The desktop matched all 17 scenes and 5,010 pointer picks. The
terminal used disposable PTYs. Repository boundaries and ShellCheck
passed for the checked scripts.

On published Slop `4cceb52b966c9c0e7d43db27cd9ef6dc4596e088`, compiler
discovery, two core replays and the relationship tests passed again.
Both `./slop` and the `./kern` compatibility name generated the exact
optimized executable measured above. On both Slop revisions, the
hard-break replay matched frozen Rune profile 17 and live profile 18
at `30b9bd61eef04f10d510a97c65446ed38aa895b8` on both Linux targets.
Each profile covers 441 layouts, 8,106 caret placements, 68,577
pointer hits, 49,431 selections and 315,534 keyboard transitions.

No live provider, native ARM64 writer, physical power loss or Apple
device was exercised. Next, repeat short edits on a quiet machine and
time the full path through the watcher at increasing history sizes.
A2, G13-recovery and F3 remain partial. The checklist has four verified
entries, 37 partial and one stale. Overall completion remains unknown.

### Saving watched replies in long conversations, December 15

Private `1b86450` fixes a case where the watcher accepted a prompt
and the store then ran out of cells before it could save the answer.
Slop `b4651d2fed379215e6aa75e555058d7763a8d094` built both sides of
the comparison. The earlier private commit was `c1a7dd0`.

#### What failed

The [offline regression](../kern/send/history_test.py) uses the Rust
importer to build message, reply, issue and ticket tables. Earlier
tickets have synthetic proof fields. The final request uses the real
controller, ticket, watcher, receipt and store. The child checks the
current prompt and the last 32 messages before answering.

In a separate recovery check the previous build accepted a turn
but failed to finish it with 90,000, 110,000 and 160,000 prior
tickets. It could still resolve the 90,000-ticket case. At the other
two sizes even proof lookup exceeded the reader capacity. The new
build resolved all three existing acceptances and stopped each
interrupted turn on explicit request. A second launch was refused
and all three histories reopened. This prevents a duplicate. It
cannot restore an answer the earlier process never wrote.

The store now borrows the checked reply table while the same writer
holds the lock. A bound launch also retains the checked ticket table
after releasing scratch space. New rows with keys above the base
maximum can grow the three history tables in place in memory. The
reader validates order, keeps the last put per new key and moves
columns backwards. It never overwrites a stored table to make space.

The native limit remains 6,291,456 cells. A deletion or an update
to a base row uses the full merge. At 160,000 prior tickets, replaying
one original ticket made that merge exceed the limit. The store
refused acceptance and left the log byte-identical. Restoring the
test fixture allowed one launch, the exact reply, successful
settlement and rejection of a duplicate. A second turn interrupted
immediately after acceptance was explicitly recovered as stopped.

#### Time through the watcher

[Run 1](watched-delivery-1.kn) and [run 2](watched-delivery-2.kn)
each cover three histories and 32 measured pairs per history after
four warmups. The [reproduction steps](../kern/store/README.md#measuring-watched-delivery)
build both stores. The watcher, durable controller, provider adapter
and receipt binaries matched byte for byte. The store grew from
518,827 to 523,259 bytes.

The [driver](../kern/send/measure_watcher.py) times target lookup,
durable release, the wait for acceptance, completion, proof lookup
and settlement after restarting the controller. Total time includes
process startup, disk sync and the offline child. The grace period
uses a simulated clock. The parent checks the saved rows and reopens
each result outside the timer. Ticket and turn IDs are freshly
generated. The replay case reads half of 8,192 prior turns from 32
committed log frames. Other cases start with an empty log.

Times are in milliseconds, earlier / current. The p95 is rank 31
of 32. CPU sums user and system time in child processes. The final
column counts pairs with lower elapsed time on the current build.

| Prior tickets | Run | Median total | p95 total | Median CPU | Faster pairs |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 1 | 40.397 / 38.505 | 50.174 / 49.029 | 22.474 / 22.039 | 21 |
| 32 | 2 | 40.354 / 40.973 | 47.379 / 52.095 | 25.689 / 24.712 | 14 |
| 8,192 | 1 | 142.233 / 129.113 | 161.077 / 145.923 | 120.442 / 109.032 | 26 |
| 8,192 | 2 | 153.127 / 138.377 | 174.501 / 154.107 | 132.968 / 120.442 | 30 |
| 16,384 | 1 | 155.391 / 134.080 | 166.703 / 150.045 | 136.727 / 113.212 | 30 |
| 16,384 | 2 | 163.454 / 135.794 | 200.071 / 176.471 | 144.791 / 117.201 | 30 |

The larger cases improved in both runs. For 16,384 tickets,
median acceptance fell from 40.388 to 31.219 ms in run 1 and
from 44.760 to 33.061 ms in run 2. Median completion fell from
48.361 to 41.872 ms and from 52.542 to 40.994 ms. Target lookup
and release medians rose in both runs at that size. The second
short run lost 0.619 ms at the median and 4.716 ms at p95. Neither
short run improved p95 through the watcher alone. Concurrent machine
activity and synthetic provider startup affect these results. They
do not establish a speed lead against other apps.

#### Integration checks and limits

The [decode and replay tests](../kern/store/reuse_test.py) confirmed
one reply-table decode per start or finish. All 90 cases on growing,
overwritten and deleted rows matched the general native merge and
the Python reference. Unsorted base tables were rejected.
Five temporary incorrect builds were caught. They chose the first
put, copied overlapping columns forward, skipped the ordering check,
decoded replies twice or treated a base replacement as an append.

The guarded optimized store, branch, project, watcher, send, account,
statistics, cross-target sync and offscreen desktop suites passed.
The desktop matched 17 scenes and 5,010 pointer picks. In the full
terminal run, the last OpenCode suite timed out once waiting for the
first queued preview. Its last observed frame showed one second on
the send countdown. The whole OpenCode suite and two further queue
replays passed on the same sources with the original deadlines.
The cause of that timeout remains unknown.

On published Slop `2cd81eece40afd53a4621a8f8124a79d3b090943` the store,
watcher, adapter, receipt and durable controller binaries matched the
measured binaries byte for byte. Both compiler names also built
identical optimized standalone stores. Compiler discovery, core
replays, relationship checks, the 90 replay comparisons and the
160,000-ticket test passed again. Both Slop revisions passed the
Rune hard-break checks for frozen profile 17 and live profile 18
at `30b9bd61` on x86-64 and emulated ARM64. Each covered 441 layouts
and 315,534 keyboard transitions.

This evidence covers synthetic local turns. Large mixed updates,
attachments, concurrent history growth and receipt size can still
exhaust memory. No live provider, native ARM64 writer, physical
power loss or Apple device was exercised here. Next, measure the
mixed-update fallback and track the short-history p95 on an idle
machine. A2, G13-recovery and F3 remain partial. The audit still
reports four verified, 37 partial and one stale. Overall completion
remains unknown.

### Reopening an edited conversation at 160,000 tickets, December 15

Private `80c7cb3` fixes reopening after an early edit in a long
conversation. Slop `2cd81eece40afd53a4621a8f8124a79d3b090943` built
both versions. The earlier private revision was `a3cab1c`.

#### Failure and recovery

The [fixture](../kern/send/history_test.py) imports synthetic history
through the Rust SQLite importer. The earlier store committed an edit
to the oldest synthetic prompt. The next relationship audit, target
lookup and undo all failed with a reader capacity error. Replacing the
executable allowed the same workspace to reopen. The test then
undid and redid the edit, sent once, reconciled the ticket and
refused a second launch. All 88 original KTB1 files had identical
SHA-256 hashes and the original log remained a byte-exact prefix.
No compaction, import or history deletion was needed to resume.

The [Slop reader](../kern/store/store.kn) sorts the log and keeps the
last operation for each integer key. It finds the runs of original
rows that survive, moves them within the loaded columns and fills in
the replacements. It skips empty runs, including consecutive inserts.
Only a surviving non-null cell can preserve an old column type. The
sort and decode scratch space holds the plan. Stored tables and log
frames retain their existing format.

The watched test edits, undoes and redoes the prompt, replays an old
ticket, changes a reply record and discards a temporary message.
It checks the last 32 messages, exact reply, proof settlement and
duplicate refusal. An interrupted second turn recovers as stopped.
The larger test adds another thread's messages until the actual live
tables exceed the 6,291,456-cell budget. Acceptance then fails with
the original log intact.

#### Offline send latency

[First run](mixed-delivery-1.kn) and [second run](mixed-delivery-2.kn)
follow the [measurement procedure](../kern/store/README.md#measuring-watched-delivery)
using `--mixed`. Each build starts from a separate copy of the same
edited history. In the 8,192-ticket case, half of the previous turns
also come from the log. Only the store binary changed, from 523,259
to 526,563 bytes. The watcher, provider adapter, receipt reader and
durable controller matched byte for byte.

The timer includes target lookup, release with a simulated countdown,
an offline child, durable writes, restart, proof lookup and settlement.
The [driver](../kern/send/measure_watcher.py) checks the saved rows
and reopens the result outside the timer. Times are milliseconds,
earlier / current. Each row uses four warmup pairs followed by 32
measured pairs. The p95 is rank 31. CPU is combined child user and
system time. The last column counts lower elapsed times in a pair.

| Prior tickets | Run | Median total | p95 total | Median CPU | Faster pairs |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 1 | 40.865 / 40.755 | 54.034 / 53.761 | 26.409 / 25.849 | 16 |
| 32 | 2 | 41.124 / 38.675 | 49.865 / 54.716 | 26.950 / 25.109 | 19 |
| 8,192 | 1 | 168.538 / 159.209 | 193.784 / 186.160 | 149.163 / 139.235 | 21 |
| 8,192 | 2 | 177.461 / 163.762 | 260.882 / 226.798 | 137.276 / 131.712 | 22 |
| 16,384 | 1 | 181.079 / 162.221 | 206.873 / 214.314 | 159.397 / 142.101 | 22 |
| 16,384 | 2 | 316.426 / 295.990 | 937.546 / 617.387 | 165.917 / 142.872 | 27 |

At 16,384 tickets, median time to acceptance went from 46.095 to
40.234 ms and from 67.793 to 64.216 ms. Median time from acceptance
to completion went from 53.141 to 52.241 ms and from 63.807 to
58.103 ms. The first run lost on p95 for this history. The second
lost on p95 for 32 tickets. Short sends split evenly in the first
run. Terminal tests were running on the same machine. The second
large run had much higher elapsed times on both builds. Two runs do
not establish a stable latency bound or performance on a live service.

#### Verification and limits

The [differential tests](../kern/store/reuse_test.py) matched all
315 histories against general replay and the Python reference. These
include mixed directions within one column, all rows removed, repeated
edits, torn tails and 64 deterministic random cases per table. They
also checked invalid key order, null column tags, the last available
row, a one-row overflow and a delete that makes the result fit.

In separate scratch builds, all 315 histories matched on Linux x86-64
and emulated ARM64. The read-only sync probe called the production
table reader with application validation on quiescent test copies.
The optimized x86-64 reader also matched signed integer key extremes
and four frames of 65,536 unordered deletes. One extra change was
refused with the entire log intact. Seven deliberately broken builds
failed the regression checks. They changed the winning operation,
a source run, column order, null type retention, the capacity boundary,
delete handling or replacement of the last original key.

The guarded store, branch, project, watcher, send, account, statistics
and cross-target sync suites passed.
The terminal fixtures matched the Rust capture. The full terminal
suite passed on the final reader, including queued files, previews,
permission decisions and lost acknowledgements. The offscreen
desktop matched 17 scenes, 7,079 boxes, 985 text widths and 5,010
pointer picks.

The two command names `./slop` and `./kern` built byte-identical
optimized stores. The follow-up on published Slop
`c5dd8df1ac5d927383ac46205808704a2253c0e4` reproduced those binaries
and the measured store, watcher, adapter, receipt reader and durable
controller. The relationship, replay and 160,000-ticket checks passed
again. Both compiler revisions passed the Rune hard-break comparisons
on x86-64 and emulated ARM64. Frozen profile 17 and live profile 18
at `30b9bd61` each covered 441 layouts and 315,534 key transitions.

A separate build over the concurrent working changes passed the store
replay checks. Its unfinished sync and watcher builds failed with the
published compiler both before and after this patch. Those changes
refer to operations including `b3compress` that are absent from
`c5dd8df`. They are excluded from this checkpoint. Retest the combined
build when the matching compiler is published.

The original and resulting table must each fit alongside the other
live tables. The reader still needs space for the log and decoded bytes.
Empty tables, other key shapes and other tables can still require
a separate merged copy. These checks used synthetic local workspaces.
Live providers, physical power loss, native ARM64 writes and Apple
devices remain outside this evidence. Next, repeat the latency runs
on an idle machine and measure the remaining memory cost of large
attachment and receipt histories. A2, G13-recovery and F3 remain
partial. Four of 42 top-level checks are verified, 37 partial and
one stale. Feature completion remains unknown.

### Saving measured replies and inspecting tool history, December 15

Private `42ad711` fixes an accepted turn that could lose its reply when
the workspace had a long tool history. At `f4638e9`, an offline send
with 160,000 earlier turns and one tool call per turn passed the
relationship and destination checks. The watcher accepted it, then
the store ran out of reader space before recording the reply. The log
had only the acceptance transaction. With two calls per earlier turn
the relationship check itself ran out of space.

#### What changed

The [Slop store](../kern/store/store.kn) now releases each temporary
receipt table after checking it under the writer lock. It retains the
IDs and source strings needed to commit the reply. Activity and tool
details stay together for their relationship check, then leave memory
before the ticket check. Six more tables can now reuse their loaded
columns during replay, including binary attachments. The on-disk
format and the 6,291,456-cell limit are unchanged.

For short text keys paired with integer IDs, the store compares both
the full ID and the text bytes on a hash match. Long keys and crowded
buckets still use sorting. The [terminal](../kern/terminal/saved.kn)
reuses conversation links for issue counts while Saved tools is open.
It reloads the conversation on exit, so another window's changes can
appear there.

#### What the user can recover

The [large history test](../kern/send/history_test.py) imports
synthetic rows through the Rust SQLite importer. Each of 160,000
turns includes usage, first-request context, an issue count, a ticket,
two tool calls and a four-byte file. The test also replaces an old
attachment in the log. It sends twice through a synthetic child,
checks the exact prompt history and reply, restarts the controller
and settles both tickets. Both duplicate launches are refused.

The stored replies each show a first request of 23 tokens, one
interrupted tool and separate model rows for zero and missing cost.
The 90-day Usage query reports 160,002 replies, 2,240,006 processed
tokens and two unpriced rows. The CLI and terminal both retrieve the
tool details. Moving back to an earlier reply shows two completed
calls. Escape and Ctrl+C each restore the original conversation in
the unchanged workspace. Inspection leaves the log byte-identical and
the attachment table's SHA-256 unchanged. A reply already missing
from an old log cannot be reconstructed from its acceptance alone.

#### Paired delivery measurements

[Run one](receipt-delivery-1.kn) and [run two](receipt-delivery-2.kn)
use the [offline driver](../kern/send/measure_watcher.py) with
[`--receipts`](../kern/store/README.md#measuring-watched-delivery).
Slop `977f93513becbc94672f74cdb839af37432b8c8f` built both
stores. The executable grew from 526,563 to 528,731 bytes. The
watcher, provider adapter, receipt reader and controller were
byte-identical across builds.

Each cell shows earlier / current. Times are milliseconds. Every row
uses four warmup pairs followed by 32 measured pairs, with each build
going first four times per eight pairs. The timer covers destination
lookup, simulated countdown, release, offline execution, durable
writes, restart and settlement. Fixture preparation and verification
are outside the timer. The p95 is rank 31. CPU includes child user
and system time. The last column counts faster elapsed times out of 32.

| Prior turns | Run | Median total | p95 total | Median CPU | Median peak MiB | Faster pairs |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 1 | 40.519 / 40.951 | 54.233 / 51.740 | 24.600 / 25.632 | 19.926 / 19.926 | 12 |
| 32 | 2 | 43.093 / 39.528 | 51.531 / 55.043 | 23.993 / 23.243 | 19.754 / 19.754 | 21 |
| 8,192 | 1 | 143.330 / 121.930 | 166.689 / 134.072 | 121.076 / 97.826 | 20.586 / 20.586 | 31 |
| 8,192 | 2 | 143.562 / 120.130 | 172.394 / 160.757 | 123.346 / 100.231 | 20.426 / 20.426 | 27 |
| 65,536 | 1 | 975.459 / 771.226 | 1159.554 / 893.617 | 903.793 / 701.953 | 77.613 / 47.617 | 29 |
| 65,536 | 2 | 961.818 / 704.348 | 1278.682 / 942.967 | 894.277 / 638.139 | 77.613 / 47.383 | 31 |

At 65,536 turns the updated store won 60 of 64 pairs. The median
peak fell by about 30 MiB. Each sample uses a fresh parent and reports
the largest child resident set from Linux `RUSAGE_CHILDREN`. The
whole process group can use more. Smaller histories had equal
reported peaks, which can include the cost of forking the driver.
The first short run lost on median elapsed and CPU time, the second
on p95 elapsed time. The terminal suite ran concurrently. These
samples establish neither an idle-machine bound nor live service
latency.

#### Checks and remaining limits

Published Slop `fcec14bc12f731e0ac4a1f7eb3ba88c00e2a2426` reproduced
the measured store, terminal, watcher, provider adapter, receipt
reader, controller and statistics binaries. The current `./slop`
and compatibility `./kern` commands produced byte-identical optimized
stores on both revisions.

The guarded store, branch, project, watcher, send, account, statistics
and cross-target sync tests passed. The watcher matched 28 Rust
outcomes. The [replay tests](../kern/store/reuse_test.py) matched 945
histories against general replay and the Python reference. A separate
read-only probe ran the same cases through the production table reader
on Linux x86-64 and emulated ARM64 using quiescent copies. Both targets
also matched SQLite on 86 new owner and source comparisons, including
negative IDs, colliding names, long text and duplicate pairs.
The comparisons detected five deliberately broken builds. They ignored
the owner, ignored the source, missed a duplicate or skipped the
fallback for long keys or crowded buckets.

The full terminal suite used the first compiler revision. The offscreen
desktop matched 17 scenes, 7,079 boxes, 985 text widths and 5,010
pointer picks. Both Linux targets passed Rune's hard-break comparison
for frozen profile 17 and live profile 18. Each profile covered 441
layouts and 315,534 key transitions. The live Rust editor revision was
`30b9bd61eef04f10d510a97c65446ed38aa895b8`.
A separate two-process test used the 32-turn fixture. The open tool
panel retained its original prompt while a second writer edited it.
Exiting with either Escape or Ctrl+C and reopening showed the new
prompt without changing the writer's log.

A separate optimized build including the concurrent edits to the store
passed replay and relationship tests. Other pending changes require
`b3compress`, which is absent from the published compiler used here.
They remain separate from this checkpoint. The combined application
still needs verification once that compiler change is published.

The largest simultaneously needed tables must still fit. Large file
contents, long text and log size have separate limits. The four-byte
files exercise row count and binary replay. Large file payloads,
live services, native ARM64 writes, physical power loss and Apple
devices still need separate measurements. Next, vary attachment byte
size independently of row count and check recovery at the byte limit.
A2, G13-recovery and F3 remain partial. The checklist has four
verified entries, 37 partial and one stale. Overall feature completion
remains unknown.

### Opening workspaces with large attachments, December 15

Private `a3a3b69` opens a conversation with 176 MiB of earlier files,
saves a new reply and recovers an interrupted send. At `195ffb1`,
the same workspace exceeded the reader's 160 MiB arena. The terminal,
relationship audit and watched send failed. Delivery stopped before
acceptance and left the log unchanged. Message listing and the desktop
snapshot already worked.

The [Slop reader](../kern/store/store.kn) keeps file metadata and
checks content in 64 KiB pages. It verifies the complete checksum,
dictionary and references, even for files the user never selects.
Retry, branch and Rewind read the selected bytes from the original
open file. Replacing a path cannot silently redirect a selection.
The format and write limits stay unchanged.

#### Recovery and integrity

The [attachment test](../kern/send/attachment_test.py) imports 32
earlier turns and eleven distinct 16 MiB files through the Rust SQLite
importer. The terminal shows names and sizes, opens Saved tools and
reloads. A synthetic provider finishes a send. The next send stops
after acceptance and recovers explicitly as stopped. Both duplicate
launches are refused. Compaction of other tables preserves the original
attachment image byte for byte. A snapshot copying all eleven files
still fails before publication.

A second fixture covers dictionary tokens crossing a page, shared
references, null and empty values, log replacements, deletion and
branch copies. Nine damaged images failed without publication. Forced
reads of seven and 4,093 bytes passed. Six deliberately incorrect
builds failed the checksum, duplicate, length, trailing data, reference
or copied content checks. [Rewind](../kern/desktop/rewind_test.py)
rejected six single-byte changes in a 1 MiB file with a four-byte tail.
Restoring the original permitted the branch. Both copies matched after
compaction. A terminal retry also needed to release its preview bytes
before reading the same selection for publication.

#### Matched Linux measurements

[First run](attachment-1.kn) and [second run](attachment-2.kn) compare
`195ffb1` / `a3a3b69` on the same imported stores. Each row uses four
warmup pairs and 32 timed pairs. Each build starts first four times
per eight pairs. Elapsed time runs from process launch through exit
for one 120 by 32 terminal frame or the `check-links` audit. Fixture
generation and output checks are outside the timer. All 384 pairs
produced identical output. The p95 is rank 31. CPU is median user
plus system time. Peak is median maximum RSS from `wait4`, which can
include inherited pages before execution. Faster pairs count elapsed
wins for the new build out of 32.

| Eleven files | Run | Command | Median ms | p95 ms | CPU ms | Peak MiB | Faster pairs |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 44 KiB | 1 | Terminal | 1.428 / 1.421 | 1.652 / 1.733 | 1.337 / 1.365 | 27.582 / 27.582 | 17 |
| 44 KiB | 1 | Audit | 1.737 / 1.720 | 2.021 / 1.991 | 1.694 / 1.677 | 27.348 / 27.348 | 16 |
| 44 KiB | 2 | Terminal | 1.453 / 1.466 | 1.600 / 1.643 | 1.412 / 1.359 | 27.484 / 27.484 | 14 |
| 44 KiB | 2 | Audit | 1.841 / 1.845 | 1.981 / 1.954 | 1.763 / 1.760 | 27.484 / 27.484 | 19 |
| 22 MiB | 1 | Terminal | 62.243 / 20.060 | 89.044 / 31.998 | 61.879 / 19.801 | 35.680 / 35.680 | 32 |
| 22 MiB | 1 | Audit | 76.435 / 27.123 | 88.247 / 32.743 | 76.121 / 26.856 | 35.680 / 35.680 | 32 |
| 22 MiB | 2 | Terminal | 62.750 / 19.621 | 88.306 / 31.839 | 62.448 / 19.396 | 35.969 / 35.969 | 32 |
| 22 MiB | 2 | Audit | 87.240 / 30.126 | 88.685 / 31.676 | 86.912 / 29.885 | 35.969 / 35.969 | 32 |
| 132 MiB | 1 | Terminal | 401.729 / 115.100 | 527.558 / 180.737 | 400.283 / 114.639 | 132.979 / 75.613 | 32 |
| 132 MiB | 1 | Audit | 394.192 / 125.683 | 515.826 / 175.855 | 392.994 / 125.130 | 132.695 / 75.613 | 32 |
| 132 MiB | 2 | Terminal | 385.367 / 116.097 | 519.376 / 182.207 | 383.844 / 115.679 | 132.754 / 75.844 | 32 |
| 132 MiB | 2 | Audit | 383.567 / 152.120 | 512.422 / 172.899 | 382.190 / 151.576 | 132.695 / 75.844 | 32 |

Both commands won all 256 pairs at 22 and 132 MiB. At 44 KiB the
terminal lost p95 in both runs and both commands lost median elapsed
time in run two. The store grew from 528,731 to 543,451 bytes and the
terminal from 593,451 to 607,171 bytes.

[Resident memory](attachment-resident.kn) records the live Slop process
through Linux `/proc` after opening and after each of eight reloads.
The peak and current readings were equal at every observation. At
22 MiB they fell from 23,644 to 1,224 KiB. At 132 MiB they fell from
136,288 to 1,216 KiB. At 176 MiB only the new build opened, using
1,224 KiB. The new process retained four descriptors across reloads,
one more than before. These readings exclude the host and filesystem
cache. The [procedure](../kern/store/README.md#reading-large-attachment-histories)
recreates both experiments.

#### Integration and remaining work

Published Slop `1f8ab9e332f6d8e5aab02e5e729ded83f77a2da5`
built the timed binaries. Published `9026d35da605c5167adb79854f00f2356f087fa1`
reproduced the new store, terminal, watcher, provider, receipt reader,
send controller and statistics binaries byte for byte. Both compiler
names produced the same optimized store. The large audit passed on
Linux x86-64 and emulated ARM64. The sync export probe needed the new
reader dependency. After correction both targets passed 30 export
selections and 380 incompatible inputs. The terminal suite finished
successfully while that independent probe changed. All other input
hashes matched and the corrected probe matched the tested sync source.

Guarded store, branch, projects, accounts, watcher, send, terminal and
desktop checks passed, including 17 desktop scenes, 7,079 boxes, 985
text widths and 5,010 pointer picks. Rune's hard-break replay matched
441 layouts and 315,534 transitions per profile on each architecture
with frozen profile 17 and live profile 18 at Rust
`30b9bd61eef04f10d510a97c65446ed38aa895b8`.
A separate store build including concurrent edits passed replay and
relationship checks. Other pending work needs `b3compress` and stays
outside this checkpoint.

Metadata, log replay and the selected transaction must still fit.
The 16 MiB selection and transaction limits remain. Raw dumps and
compacting a changed attachment table still need full images. Next,
stream that compaction and check interrupted replacements. Native
ARM64 writes, physical power loss, live services and Apple devices
remain unverified for this change. A2, G13-recovery and F3 remain
partial. Four of 42 checklist entries are verified, 37 are partial
and one is stale. Overall feature completion remains unknown.

### Compacting an edited attachment history, December 15

At `6a97d1a`, a workspace with eleven 16 MiB files opened but replacing
one with three bytes and compacting exceeded the 160 MiB reader arena.
The failed operation left both input hashes unchanged. Private
`1b95250` compacted the 184,549,600 bytes to 167,772,386 bytes.
The output matched a fresh Rust import exactly. The
[send regression](../kern/send/attachment_test.py) also checks the
replacement in an imported workspace, repeats the same log record and
verifies that the earlier synthetic reply remains readable.

The [Slop store](../kern/store/store.kn) plans the metadata, presence
bitmap and dictionary references after replay, before replacing any
table. It copies each distinct payload once in final row order, checks
the pinned bytes and writes a fresh checksum. It retains the original
log until every table replacement and directory sync finishes. This
also handles a deleted first reference, a later surviving reference
and the same bytes appearing in both the image and the log.

#### Restart evidence

The [recovery suite](../kern/store/recovery.py) matched Slop's encoder
through 38 compactions and 17 forced exits across three tables and
the log. Tests checked the first output page, full staged file,
installed tables, log and eventual restart separately. An in-place
change during copying stopped publication of that table. The log
survived. After restoring the input, replay recovered the exact
expected bytes. The lock remains mandatory.

Additional disposable checks covered 128 seeded histories, including
42 that shrank below 1 MiB. Seven-byte and 4,093-byte reads still
matched with all hash buckets forced together. A reduced size ceiling
accepted the exact output and rejected one byte over before installation.
Four file size limits interrupted the write at 65,536, 65,537, 1,179,911
and 1,179,913 bytes. Each left the original attachment image and log
available for a successful retry. Five deliberately incorrect builds
failed the byte comparisons for checksum, reference number, null
bitmap, shared literals and copied data.

#### Matched compaction measurements

[Run one](compact-attachments-1.kn) and [run two](compact-attachments-2.kn)
compare `6a97d1a` / `1b95250` with the
[Linux driver](../kern/store/README.md#compacting-changed-attachments).
The size column counts the eleven payloads before replacing one with
three bytes. Each row used four warmup pairs followed by 32 measured
pairs. Each build went first four times in every block of eight.
Each timed process opens the store, compacts the change, syncs the
replacements and exits. Restoring the fixture and matching the output
SHA-256 to the Rust import are outside the timer. All 192 pairs
produced the expected image and empty log.

Elapsed p95 is rank 31. CPU is median user plus system time. Peak is
median maximum RSS from `wait4` and can include pages inherited from
the parent before execution. Faster pairs count elapsed wins for the
new build out of 32.

| Files | Run | Median ms | p95 ms | CPU ms | Peak MiB | Faster pairs |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 44 KiB | 1 | 5.184 / 4.764 | 6.209 / 9.667 | 2.130 / 1.978 | 27.691 / 27.691 | 18 |
| 44 KiB | 2 | 4.406 / 4.431 | 6.199 / 6.353 | 1.983 / 1.992 | 27.359 / 27.359 | 16 |
| 2.75 MiB | 1 | 22.330 / 11.138 | 28.937 / 15.036 | 18.013 / 7.280 | 29.359 / 29.359 | 32 |
| 2.75 MiB | 2 | 21.860 / 11.476 | 28.623 / 14.916 | 17.919 / 8.090 | 29.043 / 29.043 | 32 |
| 22 MiB | 1 | 151.252 / 56.074 | 203.182 / 76.082 | 136.768 / 48.703 | 42.473 / 35.695 | 32 |
| 22 MiB | 2 | 143.014 / 51.700 | 179.073 / 66.146 | 128.623 / 46.280 | 42.473 / 35.230 | 32 |

The new compactor won all 128 pairs at 2.75 and 22 MiB. At 44 KiB
it lost p95 in both runs and the median in run two. The composed
store grew from 543,451 to 551,435 bytes. These measurements compare
two private builds on synthetic local data.

#### Compiler and integration

Published Slop `ef90d35b9d97eb534a09bf50971771f5f5babf44`
built both timed versions. Slop `ea630a6c66ce97b1a4a03b060ef5145206a622a8`
reproduced eight new executables byte for byte, including the timed
store and terminal. The `slop` and `kern` entry points produced the
same optimized standalone store. The desktop checks passed with the
shared Z3 5.5.0 solver, 17 scenes, 7,079 boxes, 985 widths and 5,010
pointer picks. Rune passed 441 hard-break layouts and 315,534
transitions per profile on x86-64 and emulated ARM64 with frozen
profile 17 and live profile 18 at Rust
`30b9bd61eef04f10d510a97c65446ed38aa895b8`.

Guarded store, account, branch, project, cross-target sync, watcher,
send and terminal checks passed. A separate build with the concurrent
store edits passed replay, relationship checks, the binary cases and
the large Rust comparison. Uncommitted changes in other workstreams
remain outside this checkpoint.

Raw table dumps, non-attachment tables, metadata, log and the active
transaction still have memory limits. The maximum supported attachment
image is 4,294,967,295 bytes. The reduced ceiling test leaves performance
at that maximum unknown. Next, measure large histories with many distinct
small files and check raw inspection at the byte limit. Native ARM64
writes, Apple devices, live services and physical power loss remain
unverified for this change. A2, G13-recovery and F3 remain partial.
The checklist still has four verified entries, 37 partial and one
stale. Overall feature completion remains unknown.

### Slop integration check, December 15

Private `dc9a102d3be18804057b610784887e678ba59f46` passed a
targeted replay with published Slop
`586e022ad0f8a641e01ffe4ddc8eaddd142111ba`. The run used a clean
archive of the committed application, one low-priority job and the
matching compiler, cross compiler and libraries. It excluded pending
worktree changes. Both compiler names passed discovery and core replay.

The new terminal and composed store matched the SHA-256 hashes and
sizes in [run one](compact-attachments-1.kn) and [run two](compact-attachments-2.kn).
Terminal replay covered 11 transcript views and 96 layouts. The store
matched 25 Rust queries and 945 replay histories. The offscreen desktop
matched 17 scenes, 7,079 boxes, 985 text widths and 5,010 pointer picks.
The read-only sync and relationship probes passed on Linux x86-64 and
emulated ARM64, including 30 exports and 380 incompatible inputs.

The port has no direct use of the changed `put32s` writer or the Wasm
batch target. This checks native application compatibility. It adds
no Wasm, performance or feature-completion claim.

### Inspecting large attachment histories, December 15

Private `640069e81bd1a1cf4927744e1e4ee23bc102d96e` streams the content column for
`table attachments 1` and standalone `dump PATH`. Logged replacements
and deletions appear only in the workspace view. The input file stays
open while the command reads each literal again. Nearby small files
can share one 8 KiB read. The dictionary now mixes both halves of
each fingerprint when choosing a bucket. This keeps sequential
counters in the last bytes from putting every file on the same list.
An exact byte comparison still decides whether two literals match.

The earlier store at `d83f2b3` refused both commands at 167,772,160
bytes. The [new tests](../kern/store/inspect_test.py) checked every
hex digit of sparse images at that size and at 4,294,967,295 bytes.
Each replay kept the last file alongside a logged value. Both commands
refused 4,294,967,296 bytes without output. Checks covered nulls, empty
files, dictionary references on either side of the read window, changed
checksums, duplicate literals, renamed files and in-place edits.
A change during output can leave partial text. Check the exit status.

#### Small files

[Run one](inspect-attachments-1.kn) and [run two](inspect-attachments-2.kn)
used optimized standalone Linux x86-64 stores built with published Slop
`586e022ad0f8a641e01ffe4ddc8eaddd142111ba`. The
[driver](../kern/store/measure_inspection.py) generated 8,192 distinct
128-byte files with either varied bytes or an eight-digit counter
after a shared prefix. Both stores received the same base, one delete
and one replacement. Each command started in a fresh process. Reading
included writing the full answer to a temporary file. Compaction
included durable publication. Fixture resets and exact comparisons
of output, image and log were outside the timer.

Each row omits four warmup pairs and includes 32 timed pairs. Each
build ran first four times per block of eight. Durations are milliseconds
in earlier / current order. The p95 is rank 31. CPU is median user plus
system time. Wins count lower elapsed times for the current build.

| Files | Operation | Run | Median | p95 | CPU | Wins |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Varied | Inspect | 1 | 22.139 / 6.802 | 28.072 / 8.794 | 21.861 / 6.652 | 32 |
| Varied | Inspect | 2 | 22.908 / 6.884 | 28.248 / 8.633 | 22.693 / 6.682 | 32 |
| Varied | Compact | 1 | 11.669 / 9.958 | 16.730 / 13.987 | 7.676 / 6.186 | 23 |
| Varied | Compact | 2 | 11.035 / 8.708 | 15.012 / 11.983 | 7.950 / 5.941 | 30 |
| Counter | Inspect | 1 | 14.914 / 6.935 | 21.002 / 9.024 | 14.767 / 6.784 | 32 |
| Counter | Inspect | 2 | 14.447 / 6.697 | 17.866 / 8.520 | 14.280 / 6.490 | 32 |
| Counter | Compact | 1 | 61.716 / 10.569 | 95.168 / 15.815 | 57.307 / 6.944 | 32 |
| Counter | Compact | 2 | 62.237 / 10.104 | 94.568 / 14.443 | 58.413 / 6.684 | 32 |

All 256 pairs produced the expected bytes. Inspection won every pair.
Compaction lost 11 pairs on varied files. The executable grew from
380,011 to 383,203 bytes. These results cover two synthetic local
histories. They do not establish performance on other devices or on
a full 4 GiB of distinct physical data.

The guarded store, account and branch checks passed. The desktop
search reader built. The terminal and send tests covered 176 MiB
of imported attachments, recovery and a changed image compared with
a fresh Rust import. Read-only relationship and sync probes passed
on Linux x86-64 and emulated ARM64. A separate build with pending
store edits passed inspection at 160 MiB and log replay.

Metadata, other schemas, composite keys, log and active transactions
still have memory limits. The selection limit remains 16 MiB. Next,
measure repeated references in shuffled order and check raw inspection
with metadata close to the arena limit. Native ARM64 writes, Apple
devices, live services and physical power loss remain unverified for
this change. A2, G13-recovery and F3 remain partial. The checklist
still has four verified entries, 37 partial and one stale. Overall
feature completion remains unknown.

### Physical iPhone installation, December 14

At 09:19 Pacific the Mac installed the signed Rune reference client on
the paired physical iPhone 14 Pro Max. This supersedes the earlier
CoreDevice 4016 result for **D2-install**. The [device record](phone-recovery-checks.json)
retains the attempts. An initial inventory already showed version 0.1.0
build 1, which could not establish the installed build's provenance.

The unsigned IPA matched the recorded 17973978 bytes and SHA-256
`9cc42a2f188bcb1073432a86982211311f704a7d0c7d0a9a03c05085146d1cf9`
on both hosts. The Mac stage's manifest matched the local manifest.
`shasum -a 256 -c SHA256SUMS` verified the stage before running
`python3 -B apple-job iphone-xcode` and collecting that same job.
The matching development profile expires December 12, 2027. The installer
verified the signature and confirmed the bundle after installing in
place. A second, independent `devicectl device info apps` query returned
P3 Code 0.1.0 build 1, `dev.parkerr.OmarchyCode.Rune`. No uninstall,
Keychain permission change, launch or user input was required. The Mac
CLI still matched the [recorded release](installed-checks.json).

The first package predated a workspace lockfile change, so
`bin/goal --open` flagged the installation as stale. At `a35fb7d` I
copied the cached dependencies into a separate target directory,
removed the phone executable and its fingerprints from that copy
and rebuilt the phone crate with `remote/phone/unsigned-ipa --release`.
The two executable files differed inside the Mach-O UUID field. The new
archive is 17973986 bytes with SHA-256
`a0aaeda54d80e0d2ddffe3d33d254fde5e4578196717d3f7c09862699668e1a7`.

At 09:32 Pacific the Mac installed this second package in place. Set
`IPHONE_IPA` to the new archive, unset the temporary `CARGO_TARGET_DIR`
and run `bin/guard bin/apple-stage mac`. Verify the manifest on each
host, run `python3 -B apple-install check-xcode` in the Mac stage and
repeat the signing and inventory checks above. Xcode verified the
executable byte for byte before signing. The profile, version, build
and device query matched the first installation.

`bin/guard python3 -B tests/phone_install.py target/apple.C5Sfafp1`
verified the local copy of that stage. Use the path printed by the
staging script for a new release. The [receipt checks](../tests/phone_install.py)
rejected each missing input, a changed lockfile, a mismatched receipt
and simulator evidence. `bin/goal --json` now reports **D2-install**
verified using 25 physical build inputs. The ten simulator results
still use their previous inputs and remain stale. The top-level counts
and nine unverified benchmark groups remain unchanged.

**D2 remains partial.** This is the Rust reference client. Physical
launch, camera pairing, typing, attachments, cellular handoff and
recovery have no new result. Next, repeat the simulator checks, test
reconnection on the phone and verify peer transport independently.
Keep the Rust reference available for comparison with Kern.

### Thread search timing, December 14

At `983b31b` [the timing driver](../kern/desktop/measure_search.py)
recreated the SQLite store and checked the answers against the same
60-thread, 1188-message snapshot in native tables. All three programs
returned the ordered IDs for 16 accepted inputs and refused 513 bytes.
The CLI measurements include starting a process, opening the store and
collecting output. The desktop reader also checks the pane order and
returns a bounded page of labels. Neither CLI does those two extra jobs.
Python parsing, display layout, input and painting are outside the timer.

[Raw samples and executable hashes](kern-search-timings.kn) cover two
runs on strixy, Linux x86-64, Intel Core i9-14900HX, Btrfs in `/var/tmp`.
After the desktop build, source `kern/env.sh`, set `TMPDIR=/var/tmp`
and `CARGO_BUILD_JOBS=2`, and run the commands below.

```sh
bin/guard cargo build --locked --offline --example store_reference
bin/guard cargo build --locked --offline --release --bin omarchycode
bin/guard python3 -B kern/desktop/measure_search.py
bin/guard python3 -B kern/desktop/measure_search.py
```

Each cell reports median / p95 / median absolute deviation in milliseconds.
There were four warmups and 40 timed searches per query and executable,
with the order rotating and alternating. The empty query matches all
threads. The remaining inputs are `needle`, 😀, `zzz-no-match` and 512
ASCII a characters.

| Run | Query | Rust CLI | Kern CLI | Kern desktop reader |
| --- | --- | ---: | ---: | ---: |
| 1 | empty | 3.474 / 3.878 / 0.118 | 1.074 / 1.224 / 0.060 | 1.138 / 1.416 / 0.057 |
| 1 | needle | 3.615 / 3.846 / 0.152 | 1.069 / 1.354 / 0.035 | 1.144 / 1.527 / 0.119 |
| 1 | emoji | 2.535 / 3.714 / 0.456 | 0.916 / 1.093 / 0.170 | 0.949 / 1.302 / 0.274 |
| 1 | none | 3.899 / 4.129 / 0.099 | 1.041 / 1.183 / 0.047 | 1.068 / 1.482 / 0.107 |
| 1 | 512 | 3.885 / 4.153 / 0.078 | 1.037 / 1.154 / 0.026 | 1.076 / 1.382 / 0.061 |
| 2 | empty | 3.549 / 3.864 / 0.207 | 1.109 / 1.268 / 0.051 | 1.185 / 1.420 / 0.067 |
| 2 | needle | 3.615 / 3.905 / 0.165 | 1.092 / 1.397 / 0.091 | 1.153 / 1.527 / 0.108 |
| 2 | emoji | 3.726 / 4.019 / 0.139 | 1.063 / 1.213 / 0.043 | 1.233 / 1.553 / 0.179 |
| 2 | none | 4.055 / 4.998 / 0.256 | 1.082 / 1.338 / 0.066 | 1.180 / 1.491 / 0.135 |
| 2 | 512 | 3.730 / 4.508 / 0.327 | 1.088 / 1.235 / 0.096 | 1.123 / 1.443 / 0.099 |

The Kern CLI had the lower median and p95 on each input in both trials.
The desktop reader had a higher median and p95 than the Kern CLI on
all ten rows. The first emoji trial varied most for all three programs.
Only the two CLI calls have equivalent output responsibilities. These
exploratory results do not establish interactive performance or a lead
over T3 or its derivatives. Cold caches, concurrent streams, idle and
loaded resource measurements and other platforms remain open.

### Direct input method commits

After the desktop check run
`TMPDIR=/var/tmp bin/guard python3 -B kern/desktop/measure_composition.py`
twice. [The comparison](../kern/desktop/measure_composition.py) alternates
ordinary key insertion with a native input method begin and commit on two
identical renderers. Each pair must produce the same tree, private editors
and handover bytes. The two-pane runs used four warmups and 40 measured
pairs per draft on strixy. Each cell is median / p95 milliseconds.

| Draft | Key, first | Commit, first | Key, repeat | Commit, repeat |
| --- | ---: | ---: | ---: | ---: |
| Short | 0.747 / 1.149 | 0.725 / 1.101 | 0.712 / 0.770 | 0.732 / 0.816 |
| 128 mixed-script lines | 4.417 / 9.368 | 4.296 / 9.814 | 4.044 / 8.883 | 4.472 / 8.722 |

Both commit medians lost on the repeat. The longer draft's p95 was
0.446 ms slower on the first run and 0.161 ms faster on the repeat.
The timings include the native pipes and frame decoding. They exclude
keyboard filtering, candidate selection, painting and disk writes.
They do not establish a lead over other clients.

### Clearing a submitted draft

After the desktop check, run
`TMPDIR=/var/tmp bin/guard python3 -B kern/desktop/measure_delivery.py`
twice. Each cell gives median / p95 in milliseconds on strixy. Four
warmups preceded 40 paired observations. The script alternates which
window runs first and compares the full tree and private handover
including undo history after every pair. Both paths use the same compiled
renderer and editor readbacks. Keyboard selects the whole draft and
deletes it, temporarily switching focus if needed. Direct uses packet 45.

| Draft | Keyboard 1 | Direct 1 | Keyboard 2 | Direct 2 |
| --- | ---: | ---: | ---: | ---: |
| Short, active | 1.037 / 1.313 | 0.523 / 0.739 | 0.903 / 1.086 | 0.465 / 0.575 |
| Short, inactive | 2.138 / 2.979 | 0.541 / 0.791 | 1.811 / 2.035 | 0.457 / 0.492 |
| Mixed Unicode, active | 1.853 / 2.524 | 0.527 / 1.180 | 1.772 / 2.354 | 0.523 / 1.105 |
| Mixed Unicode, inactive | 3.227 / 4.466 | 0.511 / 1.004 | 3.280 / 3.648 | 0.517 / 0.767 |

The native edit reduced median and p95 in both trials on all four inputs.
The measurements include pipe transport and frame decoding. They exclude
the countdown, private disk writes, GTK painting and provider time. They
cannot establish an overall speed lead against another client.

### Kern workspace timings

Run `TMPDIR=/var/tmp bin/guard python3 -B kern/desktop/measure_workspace.py`
after the desktop check. [Measurement details](../kern/desktop/README.md#workspace-timing)
cover 40 samples per cell after four warmups. The first run used
`138b2e1` with the measurement script, the repeat used `be0dbaa`.
Times are milliseconds on strixy, excluding GTK and screen presentation.

| Operation | First median | First p95 | Repeat median | Repeat p95 |
| --- | ---: | ---: | ---: | ---: |
| Insert one letter | 3.863 | 6.618 | 3.787 | 7.083 |
| Insert with autosave timer | 3.866 | 6.479 | 3.862 | 6.918 |
| Force a private checkpoint | 2.386 | 18.655 | 1.988 | 16.134 |
| Split and commit | 26.834 | 55.118 | 33.562 | 61.441 |
| Close and commit | 24.618 | 33.329 | 32.032 | 62.222 |

The timer added 0.003 and 0.075 ms to the two medians. The tails moved
in the opposite direction. Closing a pane took almost twice as long at
p95 in the repeat. Investigate process startup and storage latency before
drawing a performance conclusion. These runs do not compare competitors.
The separate warm resize check measured 9.34 ms median across 20 trials.

After adding the native draft browser, the same workload measured
3.722 / 6.986 ms median / p95 for one letter and 3.785 / 6.640 ms with
the timer. Checkpoint was 1.552 / 2.259 ms, split 26.419 / 32.133 ms
and close 24.272 / 27.269 ms. The variation between runs remains open.

At `ebb2d38` the same 40 samples with editor history enabled measured
4.298 / 7.474 ms for one letter, 4.282 / 7.749 ms with the timer,
2.014 / 18.216 ms for checkpoints, 31.719 / 58.332 ms for splits and
27.000 / 57.380 ms for closes. All five p95 values were higher than
in the previous run. These sequential samples cannot isolate the cost
of editor history from changes in machine load.

With the desktop at `1cc7c00`, run the expanded script from `bc4bc60`
twice. Each prompt trial opens a versioned message in a new store copy,
saves two lines of text and searches for a mixed-case substring. Both
the saved text and the other private draft must survive byte for byte.

| Operation (ms) | First median | First p95 | Repeat median | Repeat p95 |
| --- | ---: | ---: | ---: | ---: |
| Insert one letter | 3.610 | 9.992 | 3.628 | 7.769 |
| Insert with autosave timer | 3.749 | 8.413 | 3.758 | 7.311 |
| Force a private checkpoint | 1.835 | 15.422 | 1.802 | 3.179 |
| Split and commit | 33.606 | 61.933 | 33.205 | 39.067 |
| Close and commit | 31.768 | 35.812 | 31.815 | 34.321 |
| Open saved prompt | 4.347 | 5.233 | 4.377 | 4.995 |
| Edit and commit | 35.034 | 63.842 | 32.597 | 40.055 |
| Search sent prompts | 3.760 | 4.282 | 3.641 | 4.214 |

Relative to `ebb2d38`, both runs had faster median insertion, slower
median splits and closes and higher p95 for insertion without a timer.
Commit latency varied most between the two prompt trials. The script
times the local store, renderer and host together. These runs cannot
attribute the variation to one component or establish a competitor lead.

### Long composer spans

At `393baaf` the renderer split the existing 131,072-entry buffer into
383 short slots and 31 slots for up to 1,056 bytes. A full 1,024-byte
span and the next cluster can now be reused. The desktop diagnosis test,
including the refusal with two full 128 KiB editors, took 36.040 seconds
with the earlier renderer and 1.270 seconds after the cache and caret
changes. These times include Rust capture, journal calls and process
startup. Several changes separate the two binaries.

To isolate the cache limit, run
`bin/guard python3 -B kern/desktop/measure_runs.py` twice with
[`kern/env.sh` loaded](../kern/desktop/README.md#workspace-timing).
Both builds use the same short index. The table gives median and p95
in milliseconds for 20 insertions per build after three warmups, with
alternating order. Each includes frame transfer, decoding and a visible
geometry query. Both builds returned identical drafts, trees and
geometry on every step.

| Input | 256 bytes, trial 1 | 1,056 bytes, trial 1 | 256 bytes, trial 2 | 1,056 bytes, trial 2 |
| --- | ---: | ---: | ---: | ---: |
| Short prompt | 3.403 / 3.528 | 3.312 / 3.518 | 4.170 / 4.334 | 3.894 / 4.295 |
| 4,096 repeated letters | 171.812 / 178.832 | 5.788 / 6.993 | 178.308 / 202.607 | 6.177 / 7.597 |
| 90 stack frames | 177.297 / 202.908 | 7.886 / 8.991 | 175.717 / 186.211 | 7.635 / 8.766 |
| Mixed Unicode | 20.947 / 23.307 | 20.761 / 24.770 | 20.942 / 23.664 | 20.668 / 22.426 |

Mixed text gained little at the median and lost at p95 in the first
trial. These are warm local renderer timings. They exclude GTK painting,
input devices and any competing app.

At `2bcb085` the cache tries up to six slots before replacing a run.
The allocation and span limits are unchanged. Repeat the same command
twice with `--probes` to compare one candidate with six. The cold
measurement checks also forced eight colliding labels through the last
slot in each size class, including wraparound and eviction.

| Input | One, trial 1 | Six, trial 1 | One, trial 2 | Six, trial 2 |
| --- | ---: | ---: | ---: | ---: |
| Short prompt | 3.387 / 3.687 | 1.839 / 1.951 | 3.593 / 3.792 | 1.971 / 2.200 |
| 4,096 repeated letters | 5.104 / 6.094 | 3.464 / 4.204 | 5.307 / 6.270 | 3.408 / 3.607 |
| 90 stack frames | 6.874 / 7.870 | 5.368 / 5.785 | 7.577 / 9.619 | 5.094 / 6.709 |
| Mixed Unicode | 19.643 / 24.522 | 4.051 / 4.399 | 20.756 / 22.466 | 4.024 / 5.349 |

The second change reduced the median and p95 in both trials on all
four inputs. Every compared draft, frame and geometry reply matched.
The mixed text includes unsupported glyphs with estimated widths.
Agreement between cache policies does not verify shaping accuracy.

### Other verification and next work

The [proof recheck](preference-recovery-checks.json) passed 26 Bend laws
and rejected 10 faulty variants. Only the proof guide had changed. D4-C
remains stale after storage and sync changes and the removal of three
test drivers. In a separate LAN trial, the Mac paired with strixy, rejected
a reused invitation and read a test conversation and drafts. The simulator
also loaded desktop text. The physical iPhone was unavailable. Repeat
interrupted exchanges, conflicting edits, recovery and revocation with
the current builds before renewing D4-C.

`bin/goal --benchmarks` now checks independent records after a failure.
It exits unsuccessfully for nine groups with changed or missing inputs.
These cover Rewind under load, installed builds, uploads, sync, choices,
retries, skills, countdown and phone agents. In the older Rust comparison
Phoenix won the first group's p95 for both single and repeated edits.
Rerun matched workloads on the Kern product before claiming a speed lead.

Next, check durable peer checkpoints, workspace search, OpenCode launches,
mixed-direction editing and terminal previews. Repeat transcript edits
and catalog synchronization across devices.
Verify live accounts and credits separately from offline readings.
Retain the originals until recovery is verified.

## Daily workflow audit

These are cross-cutting obligations from the December 12 brief. They
overlap the product rows. Keep them separate when counting outcomes.

| Workflow | State | Evidence and next acceptance check |
| --- | --- | --- |
| A1-T10 | Partial | [Changes during the countdown](first-send.json), [desktop restart](desktop-recovery.json), [phone countdown](phone-composer.md#checks), [queue editing](queue-edit-checks.json) and [Rewind](rewind-latency.md) cover the desktop, terminal and iPhone simulator. Exercise the native Mac keyboard and physical iPhone with follow-ups, attachments and late replies. |
| A1-T11 | Partial | [Live Grok to Codex handoff and offline recovery](grok-turn-checks.json) passed with 42 messages on Omarchy and terminal recovery on both hosts. The picker opened an official sign-in request and supported cancellation and retry. Verify user consent, a connected account and live use on Mac. |
| B3-drafts | Partial | [Private editors](draft-restarts.json) survived forced exits on the Omarchy desktop and in both terminals. [Shared project drafts](../website/drafts.json) cover offline conflicts, interrupted delivery, deletion and Undo. Three clients agreed after two offline edits, failed sync, removal and Undo. [Slop terminal drafts](#project-drafts-in-the-slop-terminal-december-14) and [private edit recovery](#private-recovery-for-terminal-project-edits-december-14) passed a local two-store exchange with the desktop. [Smaller writes](#faster-project-draft-recovery-in-slop-december-14) reduced typing delay. Check the Mac keyboard, physical touch and reconnect in D2. |
| C4-plans | Partial | [Account and model rankings](model-rankings.md) use measured inputs. The [six-stop sequence](effort-live.json) matched all ten positions on Omarchy. [OpenCode discovery](model-rankings.md#opencode-variants) and routing passed on Omarchy. Verify other providers and devices, subsidy inputs and commentary sources. |
| Actions | Partial | [Count operations](action-learning-checks.json), [164 requests](request-checks.json) and [three naming conventions](naming-checks.json) support checked reuse. [Branch rules](branch-actions.md) and [release titles](release-titles.md) passed in two projects each with one local model. [Scripted choices](action-language.md#how-quickly-the-estimate-changes) test five patterns. [Failure recovery](action-language.md#fix-a-failed-count) covers all seven counts. [Skill transfer](project-skills.md#what-changed-on-december-13) covers six projects, complete rules and partial updates. [Revision replay](skill-output-replay.json) checks one conflicting instruction. Investigate incorrect responses and test independent models. |
| Website | Partial | Interactive checks cover Boo, the brain fallback, [Undo send](../website/index.html#undo-example), keyboard controls, learning and benchmark charts. Finish the physical phone review, parrot realism and missing comparisons. |

## A2. Paused T3 work and sessions, December 13

Built at `79c8d08` on strixy. Imports now carry T3 provider sessions as
resumable references, and open runs, waiting requests, outbox side effects,
goals, background tasks and planned limit continuations as paused records. A
later import gives each record T3's final status. Scheduled tasks import
paused without webhook tokens or secrets. Unsupported thread, project and
settings state is kept as data, and each key is counted. Nothing is sent,
answered or replayed.

The seven tests in `tests/migration_state.rs` passed with the twenty existing
migration tests. They cover repeat imports, closing finished work, session and
schedule conflicts with full rollback, credentials left out of every workspace
file, and an import killed inside its write transaction; a probe confirmed the
kills landed with uncommitted data and committed nothing. `bin/check-migration`
on a private snapshot of `statev2.sqlite` with `--config` imported 22,003
messages, 625 sessions, 32 paused records and 2 schedules, and counted 111
unsupported keys. The repeat added nothing. Integrity, roots, session counts,
97 attachment digests and the credential scan passed.

Merged with the A1 plan turn work, one A1 test failed: its T3 fixture has a
runs table without the `status` column the paused import reads. The import
now checks every column a record kind reads and skips that kind when a
column is missing, as an older T3 would need. The desktop UI check that
failed from a Git checkout under load now runs from a temporary folder,
because the first project follows the working folder and its Git details
moved the title bar mid-check. What still requires T3 is listed in
[decisions](decisions.md#what-still-requires-t3).

## A3. Runtime boundaries, December 13

Every tracked file outside Rust now has a class and a reason in
[boundaries](boundaries.md). Run `python3 -B tests/boundaries.py` to check
that the list is complete. It fails when a file has no row or a row decides
nothing. The list covers 871 files: 78 packaging, 15 platform bindings,
17 extension glue, 13 proofs, 146 dev tools and 591 documentation. Eleven
files still hold run-time logic that belongs in Rust.

The watcher refresh moved from Python into [the CLI](../src/services.rs) as
`omarchycode refresh-watchers`. The installed helper is now three lines that
call it, so both installers keep their path. Unit tests check every rule and
restart an idle watcher on a replaced binary under a stand-in service
manager. `tests/watchers.py` now runs in `bin/test` against the debug CLI
and passed. The Omarchy theme hook now runs `tasto icon install`.

pBrain worked with pBrainShell absent. With only the CLI and
`pbraincode-engine` on the search path, `tests/brain.py APP --live --bundled`
passed, with zero inference on replay and a working undo. Without `bs`, a
Brainshell thread now fails with a message that names the missing command.
`P3_GUARD_SLOTS=2 bin/test` passed at `ce6aa6e`.

The bundled agent-sync (Python) and agent-workspace (Bash) remain open.
Porting agent-sync needs its tests carried over first, or P3 Code can call
an installed agent-sync instead. Testing a port of agent-workspace needs a
seat separate from the user's session.

## G13-tests. Test purge and build guard, December 13

A debug build on December 13 starved the desktop until strixy had to be
power-cycled. The T3 Code runtime gives its agents' slice a memory ceiling of
60.5 GB on a 62 GB machine, the local model holds about 26 GB, and Omarchy's
`vm.swappiness=1` made the kernel evict the desktop's code pages instead of
stopping the build.

Two user drop-ins now hold the line. `app-t3code.slice` is capped at 20 GB
high, 24 GB max and 2 GB of swap, with CPU and disk weight 10.
`session.slice` keeps 4 GB protected and gets weight 400. [`bin/guard`](../bin/guard)
runs a command in its own scope (16 GB high, 20 GB max, low priority) unless
a cgroup above it already has a ceiling, and `bin/test` runs itself under it.
[`bin/offload HOST`](../bin/offload) copies the tree to another machine and
runs the portable Rust half there with this machine's Rust version.
`bin/test --rust-on mac` does that while the Linux half runs here.

That guard failed the same evening. At 21:00 four agents built at once: a
workspace build linking the desktop test binaries, a workspace Clippy run, a
GPU render and a desktop Clippy run, each Cargo run free to start 30
compilers. The 24 GB ceiling had assumed the local model needs 26 GB, but
with its mapped model files it keeps about 37 GB resident, so the agents'
share left the desktop about 1 GB. strixy stopped responding for 15 minutes
and was power-cycled; its journal ends at 21:00:19. The Mac ran no build. Its
keyboard and mouse come from strixy through openair-kvm, so it lost its input
at the same moment. The disk weights never acted either: this NVMe uses the
kyber scheduler, which ignores them.

Every compiler now starts through [`bin/rustc-slot`](../bin/rustc-slot), Cargo's
`rustc-wrapper` in `.cargo/config.toml`, so the limit holds in every checkout
and worktree however many agents build. At most six compilers run on the
machine at once, and only one of them works on the five crates that each need
about 3 GB (`rune` and the four workspace crates). A compiler starts only while
3 GB are free, and it is the kernel's first choice if memory still runs out.
`app-t3code.slice` is now capped at 10 GB high, 13 GB max, no swap and 24
cores, and `app-graphical.slice` keeps 3 GB protected. `bin/guard` queues
guarded commands one at a time unless `P3_GUARD_SLOTS` says otherwise, and
`bin/offload` runs one command at a time on the other machine, on half its
cores. Dev builds keep line tables only, and dependencies carry no debug
information.

Two waves of Haiku reviewers classified 593 tests and scripts against the
timing baseline. Removed were tests that wait on timers or settle loops,
check layout positions or element presence that the types and `--check-ui`
already cover, repeat another test's path at a slower layer, replay recorded
evidence, or need a paired Mac, a phone or a live account and never ran in
the suite.

| Measure | Before | After |
| --- | --- | --- |
| Rust tests | 434 (1 failing, 6 ignored) | 347 (0 failing, 1 ignored) |
| Test scripts in `tests/` | 77 | 49 |
| `bin/check-*` scripts | 28 | 11 |
| Desktop test binary | 23.5 s | 10.7 s |
| Workspace `cargo test` | 31.9 s summed | 18.9 s wall |
| Scripts in `bin/test` (per-script baseline times) | 126 s | about 54 s |

The removed files can be restored from commit `20ef2c9`. Goal rows whose
evidence came from a removed runner read Stale in `bin/goal` until another
check covers them.

The baseline failure was a test bug. The desktop `click` helper clicked
while the Settings page slid back in, so a click meant for a provider's Edit
button landed on a harness button passing over it. It now lets animations
finish first.

The first full run on the Mac found one product bug and three portability
gaps. macOS reports file changes under a folder's real path, so a usage file
configured as `/var/...` changed as `/private/var/...` and its meter never
refreshed; the desktop watcher now matches both. An import test and a
recovery test compared `/var` with `/private/var` temp paths and now use
canonical paths. The two upstream port tests run under GNU `timeout`, which
only the Linux watcher has, so they are ignored elsewhere. The portable half
then passed on the Mac in 59 s: 344 passed, 3 ignored.

`bin/goal` read every bullet after the December 12 heading as a daily
workflow, so the December 13 requests broke its audit. It now stops at the
next heading.

## G13-models. Three model sources on one page, December 13

The sidebar's **Model scores** button opens a page, not a popup, and
intelligence and other neutral scores are muted gray; green marks only the
better of two compared numbers and red only errors. The page switches between
Artificial Analysis, Slopalytics and Hugging Face. Each source can be
filtered, ranked by any column and compared model against model, and every
number names its source and date. A number a source does not give reads
**not reported**, and those models are listed after the ranked ones.

Slopalytics has no API. P3 Code reads the data literal embedded in its page
script without running it, plus its public T3 Code usage file, and says so on
the page. Hugging Face publishes no overall intelligence score, so its page
ranks by providers, prices, speed, context, model card benchmarks and
downloads, and says that too. [Model rankings](model-rankings.md) lists every
address, format and field read. Copies are cached for six hours, read again
while the page stays open, and kept on screen with a red line when a later
read fails.

Merged at `77ab4df`, the full `bin/test` passed in 175 s: 407 Rust tests, 2
ignored, 0 failed, with the build limits holding (no more than three
compilers at once, and no memory or disk pressure on the desktop). The render
check wrote `slopalytics-page.png`, `huggingface-page.png` and
`huggingface-compare.png`, which show the switch, the source and date line,
gray scores and a comparison popup. Long notes in the comparison popup are
cut off at the box edge.

## A1-guide-thread-sidebar. Thread references, December 13

P3 Code now copies and opens thread references the way T3 Code does,
matched against T3's thread menu at upstream commit `dfe224e`. A thread link
reads `p3code://thread/WORKSPACE/ID`, where WORKSPACE is the store's random
`sync-id`, so a link opens only in the workspace that made it; a link to
another workspace or a deleted thread says so and opens nothing. Each sidebar
thread has a Thread actions button, named with the thread's title, and a
right-click menu with Copy reference and Copy link. Copy reference copies the
thread's latest linked pull request, or the thread link when there is none,
and confirms with "PR link copied" or "Thread copied". Ctrl Shift C copies the
open thread's reference, and F1 lists it. The menu waits for the workspace
identity to load, so it never offers a link nothing can open.

A link to a thread in this workspace pasted into a composer becomes a chip
with the thread's title and icon. Clicking it opens the thread, Backspace
removes it whole, and sent prompts and drafts carry it as `[title](link)`,
which a restored draft turns back into a chip. `p3code open LINK` and
`p3code tui LINK` open the thread a link names. In the terminal the
Conversations list shows each thread's pull request, Ctrl+R copies the
reference and Ctrl+L the link through OSC 52, and a pasted link becomes a
Markdown link with the thread's title.

Rune runtime tests with a memory clipboard copy both kinds of thread and
paste them back: a PR URL stays plain text, a thread link becomes one chip
sent as `[title](link)` ([test](../desktop/src/references/tests.rs)). Terminal
tests check the exact OSC 52 bytes ([test](../src/tui/picker/threads/tests.rs)).
Merged at `7120b00`, the full `bin/test` passed. Open: the mobile group parts
of this guide item; a system handler for `p3code://` (it changes MIME defaults
and would start a second window, so it waits for a decision); T3's Copy other
submenu, opening T3-format links from imported history, and Copy reference on
the iPhone. OSC 52 is checked byte for byte but not in a live terminal, Ctrl
Shift C through the key handler rather than a real window, and the chip's
screen reader name is the title alone, because Rune's inline pills have no
label hook at the pinned revision.

## G13-statistics. Usage statistics, December 13

Settings, Usage now matches T3 Code's Usage page at `dfe224ef`
(`UsagePage.tsx`, `UsageProviderChart.tsx`, `UsageModelDialog.tsx` and the
usage helpers). Its tabs are Limits, Cost and Tokens, in T3's order. Cost and
Tokens cover the past 24 hours or 7, 30 or 90 days (30 by default), bucketed
by local hour or day. The page shows the total with its thread count, each
provider's value and share, a chart of smooth lines that never dip below
zero, processed, cached and uncached input, output, the tokens by type, and a
breakdown by model or by day. Hovering the chart shows each provider's value
and the total for that period. Clicking a model opens its cost, tokens, cost
per million tokens, cache hit rate and tokens by type. The page reads the
store each time it opens and on refresh, and keeps the old figures dimmed
until the new ones arrive.

Every number is one a provider reported when its reply finished. Each reply
keeps a `reply_usage` row per model: uncached, cached and cache write input,
output with reasoning inside, and cost in millionths of a dollar only where
reported. Codex gives its turn total with no cost, Claude Code its per-model
usage and cost, and OpenCode its step reports, added up, with a zero cost
counted as unknown as in T3. A reply with no report keeps a row without
numbers, so the page counts it as not reported rather than zero. Where T3
estimates from its own price list, P3 Code keeps no prices and says the
number was not reported: Codex replies read Unpriced, Cache savings reads Not
reported with a tooltip saying why, and the Cost tab shows tokens by type
where T3 shows cost by type. Grok, Antigravity, Brainshell and custom
commands report no turn totals, and an info icon beside the total says how
many replies that leaves out.

Merged at `f96777d`, the full `bin/test` passed in 399 s with 425 Rust
tests, 2 ignored, 0 failed, and no memory or disk pressure on the desktop.
The render check
wrote `usage-tokens.png`, `usage-cost.png`, `usage-cost-week.png`,
`usage-day.png`, `usage-chart-hover.png`, `usage-model.png` and
`compact-usage.png` from a seeded month of Codex, Claude Code, OpenCode and
Brainshell replies. Open: history imported from T3 or run before this change
is not counted, because T3 reads each provider's own transcripts; cache
savings, cost by type and Codex costs need a price list; Brainshell's usage
event looks like a context reading rather than a turn's spend, and its
stripped binary could not confirm it, so nothing is counted; T3's Usage
shortcuts (C, T, L, Ctrl Shift 1 to 4), the remembered tab and period, the
per-model chart in the model panel and cost columns in the Tokens day
breakdown are not ported; and no live account has been checked, only the
fake harness in `tests/first_request.py` and unit tests.

## G1. Context handoff like T3 Code, December 13

A provider handoff now draws T3 Code's row (`HandoffRow` in its timeline
divider) in Rune and in the terminal. When you choose another account and
**Hand off**, the new branch shows a swap icon, **Context handoff pending**,
the model the conversation last used, an arrow and the model it moves to,
in work log sizes with model names in their provider's color. Choosing again
before you send moves the same row, choosing the provider it came from
(**Return to**) removes it, and a provider disabled in Settings shows no
pending row, as in T3's composer. Once a send carries the context, the row
reads **Context handoff** and names every model whose prompts the shared
messages hold, oldest first and comma separated. A failed send turns the
icon and label red until a later send gets an answer. Hovering or focusing
the label shows how many messages, KiB and files the send shared and after
how many failed sends; the endpoints are focusable and name their provider
and model. Same-provider model or effort changes show T3's short note under
the prompt instead. The terminal prints the row on one line with `failed`
in words.

The core records each prompt's provider, model and effort, and each
handoff's two sides, its state (pending, running, answered, failed or
stopped) and what the carrying send shared. Both tables are additive, so
the schema stays at version 4, and no provider session moves between
accounts. Rune runtime tests check the row's sizes, colors and wording, the
pending row toward an enabled provider only, and starting, moving and
cancelling a handoff from the picker (`desktop/src/handoff/tests.rs`).
Workspace tests check a sent row's models and a stopped send
(`tests/workspace.rs`). The render check wrote `handoff.png`,
`handoff-sent.png` and `handoff-failed.png`. On its own branch the full
`bin/test` passed with 416 Rust tests, 2 ignored, 0 failed. Merged at
`78af7ca`, it passed again with 463 Rust tests, 2 ignored, 0 failed. Open: the iPhone app shows no handoff row yet; in
the pure black theme a failed row turns white, because that palette's error
color is white (`src/appearance.rs`); and the row has not been checked
against a live provider switch on real accounts.

## A3. Agent workspace in Rust, December 13

The bundled agent-workspace was 466 lines of Bash over `hyprctl` and `jq`
(`integrations/workspace/bin/agent-ws`). It placed agent windows on the
agents' workspace, moved other programs' windows there, listed the running
coding agents and ran desks, each a Hyprland of an agent's own with its own
pointer, keys and screenshots. Every command now lives in
[`src/agent_workspace.rs`](../src/agent_workspace.rs) with the script's
output and exit statuses, and `p3code tool workspace` runs it from the CLI,
so the Bash copy is gone. Every program it starts goes through one host
trait and every `hyprctl` call through one function, so the tests answer
with fakes and never touch a real Hyprland session. Two behaviors changed
on purpose: when `hyprctl` itself fails, desk records are kept and the
command exits with `hyprctl`'s status where the script deleted them, and
`watch-window` starts `p3code tool workspace watch`. `integrations/run`
refuses `workspace` and points at the CLI, and the bundle check looks for
the desk configuration the CLI reads.

Twenty-six unit tests cover the commands and desks against a fake host
(`src/agent_workspace/tests/`). Three end-to-end tests run the CLI with a
cleared environment and only fakes on its search path: help, list and run,
errors and statuses matching the script, and `watch-window` starting the
CLI again (`tests/agent_workspace.rs`). Merged at `78af7ca`, the full `bin/test` passed in 217 s with 463 Rust
tests, 2 ignored, 0 failed, and no memory or disk pressure on the desktop. The
installed `~/.local/bin/agent-ws` that agents on this machine use is a
separate tool and was not changed. Open: no live desk was started, because
that opens a window, and porting the bundled agent-sync (Python) is the
other half of this row.

## T3 parity. Message buttons and new projects, December 13

Compared against T3 Code at `25673d88` (`MessageCopyButton.tsx`,
`TimelineUserMessageRow.tsx`, `TimelineAssistantRows.tsx`, `CommandPalette.tsx`).

- Message buttons use T3's ghost `xs` size: 24 tall, 28 wide, 8 radius, a 12
  icon, 2 apart. Copy shows an accent check after copying, as in T3.
- Prompts list Edit from here, then Copy. Replies list Copy, Fork, Quote, then
  Read aloud, below the reply instead of beside the provider name. The latest
  reply keeps its buttons visible. Older rows reveal theirs on hover.
- The new project panel lists New project, Local folder and Git URL as rows,
  each with T3's description, and previews `Creates <folder>/<name>` before
  creating anything.
- Checks: `cargo fmt --all --check`, workspace clippy with 0 warnings,
  `cargo test --workspace --no-fail-fast` passed, and `--check-render` wrote
  50 screens, including `turns.png` and the new `add-project.png`.
- Still different: T3 shows a timestamp in each row. P3 messages don't store
  one yet. T3 also adds projects from its command palette with a choice of
  environment. P3 uses its own panel.

## Actions. Release titles, December 13

The [release title test](release-titles.md) checked two conventions on eight
new titles twice. Local preview and direct replay each matched all 32 answers
without inference. The local model matched 28. In an earlier four-reply trial
only one reply qualified. The [raw results](../website/titles.json) include
that trial. Try [both formats](../website/index.html#title-demo).

In a separate [menu check](../website/title-choices.json), direct selection
and local model confirmation each matched 17 requests across branches,
filenames, identifiers and release titles. The model reported two output
tokens per digit. Each of the eight invalid title requests skipped inference.

The [installed Omarchy and Mac clients](installed-checks.json) passed the
[upgrade and rollback check](../tests/title_upgrade.py), a four-choice
terminal menu and [two-way skill exchange](paired-skills.json). Both used
temporary workspaces for [settings and draft recovery](installed-sync.json).
The Mac installation retains its local ad hoc signature. The
[effort picker](title-effort.json) preserved the draft and all ten stops.
The [interruption checks](title-workflows.json) recovered private drafts
twice in three editors. All five destination changes stopped delivery.
On Omarchy, Escape restored the follow-up while the same provider process
continued and finished once. Two simultaneous sends for the same revision
produced one delivery in each of 20 races per host, over local HTTP.
The four-pane check preserved a focused draft and scroll position during
concurrent streams. The [40 searches](installed-history.json) had a median
of 130.25 ms in the first group and 147.56 ms in the second.
The [earlier build](phone-agent-release/installed-checks.json) remains
the reference for the skill comparison, workflow and Rewind samples.

The [new checks](title-checks.json) passed 416 workspace tests, 24 integration
tests and six tests with separate fixtures. Both desktop builds rendered
45 scenes. All 26 Bend laws passed. The [new Rewind run](title-rewind.json)
checked 160 branches with two and 1,000 prior messages on both installed
hosts. The slowest group's p95 was 9.19 ms to terminal confirmation.

All [ten simulator checks](phone-recovery-checks.json) passed after the
schema change. The same gateway and CLI hashes were recorded before and
after the nine local simulator runs, including the general walkthrough.
The two paired tests used installed programs. The 35-agent tree kept the
other child running after Stop, and the draft test across three clients
left no messages or catalog entries. The physical phone remains blocked.

## A1 and C3. Follow agents on iPhone, December 13

The earlier simulator build showed five threads in a flat list. Two
child jobs were working, but the parent chat had no Agents control.
The [new view](delegation.md#on-iphone) connects each child to its
parent, keeps each chat's private draft and shows running and review
counts even when a group is closed. Open the child to check the active
turn and use Stop. The phone follows the same permission as the gateway.

The simulator check stopped the build check.
Its sibling kept the same turn and finished normally. With the group
closed, the running count dropped from two to one to zero. We added
32 more children, collapsed and expanded all 35, then reached the
oldest group in two swipes and recovered the draft in its nested chat.
The test used local processes in a temporary workspace on Omarchy.
The [site walkthrough](../website/index.html#phone-agents) uses the
three simulator captures from that run.

Review found that a change to view access left the earlier controls
visible, and the project list rebuilt a review index for each project.
The revised client removes control actions until a new connection and
groups a workspace in one pass. [Tests](../remote/phone/src/tests/agents.rs)
include a chain of 4,096 threads and 2,048 projects with two threads each.
The [timings](phone-agent-timings.json) measure the Rune view on desktop
CPUs. Expanding 256 threads took a median 5.12 ms on Omarchy and 3.46 ms
on the Mac. We have no physical iPhone latency measurement.

All [ten simulator scenarios](phone-agent-release/phone-recovery-checks.json) passed on
one phone build. In a separate walkthrough we edited and restored an
old reply across three pages, kept the draft, switched branches and
stopped a desktop turn. The three-client draft and agent tests used
installed gateways. The photo test ran against a debug gateway built
with the desktop client and CLI. The other local tests used the full
workspace build, including the phone crate. Building only the CLI and
gateway produced a third pair of hashes. Both [recorded build commands](../remote/README.md#reproduce-the-simulator-control-check)
reproduced the exact CLI and gateway hashes from their respective runs.

The [53 phone tests](phone-agent-checks.json) passed on Linux and
Apple Silicon. The workspace and integrations passed 434 Rust tests,
with six additional tests run separately. On the Mac, Xcode verified
the bundle and the development signature. The paired iPhone 14 Pro Max
still reported an unavailable tunnel. CoreDevice error 4016 prevented
verification of installation. Exercise physical touch, VoiceOver and
an authenticated parent and children on the phone after installation.

## A1-T11. Grok and the follow-up queue, December 13

On the installed Omarchy and Mac clients the [offline test](../tests/grok_tool_inputs.py)
repeated the same turns with ordinary tool updates and two kinds of
nested request. In all three cases, a tool without a final answer left
the next prompt paused across a terminal restart. Explicit resume sent
the prompt and saved the expected reply. The [four upstream reviews](upstream.md#four-t3-reviews-from-december-13)
remain open. The Grok change concerns an HTML preview.

In a [separate live check](grok-turn-checks.json) on Omarchy, Grok read
a temporary file and returned its exact contents in 8.88 seconds. After
file removal, the handoff preserved 42 messages and an earlier attachment.
Codex recovered an early label and the final answer in 6.17 seconds without
tools. The source thread stayed unchanged. This is one run per provider.
The original interruption remains unexplained. A live Mac test is open.

## Actions. Project rules and partial edits, December 13

The [installed release](phone-agent-release/installed-checks.json) distinguishes reformatting,
single values and general instructions when suggesting a project skill.
Check the added wording before approving. The model can choose the wrong
category. In a [separate replay](skill-output-replay.json) it asked for
the original words when converting a duration. The three answers were
correct, but that instruction was unnecessary. A proposal that copies a
short numeric result absent from the request now triggers a retry or rejection.

In the [six-project comparison](project-skills.md#what-changed-on-december-13),
the update used 7,376 input tokens for learned rules, down from 8,624.
It matched 66/72 answers, down from 68. Written instructions matched 52
on both builds. Both scored 34/36 across the three projects with partial
edits. The model followed the restored rule in 12/12 checks on the new build.
The two passes differed by four correct answers on the updated build.
The 95th percentile rose from 725 to 793 ms. The [release title trial](release-titles.md) follows up on four title misses.
Investigate the two credit misses. Test another model before generalizing the result.

The [updated clients](skill-output-checks.json) passed skill review,
insertion and Undo in the terminal on both hosts and in Rune on Omarchy.
The [paired clients](phone-agent-release/paired-skills.json) preserved local rules on conflict.
The [workflow checks](skill-output-workflows.json) repeated three-editor
draft recovery, five destination changes, live withdrawal and 40 phone send
races. The [160 measured Rewinds](skill-output-rewind.json) all preserved
both transcripts and caused no extra provider call. The highest group p95
was 8.492 ms. [Four-pane search](history-search.md#search-during-the-project-skill-comparison)
slowed during the model comparison. The group medians ranged from 264 to
291 ms, then 97 to 105 ms on the same binaries afterward. In a
[controlled repeat](history-search.md#four-panes-during-local-inference),
medians were 104 and 105 ms without added local inference, compared
with 170 and 184 ms during inference.

An [isolated query experiment](history-search.md#narrower-search-query-experiment)
passed all seven Rune search tests. In paired searches it was faster
on 29/40 targets without additional inference and 22/40 with inference.
Its p95 rose in two of the four pairs. The installed query is unchanged.

The first Brainshell run ended without the expected edit approval.
Denial left no file or outstanding permission on the repeat. On the iPhone
simulator, the first attempt failed to type before the keyboard was ready.
After a half-second focus delay, the [new pairing](skill-output-release/phone-recovery-checks.json)
preserved the private draft, both offline edits, removal, Undo and a newer
edit with no message or prompt sent. The paired physical iPhone still
showed an unavailable tunnel. Native Mac keyboard and physical phone
input remain open.

The [site](../website/index.html#skill-timing) passed 16 widths, keyboard
navigation and 348 chart checks. The local release accounts for 425
Rust tests plus six with separate setup and 26 Bend laws. All 45
reference screens per platform matched their respective prior renders.

## A1-T10 and F2. Rewind with the phone simulator and model running, December 13

The [browser release](rewind-latency.md#december-13-installed-release-under-load)
kept both transcripts exact and called no provider during Rewind. The
[new run](rewind-load.json) contains 800 measured terminal branches and
40 warmups across ten conditions. Both builds stayed below 100 ms at
p95. The highest group p95 was 10.779 ms during a simulator scenario.
The previous queue editor build also met the target on repeat. The two
earlier misses remain unexplained. The simulator separately verified
completed and active turns, an empty new branch, a paused original
follow-up and the unsent draft. Physical iPhone behavior remains open.

Run `bin/goal --benchmarks` for both sizes and both groups, including the
earlier misses. The checks reject missing requests,
overlapping intervals, stale scripts and inconsistent workload labels.
The installed Omarchy and Mac binaries passed `bin/request-results --installed`
with 82 learned counts and 82 skips each.
The three-device sync test ran again after
the goal command changed. The simulator retained its private draft.
After an interrupted connection, removal and Undo it agreed with both
installed clients on the final versions. The [sync record](skill-output-release/phone-recovery-checks.json)
shows zero messages and zero prompts.

## D1-L. Reversible activation and crash reports, December 13

The earlier [activation script](../bin/activate) failed eight of ten
rehearsals. Undo could remove a pre-existing shortcut or watcher and
replace a symlink. The new script tracks ownership and attempts rollback
on failed reloads. All [14 tests](activation-checks.json) passed with
local stand-ins for the session commands. The live desktop already showed
P3 Code on Super+Ctrl+Shift+A with the widget enabled and watcher active.
These checks left those settings in place.

Two applications reused PID 843 in a test. Clicking the first notification
opened the second report. The [installed adapter](../omarchy/crash/omarchy-notification-send)
now opens the recorded report by ID. The desktop test
opened both reports across a restart. Each saved repair draft matched the
right report and neither was sent. See [reproduction steps](crashes.md).
Still exercise the real system services on a clean Omarchy installation.

## D3. Wait for a browser decision, December 13

The previous `click` command returned `pending`. Agents can now call
`follow` with a link ID to [wait for review](browser-check.md). The
extension shows the destination and defaults to Deny. The agent can
withdraw a pending request while the server still answers pings.
Only an explicit approval can request navigation. Sharing then ends.

The [installed checks](browser-grant-checks.json) used a temporary Brave
profile and a local model on Omarchy. Qwen selected the changelog from
three labels. The [test provider](../tests/browser_grant.py) used MCP
from a P3 conversation. The test simulated keyboard review, counted one
visit and checked the saved reply. Denial, expiry, cancellation and a
changed link produced zero visits. One expiry took 45.003 seconds. Both
desktop installations passed 11 native host checks. The Linux installer
restored the previous proxy, host and extension after an interrupted
upgrade. The Mac passed signature, upgrade and rollback checks.

The workspace and integration suites passed 425 Rust tests. The six
separately configured checks use the same installed client builds as the
[desktop run](draft-restart-checks.json). Browser checks are additional.
The Mac still reported an unavailable physical iPhone tunnel (4016).

## E2. Withdraw a tool call while an MCP server starts, December 13

The installed Omarchy and Mac proxies both forwarded a withdrawn
request before the server could read its cancellation. With a full
queue, the cancellation could be dropped. The [proxy](../integrations/lazy/src/shim.rs)
now removes a matching queued request before dispatch. After dispatch
it passes the cancellation to the server. See the
[MCP cancellation rules](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation).

The [test](../integrations/lazy/tests/starting.py) holds initialization
until a rejected ping confirms that the proxy read the cancellation.
The [installed results](mcp-cancellation.json) cover both ordinary and
full queues. Withdrawing number 7 left text ID "7" and a simulated
denial for number 8 in order. Cancellation for live request 9 reached
the test server. Neither test used a privileged operation. Elevate
reported Guarded mode. Its live approval and cancellation paths remain open.

The [profile test](../integrations/lazy/tests/profiles.py) used two
temporary homes each for Codex, Claude and Grok on both computers.
Each pair started the local server twice, then served two distinct
cached lists without another start. Only the owner could read the files.
The [Linux updater](../bin/update-linux) replaced the bundled proxy,
preserving custom links and unmarked installations. The signed Mac
bundle passed the same proxy checks. Standalone callers, backup
restoration and retirement remain open.

## B3-drafts and A1-T10. Keep private edits through a crash, December 13

The [previous builds](escape-release-checks.json) saved drafts on a
normal exit. A forced quit brought back deleted text in one pane and
lost the new draft in another. The two-pane test
reopens both editors and types a suffix in the second. It also checks
the transcript, prompt catalog and local provider call log.

| Installed client | Both edits survived before | With autosave | After a blocked write |
| --- | --- | --- | --- |
| Omarchy desktop | No | Yes | Yes |
| Omarchy terminal | No | Yes | Yes |
| Mac terminal | No | Yes | Yes |

All [nine runs](draft-restarts.json) left the transcript, prompt catalog
and provider log empty. The last three temporarily replaced the session
file with a directory. Each client retried without more input.
The [timer](../src/session/drafts.rs) schedules a save after 400 ms of
quiet or two seconds of typing. A failed save schedules a five-second
retry. Edits since the last successful write can still be lost.

The desktop typing test observed saves at
20 and 30 characters, then no change to the file for 800 ms. We typed
a second draft during Undo and stopped the app 1,255 ms after pressing
Enter. After restart, the first prompt stayed paused and the new text
stayed in the editor. The session file had owner-only permissions.

The installed CLI, Rune desktop and gateway changed on both computers.
Both Omarchy watchers now run the installed CLI. The Mac installer kept
the existing Brave registration, which resolves to the installed host.
The [prior observations](escape-release/) remain available.

The [installed pair](browser-release-checks.json) passed 82 learned requests
and 82 skips per host. We repeated [40 simultaneous sends](phone-delivery.json),
[settings and project draft recovery](browser-release/installed-sync.json) and
[skill transfer in both directions](browser-release/paired-skills.json). The simulator
and both hosts agreed on [offline edits, deletion and Undo](browser-release/phone-recovery-checks.json).
The Mac still reported an unavailable physical iPhone tunnel, error 4016.
Physical touch and native Mac desktop input remain open.

The two groups of 20 [searches](browser-release/installed-history.json) in four
streaming panes had medians of 97.75 and 103.48 ms. The [test record](draft-restart-checks.json)
includes 401 workspace tests, 24 integration tests and six tests
with separate setup. Both Bend verdicts passed. The 45 desktop
frames on each host matched that host's previous build. The draft
chart initially overlapped at 320 pixels. After the fix the site
passed 16 widths, keyboard navigation and 340 chart value checks.

## A1-T10 and A1-guide-keybindings. Repeated Escape, December 13

In the previous Omarchy desktop and both terminals, the first Escape
took back a queued follow-up. The next Escape stopped the original
provider, even though the restored text was in the composer. The
[paired runs](escape-release/escape-draft.json) used the same local provider in
disposable projects. It wrote its process ID as it worked and waited
for permission from the test to finish the original response.

| Client | Original reply finished before | Finished after | Separate stop control tested |
| --- | --- | --- | --- |
| Omarchy desktop | No | Yes | Stop with an open draft |
| Omarchy terminal | No | Yes | Ctrl+C with just a file |
| Mac terminal | No | Yes | Ctrl+C with just a file |

Each updated client kept the same provider process, with one request
and no withdrawn text in the input or transcript. Find, the model
picker and Help each closed without interrupting the Omarchy reply.
Escape in an empty composer still stopped the turn on all three clients.
The desktop test also checked the saved
text after quitting. The terminal test did
the same with a pending attachment. The first Mac test blocked on its
final redraw. The harness now reads the terminal until the process exits.
The previous Mac executable reproduced the failure with this change.

The [new release](escape-release-checks.json) replaced the CLI and desktop
on both computers. The gateway, inference engine and iPhone binaries
stayed the same. The [prior release](phone-queue-release-checks.json)
and its [observations](phone-queue-release/) are separate. The updater
deferred a busy upstream review. Both watchers subsequently matched
the new CLI. No review decision changed.

The [desktop restarts](escape-release/desktop-recovery.json), [five destination changes](escape-release/first-send.json),
[40 simultaneous phone sends](escape-release/phone-delivery.json), [device sync](escape-release/installed-sync.json),
[three-client drafts](escape-recovery-checks.json) and [two-way skill transfer](escape-release/paired-skills.json)
passed again. Both computers ran the installed request suite. Forty
four-pane [history searches](escape-release/installed-history.json) on Omarchy gave
group medians of 121.72 and 122.75 ms. The Mac ran 27 queue and
14 model and picker tests. Native Mac keyboard input, the physical iPhone
and keyboard focus across the other clients remain open.

The [release checks](escape-checks.json) cover 399 Rust workspace cases,
24 integration cases and six separately configured tests. Both Bend
verdicts passed. All 45 desktop captures on each platform matched the
prior build on that platform. The first full run exposed a reused file
variable in the goal test. The next left an extra trial result in a
temporary directory. Both test issues were fixed and `bin/test` passed
from the start. The [site](../website/index.html#undo-example) passed
`bin/check-website-ui` with two presses, 16 layout widths and all 337
chart values checked. The local site has not been published.

## A1-upstream. Background services after a Linux update, December 13

Both active watchers on strixy were running earlier, deleted executables.
The command on disk was newer. The [installer](../bin/install) and
[update package](../bin/update-linux) now check the actual running
executable and [refresh idle watchers](../bin/refresh-watchers). An
active review, approved port job, pull request poll or failure poll
defers its refresh. Custom and inactive services stay untouched.

The first live refresh held the locks through startup. Both new services
deferred their first read. The revised helper releases the locks on exit
of the retiring process. Reinstalling the same CLI on strixy started all
four polls in the first second without a lock error. Both processes
matched the installed binary. A second invocation left them running.
The [checksums](watcher-checks.json) cover 327 unchanged reviews, including
their decisions. Two more T3 reviews arrived with the current product
name. All 329 were ready. No port was authorized or published.

`bin/check-update` passed two upgrades in a disposable home, command
collision protection and the [watcher tests](../tests/watchers.py).
`python3 -B tests/upstream.py ~/.local/bin/p3code` passed both feeds,
restart, independent catch-up, retry, duplicate suppression and inert
review output. ShellCheck passed on both install paths and packaging.

### Which changes to consider

The [paired replay](upstream.md#checking-a-recommendation-against-the-clients)
uses the same 16 saved public commit samples with and without local
client details. The original instructions suggested adapting 14. The
candidate suggested adapting six. Recommendation counts are not scores.
Eight cases were held back. The candidate still changed the target of a
machine-label fix and made a claim about every client based on a partial
screen list. Test exact local targets and explicit uncertainty on another
set before shipping it. The experiment did not alter live instructions.

- Skip the [T3 iOS terminal patch](https://github.com/pingdotgg/t3code/commit/af958dc882ab853edbd8d7ef4d4a723d6eedc303). A future terminal should keep soft-wrapped URLs intact and preserve deliberate newlines.
- Inspect the exact target of [T3 machine-name direction](https://github.com/pingdotgg/t3code/commit/3c7cb963a73ec0cdcde56a443181a7efbc37289b). The paired access list shows a grant ID. A different label cannot establish that this fix applies.
- Defer [T3 transcription model removal](https://github.com/pingdotgg/t3code/commit/fc9d1b57cf517bac7375d82b9d6fffec1985aef0) until there is a matching phone model manager. Verify that an active dictation session keeps its model.
- Skip [Herdr preview documentation](https://github.com/herdrdev/herdr/commit/fc0f99a5c54e40e60270c4f91c20ebaef03bb924). The sample changes release documentation.

## A1-T10, B3 and D2. Phone drafts after another device sends, December 13

In the [previous simulator build](first-send-phone-checks.json), a desktop
message arrived while the phone counted down to a queued upload. The
gateway rejected the old request correctly. After pairing again the
[phone](../website/images/queue-before.png) offered **Queue** and
**Resume**, even though both hit the same conflict. A separate draft
occupied the editor. Taking back one follow-up could still leave the
others blocking delivery.

The [composer](phone-composer.md#when-another-device-sends-first) now
offers **Review** and **Send draft** when the queue no longer matches
the chat. Only the message in the editor can start a new countdown.
The other messages keep their original destination and stay paused.
A late upload receipt must match both the text and the ordered files
before clearing a draft.

In the [new check](phone-queue-checks.json), the first conflict left
the host with zero phone prompts and zero attachments. We restarted
the app, paired again, canceled and sent a separate draft, then took
back one message and sent both JPEGs once. The second follow-up was
still available on the phone. Three Rust regressions failed on the old
code. All 44 phone tests passed on Linux and Apple Silicon.

The three-client test used temporary projects
with the installed CLI and gateway on Omarchy, the installed Mac CLI
and the iOS 27.2 simulator. A draft saved from the phone reached the
Mac. Both computers edited it while disconnected. The first sync
failed during a database write. After a route change and fresh pairing,
the simulator showed both edits. Removal on the Mac left one version,
Undo restored both, and a later edit survived a competing deletion.
The phone reopened the list after each change. A private message
survived without appearing in the transcript or prompt catalog.

The [site](../website/index.html#phone-queue) compares three captures
from the two builds. The link, screenshot controls and keyboard navigation
passed at 320, 390 and 1390 pixels. `bin/test` passed 399 workspace and
24 integration cases. The six separate passes, 45 renders on each
computer and 27 Mac desktop queue tests come from the unchanged builds
in the [earlier record](first-send-checks.json). Both machines passed
`bin/request-results --installed` again.

The [phone record](phone-queue-recovery-checks.json) covers nine focused
simulator checks and the combined conversation test. The latter also
verified provider readings, full prompt search, edits, delegation and
cancellation. The first long batch stopped during the draft check. A
retry started before the app was ready. All remaining checks passed
from the pairing screen.

Xcode verified the new unsigned bundle and the development signature.
The paired iPhone still reported CoreDevice error 4016 during installation
and the separate inventory check. Installation, launch, camera pairing,
touch, physical keyboard input and network handoff remain open.

## A1-T10. First sends after a destination change, December 13

In the [previous build](revision-release-checks.json), changing an
account's configuration during the three-second countdown sent the first
message to the replacement connection. This also happened with **Send now**.
Queued follow-ups already checked the destination.

The [terminal](../src/tui/hold.rs) and [Rune worker](../desktop/src/worker.rs)
now remember a fingerprint of the destination and most recent turn.
The [store](../src/run.rs) checks both inside the transaction that saves
the prompt. [Organizer requests](../src/organize/agent.rs) check the
selected account before reading any thread titles for the proposal.
Resending on a branch uses the same preparation as a first message.
An unsent draft never resumes a countdown after restart.

The test changes the arguments of a disposable
provider without changing its name. Both terminals test timer expiry
and Send now with a staged attachment whose source has been removed.
The installed Rune desktop on Omarchy tests timer expiry. The
[five cases](first-send.json) each produced a provider call, a prompt and
two messages [before the fix](first-send-before.png). The updated clients
[restored the draft](first-send-restored.png) in every case with zero calls,
prompts or messages. These tests cover changes after the countdown starts.
They cannot recall a message already delivered to a provider.

All 27 [Rune outbox tests](../desktop/src/outbox/tests.rs) passed on both
computers. New cases cover a competing turn with a second draft, a
changed organizer destination and an explicit retry. The Mac used the
Rune test runtime and a terminal. Native keyboard and display checks
and the physical iPhone workflow remain open.

The [paired builds](phone-queue-release-checks.json) passed the 164 count requests,
two-way project skill transfer and [settings and draft recovery](phone-queue-release/installed-sync.json)
in temporary profiles. The [40 loopback races](phone-queue-release/phone-delivery.json)
accepted one message each. Median times to acknowledge storage were
2.925 ms on Omarchy and 4.745 ms on the Mac. The
[two search groups](phone-queue-release/installed-history.json) measured 96.19 and 96.01 ms
at the median with four active streams. Host load varied across builds.

The first local Brainshell run did not produce an approval request for
the test edit. The harness stopped before reaching the Rune case.
Two further runs of `bin/check-brainshell ~/.local/bin/p3code --desktop --analysis`
verified denial, no file or pending approval, cancellation, recovery,
fresh reads, the organizer draft and the selected local model in Rune.
The first run did not establish why the request was missing. The
[suite record](first-send-checks.json) includes each attempt.

`bin/test` passed with 396 workspace and 24 integration Rust tests.
All six separately configured Rust cases passed, for 426 distinct cases.
`bin/goal --benchmarks` and the negative tests in `tests/goal.py`
passed. Both installations rendered 45 screens. `bin/check-website-ui`
matched 335 chart values, the Rust totals and 26 Bend laws. It checked
16 widths and the new [destination chart](../website/index.html#destination-timing)
at mobile and desktop sizes. This is a local website check.

For A1-T10, next exercise an incoming turn during an iPhone countdown and
check restart recovery for both drafts. The Mac still reports a paired
phone with an unavailable tunnel. An app inventory query at 06:11 Pacific
returned CoreDevice error 4016. The installed phone build remains unknown.

## Actions. Review a revised convention, December 13

A proposal in the fourth local run copied the entire seconds rule and
put the new minutes and seconds rule behind a condition. Adding stronger
wording to the generation prompt reproduced the copy. Rebuilding from
the new example alone produced all three expected duration answers.

On that evidence, the [skill generator](../src/brain/skills/model.rs)
now uses its single retry when the first proposal begins with the whole
previous rule, ends that rule with sentence punctuation and appends text
after a space. The second request omits the previous text. Both the old
and proposed versions remain visible for approval. A completely
unchanged rule still fails validation. The [two-provider test](../tests/project_skills.py)
covers a copied rule with an exception, an independently confirmed addition,
discard, a stale proposal, approval and rollback. A paraphrased conflict
can still slip through. Review the proposed text before saving.

The [replay](skill-revision.json) uses the same two recorded proposals
and the same local Qwen model on Omarchy. Each build requires explicit
approval before the three held-out requests. Both restored the prior rule
on Undo. The original build matched zero answers. The revised build
retried once and matched all three. [Reproduction steps](project-skills.md#replay-a-conflicting-revision)
keep this controlled check separate from fresh model trials.

In the [fifth fresh run](../website/skill-transfer-fifth.json), the model
generated all six proposals on the first try. All six duration answers
and six support routing codes matched. Four of the six release titles
missed. Written instructions matched 16 of 18 requests with 1,337 input
tokens. Approved skills matched 14 of 18 with 2,342. This run did not
trigger the new retry and cannot measure its effect.

The [skill revision builds](revision-release-checks.json) passed the Actions replay
on Omarchy and macOS with 82 learned counts and 82 skips on each.
The Mac passed the disposable upgrade, rollback, native host check,
14 picker and model tests, and the installation and launch checks.
Both computers rendered 45 screens. On Omarchy, all ten positions
in the [effort picker](revision-release/effort-live.json) matched and the
[three restarts and active-turn check](revision-release/desktop-recovery.json) passed.
The [40 loopback races](revision-release/phone-delivery.json) yielded one provider call
each. Median time to acknowledge the saved message was 5.744 ms on
Omarchy and 6.266 ms on macOS.

[History search](revision-history.json) on Omarchy ran 20 queries in
each of two groups after compilation. Median times were 157.64 and
168.47 ms. The first query took 122.74 and 116.05 ms. The same query
took 467 ms in a separate run while a compiler was active. These are
independent observations under different loads.

The [Mac and Omarchy sync tests](revision-sync.json) used disposable
profiles over two SSH forwards on one LAN. Settings recovered in
174.437 ms after an interrupted transaction and route change. Drafts
recovered in 119.771 ms. Each is a single recovery. Both offline
edits survived, a stale write failed, and deleting and restoring a
draft left the prompt catalog empty. Use
`python3 -B tests/paired_recovery.py mac` and repeat with `--drafts`
before the SSH alias. `bin/check-device-sync mac` verified eight skill
directories, 13 MCP configurations, conflict recovery and a second
sync with no changes. These tests used temporary configuration files.
WAN and signed-in client checks remain open.

The [test record](revision-checks.json) ties the builds to 393 workspace
tests, 24 integration tests and six Rust tests run separately.
`bin/test` passed. `bin/check-website-ui` verified 333 chart values,
423 Rust tests and 26 Bend laws. The site passed 16 viewport widths,
keyboard checks, the interactive lesson, Undo, and the WebGL and software
versions of Boo. No website was published.

For the [phone package at the time](first-send-phone-checks.json), Xcode
returned details for the paired phone but could not list installed apps.
The tunnel was unavailable and the inventory request returned CoreDevice
error 4016. No Apple USB device was attached to Omarchy. The earlier
installation entry from December 12 applies to an older build.

## C4-plans. Discovering OpenCode variants, December 13

The catalog test starts the installed
OpenCode v2.5.1 in a private network with two connections. Both expose
a model named Neon. The Rune picker found `low` and `high` on `local/neon`
and `careful` and `very-quick` on `lab/neon`. Selecting `very-quick` kept
the unsent draft and created no message. An explicit turn reached the
loopback server with the selected variant. The server saw one assistant
request. Title generation is counted separately.

[Picker tests](../desktop/src/models/tests.rs) also check the preset menu
and a refresh that reorders or removes the pending option. Variant names
carry no benchmark score. The picker uses the installed client's list
of available models and requests details only when the user opens the
relevant controls. It retries a cold, empty response twice. On the first
probe the service returned zero records and then 15 records.

This covers two connections within one installation. C1 remains open.
In a separate probe with disposable account folders, the second home
timed out while requesting metadata. Running each API request with
`--standalone` returned an empty catalog. Separate OpenCode account
folders remain unavailable. No login files were copied.

The [catalog test record](catalog-checks.json) accounts for 393 workspace
tests, 24 integration tests and six separately exercised tests. Both
desktops rendered 45 screens. The Mac ran 12 model tests and two picker
tests, plus a disposable upgrade and rollback before installation.
`bin/test` and `bin/goal --benchmarks` passed. `bin/check-website-ui`
checked 330 chart values, 423 Rust tests and 26 Bend laws, then ran
the interactive site at widths of 320, 390 and 1390 pixels. Three interrupted
desktop sends recovered every draft. Withdrawing a follow-up preserved
the live process and kept the draft out of the prompt catalog.
The [effort sequence](catalog-release/effort-live.json) matched all ten positions.

On Omarchy and the Mac, the [catalog builds](catalog-release-checks.json)
passed `bin/request-results --installed`, including 82 learned counts
and 82 skips. The extended replay checked 35 failed inputs per host.
A separate paired skill transfer preserved the approved text on conflict. Run `bin/bench-choices` and
`bin/retry-results` for the prediction and retry measurements. Both
hosts produced the same 615 scored predictions as their prior builds.
Earlier samples are [archived by build](effort-release/).

[Phone delivery](catalog-phone-delivery.json) produced exactly one saved prompt
and one provider call in each of 40 races. The median acknowledgement
took 11.867 ms on Omarchy and 6.346 ms on macOS, up from 8.995 and
6.195 ms in the [earlier sample](effort-phone-delivery.json). The hosts
were running other tasks. These runs do not isolate the effect of the
code change. At 05:19 PST Xcode still listed the paired iPhone with
Developer Mode enabled and its device tunnel unavailable.

The [fourth skill run](../website/skill-transfer-fourth.json) got 1 of
18 answers right from bare requests, 16 with written rules and 13 with
approved skills. The duration revision kept seconds as the default and
required another instruction to get minutes and seconds. All three
unseen requests after the update used the old format. The full results
are in [Project skills](project-skills.md#reproduce-the-checks).

## C4-plans. Selecting a model without sending the draft, December 13

The [reference video](https://x.com/AdamHoltererer/status/2131809664442761236/video/1)
shows the thumb between stops, the composer previewing the closest stop,
Up moving to Fable High and Down returning to Astra Ultra. The video also
shows six editable rows. The desktop uses a 478 point panel, keeps the
black theme and pink accent, and lets the user choose a different set of
stops. The sample names illustrate the interaction. They do not establish
model availability. The clip stays outside the repository.

A fresh score can now update suggestions in an open picker. A drag keeps
its original targets. Releasing the thumb checks the selected suggestion
and the saved list again. Escape abandons the preview. The header shows
an exact Intelligence Index when available, with the source on hover.
[Model tests](../desktop/src/models/tests.rs) cover late scores, quota
exhaustion, unsent drafts, pointer position, Escape and all four arrows.

The [live sequence](effort-release/effort-live.json) started on Astra High in a private
Omarchy desk. The [previous build](phone-release-checks.json) went to
Medium on the first Down press. All ten positions then differed from the
expected sequence. The [effort build](effort-release-checks.json) matched
all ten, including both endpoints. These positions depend on earlier
keys. Both runs preserved the draft with zero messages and provider
calls. Repeat with Pillow installed and an unused output directory.

```sh
python3 -B tests/effort_desktop.py ~/.local/bin/p3code ~/.local/bin/omarchycode-desktop /tmp/p3-effort
```

The six choices use isolated Codex, Antigravity and Claude commands.
An earlier fixture used an unqualified OpenCode model ID, then tried a
separate effort on a qualified ID. Both failed. The six choices test
interaction. They establish neither a pixel match nor model availability.

The OpenCode check used the installed
v2.5.1 CLI and a local model fixture. The desktop sent the right native
ID but labeled High as Default. The new picker shows the suffix and
offers variants saved against that model. Selecting High and Low in
separate private desks left the draft intact. After closing each window,
an explicit CLI send from the same thread reached the loopback server
with the selected value. Each run also sent a Low request to name the
conversation. This verifies routing. It measures no model intelligence.
The [catalog check](#c4-plans-discovering-opencode-variants-december-13) covers discovery in the next build.
Plan costs still depend on user fees and supported T3 usage reports.
No outside opinions were inferred.

The [test record](effort-checks.json) includes 389 workspace tests, 24
integration tests and five separate tests. `bin/test` and
`bin/check-website-ui` passed. The site matched 327 chart values,
418 Rust tests and 26 laws. Browser runs at 320, 390 and 1390 pixels
covered draft recovery and the Actions lesson. Both desktops rendered
45 screens. The Mac passed ten model tests, a disposable upgrade,
collision and rollback checks, and the `P3 Code.app` launch check. The physical
bundle remains Tasto.app for compatibility. The existing browser host
stayed in place. On both installations `bin/request-results --installed`
checked the four binaries and replayed 82 learned requests and 82 skips.
The [effort release restart checks](effort-release/desktop-recovery.json) recovered three
drafts and left a running provider process intact when Escape withdrew
its follow-up. The [older comparison](countdown-recovery.json) retains
the exact builds originally measured. At 05:05 PST, the Mac still listed
a paired iPhone with Developer Mode enabled and the device tunnel
unavailable. OpenAir offers file transfer to this phone. Installation
and a physical sync test remain open.

Two Brainshell runs failed before the final pass. One timed out waiting for
a read during cancellation. Another saw no request to edit proof.txt. The
denied write passed in isolation and the unchanged full check passed on
retry. The cause of the intermittent failure is still unknown.

## A1-T10, B3-drafts and D2. A phone send interrupted by another client, December 13

Four [regressions](../remote/phone/src/tests/send_recovery.rs) failed
before the fix. A timer could start after a failed save. A message could
go to a changed conversation. A late tap could send a replacement draft.
A failed write during withdrawal could lose the follow-up.

The [phone composer](phone-composer.md) now saves before starting the
timer and before dispatch. Taking a message back moves the draft and
attachment references in the same write as the queue. The migration
checks the replacement against both old files before removing either.
The gateway checks the thread revision and provider configuration
inside the transaction that saves the prompt.

[Seven simulator scenarios](first-send-phone-checks.json) passed. One
started a desktop turn while a phone message was counting down. Refresh
kept the phone draft. Closing the app during the next countdown and
pairing again left the draft unsent after the original deadline.
**Send now** added it once. The other tests cover project conflicts,
offline recovery, queue edits, photos, Rewind and tool review.
The combined `bin/check-phone` walkthrough also passed. It checked
usage, resets, paging, edits and history, catalog search and reuse,
delegation, stopping from both clients, restoring a draft and disconnect.
The simulator used disposable projects and a loopback gateway.
The file test used the gateway built alongside the desktop. Its hash
is recorded separately.

[Two independent gateways](../tests/phone_delivery.py) received different
messages for the same revision. Each of [40 races](effort-phone-delivery.json)
produced one provider call and one saved prompt. Replaying the winning
request after losing its receipt never created a duplicate. Both installed
hosts rejected old revisions and changed provider settings. On Omarchy
the median time to acknowledge the winner was 8.995 ms. On Mac it was
6.195 ms. These are loopback measurements from request to receipt. They
exclude the three-second countdown, model reply and phone network.

The Mac checked the device bundle and verified its development signature.
Xcode listed the iPhone 14 Pro Max as paired with Developer Mode enabled.
Its connection tunnel was unavailable and installation failed with
CoreDevice error 4016. Confirm installation in the device inventory before
testing actual camera pairing, touch, keyboard, Wi-Fi and cellular recovery.

The [site demo](../website/index.html#undo-example) keeps a scripted
reply running during Undo and shows Rewind after delivery. The browser
check verified the keyboard, countdown, closing the example and a late
release at 320, 390 and 1390 pixels. The [earlier phone record](phone-previous-checks.json)
and [previous desktop release](countdown-release-checks.json) remain
available for comparison.

`bin/test` passed. The [test record](phone-send-checks.json) covers 384
workspace tests including 41 phone tests, 24 integration tests and five
separate passes with a local model or isolated provider profiles. Both
Bend files passed. `bin/check-website-ui` checked 327 chart values and
both site pages. The installed Mac and Linux programs passed
`bin/request-results --installed` again. Their hashes match the prior
release, so the record retains its 45 desktop renders per platform.
The new phone test runs on every `bin/test` and the goal report checks
the timings, outcomes and build hashes in the recorded trials.

## A1-T10. Recover a send after a crash, December 13

The [installed desktop and terminal](installed-checks.json) save a private
copy before starting the three-second countdown. A restart restores the
draft or a paused follow-up. If you keep typing in Rune and then undo,
the earlier text, files and quotes stay separate above the new draft.
A failed session write cancels the send. Keep the window open to copy or
retry that draft.

[Six trials](countdown-recovery.json) alternated the previous and current
desktop builds in private Omarchy sessions. The [test](../tests/countdown_desktop.py)
terminated its own process 868 to 952 ms after Enter, reopened the workspace
and waited through the original deadline. The previous build recovered
zero of three drafts. The new build recovered all three. No provider calls
or messages appeared in any trial. These observations cover the countdown.
A crash between release and the first transcript write remains untested.
After a provider sees the prompt, Rewind creates a clean branch. It cannot
recall a request or reverse an external change.

A separate keyboard test sent a request
to a local provider in the installed desktop. While the provider worked,
the test queued a follow-up and pressed Escape. The same process kept
working and finished once. The [result](../website/countdown.json) shows
one call and two messages. The withdrawn text returned to the composer
and stayed out of the prompt catalog.

All 24 queue tests passed on Omarchy and on the Mac. The [new cases](../desktop/src/outbox/tests/countdown.rs)
cover late pointer releases, two concurrent countdowns, a full queue,
whitespace with files, separate drafts and recovery after a failed write.
The Mac also passed the Escape, handoff and rewind tests in Rune.
The first two-pane test clicked mid-animation and missed the button.
It now waits for layout and verifies that only the selected timer ended.
[Terminal tests](../tests/terminal.py) on both machines recovered an
attachment after its source file was deleted. Write failures before
countdown, on a second Enter and at timeout left the draft editable.

The [test record](countdown-checks.json) accounts for 375 Rust workspace
tests, 24 integration tests and five additional tests run with separate
fixtures. `bin/test` passed, including both Bend proof files.

The Mac upgrade rehearsal tested backup, rollback and the browser host in
a temporary home. Both installations rendered 45 samples. [Settings and
project drafts](countdown-sync.json) and [approved skills](paired-skills.json)
passed in both directions. The private hub test converged across eight
skill folders and thirteen MCP configurations. The Mac listed the physical
iPhone as paired but its connection was unavailable. The phone tests in
this run used the Rust client harness.

A [third local model run](../website/skill-transfer-third.json) followed
a timeout on the first attempt. It matched 14 of 18 answers with learned
skills, 16 with written rules and one with the request alone. Three skill
misses added bold text. The [earlier builds](skill-release-checks.json)
and their [test record](skill-checks.json) remain separate.

The local site shows the three skill runs and the [restart trials](../website/countdown.json).
The initial 320 px check found clipped series labels. Moving the bars below
their labels fixed the layout. `bin/check-website-ui` passed at 16 widths.
The offline check verified 323 chart values and 26 Bend laws. The site
has not been deployed.

## Actions. Learn a project rule, December 13

A reply that follows a new rule can now teach the next thread. Open
**Actions → Skills** and choose **Suggest a skill** or **Improve**. Read
the instructions, save or discard them, then choose **Add to draft** in
a new thread for the same folder. The provider sees them only if you send
the draft. [The guide](project-skills.md) also covers terminal and CLI use.

The desktop check saved a release
title convention, inserted it above an existing draft and undid the
insertion. The saved session contained the original draft and the
provider received just the teaching request. In the terminal the first
restart check found that a saved multiline skill looked blank because
only the last line was visible. The composer now shows up to ten rows
and marks truncated text. The [terminal test](../tests/terminal_learning.py)
starts a second process and looks for the actual rule on screen.

In early tests, a local model returned unusable JSON, copied an issue
identifier, repeated the old routing rule and answered `70` when the
project required `70s`. P3 now requests structured output. It rejects
literal copies of longer examples and some ticket identifiers. On an
invalid proposal it tries once more, omitting the older text, and flags
the replacement for review. A user still has to check privacy and
correctness. A [fixture](../tests/project_skills.py) tests stale answers,
concurrent skill edits, consent, disabled recording and revision rollback.

The [live test](../tests/skill_transfer.py) used two profiles of
`qwen4-35b-a3b-geode-q4i` on Omarchy. Each profile ran in the same project
folder, with a fresh thread for each request. Each project changed its
convention once. Both runs required a correction to the first duration
example. We kept every unseen answer. The terminal display fix separates
the two builds. The skill logic stayed the same.

| Exact answers on 18 requests | Request only | Written rule | Learned skill | Followed restored rule |
| --- | ---: | ---: | ---: | ---: |
| [First run](../website/skill-transfer-first.json) | 1 | 16 | 15 | 2 of 3 |
| [Second run](../website/skill-transfer.json) | 1 | 14 | 16 | 3 of 3 |

All six rollbacks restored the right text. The learned rule missed two
titles on the installed CLI. For instance, the model replied `Resolve
paths for MAC-306` where the project required `Resolve paths (MAC-306)`.
With the learned rule the 18 calls used 2,156 input tokens against 1,337
with written instructions. Generating six proposals cost another 2,615
input and 510 output tokens in seven calls. Under concurrent build load,
median elapsed time for learned requests was 1,423 ms, including a
median 36 ms to fetch the rule. Written requests took 1,377 ms.
`bin/skill-results` recomputes both runs. These small trials give no
basis for a general speed or accuracy advantage over written instructions.

The [installed builds](installed-checks.json) on Omarchy and macOS both
passed `bin/request-results --installed`, including the two-profile
skill test and the terminal restart. We used the existing local Mac
signing method and preserved the previous browser host. The
[paired skill check](../tests/paired_skills.py) exchanged synthetic
exports over SSH in both directions twice. Each receiving project
staged the new rule, refused a mismatched channel, recognized the
duplicate and kept its approved text when the next import conflicted.
[The readback](paired-skills.json) recorded no inference or provider
calls on the receiving side. This exercises explicit transfer. Automatic
cross-device merging of these project rules remains open.

`bin/check-device-sync mac` separately checked eight skill directories
and thirteen MCP configurations in disposable profiles. The [paired
recovery test](skill-sync.json) ran again after the database change,
including the fallback route, concurrent edits and draft rollback.
The Mac listed the physical iPhone 14 Pro Max as paired with Developer
Mode enabled. The Xcode tunnel was unavailable. This desktop release
does not establish an updated physical phone installation.

[The test record](skill-checks.json) counts 365 workspace and 24
integration tests under `bin/test`. The other five passed with their
required isolated profiles or local model. Both desktops rendered 45
samples. The website tests compare both sets of
skill bars with the individual answers and check the layout at 16 widths.
The site files are local. This record makes no deployment claim.

## Actions. Correct a failed count, December 13

A missing file used to leave the same count selected on the next request,
even after two failed runs. Now the request stays available for review
and a separate retry. Changing the file name in Rune lets you update the
draft first. Undo restores the original question. The desktop
test changed `lost.txt` to `c.txt`,
undid and redid that change and ran the new count. Rune displayed four
lines. The conversation retained its four teaching messages. The
provider fixture saw just the two initial calls.

The [failure tests](../tests/action_failures.py) exercise rephrasing, old
menus, separate conversations, learning controls and retention. A
[deliberately wrong answer](../tests/brain.py) failed verification. The
[recorded trials](action-retry-checks.json) use five empty projects per
machine. Each project learns seven counts from 14 examples. All 35
missing files or input pairs on each host triggered review. After we
provided the files, every retry and later replay returned the correct
answer. No additional model calls ran. Learning more general repairs
from new projects remains open.

The first implementation added 2.82 ms to the median time for a
successful pick in [one Omarchy comparison](retry-first-paired.json).
It opened the local database separately to read the thread and its
failure history and to clear an empty failure record. P3 now reads
them together while holding the thread lock. It removes a failure
only when a matching one exists. It still checks the file contents.

[Three comparisons with the prior release](../website/retry-paired.json) used both
orders on the same 164 scripted requests. All results agreed. Median
execution went from 18.178 to 17.274 ms across 492 counts per build.
The 95th percentile went from 23.504 to 22.573 ms overall. It rose
from 24.064 to 25.305 ms in the first trial. The new build was faster
on 300 of 492 executions and 680 of 984 selections. Timings include
CLI startup, local storage and engine work. They describe this machine
and these fixtures. `bin/retry-results` recomputes the figures, including
the [comparison with the first repair build](retry-tuned-paired.json).
The [reproduction instructions](action-language.md#fix-a-failed-count)
use empty workspaces and a shared engine.

A separate [repeat with the packaged command](retry-repeat.json)
kept the same inputs, decisions and build hashes. It ran faster on 349
of 492 counts. Median execution went from 19.027 to 18.140 ms and the
95th percentile from 22.407 to 21.884 ms. The website keeps the first
three trials separate from this repeat.

Both [installed releases](installed-checks.json) passed the 164 count
requests, branch rules, context transfer, simulated Grok failures and
the [paired settings and drafts trial](retry-sync.json). The Mac
rehearsal covered installation, migration, backup and rollback. The
[interactive lesson](../website/docs.html#example) passed file rename,
failure, retry, Undo and Redo at 320, 390 and 1390 pixels. The browser
test checked the timing chart at 390 and 1390 pixels.

`bin/test` passed 364 Rust workspace tests, 24 integration tests and
both Bend files. All five tests that require separate setups passed,
including two local organizer tests, the isolated Codex login and
four-pane tests, and the Brainshell and Artificial Analysis test.
Xcode still listed the paired iPhone with no available tunnel. These
checks leave the physical install open.

## B3-drafts. Recover a private phone draft, December 13

Typing `Unsent text`, restarting the app and pairing to the same computer
used to leave the composer empty. The iPhone app now saves changes on the
phone after 400 ms of inactivity, on Back and when the app loses focus.
Pair for control again and open the same conversation to recover the
message and its files. Sharing a project draft still takes an explicit
save. See [the phone controls](phone-composer.md#pick-up-where-you-left-off).

The simulator recovered separate messages in two conversations and
an edit made with the gateway stopped. After the computer changed its
version, **Save a copy** preserved both texts. A second restart recovered
the last typing without leaving the composer. Disconnect discarded the
phone copies after confirmation. No prompt reached the provider or the
catalog. A separate test restored a JPEG after Undo and a restart. The
computer received the image only on explicit delivery.

An edited follow-up kept its two photos across a separate restart. It
stayed paused until Resume, then delivered once. `bin/test` passed
364 workspace tests, including 32 phone tests, and 24 integration
tests. All five special cases passed separately or in the isolated
picker check. The first two organizer attempts found no local model
on port 8082. Starting the failed `local-model.service` and warming
Qwen4 fixed that. The [installed builds](installed-checks.json) on
Omarchy and macOS passed the same 164 count requests, Grok fixtures,
handoff, branch rules and rollback.

The [record](phone-previous-checks.json) identifies the build and
separates simulator checks from physical device checks in `bin/goal`.
Xcode verified the device package on the Mac. Signing failed in a remote
shell, then passed through `python3 apple-job iphone-xcode` in the Mac
login session. CoreDevice error 4016 prevented installation. Xcode
reported a paired iPhone 14 Pro Max with Developer Mode enabled and
no available tunnel. Repeat the [device install](apple.md#install-on-a-physical-iphone)
and check camera pairing, hardware keyboard input and network changes
on the physical phone.

## F2-7. Identify the faster app in the edit report, December 13

The command line printed the internal reference key `t3` for a missed
timing target even when the comparison app was Phoenix. Both
`bin/goal --benchmarks` and `bin/composer-results F2-7` now use the same names
as the site and preserve ties. Rechecking the [saved trials](composer-benchmarks.md)
confirmed two first-group p95 losses against Phoenix. Adding a letter
took 391.479 ms for P3 Code and 166.198 ms for Phoenix. Repeated edits
took 326.499 ms and 299.085 ms respectively. These include screenshot
time. P3 met the second group's timing targets. Both groups must pass.
The observations and verdicts are unchanged. `bin/check-website` checked
both pages and 308 chart values.

## Actions. Changing a branch convention, December 13

P3 Code can keep a leading issue key intact while formatting a title,
then move the key to the end after a reviewed rule change. The
[guide](action-language.md#keep-an-issue-key-in-a-branch-name) covers
the two required examples, conflicts and undo. The [interactive
example](../website/index.html#issue-demo) uses the same six test
titles and both rules in its browser checks.

In [two Omarchy comparisons](branch-actions.md), local replay returned
24 of 24 exact names with a median of 10.14 ms, made no provider calls
and skipped all 48 unsupported requests. Qwen returned 14 exact names
in 24 requests and used 3,699 tokens. Teaching cost 1,909 tokens across
13 replies. The [raw results](../website/branches.json) include five
declined replies and separate evidence from an incomplete pilot.
Both projects rejected stale decisions and restored the earlier rule.
Test unrelated conventions and recovery from failed script changes next.

The [installed releases](installed-checks.json) passed 82 counts,
82 skips, both branch formats, approval and rollback, provider failures
and a 42-message handoff with fixtures. Both terminal clients passed
the new issue-key review. The [Rune check](../tests/action_learning_desktop.py)
used two scripted replies on Omarchy, then displayed `fix/P3-007-retry-api`
without another model call. Each desktop rendered 45 nonempty frames.
The Mac also passed isolated installation, failed upgrade recovery
and signature verification. Xcode verified the existing unsigned iPhone
build. The paired phone still had no tunnel for a physical test.

The [verification record](branch-checks.json) covers 359 workspace and
24 integration Rust tests. Five additional tests passed with isolated
provider profiles or the local model. Both proof files passed with 26
laws. The browser checks exercise both naming demos, keyboard input,
unsupported phrases and 308 chart values. A phone screenshot caught
a label running under its bar. Both naming charts now give each
label its own row, and the layout test checks for text overflow.

## B1-G and F3. Search during four active turns, December 13

A unique result on an older page now travels with the search worker’s
reply. The desktop can jump there without refreshing every pane.
[Search checks](../desktop/src/find/tests.rs) cover offscreen results,
cancellation, multiple matches, focus, streaming and draft retention.

The [first measurements and alternating repeat](history-search.md)
covered 160 searches and eight warmups on Omarchy. All four clients
remained active and the requested message became visible each time.
In the alternating groups, p95 fell from 195.39 to 184.97 ms and from
196.81 to 169.99 ms. The new build won 25 of 40 matched targets.
The median was 0.67 ms slower in group one and 5.03 ms faster in group
two. This leaves a mixed result for typical latency. Run
`bin/goal --benchmarks` to check the inputs, raw timings and order.
Compare the same workload with other apps and test physical input next.

The [installed release](history-search-checks.json) passed 356 workspace Rust
tests and 24 integration Rust tests, the terminal and gateway workflows,
lint checks and both Bend proof files. The first terminal regression
could quit on a preview before the answer was saved. Waiting for the
saved assistant row passed six repetitions on Omarchy and three on the
Mac. The benchmark verifier rejects incomplete, reordered, changed and
wrong-build samples. Both desktops passed a second installation check
after the search change, including 45 nonempty frames on each computer.

All five Rust tests with extra prerequisites passed separately. The
Codex picker used an offline home. The
[four-pane harness](../bin/check-agents) used loopback providers.
Two organizer tests used the local model on port 8082. The
BrainShell check selected Qwen4 Low through
Artificial Analysis and verified cancellation, denied writes, recovery
and a skill proposal left for review. The temporary server was stopped.

## A1-T11. Grok, handoff and sign-in, December 13

In two live reads on Omarchy, Grok returned a 16-character value from
a temporary file. The previous P3 build saved 80 characters each time.
A separate protocol trace showed 64 characters before the tool and 16
after it. A test with no answer after the tool reproduced a false
success in the phone gateway. The original interrupted session had
insufficient evidence to establish its cause.

The [adapter](../src/provider/grok/reply.rs) shows progress while Grok
works. Only an answer after the last new tool request goes into the
conversation. Late updates to an existing tool keep the answer intact.
The [gateway checks](../tests/phone_grok.py) cover a failed read, an
unfinished call, a disconnect, a token limit, permission requests and
a clean retry. The [terminal](../tests/terminal.py) kept the next message
paused across restart. Explicit resume sent it once.

Run `bin/verify-grok --long` to exercise two real provider turns. This
uses quota and a disposable project. The [runner](../bin/verify-grok)
produced 40 local messages, attached a file and deleted its source.
Grok read a second file and returned its exact value. After that file
was removed, the branch showed all 42 messages and preserved the earlier
attachment. Codex used no tools and returned the random label from the
first of the 32 recent messages plus the last answer. The source thread
was unchanged. The two short trials and the long one all passed on
Omarchy. [Recorded durations](history-search-checks.json) are single observations.
The [offline handoff test](../tests/handoff.py) separately checked the
exclusion of older text and file contents on both installations.

The Rune test used the installed Codex
executable in an empty offline home. From the picker it added a second
account in a private folder, checked the requested authorization URL,
reopened it, canceled and retried. Rune captured each browser request
in memory. No browser or account holder completed authorization. The
draft and original profile survived. Separately, both linked T3 Codex
profiles on Omarchy reported fresh limits and reset times after refresh.

Omarchy and macOS both passed the [installed checks](../bin/request-results)
for the four executables, 82 learned counts, 82 skips, provider fixtures
and handoff. Each desktop rendered 45 frames. The upgrade kept all three
previous Linux binaries and a Mac bundle backup. The ad hoc Mac signature
and isolated rollback passed. OpenAir delivered one launch per race in
ten trials. The Mac had no Grok command on its path. Xcode verified the
unsigned iPhone package. The paired iPhone 14 Pro Max still had no tunnel.

## A1-T10 and D2. Queue editor, December 13

Click the pencil on desktop, press Ctrl+O on the selected terminal entry
or tap **Edit** in **Follow-ups** on iPhone. Saving replaces just the
queued text. Your current draft stays where it was. **Cancel**, **Back**
or Escape leaves the original message in place. Resume explicitly to
release the queue. A sent message still requires Rewind. A branch can
exclude the message from future context. It cannot undo an external
side effect or recall the request from a provider.

The [desktop tests](../desktop/src/outbox/tests.rs) cover a reply ending
while the editor is open, edits before a turn is acknowledged, another
pane's draft, a delayed Save click, a failed write, restart, quotes and
staged files. All 14 passed. The [terminal exercise](../tests/terminal.py)
opened a real terminal, canceled an edit, rejected a local command, saved
new text with an attachment and resumed after a restart with the original
file deleted. The separate 50 MiB file check also passed. A late stop in
the original pane could replace a Rewind warning in a different pane.
The [regression test](../src/tui.rs) checks the stopped status in the
original pane and the warning on the active command.

On both installations the [release check](queue-edit-checks.json)
verified the four binary hashes, replayed 82 learned counts and skipped
82 unsupported prompts. Each desktop rendered 45 nonempty frames.
The Mac installation kept its ad hoc signature and backup. The
isolated upgrade check verified rollback after a simulated failure.
The Linux install kept copies of both previous executables.

The [phone tests](../remote/phone/src/tests.rs) passed all 27 cases.
The iOS 27.2 simulator run saved an edit, canceled
a second one, verified that the original turn was still running, then
restarted the app and paired again. Both messages waited for Resume.
The computer received the edited text followed by the unchanged message,
once each. The simulator also checked a stale message, saved project
drafts, delegation, navigation, undo and disconnect. Xcode verified the
device package. The paired iPhone 14 Pro Max had no available tunnel.
The device build is unsigned. Physical keyboard and touch checks remain open.

On the first photo test the simulator missed **Send now** under load
and the normal countdown expired. The rerun verified the explicit button.
With two stock JPEGs, the test edited the follow-up and restarted the
app. Pairing restored a paused queue. The gateway held no files until
Resume and then stored both images and the revised prompt once.

The workspace run passed 377 Rust tests, both Bend proof files, the
mutation checks and the integration suites. Another four Rust tests
passed with their own fixtures. The live model picker check originally
clicked on the first zero-time frame after search. After presenting
the new rows it selected Qwen4 Low from Artificial Analysis with one
click and BrainShell used the mapped model. This was a change to the
test. The live organizer and skill review checks used a local model.

The iPhone simulator rewound a completed exchange into a branch with
the exact prior messages. Stopping a running turn opened an empty
branch and left the original draft and paused queue intact. No queued
prompt entered the catalog. The [terminal measurements](rewind-latency.md)
kept all 252 trials, including warmups. The highest p95 on the installed
Mac was 7.891 ms. Omarchy reached 14.265 ms after the model and simulator
stopped. With those workloads running, both long-history groups missed
the 100 ms target at 163.292 and 164.083 ms. This remains open.

A [paired check](paired-rewind.json) alternated the order of the previous
and current Omarchy executables. The current build was quicker in 26 of
40 pairs. Their p95 values differed by less than half a millisecond in
both groups. This does not explain the concurrent slowdown.

## Action history installation, December 13

After the final pair finished, the Omarchy installation moved from the
count parser build to the [Action history release](choice-checks.json).
We retained the previous binaries and compared each with the backup
before replacing it. The installed CLI, desktop, gateway and engine
matched the recorded hashes. Terminal queue and draft checks passed.
The installed desktop rendered 45 nonempty Vulkan frames. The Mac
installation passed the corresponding 45-frame check on Metal and
retained its ad hoc signature. Both installed builds passed
`bin/request-results --installed`, including 82 correct counts,
82 skips, expiry, exclusive ticket use and the 64-choice limit.

The [website](../website/index.html#speed) passed its 16-width layout
test. `bin/check-website` checked 303 chart values, 373 Rust tests
and 26 Bend laws against the records. The isolated Chromium test
exercised all seven desktop comparisons, the median and p95, and all
three group selections at 320 and 1,390 pixels. It also checked the
164 count cases, both lines for every pick pattern, Boo and the
software fallback. These are local checks. The site remains unpublished.

## Desktop editing, December 13

[All seven desktop comparisons](composer-benchmarks.md) now include
two alternating groups of 20 pairs. The second P3 desktop build,
`58f940b62501`, passed all the timing checks against the published
Orca release and a local build of T3Libre. **Phoenix won two timing
checks in group one.** Its p95 was lower for the added letter and
repeated edits. P3 passed the second group. The two groups have to
pass separately, so the Phoenix result is a miss. T3Libre and Phoenix
also used less median GPU render time while editing.

Across both releases P3 met the timing rule in six comparisons.
The 280 pairs used two P3 builds before Action history. The Kanban
comparison used task descriptions. Some runs overlapped local inference,
builds or other checks. Repeat on a quiet system and measure long
conversations, active streams, switching panes and cold launches.
The evidence does not establish an overall speed lead.

## Action picks and desktop sync, December 12

One-choice previews show how often you picked that Action in this thread.
The [history](../src/brain/decisions.rs) keeps the last 64 decisions per
thread on the device. After five for the same provider, folder, Action
revision and selection mode it estimates how often you will pick again.
Dismissals, invalid replies, expired tickets and direct runs contribute
nothing. Picks still need a valid menu. They grant no future permission.

We ran [five scripts](action-language.md#how-quickly-the-estimate-changes)
on the staged Linux release and the installed Mac build. The two CLIs
agreed on all 615 estimates and 25 initial abstentions. The fixed 50%
forecast won on alternating choices and even odds. A shorter history
adapted faster after the switch. Prefer a separate test on new tasks
before changing the estimator. Run `bin/bench-choices` for all scores.

Adding history changed the database schema and reopened D4-C. We
reran the [recovery checks](choice-checks.json) with the updated
schema. Both older gateways passed in both roles. The older format
preserved content without parallel edit labels. The next version
also preserved the labels. The new Mac and Linux builds recovered
from interrupted sync, concurrent changes, removal and Undo. LAN
fallback, revocation and a byte-for-byte 1 MiB upload passed.
The isolated skill and MCP sync covered eight skill folders and
13 client configurations.

The [new samples](choice-sync.json) are separate from the earlier
website timings. With the same Mac client and alternating Linux
builds on one LAN, unchanged sync improved from 77.4 to 74.0 ms on
the primary route and from 78.6 to 74.5 ms on fallback. First retry
after restart slowed from 230.0 to 241.0 ms. These are medians of
40 unchanged syncs per route and four retries per build. Other tests
were running. Use `bin/goal --benchmarks` to recompute the numbers.

The new [test record](choice-checks.json) covers 345 Rust tests in the
workspace and 24 in integrations. All four tests with special setup
passed separately. Two used the local model for organization and
skill review. The BrainShell test denied a write, cancelled a run,
recovered and reviewed a skill. Four installed Codex clients streamed
from a local fixture. A paste in the fourth pane took 445 ms to appear
at message 11 of 4,096. The other three panes had the same history
length. This is a single observation with concurrent work.

The first Clippy pass requested an equality assertion that prints
the unexpected text on failure. We changed that test assertion
and reran `bin/test` successfully. The 26 Bend laws have separate
checks. Both desktop releases rendered all 45 expected frames.
The Mac verified its ad hoc signature, upgraded and rolled back a
temporary installation. The [package rehearsal](apple.md) now
includes the pick and skip checks. OpenAir delivered exactly one
launch in each of ten races for a one-time approval. Xcode verified
the bytes in the unsigned phone package. The iPhone 14 Pro Max was
still paired with Developer Mode enabled and its tunnel unavailable.
The latest phone update remains unconfirmed.

The [interactive example](../website/index.html#pick-example) shows
how picking, skipping and clearing change the estimate. Open **How
quickly does the estimate change?** to inspect the five patterns.
The browser compared every point and score to the recorded data
at 320 and 1,390 pixels. A vertical SVG marker has zero width. We
corrected the check to inspect its stroke and rendered height.

## Desktop editing and count requests, December 12

The [repeated editing comparisons](composer-benchmarks.md) used
desktop `05ed41cc04cb` on Omarchy, local master at `027573e58b85`
before the count changes below. P3 Code passed the five timing checks
in both groups against T3 Code, T3.5 Code, T3 Code Copilot and
T3Kanban. There were 160 pairs in total. The Kanban run compared
its task description with the P3 Code prompt and included opening
the task form. Original T3 used less render time while idle. Copilot used less render time in
both intervals. Capture accounts for a large share of the typing time.
Some trials overlapped other local work. Compare within each pair and
repeat under controlled load before predicting physical display speed.

T3.5 stopped during the first attempt on loopback. With a dummy
interface and no route to the internet the forks completed setup.
The [site](../website/index.html#speed) shows the paired data under
**Editing**. Choose the app, group and percentile to compare timing,
memory, CPU and GPU, or download the raw samples. Run
`bin/goal --benchmarks` to verify the hashes and recalculate the results.

The [count request test](../tests/action_requests.py) combined 104
previous requests, 36 additional cases and 24 variations. The installed
CLI answered 48 of 82 supported requests and skipped all 82 unsupported
ones. The [parser](../src/brain/intent.rs) now handles natural filters
such as “How many lines in release.txt contain ERROR?”, polite prefixes
and explicit totals. The first fix passed 23 of the 24 variations.
It treated “including repetitions” as a filter in a line count. The
next change recognized all 24. These examples now belong to the
regression suite. They do not measure generalization to unseen users.

The [new releases](request-checks.json) correctly bound and replayed
82 counts and skipped 82 unsupported requests on each host. We
observed no inference during selection or replay after teaching.
The [paired timing groups](../website/paired-requests.json) compare
only the same operations. They split on timing. The change improved
coverage without a consistent speed win. See [the examples and
method](action-language.md) and `bin/request-results`.

`bin/test` passed 367 Rust tests. The four ignored tests passed
separately. Two covered local organization. The Rune test streamed
four Codex fixtures through 4,096 messages per pane. A paste to
visible message 11 in the fourth pane took 448 ms under load.
The first BrainShell run lost the temporary model server when a
different test stopped it. Running with its own model server passed,
including a denied write, cancellation, recovery and skill review.

On Omarchy the old CLI, desktop and gateway hashes matched their
backup before replacement. The installation passed the terminal
suite, remote help, UI checks and 45 offscreen renders. The
`bin/request-results --installed` check rejected the previous CLI,
then verified all four installed binary hashes and replayed all
164 cases on the upgraded build. The website checked 243 chart
values and 16 widths. At 320 and 1,390 pixels the browser exercised
every example and all six statistic and group combinations for
each of the four editing comparisons.

The Mac kept its ad hoc signature. Two Apple Development identities
were available, so the installer declined to choose one. The local
installation passed signature verification, terminal checks and
the 164 requests. We replayed `bin/request-results --installed` on
macOS with the system Python 3.9.6 as well as on Omarchy. Both
systems matched the recorded CLI, desktop, gateway and engine. The Mac and Linux builds each rendered 45 frames
offscreen. An unchanged phone build passed the Xcode bundle check.
The physical iPhone 14 Pro Max reported paired with Developer Mode
enabled but no Xcode device tunnel. Physical installation remains open.

## Actions. Learning project naming conventions, December 12

**Installed behavior.** The previous build offered no lesson for
branch names, filenames or identifiers. Now **Actions** can learn
a fixed prefix and suffix, letter case and how to join words. Two
different inputs must agree on a single rule. Two single words can
still leave the separator unknown. Conflicts pause learning. Replacing
a rule requires the message and current revision. Undo restores the
previous behavior as a fresh revision. [Try the workflow](action-language.md#teach-a-name-format)
or [change the phrase in the example](../website/index.html#name-demo).

**Desktop and terminal.** On the installed Omarchy desktop the
[Rune test](../tests/action_learning_desktop.py) used two replies,
`fix/add-caching` and `fix/save-drafts`. A new draft for “Improve Search”
returned `fix/improve-search`. The provider log stayed at two calls.
A separate desktop run checked counts. The [terminal test](../tests/terminal_learning.py)
passed on Omarchy and Mac. Run the desktop test with `--naming` to
select branch names. The signed Mac app passed migration, rollback and
45 Metal renders. The Omarchy installation passed 45 Vulkan renders.
The Mac verified the unchanged iPhone package with Xcode. Its physical
iPhone connection was still unavailable.

**Repeatability.** In [20 fresh projects per installed build](../website/naming.json)
the same nine held-out names matched and the same ten unsupported requests
were skipped. The [test](../tests/action_naming.py) compares project file
bytes, the provider log and message history. It checks wrong selections,
expiry, stale approvals across threads, disagreement, correction and two
Undo steps. These are 19 distinct requests, repeated to measure variation.
Other release checks ran at the same time, especially on Omarchy.

| Median over 180 local runs per host | Omarchy | Mac |
| --- | ---: | ---: |
| Select a rule and preview the result | 13.29 ms | 8.70 ms |
| Redeem a reviewed choice | 15.12 ms | 9.40 ms |
| Run directly by name | 11.64 ms | 7.27 ms |
| Validate and render inside the direct run | 8.46 µs | 3.50 µs |

The first three rows include process startup. The last row excludes
database access, parsing the original prompt and displaying the result.
Run `bin/goal --benchmarks` for p95 and the recorded build checks.

**Local model.** The [separate comparison](../tests/naming_model.py)
ran on Omarchy with Qwen4-35B-A3B Geode Q4I. A cold start timed out.
A preliminary answer dropped the word “Fix”. After warmup we recorded
each teaching attempt and required an exact match before accepting it.
Six of eight replies qualified. All eight cost 957 tokens in total.
Each method then got the same nine new requests. Trial order rotated.

| Method | Exact answers | Input tokens | Output tokens | Median time |
| --- | ---: | ---: | ---: | ---: |
| Ask the model with project conventions | 3/9 | 1,048 | 77 | 1,215.10 ms |
| Ask the model to confirm a numbered choice, then run | 9/9 | 985 | 18 | 1,020.81 ms |
| Preview locally, then run | 9/9 | 0 | 0 | 34.15 ms |
| Run a known local rule | 9/9 | 0 | 0 | 13.75 ms |

The model lost credit for added Markdown, extra names and stripped
accents. The exact-match check trims outer whitespace. Direct model
answers include a Python bridge and saved chat turn. The two review
paths each start two processes and exclude human decision time.
[Full replies and measurements](../website/naming.json) and the
[checks and source hashes](naming-checks.json) cover this small test
set only. These results say little about an unfamiliar request or
a different model. No calibrated confidence estimate is available.

**Scope.** One current rule per kind per project folder. The result
is text. It cannot create a branch, write a file or execute a tool.
Natural-language inputs outside this grammar, cross-device rule
sharing and a general skill improvement loop still need work.

## B3-drafts. Saved project prompts, December 12

**Editing.** The installed build initially returned HTTP 422 for direct
edit and undo. Reopening the list after removal lost the only way back.
In the [new desktop catalog](../desktop/src/drafts.rs), use the pencil
to edit the saved text. On [iPhone](../remote/phone/src/view.rs), choose
**Prompts > Project drafts > Edit**. Editing leaves the composer alone.
An outdated edit stays in the editor so **Save a copy** can keep it.
The [CLI and API](../remote/README.md#save-a-project-draft-for-later)
share the same [transaction](../src/drafts/edit.rs). The gateway tests
check control access and refuse stale writes and repeated undo.

**Recovery.** Each edit and undo creates a distinct version. Removed IDs
carry no text in sync. A computer keeps one private recovery entry per
project for up to ten minutes, also accessible to a phone controlling
it. The next edit or removal replaces the entry. **Forget** clears it.
Expiration blocks restoration and the next workspace open or management
request removes the record. The [storage tests](../tests/drafts.rs)
cover expiry, restart, invalid edits, delayed delivery and older peers.
The Rune test opened a fresh 920 by 700 desktop runtime on the same
store, undid the prior edit and inserted the restored text after
the existing composer text.
The [mixed gateway test](../bin/check-preferences) ran in both directions
with two previous gateways. The immediately preceding release preserved
both **Parallel edit** labels. The release before that preserved the text
without those labels. Both passed removal and Undo.

**Installed pair.** Run `python3 tests/paired_recovery.py --drafts mac`.
The test stops the gateway and edits one
draft independently on each computer. It interrupts the Mac import
after the gateway has received the Mac edit. It switches SSH routes,
restarts the gateway and verifies both versions by text and ID.
All six runs kept both edits, survived ten more syncs, removed one
version, restored it under a fresh ID and kept a new edit after a
concurrent removal. No drafts entered the sent catalog or the other
project. Both routes use one LAN.

**Timing.** The [chart](../website/index.html#draft-timing) includes
three runs with other sync tests active and three sequential runs. Median
reconnect took 290.4 ms and 130.7 ms respectively. The
comparison held the Mac client fixed and
alternated gateways in two sets of four trials. The previous gateway
took 82.0 ms on the first route and 74.6 ms on the fallback. This build
took 77.8 ms and 79.4 ms. Median first retry rose from 253.6 to 261.2 ms.
Each route has 40 unchanged syncs per build. Each build has four retries.
These times include CLI startup. See the [raw samples](../website/drafts.json)
and [build hashes](preference-recovery-checks.json). Run
`bin/goal --benchmarks` to verify them.

**Device checks.** `bin/check-phone --draft-only` paired an iOS 27.2
simulator by QR, revised and removed a draft, reopened the list to undo
each change and retained a stale edit after the computer removed its
source. **Save a copy** and **Forget** preserved the composer. The test
disconnected and the simulator was stopped. Xcode verified the unsigned
device bundle. The physical phone was paired with its tunnel unavailable.
Signing, installation and touch checks on that phone remain open.
The Mac and Omarchy releases passed terminal Rewind and 45 render checks
each. The Mac passed installation, migration, rollback and signature
checks. The local site passed 16 widths and 159 chart values.

## Actions from completed replies, December 12

**What changed.** On the earlier Linux CLI the same provider returned
`3` twice for the same file. The manual command accepted
`count lines in a.txt` and rejected `How many lines are in a.txt?`.
The [review](../desktop/src/actions/learning.rs) now handles either
form. The [procedure](action-language.md#teach-a-count) explains the
two decisions, the eight further checks and how to stop. The limit is a
local default for this implementation. The grant remains on one host.
There is no hidden replay or automatic tool execution.

**Actions-1.** The [installed test](../tests/action_learning.py) starts
a fresh CLI process for every step. A fixture returns a known decimal.
Both hosts verified one reply, skipped other operations and conversations,
checked a distinct second input automatically and ended learning. A third
file returned the expected count with no new provider call. Every one of
40 timed replays returned the right answer. Further cases covered a stopped
grant while the provider was running, eight repeated inputs, disabled
recording, a failed provider, a stale reply, file drift, a symlink, undo
in another conversation and changes to provider settings. The [GitHub
alert regression](../bin/check-actions) retains the user message link
for manual review while excluding that reply from automatic learning.

**Actions-2.** On Omarchy, run `python3 -B tests/action_learning_desktop.py
~/.local/bin/p3code target/audit/af-rune` on a private 1600 by 1000 desk.
The installed Rune app showed a candidate after the click, promoted it
after a second answer and returned four for the next file. Two fixture
calls and four transcript messages remained. Opening review preserved
an existing draft in the Rune test. On the Mac the installed CLI,
upgrade, rollback, signature, terminal and 45 Metal renders passed.
The physical Mac interaction remains open.

**Actions-2T.** The [terminal test](../tests/terminal_learning.py) on both
installed builds used a pseudo-terminal. Preview, refusal without consent,
start, stop and a stale approval preserved the original two messages
and one provider call. The [interruption test](../tests/action_learning_recovery.py)
ran on both machines with disposable copies of the installed clients.
It withheld the real engine reply after saving the first example and
again in a separate project after promotion. Neither case retried
the observation or armed the next turn. The successful agent answer
survived the lost acknowledgment.

**Actions-3.** Run `python3 tests/action_learning.py ~/.local/bin/p3code
--trials 20` on each desktop. The [raw timings](../website/learning.json)
include launching the CLI. The second turn includes the Python fixture.
The [build record](action-learning-checks.json) includes executable and
source hashes. Times are milliseconds. The p95 is sample 19 of 20 in
ascending order.

| Operation | Omarchy median | Omarchy p95 | Mac median | Mac p95 |
| --- | ---: | ---: | ---: | ---: |
| Approve first example | 11.74 | 14.15 | 22.01 | 23.90 |
| Send second request and verify | 32.62 | 37.74 | 44.31 | 50.10 |
| Run on another file | 6.28 | 6.87 | 12.15 | 13.65 |

**Limits.** This measures a local CLI round trip on short text files.
Provider response time and comparisons against other products remain
separate. In the installed Omarchy `bin/check-knowledge` run, the
candidate took 356,618 ns and the original took 257,158 ns. The Mac
recorded 379,875 ns and 252,791 ns respectively. Both hosts kept the
original. The seven operations are counts of lines, words or
bytes on one or two files, plus counting lines containing a literal.
General script synthesis, other task families and live model comparisons
remain open.

**Website-1.** Try the [guide](../website/docs.html#example) with an
edited sample. The browser uses the sample text only. Tests cover a
wrong answer, stopping, reapproval, keyboard activation and an edited
third file with Unicode spaces at 320, 390 and 1390 pixels. See the
[chart](../website/index.html#learning-timing) and run
`bin/goal --benchmarks` to check the records against the raw samples.
The site remains local.

## D5. Host-approved OpenAir launch, December 12

**Owner control.** Run `p3code openair-ready THREAD [SECONDS]` with
the reviewed prompt on stdin. The [waiting command](../src/openair/launch.rs)
keeps the text in memory. The owner can end it before launch. The default
window is 120 seconds, with a minimum of one second. A private local
socket accepts one matching request. The normal conversation lock checks
the provider, folder, message revision and last turn before saving.
There is no background queue of approved prompts to resume after a crash.
A hard kill can leave an inactive socket file. It contains no prompt and
cannot start another turn.

**OpenAir.** The [adapter](../openair/adapter/SKILL.md) declares fields
for inspection, launch and stop. Launch accepts only the thread number and
ticket. Its acknowledgment means the owner saved a turn. Use inspection
after a lost reply. Cancellation requires a separate, local, turn-specific
grant. Neither operation returns prompts, file paths or model replies.

**Installed pair.** The [local release record](openair-launch-checks.json)
includes source hashes, both installed CLI hashes and the test samples.
[Package checks](../bin/check-openair) passed 26 cases on each machine.
Both temporary libraries listed four actions with the expected fields
and reported an edited package as unapproved. Each machine also ran ten
[races](../tests/openair_launch.py) with two independent adapter processes
per ticket. Every pair produced one success and one saved user message.
The median time for both adapters to return was 6.4 ms on Omarchy and
9.4 ms on the Mac. This measures local process startup and contention.
Provider completion and the paired network were outside the timer.
The [Mac instructions](apple.md) include both reproduction commands.
The upgraded pair repeated the interrupted sync test and `bin/check-lan mac`.

**Remaining check.** An OpenAir MCP dry run refused the activity request
on the paired Mac because its plugin permission is set to never.
The approved plugin libraries and policy were left alone. Live discovery,
approval, launch, monitoring, reconnect and cancellation on that transport
still need permission. A private package library on each host can test
the adapter and production runner independently.

## D4-C. Interrupted desktop sync, December 12

**Reproduction.** Lose the reply after the gateway accepts a favorite.
Remove that favorite on the gateway, edit text display on the other
computer and retry. The [regression](../remote/src/tests/preference_recovery.rs)
initially failed because the deleted favorite returned. The gateway and
sender now commit each receipt with its local settings. On retry the
sender checks the earlier result, preserves intervening local edits and
compares both copies against the accepted values. An undelivered request
is retired before the next exchange.

**Review.** In [Devices](../desktop/src/devices.rs) each choice applies
to one setting. The Rune test chose the local model order and the other
computer’s theme. The first choice left both copies alone. The gateway
test changed a value during review and rejected the stale choices. The
[CLI](../remote/README.md) keeps the explicit flags for all conflicts.
The previous release and this one exchanged themes and favorites in
both directions. Recovery after a lost reply requires two updated peers.

**Installed pair.** Built and installed on Omarchy and macOS from master
at `027573e` with the [recorded local changes](preference-recovery-checks.json).
Run `python3 tests/paired_recovery.py mac` three times with the two
installed copies and a trusted SSH alias. Each run paired empty stores
using a one-time sync grant. A SQLite trigger failed the sender’s commit
after the gateway saved the settings. Both machines held write transactions
open while the SSH route changed. After a gateway restart all three runs
kept both newly added favorites, both saved drafts and three distinct
prompts. Neither deleted favorite returned. The theme reverted to black,
density and plain text survived, and a repeated sync did not change the
display revision. The test detected a second conflict, resolved it,
restored the original route and verified revocation. A second interruption
exposed a disabled provider blocking all preference recovery. The fix
retains the local selection and skips the unavailable provider until
the user enables it. A theme change can also preserve a disabled profile
without enabling it.

**Measurements.** The first retry took 270.055, 232.116 and 278.378 ms.
These [samples](../website/sync.json) include CLI launch, starting after
the gateway was ready. For 30 unchanged syncs per route the primary
median was 85.8 ms and the fallback median was 77.1 ms. Both routes
crossed one LAN. `bin/check-lan mac` also verified the live turn,
project drafts, link lists, a file transfer and deduplication.
`bin/check-device-sync mac` passed in disposable homes with eight skill
folders and 13 MCP configurations. D4-S still needs live enrollment.
D4-N still needs an independent WAN. The Mac reported the physical
iPhone as paired with its tunnel unavailable.

**F1.** [Five additional Bend laws](../proofs/README.md) cover delivery
after cancellation, acceptance, replay and two favorite membership cases.
The [fault checks](../tests/receipt_proof.py) reject five broken versions
at their named laws. These proofs assume atomic storage and one request
per pair and direction. The installed tests exercise those boundaries.

**Regression checks.** `bin/test` passed 342 workspace tests and 24
integration tests. Four optional tests passed separately using a local
model, Brainshell and four accounts against local fixtures. The release
checks rendered 45 screens per desktop and exercised terminal Rewind.
The Mac check included an upgrade that intentionally failed and restored
the installed copy. The [site](../website/index.html#sync-timing)
lists the three retries on the final pair. The release record keeps the
[previous measurements](sync-before-naming.json), [older samples](sync-before-drafts.json) and [earlier runs](sync-before-learning.json) separate. `bin/goal` now lists the verified count and
total by category. It reopens D4-C and F1 if their tracked inputs change.

## D2 and C1. Review a running job on iPhone, December 12

**What changed.** A control client can see the last 1,200 UTF-8 bytes
of streamed reply text, the most recent tool and counts for runs on its
gateway. The preview lives in memory until the job ends. Projects marks
threads that need a decision. [Review tool request](phone-composer.md#review-a-tool-without-losing-a-draft)
shows the thread, prompt excerpt and full request before offering
**Allow once** or **Decline**. The prompt editor and queue survive review.

**Who can answer.** Direct control pairing enables review for agents
started through that session. An existing host must opt in with
`--control --review-tools`. Granting permission to stop a local run
does not grant permission to answer it. A decision needs the owning
gateway, thread, turn and request ticket. The database accepts the
first live answer. The phone freezes the request during review and never
automatically resends a decision.

**Evidence.** The [release record](live-phone-checks.json) identifies
the binaries and tests. The iOS 27.2 simulator exercised a local structured
provider via QR over loopback. `bin/check-phone --live-only` verified
the preview, tool count, project marker, draft, denial, approval and
a competing desktop answer. Gateway tests rejected a viewer and an
unrelated gateway. Two simultaneous answers produced one success and
one conflict. On both installed systems, a [Grok protocol fixture](../tests/phone_grok.py) handled
one-time approval and denial, rejected a stale answer, reported an empty
turn as an error and accepted another prompt on the same thread.

**Decision timing.** The first gateway checked the database every
100 ms. The updated gateway also wakes a waiter on the same store as soon
as the answer commits. Other processes still check the database. Expiry
now takes any saved decision in the same operation that retires its
ticket. A regression test covers a decision that arrives just before
expiry.

| Installed system | Build | Median acknowledgment | Median observed result | 95th percentile result |
| --- | --- | ---: | ---: | ---: |
| Omarchy | Poll | 1.047 ms | 105.040 ms | 116.865 ms |
| Omarchy | Notify | 0.952 ms | 15.424 ms | 16.403 ms |
| macOS | Poll | 0.832 ms | 104.279 ms | 120.330 ms |
| macOS | Notify | 0.804 ms | 19.952 ms | 20.260 ms |

The [80 trials](../website/tool-review.json) used the installed gateways
on strixy and the Mac. Each host ran the polling build first, then the
updated build. Each group alternated ten denials and ten approvals in a
temporary workspace. System load was uncontrolled. Both timers start at
the decision request. The first stops on receipt of the complete HTTP
response. The second includes a rejected duplicate, local fixture exit
and checks every 10 ms until the final answer. The timings exclude phone
interaction, network transit outside the host and model inference.

Run `python3 tests/phone_review.py ~/.local/bin/p3code --runs 20` for the
installed version. `bin/goal --benchmarks` checks release hashes, trial
order, counts and medians. The [site](../website/index.html#tool-timing)
shows the observed results. Its browser test checked 16 widths, chart
values, keyboard navigation and reduced motion.

**Regression checks.** `bin/test` passed with 322 workspace Rust tests,
24 integration Rust tests, the Bend proofs and the additional scripts.
Four opt-in tests passed separately with the local model, Brainshell
and four isolated Codex profiles running against a local test server.
The [release record](live-phone-checks.json) lists the commands.

**Install checks.** Both operating systems passed 45 desktop renders,
terminal Rewind and local installation checks. The Mac passed migration,
rollback, signing and OpenAir integration checks. The Mac to Linux file
test verified byte equality, rejection of duplicates and revocation. The
sync test used eight skill folders and 13 MCP configurations.

**Remaining.** Verify on physical hardware with the camera, Wi-Fi and
cellular routes. The Mac saw the paired iPhone without a device tunnel.
The simulator used the decoded invitation. Live authenticated Grok service
and provider-specific dialogs outside the shared permission flow remain
untested here.

## F2-4. T3.5 Code desktop setup, December 12

The [offline check](t35-input.md) stopped before the first timed pair.
The pinned AppImage matched the release hash. P3 accepted the test
phrase and letter. T3.5 showed the connection screen on launch, reload
and restart. The [interrupted attempt](t35-interrupted.jsonl) cannot
support a comparison. `bin/goal --benchmarks` checks the three images
and distinguishes this attempt from completed measurements.

## A1-T10, D2 and D4. Phone attachments, December 12

The [release record](phone-files-checks.json) identifies the files,
builds, tests and five transfer observations on top of `027573e`.

**Composer.** The Rune [phone client](phone-composer.md#send-a-photo-or-file)
keeps each selection with the current conversation. A failed batch
leaves the previous selection intact. Saving a project draft with files
offers **Save text only**. Both the words and files stay in the editor.
The [phone tests](../remote/phone/src/tests.rs) checked file changes
after selection, failed batches, missing copies, old gateways and
acknowledgments for a different selection.

**Simulator.** `bin/check-phone --files-only` opened Files and cancelled.
Photos could not convert a stock HEIC. **Choose originals** recovered
the 2.7 MiB file. The test selected two JPEGs, removed one and tapped
Undo. The computer had no new message or files. Send now stored one
JPEG. With another provider running, withdrawing a queued pair of
photos kept the original turn active. After app termination and a
fresh QR pairing the queue stayed paused. Resume delivered both photos
once. An earlier run missed the three-second Undo window under load.
The repeat verified the untouched database before dispatch.

**Gateway.** The [upload tests](../remote/src/tests/attachments.rs)
accepted 50 MiB and rejected one extra byte. They rejected oversized
images, a view-only grant, invalid metadata, altered contents and a
duplicate request. Rollback left no partial files or messages.

**Installed clients.** Omarchy and macOS passed 45 renders each and
the terminal Rewind test. The Mac passed isolated migration, rollback,
signing and OpenAir checks. `bin/check-device-sync mac` checked eight
skill folders and 13 MCP configurations using temporary workspaces.
In five runs of `bin/check-lan mac`, a Mac test client uploaded 1 MiB
over a local fallback SSH tunnel. The Linux gateway received identical
bytes and rejected every duplicate. Time to confirmation ranged from
83.1 to 97.2 ms with a median of 93.1 ms. `bin/goal --benchmarks`
checks the recorded samples, test script and published figures.

**Checks.** The standard suite passed 317 workspace and 24 integration
tests. The remaining four passed separately with a local model and
isolated Codex profiles. Both Bend files passed. The local website
checked 124 static chart values, 144 interactive comparison values,
the upload chart and 16 layout widths. The public site is unchanged.

**Open.** Xcode verified the unsigned ARM64 package and its executable.
The paired physical phone had no active device connection. It still
has the earlier install. Verify the new build, real file selection,
Camera capture, pairing, upload, interruption and recovery over Wi-Fi
and cellular on hardware. Transfers above 50 MiB remain open.

## A1-T10, D2 and F1. Rewind on terminal and iPhone, December 12

The [release record](rewind-checks.json) includes source and installed
hashes on top of `027573e`. On [desktop, terminal and phone](branches.md#sent-to-the-wrong-thread),
Undo can prevent dispatch. Rewind after dispatch opens a branch with
the earlier messages. It sends no correction. It cannot retract a
request from a provider, preserve the provider's hidden state or reverse
external effects.

**Terminal**. Both installed CLIs passed
`python3 tests/terminal.py ~/.local/bin/p3code --rewind-only`.
During a live reply the test queued a follow-up and typed a draft.
Ctrl+K and Rewind opened a new pane. The next provider input contained
the preceding exchange and excluded the interrupted prompt and queue.
The original kept both unsent texts. A second client sent another
message while Commands was open. The stale selection created no branch.

**Timing**. [160 terminal rewinds](rewind-latency.md) preserved both
conversations and sent no extra request. With 1,000 earlier messages
the slower group had p95 of 5.746 ms on Omarchy and 8.134 ms on the
Mac. The timer measures Enter to the terminal confirmation. This
excludes provider time and display refresh. The original T3 and E3
input measurements below belong to earlier releases.

**Phone**. The simulator test used a disposable
gateway and a decoded QR invitation. The completed case retained two
messages on the branch and four on the source. The live case stopped
the first request, opened an empty chat and recovered the draft and
paused queue on the source. The full simulator run also checked
backgrounding, restarting, reordering and resuming each follow-up once.
The [gateway tests](../remote/src/tests.rs) reject attempts to stop
another gateway's turn and an obsolete request for a newer turn.
The [attachment test](../tests/attachments.rs) exported the earlier
file after deletion of its source. The omitted file remained on the
original thread. Neither file was sent on the next request.

**Checks**. The release passed 312 workspace and 24 integration tests.
The four separate cases passed with an isolated provider fixture and
a local model. The first Brainshell run lost its shared model process
before the cancellation check finished. A repeat with a dedicated
process passed cancellation, recovery, file reads and skill review. Both
[Bend files](../proofs/README.md) passed all 21 laws. The
[negative checks](../tests/rewind_proof.py) rejected five faulty
variants at the intended laws. The local site passed 119 static
chart checks and 144 interactive values across the two comparisons.
The browser check covered 16 widths. No public deployment.

**Install**. Both machines passed 45 renders each. The Mac passed
isolated upgrades, rollback, signature and OpenAir checks. The Linux
installation matched the release binaries. LAN and sync checks passed
between them with eight skill folders and 13 MCP client configurations.
Xcode checked the unsigned ARM64 phone bundle and the executable bytes.
The physical iPhone was paired with no available connection. Its existing
install remains in place. Device installation, Camera pairing over
Wi-Fi, phone file uploads and larger attachments remain open.

## B1-T and F2-2. Terminal command search, December 12

The [reference list](comparison-builds.md) identifies the selected projects
and downloadable artifacts. Six references have no timing samples.
We used the E3 terminal client at `b572d1ce` with a fresh local T3 Code
0.1.16 server. The [first 40 pairs](../website/e3-original.jsonl) missed the
[decision rule](e3-terminal.md). P3 led for launch, opening the palette
and entering a query in each group. E3 had a lower p95 for the appended
character in group one, 1.511 ms against 1.573 ms. The difference in
group two was under 0.003 ms in P3's favor.

The [PTY regression](../tests/terminal.py) recorded two full clears
per keystroke on the previous release. The [list view](../src/tui/picker/list.rs)
retains the visible rows, redraws only changes, removes stale rows
and starts fresh on resize. Ctrl+U clears ordinary searches. Message
history keeps its separate undo binding.

**Repeat.** The [updated release](desktop-input-build.json) completed
[40 new pairs](../website/e3-terminal.jsonl) using the same E3 binary
and server. P3 met all five timing targets in both groups.
P3 showed a query in a median 15.44 ms
and E3 in 1,586.66 ms. E3 started a T3
server each time. Keep this result separate from reconnection to a
running server and from display latency. The full local suite and the
installed CLI redraw test passed. The Mac passed three isolated installs,
legacy migration and rollback. The updated Mac app passed signature,
terminal, OpenAir and 45 Metal render checks. The physical iPhone was
still paired with no connection. The site remains local. It now includes
both E3 datasets. The static check matched 119 chart values. Chromium
verified 144 interactive values and both comparison layouts at 16
window widths. The new validation checks the SHA-256 of each complete
trial file as well as the binary hashes and order of the pairs.

**Next.** Exercise warm E3 reconnection separately from the fresh server
test. Use the [pinned releases](comparison-builds.md) for the remaining
desktop tests. Verify each setup and composer visually before measuring.
Recheck physical iPhone availability and preserve the last installed
build until the new one passes its launch and pairing checks.

## A1 and F2-1. Desktop setup and first input, December 12

The goal is active on master. [Build hashes](desktop-input-build.json)
identify the installations over `027573e`. The desktop changed since the
phone update. The CLI, gateway and iPhone package hashes stayed the same.

**Setup recovery.** A normal quit after Continue locally saved the
workspace. Interrupting the desktop first returned the user to onboarding.
The [regression](../desktop/src/tests.rs) failed because no session file
existed. The [desktop](../desktop/src/panels.rs) now saves the workspace
on leaving setup and reports a save error. Reopening in the Rust test
restored the original draft with no threads. On a private agent desk the
release opened the empty project after forced termination and accepted
typing without asking for setup again.

**Release.** The 332 Rust tests in `bin/test`, both Bend verdicts and
the four separate model and account tests passed. The Omarchy binaries
matched the release. The Mac passed three isolated installs, rollback,
signature verification and the local update. The desktop produced 45
Vulkan and 45 Metal renders. Both OpenAir checks passed. Xcode still
reported the physical phone as paired with its connection unavailable.

**Desktop comparison.** P3 Code met all four timing criteria in both groups.
[All 80 launches](../website/desktop-input.jsonl) opened the same empty
project and accepted the same text. Median launch through the first
prompt took 288.3 ms for P3 and 2,262.7 ms for T3 Code 0.1.16.
The [protocol and results](desktop-input.md) include p95, variability,
CPU, memory and the discarded incomplete attempt. Capture cost differed
by app, so frame latency remains open. Run `bin/goal --benchmarks` to
verify and compare both groups and see the untested references.

**Website.** The local Chromium check
verified all 72 values across six desktop chart selections, keyboard
switching and layout at 16 widths from 320 to 1920 pixels. The demo and
learning diagram agreed for typed text, a single word, empty input and
Unicode spaces. Both the 390 and 1390 pixel windows showed all four
poses of Boo and the scan. Reduced motion restored the still image.
A simulated graphics context loss switched from WebGL to visible software
pixels. The offline check matched 107 chart values
and now catches stale proof counts in the download. No public deployment.

## A1-T10 and D2. Phone follow-ups and conversation edits, December 12

The [release record](desktop-phone-checks.json)
identifies the local builds over `027573e`. Run `bin/goal` for the
inventory or `bin/goal --open` for outstanding checks.

**iPhone controls.** Use [Queue](phone-composer.md) while an agent
works. Undo leaves that run alone. The phone keeps up to eight messages
per thread across 16 threads. QR control sessions can recover paused
queues after a restart. A manual connection keeps them in memory.
Explicit disconnect clears them. There is no automatic retry after a
network error. The queue stays on the phone. Shared project drafts
remain available through Prompts.

**Reproduction.** A background refresh could briefly swallow a tap on
Queue. The [phone test](../remote/phone/src/tests.rs) presses Queue and
Undo with a read outstanding. Foreground requests now supersede that read.
The simulator check opens a second provider from
the CLI and confirms that withdrawing a follow-up keeps the original
turn running. It then changes the order, terminates the app, pairs again
and checks the transcript after the countdown would have expired. Resume
sent both messages once in the chosen order and preserved a new draft.

**Conversation changes.** Before the fix, a second client could change
the history behind a pending message. The [workspace test](../tests/workspace.rs)
reproduced the stale destination after editing a parent's earlier reply.
A [per-thread revision](../src/schema.sql) now changes on edit, undo or
redo. It covers messages inherited by a child through its handoff cutoff.
Later parent messages leave the child alone. The [send path](../src/run.rs)
checks this revision in the same transaction that saves the prompt.
Review and requeue any drafts saved with the old destination format.
The [gateway tests](../remote/src/tests.rs) cover reused receipts, a
competing turn, edit followed by undo, view access and older history.
The terminal test edits a reply during the three-second hold. Only the
original turn reached the provider.

**Release checks.** `bin/test` passed 308 workspace and 24 integration
tests plus both Bend checks. The four additional tests passed with the
local model and isolated accounts. In an earlier Brainshell run the
model returned an edit as text. No permission request appeared. A repeat
and the final build both exercised a real request, denied it and confirmed
the file stayed absent. The 40 local routing replays had 20 matches and
20 skips with zero provider calls. The migration rehearsal checked 19,756
messages and 92 attachments. A second import added zero messages.

The Omarchy install matched the release binaries. The Mac passed three
isolated installs, rollback, signature verification and the local upgrade.
Each platform rendered 45 scenes. The installed builds passed
`bin/check-lan mac` and `bin/check-device-sync mac` in temporary workspaces,
including eight skill folders and 13 MCP configurations. Physical keyboard
checks, phone attachments, transfers over 50 MiB and independent WAN tests
remain open.

**Device status.** The iOS 27.2 simulator used an iPhone 18 Pro Max profile
and decoded invitations over loopback. Xcode verified the ARM64 app,
executable bytes and signature. Two install attempts failed with
CoreDevice 4016. The paired physical iPhone reported an unavailable
connection. Its prior install remains the last confirmed version.
Repeat the [signed install](apple.md#install-on-a-physical-iphone) when
connected, then test Camera pairing and the full flow over Wi-Fi.

**F1.** Both Bend verdicts passed with 17 [laws](../proofs/README.md).
The four new ones cover the effects of one queue countdown. In temporary
copies, Bend rejected rearming on restart, ignoring a changed target,
swapping the current draft with the outgoing text and leaving the next
message armed after acceptance. These checks assume the gateway compares
the right values. They do not establish delivery over a broken connection.
`bin/check-website` matched 95 chart values, 336 passing tests and the
17 proof declarations against the local site. No public deployment.

## A1-T10. Two clients on one thread, December 12

The [installed release](desktop-phone-checks-multiclient.json)
includes the changes over `027573e`. Run `bin/goal` to see the inventory,
`bin/goal --open` for the gaps and `bin/goal --command` for a new thread.

**Reproduction.** On the [previous release](desktop-phone-checks-before-race.json),
a second CLI finished a turn during a terminal countdown. The queued
prompt ran after that intervening turn. The [store](../src/run.rs) now
checks the preceding turn under the same lock as the destination. A
client can advance its own queue with the turn it just started. A
different client cannot advance it. Old queues without this information
stay editable and need review. The check covers new turns. Edits to
older messages still need a separate test.

**Verification.** The [terminal test](../tests/terminal.py) on Linux
and macOS saw just the original and competing calls. The [Rune
tests](../desktop/src/outbox/tests.rs) on strixy checked the transcript,
the catalog and the recovered editor. The pointer test initially clicked
during the transition. It now waits for the paused controls to settle.
Escape can also take back a paused message after the earlier reply ends.
Repeat with `cargo test -p omarchycode-desktop --locked outbox::tests`
and `python3 tests/terminal.py target/release/omarchycode --queue-only`.

Run `python3 tests/terminal.py target/release/omarchycode --queue-files`
for the attachment boundary. Both systems rejected 50 MiB plus one byte,
then accepted exactly 50 MiB. After source deletion, cancellation,
restart and explicit resume, the received SHA-256 digest matched the
staged bytes. Larger transfers, phone follow-ups, a physical Mac keyboard
and iPhone camera pairing remain open.

**Release.** The Omarchy binaries matched the release. Mac signature,
three isolated installs, rollback and the final install passed. Both
platforms rendered 45 scenes. The suite passed 319 Rust tests and both
Bend checks. Four further tests passed with local models and isolated
accounts. All 40 Action routing cases passed with zero provider calls.
The repeatable migration imported 19,700 messages and 92 attachments
on the first pass and zero new messages on the second. The installed
Mac and Linux builds repeated the LAN fallback, project draft, skill
and MCP checks. The iPhone package was unchanged.

## A1. December 13 source inventory

`bin/audit-t3 UPSTREAM_CHECKOUT INSTALLED_APP_ASAR` reproduced the
[original inventory](t3-baseline.json) byte for byte. Append `--changes`
to reproduce the [release comparison](t3-changes.json). It reads Git
objects for `3cc5aa27`, v0.1.16 at `64fe9a63`, `34977e48` and
[review 367](t3-review.json) at `d18fcd3e` without changing the checkout.
The installed archive and CLI agreed on
`0.1.9-nightly.20261110.4491`.

The December 12 comparison covered 274 method names, 59 guides and
21 CLI commands. One method appeared in the [next snapshot](t3-changes.json),
bringing the total to 355 reference entries. Eight guide files and
twelve contract files changed across the three comparisons. These are
source counts. The full workflow audit is still open. This comparison
does not authorize any port.

The [goal inventory](../bin/goal) checks the installed archive digest,
the order of the snapshots and the review rows for changed guides and
new methods. On December 13 we verified that the earlier two comparisons
still match, then added the third. The table lists checks still to run.

| ID | Guide or method | Acceptance check still open |
| --- | --- | --- |
| A1-guide-browser | Browser | P3 Code never offers browser tools automatically. There is no Agent browser access setting or project override, the shared_tab tool is added only by hand, each tab needs explicit sharing, and P3 Code does not turn on Claude in Chrome. The lean launch, read when each session starts, already removes MCP servers ([test](../tests/first_request.py)). Decide whether to add automatic access before testing project overrides at the next session and removal of the offered tools. |
| A1-guide-keybindings | Keyboard | [Repeated Escape](escape-draft.json) passed on Omarchy and in the Mac terminal. Check native Mac and iPhone input, including focus in Find, dialogs, menus and the composer. |
| A1-guide-providers-claude | Claude | Exercise MCP sign-in, cancellation and project browser overrides. Send a correction during a long command or child job. P3 Code never steers a Claude turn: a follow-up waits in the queue for the next turn. Pull request updates reach Claude during a turn through its PostToolBatch hook. Passed December 13 with a scripted Claude: an update Claude ended before reading stayed undelivered, went out once with the next turn and was not repeated, and one read during the turn was not sent again ([test](../tests/claude_notices.py)). Still open: moving a shell command or subagent to the background after three seconds, which needs Claude Code's control for it and a live account. |
| A1-guide-providers-codex | Codex | Exercise MCP sign-in and verify the provider management permission on the computer and a linked device. |
| A1-guide-subagents | Subagents | [Phone group navigation](delegation.md#on-iphone) passed with 35 agents in the simulator. Exercise timeline links on desktop and phone, including a physical phone and active provider accounts. |
| A1-guide-thread-sidebar | Sidebar | Exercise mobile group creation, membership, collapse, rename, ungrouping and attention markers. Check settled groups disappear from the picker and reappear on reopen. Copy reference, Copy link, the `p3code://thread` link and the composer chip are built and tested ([thread references](#a1-guide-thread-sidebar-thread-references-december-13)); the system link handler waits for a decision. |
| A1-guide-updating | Update recovery | Passed December 13 on Omarchy. A workspace marked as newer stops the CLI with exit 78 before any change. Both services list `RestartPreventExitStatus=78`, and a transient systemd unit stopped once (`NRestarts=0`) with the file hash unchanged. The compatible version then read the same data ([test](../tests/migration.rs)). Builds before this change have no version check and cannot be fixed retroactively. |
| A1-guide-voice-input | Voice | Partial, December 13. Dictation added on Omarchy: the microphone button or Ctrl Shift D records with `pw-record` and voxtype's downloaded model transcribes it into the draft, unsent. Escape discards the recording. **Settings > Voice > Dictation on this device** turns it off per device and hides the button. Each transcription is its own process, so the model leaves memory when it ends and stays on disk ([test](../desktop/src/tests.rs)). Voxtype transcribed a synthesized clip correctly on strixy. Still open: a live microphone take, the Mac (Apple Speech) and the phone. |
| A1-method-issues.summaries | GitLab issue summaries | Test a single project with one key, 64 keys and an absent issue. Reject 65 keys. Keep missing results unknown and check fallback when the linked host lacks support. |

The goal inventory test rejects duplicate IDs, a
stale upstream reference, a missing snapshot, an unreviewed new method
and inconsistent source totals. It runs offline. A separate rerun of
`bin/audit-t3` rejected a copy of the installed archive with eight extra
bytes. The original archive and the pinned records matched again.

These changes to existing contracts also need workflow tests.

| ID | Area | Acceptance check still open |
| --- | --- | --- |
| A1-worktree-base | Worktrees | Check launch with and without an explicit base, project defaults, paths containing spaces and an older host that requires a branch. P3 Code checks the project folder, branch name and base before it changes anything. Passed December 13: an invalid or existing branch, an unborn HEAD, a folder outside Git and an ambiguous project folder each left no worktree folder, branch, Git worktree entry or project, and the next valid launch from a source path containing spaces succeeded ([test](../tests/workspace.rs)). P3 Code reports setup as one result rather than streamed stages, and paired devices do not create worktrees, so no subscriber can receive an unknown stage. |
| A1-plan-owner | Plans | Passed December 13 for imported T3 plans. T3 records the run that sent a todo list's latest update. The import keeps the turn that wrote a plan and the turn that last reported it, from the run ordinals, and orders plan updates by the reporting run, so an older copy cannot undo a later turn. A same-run update, a later turn completing the list, a reopened store and a stale copy kept turn 1 and turn 3 apart, and past work shows "Turn 1, updated in turn 3" ([test](../tests/migration.rs)). Proposed plans carry Markdown instead of steps. The installed build exited 1 and imported nothing for such a thread. The fixed import keeps the Markdown. All 431 todo lists in the local T3 database resolve their creating run in the same thread. P3 Code does not create plans of its own. |
| A1-model-refresh | Model picker | Refresh available models on demand through the orchestration client. Check linked machines and keep a usable list after a failed probe. |
| A1-review-vote | Pull requests | Distinguish an advisory approval from a required review. Check unknown status and the host's final decision. |
| A1-labs-warning | Settings | P3 Code has no Labs page or warning to accept. T3's labsWarningAccepted defaults to false. If a Labs page is added, store the acceptance with an unaccepted default for older profiles, then save an explicit choice and restart. |

## A1-T10. Terminal follow-ups and destination checks, December 12

The [build record](desktop-phone-checks-before-race.json)
identifies the installed Linux binaries and the Mac package over `027573e`.
The previous [handoff build](desktop-phone-checks-handoff.json) is archived.

**What changed.** Enter during a terminal reply used to leave the prompt
in the editor. Each pane can now queue eight messages with staged files.
Escape takes the selected prompt back without interrupting the current
reply. Use Up and Down to select, Ctrl+Up and Ctrl+Down to move, Ctrl+G
to pause or resume and Ctrl+T to attach a file. A canceled or failed turn
and a restored session leave the queue paused. The terminal also checks
that the pane is visible when the three-second hold ends.

**Destination.** Both clients check the queued thread, provider settings
and folders again under the thread lock before adding a message. If the
destination changed, withdraw the message and review it in the editor.
The [desktop tests](../desktop/src/outbox/tests.rs) changed the provider
during the countdown and kept a newer draft separate from queued files.
The [store test](../tests/workspace.rs) rejected another thread and a
changed folder. No rejected prompt appeared in history or the catalog.

**Reproduce.** Run `python3 tests/terminal.py target/release/omarchycode
--queue-only` for withdrawal, reordering, a changed source file, two panes,
cancel, failure, restart and a changed provider. On strixy, run
`bin/check-agent-terminal target/release/omarchycode`. Four isolated
Codex processes each had 4,096 messages. Escape in Foot restored the
draft while the first process continued and a second could be stopped
independently. These providers used local responses.

**Release.** `bin/test` passed 316 Rust tests and both Bend checks.
Four additional tests passed separately. Both installed clients rendered
45 desktop scenes. The Mac passed its signature, upgrade, rollback and
terminal checks. A temporary import copied 19,680 messages and 92
attachments. The repeat imported zero new messages. The local Actions
replay got 20 matches and 20 skips right without model calls. The website
check matched 95 chart values. `bin/check-device-sync mac` covered eight
skill folders and 13 MCP clients. `bin/check-lan mac` preserved drafts,
settings and an active turn through a simulated outage and fallback.

**Open.** Queues are local to each client. Check concurrent clients on the
same thread, large queued attachments, physical Mac keys and the iPhone
follow-up flow. The existing phone package is unchanged. Test physical
pairing and a real LAN to WAN transition. After dispatch, a branch can
omit the prompt from later context but cannot retract the provider call.

## A1-T11. Long provider handoffs, December 12

The [installed build](desktop-phone-checks-handoff.json) includes the handoff
fix on top of the [Action review build](desktop-phone-checks-actions.json).
The broader goal was paused at the time of this check. The inventory remains four verified, 30
partial and eight untested comparisons out of 42.

**Reproduction and fix.** With a 40,000-emoji reply, the previous build
sent only the 13 bytes of the new request. The [context builder](../src/run.rs)
now retains the opening and ending of an oversized message with a visible
omission notice. The history budget stays at 96 KiB and 32 messages.
Ordinary follow-ups use the same code. The full transcript stays on disk.

**Verification.** Both installed computers passed [five text boundaries
and the attachment test](../tests/handoff.py). The new branch showed 42
messages. Its first send included 32 recent messages and only the newly
attached file. No provider ran during the switch. The [Rune test](../desktop/src/tests.rs)
preserved the draft and a staged file after its original was deleted.
In a separate live Linux session the model picker showed the sharing
limits, the branch displayed a handoff marker and the draft stayed unsent.
These tests used local providers. Repeat the long transfer across live
provider accounts to check their own context limits.

**Release checks.** The Linux binaries matched the tested release and
the Mac passed signature, isolated installation and rollback checks.
Both rendered 45 scenes. The suite passed 311 Rust tests, four separate
provider and organizer tests, and both Bend checks. Migration into a
temporary workspace copied 19,629 messages and 76 attachments. Repeating
it added none. The installed Linux CLI passed the 40 Action regression
requests without model calls. The phone package did not change.

## Review a count from the composer, December 12

The [goal](goal.md) remains active on master. This [build record](desktop-phone-checks-actions.json)
identifies the local changes over `027573e` by release hashes. The desktop
and terminal checks below add evidence to partial rows. The totals remain
four verified, 30 partial and eight untested comparisons out of 42.

**Actions.** [Review Action](action-language.md#ask-for-a-count) recognizes
a single count, fills the file names and optional literal, and lets the user
review the current revision before a read. The [desktop test](../bin/check-knowledge)
used an isolated two-pane Rune session. The question about c.txt produced
4 with zero further provider calls, both prompt forms reached the catalog,
the training transcript kept its four messages and the other thread stayed
empty. The terminal also ran a direct count. The installed Mac passed the
single-use suggestion and refusal checks. The cross-client fixture
verified reuse between the host and shell with networking disabled.

**Selection.** In the [first comparison](action-language.md#finding-the-inputs)
the local grammar and model-confirmed grammar each scored 37/40. The model
with inputs supplied scored 27/40. We expanded the grammar after three
misses. The regression run and installed Linux replay each passed 40/40
locally. The unguarded model scored 24/40 on the repeat. Keep automatic
execution off. The next language checks need new wording, calibrated
confidence and operations beyond the seven read-only counts.

**A1-T10, B3-drafts, D4.** The live Escape check
withdrew a follow-up without stopping the active turn. Four isolated Codex
clients ran with 4,096 messages per pane in both interfaces. The Linux and
Mac releases passed draft, preference and live turn recovery
using private tunnels, plus eight skill folders and 13 MCP configurations.
Independent WAN recovery and a physical iPhone camera and LAN test remain
open. The iPhone package is unchanged from the preceding entry.

**Release and website.** Both installed desktops rendered 45 scenes and
passed the OpenAir checks. The isolated Mac installation and rollback
passed. The Linux executables matched the release after backup and
installation. The workspace passed 287 Rust tests, the integrations 24
and the separate provider and organizer runs four. Both Bend checks passed.
The temporary migration imported 19,612 messages, 143,599 events and 76
attachments. The next pass imported none. The local site passed 95 chart
value checks and browser checks at 17 widths with and without WebGL.
The website, upstream ports and repository retirements remain unpublished.

## Queued replies, numbered Actions and device sync, December 12

The [standing goal](goal.md) is active. This pass used the local master
worktree at `027573e`. The [release record](desktop-phone-checks-queue.json)
includes the Linux executable hashes, Apple package hashes before signing,
test counts and both migration runs. The 42 top-level checks keep their
previous classifications.

| Check | Evidence on this build | Open checks |
| --- | --- | --- |
| A1-T10 | [Five desktop queue tests](../desktop/src/outbox/tests.rs) cover order, file recovery, new typing, other panes, stop and restart. The live desk used Escape in the focused editor, first during the timer and then while a separate reply was running. The withdrawn text stayed out of the transcript. The original turn completed. | Check physical Mac keys, long attachments and simultaneous clients. Desktop queues stay on one computer. A dispatched prompt can be branched away from but cannot be recalled from the provider. |
| A1-T10, D2 | [Terminal](../tests/terminal.py) and [phone](phone-composer.md) use the same three-second hold. The iOS 27.2 simulator verified Undo, Back, backgrounding, Send now, automatic send and refresh after a stop. Xcode verified the signature and confirmed installation on the paired iPhone over Wi-Fi. | This simulator run used the decoded invitation over loopback HTTP. Physical camera, phone LAN control, transition to WAN and hardware keyboard remain open. |
| B3-drafts, D4 | The installed pair shared a project in temporary homes, deleted a draft through the control API, added a separate offline draft on each computer, reconnected and switched routes. Both copies converged without reviving the deletion or mixing other projects. The explicit System preference survived a fresh black default. Skill and MCP sync passed across eight skill folders and 13 client configurations. | The two routes used private SSH forwards to the installed gateway. Test the same interruption on an independent WAN. Draft sync requires a unique matching project name. |
| C4-plans | [Plans](model-rankings.md) separates Intelligence, T3 usage and Net value. Tests exercise partial months, fees after credits, exhausted accounts and ambiguous usage. | Estimates use the user's fee and supported T3 reports. Missing prices, other providers and independent commentary need evidence. |
| Actions | [Local checks](../bin/check-knowledge) verified two-file totals, literal filters, one-use menus, changed revisions, zero model calls on replay and skill review. Cross-client checks reused new files in both directions with the network disabled. Concurrent GitHub notices stay out of the original learning example. | [The language](action-language.md) covers verified text counts. Arbitrary command synthesis, calibrated confidence and unattended selection remain open. |
| D1, D5 | Installed on strixy and the Apple M2 Mac. 45 Vulkan and 45 Metal renders passed. The Mac upgrade and rollback rehearsal passed. Both OpenAir plugin suites passed. | Mac signing is local. The existing Mac native browser host was preserved. Verify extension permissions in the live profile. |

`bin/test` passed 281 workspace and 24 integration Rust tests, lint checks
and both Bend verdicts. Four separate Rust cases passed with the local
organizer model, live Brainshell and four concurrent installed Codex
clients using isolated loopback fixtures. The terminal and desktop each
handled four histories with 4,096 messages per pane. The local model was
stopped after testing. The import rehearsal checked 19,538 message bodies,
143,068 events, 821 historical work records and 75 files. A second pass
added no messages or events. No live history was replaced.

**Actions and the website.** [The paired test](action-language.md#what-the-digit-costs)
measured 32 held-out requests per format using the same local model and
files. Numbered choices used 4,376 total tokens and made 27 correct
decisions. Full commands used 5,324 and made 29 correct decisions. Five
incorrect selections on unsupported requests rule out unattended routing.
The next evaluation needs new requests, including conversions and
negative filters. Both pages passed `bin/check-website` with 86 chart
values and 309 test squares. The isolated browser check covered 17 widths
from 320 to 1,920 pixels, the new chart link, reduced motion and WebGL
fallback. The public deployment is unchanged.

**C4, reference.** Compared the downloaded [effort card clip](https://x.com/AdamHoltererer/status/2131809664442761236)
with the release render. The slider, selected effort, Fast switch,
Edit presets and Advanced controls are present. The release uses the
pink theme and shows available stops. The test profile has four stops,
while the sample frame has six. Exact styling and motion parity remain open.

## Desktop, accounts, drafts and iPhone, December 12

Local changes on master at `027573e`. [Run counts, release hashes and
migration rehearsal](desktop-phone-checks-before-queue.json) identify this candidate.
The top-level totals above are unchanged. These are checks within those
requirements.

| Area | Verified in this build | Remaining work |
| --- | --- | --- |
| A1, B3 | [Undo send and rewind](branches.md) passed with an idle and running provider, a stale turn, and Escape before and after worker creation. The installed Linux desktop held a prompt past the deadline after Escape and sent it once on the next Enter. Cross-provider handoff retained the draft and marked the branch. | Verify physical Mac keyboard behavior and longer context transfers. Recent text is limited to 32 messages and 96 KiB. A rewind preserves external side effects. |
| A1, B2, B4 | Pure black default, pink primary controls, in-place copy feedback, three project choices and safe creation with Git on master. The installed desktop launched a terminal in the selected repository on an isolated desk. | Pixel parity across all themes, hardware and T3 workflows remains open. |
| C1, C2 | Linked two enabled T3 Codex homes on strixy. Each returned its own weekly meter and reset data. The import regression covers a secondary instance with a shadow directory. A live Grok read returned the contents of a disposable file. Fixtures test one-time approval and empty or refused turns. | OAuth uses the system browser. Pi and Hermes are templates. End-to-end login and runs for every client are open. |
| C4 | Seven native charts and a two-variant comparison. The live pass covered 140 measured variants and cached reload. Plans ranks models available to each account, with reported usage and tiers. | Full site opens externally. No subsidy adjustment, historical subscription value or attribution of personal recommendations. Unmatched effort scores stay empty. |
| D1, D5 | Installed on strixy and the Apple Silicon Mac. 45 renders per machine. Mac install, rollback, local signature, CLI, PTY, native host fixture and Metal rendering passed. OpenAir plugin checks passed on both computers. | The Mac installer preserved an existing browser host. Check live browser extension grants and native display behavior independently. |
| D2, D4 | Xcode verified and signed the ARM64 package. Device inventory confirmed installation on the paired iPhone over Wi-Fi. Simulator tests covered direct QR link pairing over loopback HTTPS, revocation, saving, deleting and restoring drafts, editing and branching. The gateway tests covered two-way project draft sync. | Verify scanning with the physical camera, a real LAN session, and a handover to a configured WAN route. The simulator used the decoded link. |
| A3, E, F | Fetched T3 v0.1.16 and upstream revision `34977e48` for comparison. Both Bend verdicts passed. [Website evidence](website.md) covers 80 chart values, the interactive Action, and Boo’s four poses around the particle brain. | No blanket upstream merge, repository retirements or public deployment. Retain the commit review gate, verify each migration and measure the missing competitors. |

`bin/test` passed 261 workspace cases and 24 integration cases. All four
special-environment cases passed separately, including two local-model
organizer cases, the live Brainshell exercise and four concurrent Codex
clients using isolated loopback fixtures with 4,096 messages per pane.
The total is 289 passing Rust tests. The scripts also exercised layout,
GitHub, device scopes and reset-credit behavior. The final disposable T3
rehearsal checked 19,465 message bodies and 75 attachments. The second
import added no messages. This did not replace the user's live history.

## Brain mark, T3 model names and website, December 12

Working tree on master at `027573e` on strixy, unpublished in Git. The
website was deployed and the build installed on strixy. No commit, push,
Mac or phone build in this pass.

- The sidebar header reads [P3 Code](../assets/brain/lockup.png) in Geist
  Mono: P3 in black across the brain, then Code in the text color.
  `assets/brain/build.py` draws it from the website's particle brain,
  kerns the pair and centers it in the brain's bulk. The plain brain marks
  the empty conversation and first run. `bin/install` adds the lettered
  brain as the alternate icon `omarchycode-brain`. The monogram remains
  the default app icon.
- [Model names](../desktop/DECISIONS.md#conversation-and-settings) follow
  T3 Code's two rules, ported to `src/names.rs`. Claude offers the
  fourteen models T3 Code lists on this machine instead of three aliases.
  OpenCode models take their names from `opencode api model.list`. The
  composer shows the short name and a muted effort word with no
  separator. Threads saved with `opus`, `sonnet` or `haiku` keep working.
  Not matched: Claude's Ultrathink level and OpenCode effort levels.
- A project's edit button shows on hover or keyboard focus only.
- The [website](website.md) no longer names Tasto. Its homepage hero has
  the live brain, the brand and tab icon are the brain mark and the four
  product screenshots are current. Legacy `tasto` commands, links and
  data still work and other repository documents still mention the old
  name.
- `cargo clippy --locked -p omarchycode -p omarchycode-desktop --all-targets`
  reported nothing. `cargo test --locked -p omarchycode-desktop` passed 89
  tests with two ignored and `cargo test --locked -p omarchycode --lib`
  passed 42 with two ignored. `cargo check -p omarchycode-phone` passed.
  `--check-render` wrote 43 images and `--check-ui` passed on the debug
  build. `bin/test` and the integration checks were not rerun. The
  picker and trigger were compared with T3 Code's source and cached model
  list, not with a side by side capture of the running app.

## Cards, picker parity and Auto Hillclimb, December 12

Working tree on master at `027573e` on strixy, unpublished. No install,
commit, push, Mac or phone build in this pass. Fixtures used disposable
stores.

- Routine tasks open as [cards over the conversation](../desktop/DECISIONS.md#conversation-and-settings).
  Moving them out of full pages left the actions at the end of a scrolling
  form, below the card's edge. Five desktop tests failed on it: Send test,
  Approve and publish, Approve port and push, the usage fields and the
  branch actions could not be reached. The fields now scroll above a
  pinned action row in the edit, folder, project, provider, import,
  report and upstream cards. [Edit provider](../desktop/edit-provider.png)
  folds its three optional fields under one row.
- The [picker](../desktop/picker.png) was checked against T3 Code at
  `3cc5aa27`. Rows went from 28 to 32, the star target from 20 to 24,
  row corners to 4, rail corners to 6, popup corners from 12 to 8 and
  the list's top padding from 10 to 6. Column widths, the 16 provider
  mark on every row, text sizes and the effort column already matched.
  This compares source measurements and a Linux render. A side by side
  capture of the running T3 Code picker is still open.
- [Auto Hillclimb](../integrations/auto-hillclimb/README.md) is merged as
  native Rust in `src/experiments` with a card in Actions and the
  `p3code experiments` command. Its upstream repository still exists.
- `cargo test --locked -p omarchycode-desktop` passed 89 tests with two
  ignored. `cargo test --locked -p omarchycode --lib experiments` passed
  five. Clippy on the desktop crate reported nothing. `--check-ui` and
  `--check-render` passed on the debug build with 43 images. `bin/test`
  and the integration checks were not rerun.

## Organizer replies and GitHub delivery, December 12

Installed the working tree on master at `027573e` on strixy and the M2
Mac. See [build hashes, measurements and checks](github-provider-samples.json).
Both earlier desktops are still open. Reopen P3 Code after active work.
No phone update, published release, commit or push in this pass. All chat
and provider fixtures used disposable stores. No personal threads changed.

### A2. Organizer replies

The [folder button](../desktop/organize.png) opens a separate unsent
`$organize-threads` draft. The user can change the model and instructions
before Send. In a live Brainshell test, local Qwen returned four complete
labels followed by a paragraph. The decoder rejected the entire response.
The [new decoder](../src/organize.rs) accepts a single proposal followed
by a short, separate explanation. It discards that explanation. A second
object, duplicate ID, missing thread or invalid label still fails.

* Replayed the captured synthetic reply. Four labels reached review,
  the store was unchanged until Apply and Undo restored the initial state.
  The [regression tests](../src/organize/tests.rs) use synthetic examples.
  Run `cargo test --locked -p omarchycode --lib organize::tests -- --include-ignored`
  with the loopback model on port 8082. All 11 passed, including two live
  tests and the 36-thread review, apply and undo check.
* Three sequential runs of
  `bin/check-brainshell ~/.local/bin/p3code --desktop --analysis` passed
  with Qwen4 Low. Each verified model selection, the unsent organizer,
  a live proposal and no automatic changes. The four-pane Codex check
  measured 192.06 ms to the focused draft with 4,096 messages per pane.
  This is one observation including polling. It establishes no speed lead.

### GH7. PR creation and delivery

* PR replay extracts the
  [pinned T3 test cases](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/server/src/orchestration-v2/PullRequestSyncReactor.test.ts#L1037-L1146)
  as data. Run `bin/check-pr-parity ~/.local/bin/p3code target/audit/t3`
  with that checkout. The original Linux build matched six of 12 GitHub
  cases. Both new installs matched all 12, including the exact requested
  URLs. GitLab is excluded. Both passed `python3 tests/created.py ~/.local/bin/p3code`
  for retries, unlink and cancellation races, replays and prior ownership.
* [Installed client tests](../bin/check-tool-streams) on strixy used
  Claude Code 2.1.346 and OpenCode 2.5.1 with isolated local models and
  a simulated GitHub CLI. A failed shell command printing a PR URL did
  not cause a read. Success triggered one verification read. Only the
  owning thread received the subsequent failure. The Claude check held
  a model request open, inserted the failure and observed the notice in
  the next request after a tool call. With no tool there was no extra
  inference. Cancelling before the response left delivery pending.
* [Codex checks](../bin/check-actions) with 0.177.3 verified active
  delivery, direct pushes, linked PRs, attempts, restart and project
  fallback. A separate public read checked
  [run 48882722442](https://github.com/cli/cli/actions/runs/48882722442/attempts/1)
  in a disposable project. The API supplied no failed job. The event
  retained the run link. No live PR, GitHub write or notification change.
  See [enablement](../README.md#github-actions-alerts).
* GH7 remains partial. OpenCode receives notices on the next prompt.
  Claude needs another tool batch for mid-turn delivery. Additional
  profiles, complex scripts and paired watch state remain open.

`bin/test` passed 248 Rust tests, the integration scripts and both Bend
proofs. All four ignored cases passed separately. Both desktops passed
upgrade and recovery checks, `--check-ui` and 41 offscreen Rune renders.
Seven installed profiles matched the Linux bar. Thirty fresh CLI branches
from 1,000 messages took 5.99 ms median and 8.75 ms p95. Local logs use
`target/audit/prop-*`. The initial organizer failure is in
`target/audit/prv-brain-initial.log`.

## Organizer review, December 12

Installed on strixy and the M2 Mac from local master at `027573e` with
working changes. See [build hashes and measurements](organizer-review-samples.json).
Reopen P3 Code after your active work to use this version. Both machines
had earlier desktop processes open. No personal conversations were sent or
changed. No phone update, commit, push or public release in this pass.

### A2. Review by project

Choose the folder with two lines beside Projects. Lightning opens Actions.
The [new thread](../desktop/organize.png) starts with the
[`$organize-threads` skill](../skills/organize-threads/SKILL.md) in a
focused draft. The provider, model, effort and instructions can change
before Send. The installed desktop tests on both machines verified that
the draft remained unsent through a model change.

After Send, choose **Review changes**. Compare the current and proposed
titles and folders. All suggestions start selected. Toggle individual
threads, whole projects or the entire proposal. **Apply changes** saves
only the selection in one transaction. **Undo last sort** restores that
batch. Reopening a proposal shows pending changes for matching idle
threads. See the [Linux review](../desktop/organize-review.png) and
[Mac review](../desktop/mac-organize-review.png) with one suggestion skipped.

* The [Rune review test](../desktop/src/library/review.rs) opens 4,096
  suggestions in a 560 by 480 point window. It checks selection across
  pages, including a project split at the 24-row boundary. The
  [two-project test](../desktop/src/tests.rs) uses identical original
  titles. It applies one suggestion, then undoes it without touching a
  later edit in a skipped thread. [Core tests](../src/organize/tests.rs)
  verify loading a stored plan without project IDs, reopening it after
  apply and undo, and refusing a move between review and apply.
* `bin/test` passed 242 Rust tests, integration scripts and both Bend
  proofs. All four ignored tests passed separately. The organizer command
  below passed ten tests including two with local Qwen4. The same installed
  provider checks as [A1-T9](#a1-t9-live-and-saved-tool-calls) passed with
  disposable projects. No hosted inference was used for the fixtures.
* `bin/check-agents ~/.local/bin/p3code --desktop --history` measured
  155.53 ms from opening Organize to a focused unsent draft alongside
  other provider checks. Three sequential repeats took 79.91, 79.80 and
  216.34 ms with 4,096 messages per pane. Timings include polling. These
  four observations do not establish a comparison with T3.
* Both installs repeated the upgrade and recovery checks below. Both ran
  `--check-ui` and produced 41 offscreen frames using `--check-render`.
  The installed skills matched. The Linux bar matched all seven profiles.
  The 30-run branch test measured 5.86 ms median and 7.28 ms p95.
  Local logs are under `target/audit/sort-*`. A2 remains partial,
  including migration coverage and title quality on real collections.

## Provider tool activity, December 12

Installed on strixy and the M2 Mac from master at `027573e` with local
changes. [Build hashes, providers and samples](tool-samples.json) identify
this pass. Both older desktops were still running. Reopen P3 Code after
active work to use the new build. No personal chats were sent, moved or
renamed. No phone update, public release, commit or repository changes on
GitHub in this pass.

### A1-T9. Live and saved tool calls

Compared [T3 work groups](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/TimelineWorkGroupRows.tsx),
the installed Codex app-server schema and the installed provider streams.
The [Rune activity list](../desktop/src/work/rows.rs) shows running calls
and their outcomes. Opening the count while a tool runs keeps the list
open when the reply arrives. The latest 64 calls are visible. The most
recent 1,024 are saved with the full counts. Older calls may lack timing.
See the [Linux](../desktop/tool-activity.png) and
[Mac](../desktop/mac-tool-activity.png) renders of a sample failure and retry.

* [The log](../src/work.rs) matches native call IDs in memory. Shell v1 has
  names only. Same-name calls pair in start order. Started calls lacking
  a result at the end of a turn become interrupted. A completion without
  a start can still contribute one row. The provider controls which events
  are available. Custom profiles with extra launch options retain their
  existing text mode.
* [Codex events](../tests/created.py) cover concurrent same-name tools,
  reversed completions, duplicates, stale turns, declined commands, file
  changes and cancellation. [Native adapters](../src/provider/native.rs)
  separate text from thinking and tool data. The new activity fields use
  leaf filenames, tool identifiers, exit codes, line counts and timings.
  They omit commands, full paths, outputs, arguments and patches.
* `bin/check-agents ~/.local/bin/p3code --desktop --history` passed with
  Codex 0.177.3 and an isolated Responses fixture. A gated shell command
  in pane three opened, completed with exit zero and stayed expanded as a
  single saved row. Cancelling pane two left the others running. The TUI
  run without `--desktop` passed too.
* `bin/check-tool-streams ~/.local/bin/p3code` used Claude Code 2.1.346
  and OpenCode 2.5.1 with private loopback model fixtures. Each client read
  a disposable file. The model received its contents. Each history had
  one timed call and a clean answer. Neither test used a hosted model.
* `bin/check-brainshell ~/.local/bin/p3code --desktop --analysis` exercised
  installed pBrainShell, local Qwen4, reading a file, saved activity,
  denied edits and stopping. Live provider checks ran on Linux. Test
  native accounts, remote streams, overlapping shell calls without IDs
  and physical assistive navigation separately. A1 remains partial.

### A2 and release checks

* The [organizer](#a2-organize-threads) draft and installed skill matched
  the previous captures on both machines. In one release run with four
  4,096-message panes, opening the unsent draft took 105.02 ms and finding
  an older message took 131.98 ms, including polling. The local Qwen4
  test returned a proposal after explicit Send and left it unapplied.
  `cargo test --locked -p omarchycode --lib organize::tests -- --include-ignored`
  passed nine checks including review and undo on 36 disposable chats.
* `bin/test` passed 239 Rust tests, the script checks and both existing
  Bend proofs. All four ignored tests passed in the separate runs above.
  `bin/install`, `bin/package-update`, `bin/check-update` and
  `node omarchy/check-installed.mjs` passed. Seven enabled profiles
  matched. `bin/bench-branches ~/.local/bin/p3code` measured a 6.00 ms median
  and 8.43 ms p95 across 30 launches on a 1,000-message branch.
* `bin/mac-build`, `bin/package-update macos-aarch64`, `bin/apple-stage mac`,
  isolated `check-mac`, `apple-install mac-local` and strict signature
  verification passed. Each installed desktop ran `--check-ui` and produced
  40 offscreen frames with `--check-render`. Local logs use
  `target/audit/tool-*`. These tests do not establish a speed ranking.

## Organizer and live replies, December 12

Installed on strixy and the M2 Mac from local master at `027573e` with
working changes. [Build hashes, captures and measurements](live-samples.json)
identify this pass. Both machines still had an older desktop open. Quit
and reopen P3 Code after active work to pick up the installation. No
personal chats were submitted, renamed or moved. No phone changes, public
release, commits or repository removals in this pass.

### A2. Organize threads

Use the folder with two lines beside **Projects**. Lightning opens Actions.
The [organizer draft](../desktop/organize.png) starts with the bundled
[`$organize-threads` skill](../skills/organize-threads/SKILL.md).
The [Mac version](../desktop/mac-organize.png) has the same controls.
Choose the provider, model and effort or edit the request before Send.
Then review the proposal. Apply changes is a separate step.

* The installed desktop checks changed models with zero sent messages and
  no agent job. [Rune tests](../desktop/src/tests.rs) switched from Codex
  to Claude Sonnet with high effort, relaunched, restored both drafts,
  and exercised explicit Send, review, Apply and Undo with a test provider.
* `bin/check-agents ~/.local/bin/p3code --desktop --history` ran four
  installed Codex processes against a private loopback fixture. With 4,096
  messages per pane, Organize to focused draft took 92.08 ms. A search
  for an older message took 144.15 ms. Each is one trial including polling.
* `bin/check-brainshell ~/.local/bin/p3code --desktop --analysis` selected a
  local Qwen4 model, checked that the draft was unsent, submitted it and
  obtained a proposal without applying it. The same test read a file,
  opened and closed the saved tool list, denied a write and tested stopping.
* `cargo test --locked -p omarchycode --lib organize::tests -- --include-ignored`
  passed nine checks with the local model on port 8082. The new
  [batch test](../src/organize/tests.rs) used a loopback profile
  and 36 synthetic chats. In the recorded trial the model chose the requested
  folder for every chat in batches of 32 and four. The test verifies every
  applied label against the plan and restores the original titles and groups.
  Unconstrained folder consistency on real projects remains unverified.

### A1-T8. Live selection and tool activity

Compared T3 at `3cc5aa2`, including its
[assistant rows](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/TimelineAssistantRows.tsx)
and [work groups](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/TimelineWorkGroupRows.tsx).
Select streaming Markdown and choose Cite or Ask in side chat. Reading
starts from saved text only. [Source links](../src/citation.rs) follow
the original turn, even if another pane sends its quote first. A digest
of the prefix through the selection preserves repeated passages as more
text arrives. When that prefix changes, only a unique match in the same
answer can be highlighted. Cancellation never links to a retry.

The sidebar follows the current job while storage refreshes. Elapsed
time, tool outcomes, progress and approvals stay separate from the answer.
Expand the tool count to see up to 64 recent completions. The
[activity log](../src/work.rs) saves the most recent 1,024 and the full
count. The list shows names and outcomes. Old messages without timing
remain unchanged.

| Installed desktop | Live quote | Expanded activity |
| --- | --- | --- |
| Linux, Vulkan | [Selection](../desktop/live-selection.png) | [Tool calls](../desktop/tool-calls.png) |
| Mac, Metal | [Selection](../desktop/mac-live-selection.png) | [Tool calls](../desktop/mac-tool-calls.png) |

### Reproduction and remaining checks

* `bin/test` passed 235 Rust tests, the script suites and both existing
  Bend proofs. The four ignored tests passed in the separate runs above.
  [Selection tests](../desktop/src/citations/tests.rs) cover a growing
  reply, cross-pane send, restart, ambiguous revisions and cancellation.
  Core tests cover legacy links, project scope and 1,025 tool completions.
* `bin/install`, `bin/package-update`, `bin/check-update` and
  `node omarchy/check-installed.mjs` passed on Linux. The installed bar
  parser matched seven enabled profiles. `bin/bench-branches ~/.local/bin/p3code`
  measured 6.21 ms median and 8.04 ms p95 over 30 CLI launches with a
  1,000-message branch. These samples do not rank competing apps.
* `bin/mac-build`, `bin/package-update macos-aarch64`, `bin/apple-stage mac`,
  isolated `check-mac`, `apple-install mac-local` and strict signature
  verification passed. Both installed desktops ran `--check-ui` with a
  gated local reply and produced 40 offscreen frames with `--check-render`.
  Logs are under `target/audit/live-*`. The expanded tool images use sample
  records. Real tool interaction was exercised on Linux.
* Continue with provider-specific work details, intermediate tool states,
  keyboard and assistive navigation, phone controls and physical device
  checks. The broader A1 and A2 rows remain partial.

## Desktop release checks, December 12

Local master at `027573e` plus working changes. [Hashes and raw samples](voice-samples.json)
identify the installations on strixy and the M2 Mac. Both machines still
had an earlier desktop open. Reopen after active work to use this build.
No personal threads were sent or reorganized. This pass did not change
the iPhone app, repository history or public releases.

### A2. Organize before sending

The installed `--check-ui` now [clicks the Projects folder button](../desktop/src/check.rs)
on both desktops. In an isolated store, it opens a separate thread with
the skill draft focused, picks a different model, verifies zero messages
and agent jobs and returns to the original draft. Lightning still opens
Actions. See the [Linux](../desktop/organize.png) and
[Mac](../desktop/mac-organize.png) renderings. The bundled skill hashes match.
The provider, model, effort and edited draft survived reopening the test
workspace. The scripted provider received the skill only after Send.
The test checked the proposal, explicit Apply and Undo separately.

- `bin/check-agents ~/.local/bin/p3code --desktop --history` passed with
  four installed Codex processes against an isolated loopback fixture.
  With 4,096 messages per pane, opening the unsent draft took 86.04 ms
  including polling. This was a single release trial.
- `bin/check-brainshell ~/.local/bin/p3code --desktop --analysis` passed.
  The selected local Qwen4 model returned a saved plan and the original
  labels stayed in place. `cargo test --locked -p omarchycode --lib organize::tests -- --include-ignored`
  passed all eight tests, including rejection of an invalid final batch.

### A1-T6. Selection controls

Compared T3 at `3cc5aa2` with its
[selection toolbar](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/AssistantSelectionToolbar.tsx).
Tab reaches the visible actions and preserves the selected text. The last
action lets Tab leave the menu. Settings > Keyboard offers an optional
Ctrl+Shift+E or Command+Shift+E binding for Cite. Regression tests cover
a parked side draft in the same pane slot, returning to a visible quote
without a pending scroll, and restoring a comment at the UTF-16 limit.

### A1-T7. Read aloud

Compared the T3 [settings](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/settings/ReadAloudSettingsSection.tsx)
and [transport](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/ReadAloudBar.tsx).
Voice starts off. Choose an installed voice, preview it or hover over a
saved reply. Selecting text adds Read from here. The local player skips
code blocks by default and highlights the passage. It can pause on
switching threads. Returning to a passage works across panes. A changed
reply version in refreshed history stops the old playback.

| Installed desktop | Settings | Selection | Playback |
| --- | --- | --- | --- |
| Linux, Vulkan | [Voice](../desktop/voice.png) | [Read from here](../desktop/read-here.png) | [Player](../desktop/read-aloud.png) |
| Mac, Metal | [Voice](../desktop/mac-voice.png) | [Read from here](../desktop/mac-read-here.png) | [Player](../desktop/mac-read-aloud.png) |

The images use sample conversations, voice lists and playback state.
The [silent player tests](../desktop/src/speech/tests.rs) check the actual
passage, child process suspension, resuming, speed changes, moving to a
new passage, replacement, failure, cleanup and draft preservation.
`--check-voice` ran five times per desktop with real local voices at
0.75×, 1×, 1.25× and 1.5×. The median time at 1× to produce and validate
the sample file was 887 ms using Piper on strixy and 735 ms using the
Mac system voice. This includes process launch and polling. No audio
was played through a physical output.

### Verification and open work

- `bin/test` passed 229 Rust tests plus the script suites and both existing
  Bend proofs. The three ignored tests passed in the separate checks above.
  Linux install, upgrade, reinstall, alias collision and the installed
  Omarchy usage parser passed. `bin/bench-branches ~/.local/bin/p3code`
  measured 5.78 ms median and 7.27 ms p95 over 30 launches.
- `bin/mac-build`, both `bin/package-update` targets, `bin/apple-stage mac`,
  isolated `check-mac`, `apple-install mac-local` and strict signature
  verification passed. Both installed desktops ran `--check-ui` and
  produced 38 offscreen frames with `--check-render`. Local logs live in
  `target/audit/voice-*`.
- The goal remains active. Next compare selections during streaming,
  extended voice providers, word timing, dictation, real speaker playback,
  assistive technology and phone controls. Check folder consistency across
  real multi-batch proposals. These timings do not rank competing apps.

## Organize threads and selected passages, December 12

Local master at `027573e` plus working changes. [Build hashes and measured
samples](organize-samples.json) cover the installed Linux and M2 Mac builds.
Both desktops had an older window open. I left those processes alone.
Reopen after active turns. The phone app, public releases and remote
repositories are unchanged. No personal chats were sent or reorganized.

### A2. Organize threads

The folder with lines beside Projects opens a separate thread on
[Linux](../desktop/organize.png) and [Mac](../desktop/mac-organize.png).
Lightning stays with Actions. The import page uses the same operation.
The draft begins with the bundled [skill](../skills/organize-threads/SKILL.md).
It carries over the current provider and explicitly selected model and effort.
The user can edit the draft, change providers and close or switch threads
without dispatch. Removing the leading skill name disables the special
request. Pasting that name into an unrelated thread grants no history access.

On Send the [organizer](../src/organize/agent.rs) reads up to 4,096 eligible
conversations across projects, skipping active turns, empty threads and
previous results. Each call receives up to 32 entries with numeric IDs,
current title and folder, and the first 14 words or 100 characters of the
opening user message, whichever is shorter. These excerpts can be sensitive.
A fresh temporary directory is used per call. Codex uses read-only mode
and Claude has tools disabled. Other provider commands retain their own
permissions. The skill's no-tools instruction cannot sandbox a custom command.

The response must cover every supplied ID exactly once. Cancelled and
malformed batches produce no proposal. Review changes reopens the saved
proposal after restart. Apply and Undo recheck titles, groups and activity
within a transaction. This changes sidebar labels only. Options keeps
offline rules, local inference and undo available.

### A1. Quote a selection

Compared T3 at `3cc5aa2`, including the
[selection toolbar](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/AssistantSelectionToolbar.tsx)
and [source resolution](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/citationProcedure.ts).
Drag across saved assistant text to [cite a passage](../desktop/cite.png)
or start a separate side draft. [Quotes](../desktop/quote.png) have comments,
removal and source navigation. [Mac selection](../desktop/mac-cite.png)
and [Mac draft](../desktop/mac-quote.png) use the same Rune controls.
Source positions remain local. Excerpts and comments go into the prompt.
Tests cover backwards selection, Markdown formatting, persistence, sending
and an older page with an edited source. A duplicate match after an edit
keeps the quote and reports the ambiguity without highlighting the wrong text.

### Reproduction

- `bin/test` passed 222 Rust tests across the workspace and integrations,
  plus the script suites and both existing Bend proofs. Three ignored
  tests passed separately. The proofs cover their existing invariants.
- `cargo test --locked -p omarchycode --lib organize::tests -- --include-ignored`
  passed eight tests. The cancellation case checks zero calls before a
  cancelled run and rejects a foreign ID after a valid first batch of 32.
- `bin/check-agents ~/.local/bin/p3code --desktop --history` passed nine
  consecutive final trials in the release Rune runtime. Four installed
  Codex CLIs used a loopback Responses fixture and 4,096 messages per
  pane. From click to focused unsent draft after restoring the workspace,
  the median was 83.53 ms including polling. The selected account received
  only the expected metadata on Send. The proposal reopened from the store.
  Search under load took a median 127.38 ms. `bin/bench-branches ~/.local/bin/p3code`
  measured 5.22 ms median and 6.22 ms p95 across 30 launches.
- `bin/check-brainshell ~/.local/bin/p3code --desktop --analysis` used
  Qwen4 35B A3B Low locally. A real skill response produced a reviewable
  plan without changing the fixture groups. A separate scripted provider
  checks edited instructions, explicit review, apply and undo.
- `bin/install`, `bin/package-update`, `bin/check-update` against the previous
  binaries and `node omarchy/check-installed.mjs` passed on strixy.
  `bin/mac-build`, `bin/package-update macos-aarch64`, `bin/apple-stage mac`,
  isolated `check-mac`, `apple-install mac-local` and strict signature
  verification passed on the Apple path. Both installed skills matched
  the source. Each desktop passed `--check-ui` and generated 35
  `--check-render` frames. Local logs are under `target/audit/organize-*`.

The goal remains open. Next compare T3 selection shortcuts, read-aloud
and streaming selections. Check multiple batches with real provider
accounts, folder consistency across batches, accessibility and phone
controls. No performance ranking against other apps follows from these runs.

## Turn markers and in-thread search, December 12

The installed Linux and Apple Silicon builds include the working tree on
master at `027573e`. The [Linux turn strip](../desktop/turns.png),
[Mac turn strip](../desktop/mac-turns.png), [Linux search](../desktop/find.png)
and [Mac search](../desktop/mac-find.png) come from the installed binaries.
[Revisions, hashes and raw timings](find-samples.json) identify this build.
Both machines still had an earlier desktop process open. I left them
running. Reopen the app after finishing any active turns. The phone build,
remote repositories and published releases did not change in this pass.

### A1-T1 and A1-T5

Compared T3 at `3cc5aa2`, including
[TimelineMinimap](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/TimelineMinimap.tsx),
[ThreadFindBar](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/ThreadFindBar.tsx),
[useThreadFind](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/useThreadFind.ts)
and the [default shortcuts](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/packages/shared/src/keybindings.ts).

| ID | Reproduced | Still open |
| --- | --- | --- |
| A1-T1 | After two prompts, hover, scrub, click or use the keyboard to jump. Rune exposes the turn number, prompt excerpt and adjustment controls. The marker tests check 8 point spacing, expansion to 24 by 2 points and the selected message at 100%, 125%, 150% and 200% scale. | Physical display and VoiceOver checks, plus comparison with a running copy of T3 |
| A1-T5 | Ctrl+F or Command+F opens the current pane's search. Enter, Shift+Enter and the arrows cycle through individual matches. Escape returns to the draft. Reopening selects the query. The sidebar and Ctrl+Shift+F or Command+Shift+F search the workspace. | T3's tool rows, folded activity, rich citations, and native mobile search remain separate work. The [desktop limits](../desktop/DECISIONS.md#finding-text-without-losing-the-thread) apply to very large threads. |

Run `cargo test --locked -p omarchycode-desktop minimap` and
`cargo test --locked -p omarchycode-desktop find::`. Ten tests cover
interaction and layout, Unicode, formatting boundaries, stale queries,
two matches far apart in one reply, a 190-turn history, incremental
output and split-pane isolation. The first implementation located the
correct message but landed below it after a backward page change. The
fix anchors the highlighted range to the message inside its own pane.
The bar has a dedicated row after an overlay obscured the first prompt.

### Release checks and measurements

- `bin/test` passed with 215 Rust tests, the integration suites and Bend
  proofs. All three ignored checks passed separately. The organizer's
  first two attempts failed during a local engine startup problem. With
  the model loaded, `cargo test --locked -p omarchycode --lib organize::tests -- --include-ignored`
  passed all seven cases. `bin/check-brainshell ~/.local/bin/p3code --desktop --analysis`
  passed against the local Qwen4 engine.
- `bin/check-agents ~/.local/bin/p3code --desktop --history` uses the
  release Rune test binary and four installed Codex processes with
  isolated accounts and a loopback streaming fixture. The initial debug
  harness timed out during the combined exercise. The rerun passed with
  a more precise visibility assertion. The optimized harness preserves
  the existing timeouts. All 18 final trials reached message 11 of 4,096
  in pane four while the four providers streamed. The median from paste
  to confirmed visibility was 237.52 ms across nine runs overlapping other
  checks and 108.87 ms across nine subsequent runs. These are local
  interaction measurements. They establish no ranking against other apps.
- `bin/install`, `bin/mac-build`, `bin/apple-stage mac`, the Mac
  installation and rollback tests, signature verification and `bin/check-update`
  passed. The installed desktop passed `--check-ui` and produced 32
  `--check-render` frames on each of Intel Vulkan and M2 Metal.
- `bin/check-lan mac` passed QR pairing, offline edits, conflict handling,
  live route fallback, alert deduplication and revocation. The median of
  nine unchanged syncs including CLI launch was 55.51 ms.
  `node omarchy/check-installed.mjs` found seven enabled profiles and six
  current windows. `bin/check-actions-live ~/.local/bin/p3code` retrieved
  a real [failed run](https://github.com/cli/cli/actions/runs/48882722442/attempts/1).
  `bin/bench-branches ~/.local/bin/p3code` measured a median 4.70 ms
  and p95 6.33 ms over 30 invocations.
- Local logs are under `target/audit/find3-*`. Next compare the
  conversation reference and citation actions with the pinned T3 source.
  The existing turn index still covers 4,096 recent prompts plus the open
  page. The overall goal and the unresolved checks below remain active.

## Conversation navigation and PRs, December 12

Working tree on master at `027573e`. These are incremental checks for A1,
B1 and B3. The previous installation record follows below.

### Installation and checks

The [hashes and raw timings](turn-samples.json) describe the preceding
build. The turn strip captures above were refreshed with in-thread search.
The previous iPhone build is unchanged. There was no publication or deletion.

- `bin/test` passed with 208 Rust tests, plus the integration suites and
  Bend proofs. A previous account fixture echoed stdin and broke on the
  native protocol. The shell verification now exercises the account fixture
  over JSON, retaining the isolated home and credential checks.
- `bin/install` and `bin/check-update` passed on strixy. The Mac passed
  `bin/mac-build`, `bin/apple-stage mac`, the isolated install and rollback
  check, `apple-install mac-local`, PTY, and signature verification.
  `p3code-desktop --check-ui` and `--check-render NEW_DIRECTORY` ran on
  both installations. Each produced 31 frames, using Vulkan and Metal.
- The three environment-dependent tests passed separately with
  `bin/check-agents ~/.local/bin/p3code --desktop --history`,
  `bin/check-brainshell ~/.local/bin/p3code --desktop --analysis` and
  `cargo test -p omarchycode --lib organize::tests -- --include-ignored`.
  Four installed Codex processes used a local model fixture with 4,096
  messages per pane. The separate Brainshell check exercised Qwen4 Low.
- `bin/check-actions-live ~/.local/bin/p3code` retrieved an actual
  failure from cli/cli. `node omarchy/check-installed.mjs` verified seven
  enabled profiles and six usage windows. Both user services were active.
- `bin/bench-branches ~/.local/bin/p3code` measured 30 fresh CLI invocations
  against a warm 1,000-message store. The median was 4.70 ms and p95 was
  6.04 ms. `bin/check-lan mac` verified QR pairing, offline edits,
  conflict handling, deduplication of a delivered alert, fallback and
  revocation. Nine unchanged syncs including CLI launch took a median
  66.27 ms. These measurements do not establish a ranking against T3.
- Local logs are in `target/audit/nav3-*.log`. Test profiles contain no
  real conversations.

### Timeline parity

I compared the [timeline minimap](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/TimelineMinimap.tsx),
the adjacent logic, preview data, wheel forwarding, overlays, user and
assistant rows in the same pinned T3 source. The Rust implementation
lives in `desktop/src/minimap`, `desktop/src/reading.rs` and `src/timeline.rs`.

| ID | Reproduced in P3 Code | Remaining checks |
| --- | --- | --- |
| A1-T1 | [Turn marks](../desktop/turns.png) start at two prompts. They are 2 points tall on 8 point centers. Lines widen from 8 to 24 on hover, with neighbors at 16 and 10. Visible turns brighten. Narrow panes reveal the strip on hover. | Physical screen reader checks and a live side by side comparison |
| A1-T2 | Scrub to preview the prompt and last answer. Release to jump. The wheel moves the transcript. Arrow keys, Home, End, Space and Enter work on the focused strip. The desktop holds 128 messages per pane. Longer conversations use an index of up to 4,096 recent prompts plus the current page, with older previews read on demand. | T3-specific citation chips, remote subagent references and the oldest pages outside the index |
| A1-T3 | Scroll to end restores the live page and can show work or an approval. A second pane keeps its own scroll position. | T3's complete status summaries, attachment drop overlay and playback |
| A1-T4 | Hover to fork at a saved message without waiting for a later turn. A separate quote control inserts up to 600 characters above a draft. | T3's structured response references, prompt permalinks, provider-native fork continuity and full tool grouping |

Run `cargo test --locked -p omarchycode-desktop minimap` and
`cargo test --locked -p omarchycode-desktop quote_and_fork`. The Rune
runtime tests exercise pointer input, focus, scrolling, a 190-turn
cross-page jump and return, and a fork with a real turn held open.
A stale version, edit or resend still fails during a live turn.

### GitHub parity

GH7 now covers a [verified Codex creation](github.md#linked-items).
Compared the T3 `PullRequestSyncReactor` and its command fixtures.
P3 Code uses native Codex app-server events for standard profiles. A
bounded, background GitHub read verifies the new PR without consuming
chat text. Repeated events share a per-turn receipt. Removing a pending
link suppresses a late response. An existing CI owner always wins.
Subscriptions remain opt-in. Manual and synced links do not claim alerts.

`tests/created.py` exercises wrong numbers, stale turns, failed commands,
retries, replay, cancellation, unlink during verification, and owner
conflicts. `bin/check-actions` runs installed Codex with a loopback model,
isolated GitHub CLI and no external network. Its command created a fixture
PR, then the next model input contained the associated failure. No real
PR was opened. Complex shell programs and other providers remain open.

## P3 Code, December 12

Shared master `027573e` with local changes. The installed artifacts include
the working tree. These are local builds. No public release, production
site deployment or project deletion was made in this pass.

| Target | Evidence | What to check next |
| --- | --- | --- |
| Linux x86_64 | `bin/install`, `p3code-desktop --check-ui`, 30 Vulkan captures. Desktop SHA-256 `4a2c71d2138d32f2154d64150da3fa6b2206f435e6f8f84d3dd2e17e6f44eb68`. CLI `9ab6d30479f214dbe44fd769680b7a723b1acba003dbea8e3eb68ae78e411588` | Check a normal interactive session against T3 at the same scale |
| M2 Mac | `bin/mac-build`, `bin/apple-stage mac`, isolated `check-mac`, local installation, signature verification, PTY and 30 Metal captures. Desktop `05442a84a1ed5f5d88f854b4f00e6f8a06ab4a122b1640c893184bea5df7a1b2`. CLI `421abd4f51b397385804d5fbc46d16cecabeef908a7aea26ff76190aa2c5aa12` | Tasto.app still holds the P3 Code bundle. Check notarization and live account flows |
| iPhone | `remote/phone/unsigned-ipa` SHA-256 `402e94d648a82d426e831bcf5f045cd89226d1b5da664f5c049249dc1b218aed`. Xcode team provisioning, signature and installed bundle confirmed by `apple-job iphone-xcode`. Keychain access unchanged | Physical launch and camera pairing against a trusted gateway |

### What shipped locally

- **A1, A2.** Welcome and Settings > General discover local sources. Four
  opt-in imports read T3 projects, history and supported settings, Codex
  and Claude JSONL and OpenCode SQLite text. New native threads retain the
  last compatible model and supported Codex effort. A repeat import leaves
  later local selections intact. OpenCode checks the CLI's connection list
  on request. Only a count is shown. Its interactive login still uses the
  terminal. Private provider credentials
  stay separate. The earlier T3 import remains in place. Native transcript
  coverage uses fixtures. No bulk reorganization of the user's chats ran.
  Existing threads can be grouped and retitled with local rules or a
  loopback model. Preview, stale-write rejection and undo are transactional.
  Project edits switch to an existing checkout, preserve the original
  import root and clear old shell sessions. Git remotes are unchanged.
  Fork now snapshots committed messages. Merge with appends a second
  transcript from the same project and working folder to a new branch.
- **B1, B2.** Compared the [T3 reference](https://github.com/pingdotgg/t3code/tree/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src)
  including onboarding, model selection, base typography and Appearance.
  The [chooser](../desktop/picker.png) resolves the model and effort from
  the thread, CLI flags and supported settings. Provider-selected defaults
  can remain unknown. Added thread state labels, draggable side panels,
  reset gestures, Pull requests, the P3 mark and [appearance controls](../desktop/mac-settings.png).
  Contrast, font weight and motion are saved per desktop. Composer Actions,
  prompts and rankings stay over the thread. An exclamation mark in an
  empty composer opens Actions. Editing a file target or undoing an
  existing revision is supported. General action authoring remains open.
- **C.** Inspected the public Artificial Analysis leaderboard and its
  frontend structure using REA. Local reference files are in
  `target/audit/p3-aa`. The panel queries measured variants and offers
  five orderings with six fields, provider mapping and a query cache.
  A [skill](../skills/artificial-analysis/SKILL.md) ships on both desktops.
  Advanced filters, all site charts and parity with every metric are open.
- **D.** The phone uses iPhone Camera and a reviewed invitation. The
  desktop checks the local gateway identity before issuing a scoped code.
  A private trusted HTTPS route and key are still needed on the host.
  The default gateway is not provisioned on strixy. No public port was opened.
  On iOS 27.2, simbox dev test passed launch. The bin/check-phone QR
  test passed cancellation before pairing, explicit grant, stale write
  rejection, history paging, edits, undo, branch, regeneration, delegation,
  local and remote cancellation and disconnect. The test decodes a QR
  image and hands the link to the OS. It does not exercise a hardware
  camera. The simulator started off, was stopped and returned to automatic
  GPU selection. Logs are target/audit/p3g-device.log and p3g-phone-3.log.
- **Updates.** Settings > Support & updates uses GitHub CLI to check a
  newer immutable release and verify the selected platform asset before
  running its installer. Package with `bin/package-update` and run
  `bin/check-update` against a previous binary directory. A Linux upgrade,
  repeat install and alias collision passed. On the M2 the macOS package
  installed twice in a disposable home, preserved
  the black theme and passed signature checks. No live immutable release
  was available to test download through restart. The Mac installer passed
  isolated upgrade and rollback.
- **Website.** The local [homepage](../website/index.html) uses four
  actual app renders and a separate Actions page. Checked JS syntax and
  122 references and assets across the HTML and CSS. Production and browser
  layout checks remain open.

### Reproduce the checks

`bin/test` passed 203 Rust tests with three provisioned separately. It
also ran the CLI, integration, widget, QR, migration, alert routing and
proof checks. Local evidence is in `target/audit/p3i-ci.log`.
`cargo test --locked -p omarchycode --lib organize::tests -- --include-ignored`
passed all seven, including the local model on synthetic chats.
`bin/check-agents ~/.local/bin/p3code --desktop --history` passed concurrent
routing, four 4,096-message transcripts, resizing and cancellation.
`bin/check-brainshell ~/.local/bin/p3code --desktop --analysis` passed
structured reads, denied edits and selecting Qwen4 Low through the Rune
benchmark panel after increasing the bounded wait for a live tool call.
`node omarchy/check-installed.mjs` verified seven enabled profiles and
six current usage windows. `bin/check-lan mac` verified pairing, conflicts,
offline changes, receipt deduplication, local preference, fallback and
revocation in two disposable homes. The unchanged sync median across
nine runs was 72.19 ms including CLI launch. See `target/audit/p3i-lan.log`.
The Mac suppressed a queued alert after syncing its delivery receipt. The read-only live GitHub check retrieved a public failure without
a failed job name, which the alert treats as optional.

[Local measurements and artifact hashes](p3-workspace-samples.json) include
the installed CLI and desktop builds on both devices. Thirty fresh CLI
processes each forked a 1,000-message conversation in a warm temporary
store with a median of 6.01 ms and a p95 of 6.58 ms. Reproduce with
`bin/bench-branches ~/.local/bin/p3code`. This timer includes process
startup and the database write. It excludes model latency and rendering.
The result establishes no comparative speed ranking.

## Paired GitHub links, December 12

GH7 partial on the shared master tree based on 027573e, before the P3 rename.
Installed Linux CLI 761094e25f58 and Rune f4a7ec0e6f92, Mac CLI 4b905178bc48
and Rune d27e49f22e4b (SHA256 prefixes). `bin/test` passed 191 Rust tests.
Both provisioned suites passed separately. `tests/link_sync.rs` verifies
response loss, edits during retry, authorization and limits. `tests/pairing.py`
checks isolated lists, stop, watch removal and revocation. `bin/check-lan mac`
used disposable paired homes, test links and a real SSH tunnel. Independent
offline additions and deletion converged after restart. Nine unchanged syncs
including CLI startup took 59.97 to 80.13 ms, median 74.08 ms. Local logs
are target/audit/gh8l-{ci,lan}.log. Both native render suites passed 30 captures
and isolated Mac upgrade and rollback passed. On an isolated Linux desk,
Devices offered and stopped a list without changing the draft. Watch sync,
external association and a physical WAN transition remain open.

## Pull request watches, December 12

Installed master `027573e` with local edits on strixy and the M2 Mac.
The [measurement record](github-watch-samples.json) includes both CLI
hashes. Rune SHA-256 prefixes are `d315582ff44d` and `43e1ed1b4e37`.
The working tree is shared and unpublished. The iPhone build is unchanged.

- **A1, GH7.** Compared [T3 at 3cc5aa2](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/docs/user/source-control.md#linked-pull-requests-and-watching).
  [Watch](github.md#watch-a-pull-request) is opt-in for linked PRs.
  A read-only baseline and two-minute polls cover review changes, check
  results, conflicts, queue exits, closure and merge. Watches and delivery
  receipts are local to each thread and separate from Actions routing.
  Restarted the existing Linux alerts service and compared its running
  executable against the installed release. Both user services were active.
  No change to GitHub notification settings or user subscriptions.
- **Delivery.** Run `python3 tests/watches.py ~/.local/bin/tasto` on
  either installed client. Both passed account changes, shared fetch,
  separate recipients, restart, retries, failed-turn retention, stale
  responses, bounded results, terminal states and automatic stop limits.
  `bin/check-actions ~/.local/bin/tasto` on strixy used real Codex and
  a loopback model in a private network namespace. A merge conflict
  reached the second model input during an active image turn with
  Actions disabled. A separate Actions failure reached the correct turn.
  No comment or PR title was sent.
- **Installed Rune.** On an isolated desk, type a draft in an existing
  thread and press Ctrl+J. Open **Linked items**, choose **Watch** on a
  linked open PR, then **Stop**. Escape preserved the draft and link with
  zero messages. The captures and disposable database are under the path
  in `target/audit/gh7-desk-dir`. The [Rune regression](../desktop/src/github/links.rs)
  focuses the composer and checks the draft before and after Stop.
- **Live reads.** `bin/check-github-watches ~/.local/bin/tasto` read
  cli/cli PR 15293 on strixy and produced no spurious initial notices.
  Thirty local reads including process startup measured 2.99 ms median
  and 3.28 ms p95. On Mac, the public REST link worked but the GraphQL
  read returned HTTP 403. Both SSH and OpenAir reported a GitHub CLI
  account error and zero GraphQL allowance. Restore the Mac GitHub CLI
  sign-in and repeat the live check. No credentials were transferred.
- **Checks.** `bin/test` passed 163 workspace and 24 integration Rust
  tests plus the scripted suite. The two provisioned tests passed via
  `bin/check-agents ~/.local/bin/tasto --desktop --history` and
  `bin/check-brainshell ~/.local/bin/tasto --desktop --analysis`. Both
  releases passed terminal and Rune checks and rendered 30 frames.
  Native Mac staging, rollback and ad hoc signature verification passed.
- **C2.** Matched both installed plugin files and the enabled accounts.
  `node omarchy/check-installed.mjs` found seven profiles and six windows.
  Both displays reported a visible 69 by 40 widget.
  `bin/check-widget --capture NEW_DIRECTORY` verified cancel, one simulated
  redemption, refresh and a provider draft. The read-only installed
  `tasto reset-credit Codex` returned `noCredit`. No real credit was spent.
- **Still open.** Cross-device watch state, unrestricted review pagination,
  watching through agent tools and the full T3 wake and settle lifecycle.
  Tasto queues idle updates without starting a new agent turn.

## GitHub saved views, December 12

Installed the shared master checkout at `027573e` plus local edits on
strixy and the M2 Mac. No publish or GitHub write. The iPhone app is
unchanged. CLI hashes and [raw timings](github-view-samples.json) identify
these builds. Desktop SHA-256 prefixes were `8bdeb4377b1e` on Linux and
`4d37eea815c0` on the Mac.

- **A1, GH3.** Checked the [pinned T3 list preferences](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/pullRequest/pullRequestListPreferences.ts)
  and the issue and PR saved view code at `3cc5aa2`. Tasto now has
  [repository searches](github.md#search-and-saved-views) with separate
  item types, sorting, shortcuts, quoted text, match totals, partial
  result warnings and device-local views. [Storage](../src/github/views.rs)
  rejects conflicting changes by revision. [Search](../src/github/search.rs)
  checks result repository and type. The CLI and terminal share the
  reader. Saving, renaming, updating and removing are available in Rune
  and the CLI. Pane commands remain read-only.
- **Live reads.** Run `bin/check-github-views ~/.local/bin/tasto`.
  Both systems returned 4,713 matching pull requests and 850 matching
  issues for the test searches on `cli/cli`. Counts may change. Tested a
  second page, updating a saved search, reading it from 30 fresh CLI
  processes and removing it. Median and p95 for the local reads including
  startup and origin lookup were 6.07 and 6.52 ms on Linux, 14.12 and
  22.47 ms on Mac. These timings exclude the network requests.
- **Rune.** On an isolated Linux desk with the installed release, press
  Ctrl+J in a disposable checkout with the `cli/cli` origin. Choose
  **Search & views** and open an issue view saved with **All**, **Most
  comments** and the search `auth`. Next, open an issue on page two
  and go back. Verified the same page, search and sort. Escape returned
  to the original draft with no messages sent. Captures and the test
  database are under the path recorded in `target/audit/gh3-desk-dir`.
- **Checks.** `bin/test` passed 162 workspace and 24 integration Rust
  tests and the scripted checks. The provisioned checks passed separately
  via `bin/check-agents ~/.local/bin/tasto --desktop --history` and
  `bin/check-brainshell ~/.local/bin/tasto --desktop --analysis`.
  The [GitHub fixture](../tests/github.py) covered scope, wrong result
  types, pagination, encoding, partial results and stale revisions.
  [Rune tests](../desktop/src/github/views.rs) exercised saving, editing,
  cancellation, removal and draft preservation. [Terminal tests](../tests/terminal.py)
  verified saved queries and rejected filters stayed local. Both installed
  clients passed the terminal check and produced 30 Rune frames. Inspected
  the new views in both themes. Mac staged checks, rollback, ad hoc install
  and signature verification passed.
- **A1-upstream.** The user service was active. On a read-only check the
  stored tips matched the latest default branch commits `04c911946d`
  for T3 Code and `fc0f99a5c5` for Herdr. 53 T3 reviews and one Herdr
  review were ready. No port approval was inferred or acted on.

## Widget keyboard controls, December 12

Installed plugin 0.2.1 in the existing Tasto slot on strixy.
`bin/check-widget --capture NEW_DIRECTORY` runs a four-provider fixture
in its own agent desk with both external commands replaced. Tab reached
the row action. Return on the review cancelled with zero redemptions.
Right and Return on a fresh review sent exactly one simulated redemption
with the reviewed proof, refreshed only Codex and left the provider draft
action usable. The confirmation shows the credit expiry when available.
No real credits were used.

`node omarchy/check.mjs`, `node omarchy/check-accounts.mjs ~/.local/bin/tasto`,
`omarchy plugin validate` and `omarchy agent look plugin` passed. A plugin
reload left the component cached. After `omarchy restart shell` the system
read both installed QML and JavaScript files. IPC and bar geometry showed
the widget on both displays. `node omarchy/check-installed.mjs` matched
seven profiles and six windows. The built-in Agents panel still reads its
own subscriptions and has provider-level visibility switches. Enabling a
Tasto profile does not sign in to Omarchy or change those switches.

## Desktop file history, December 12

Both desktops now run master `027573e` plus the shared working changes.
This is a local install. The iPhone, repo on GitHub and original Agents
widget are unchanged in this pass.

- **B3.** [Rune](../desktop/src/recovery.rs) and the
  [terminal](../src/tui/picker/files.rs) share a
  [comparison](../src/recovery/compare.rs) and recheck the file before
  restore. [File history](branches.md#local-file-history) defaults to off.
  Conversation history scopes the list to one thread. Project changes
  includes closed panes. Capture is per project on the local device.
- **Checks.** `bin/test` passed 160 workspace and 24 integration Rust
  tests, plus the scripted checks. The two provisioned tests passed
  separately through `bin/check-agents ~/.local/bin/tasto --desktop --history`
  and `bin/check-brainshell ~/.local/bin/tasto --desktop --analysis`.
  [Store tests](../tests/recovery.rs) covered 102 changes across two
  folders and two threads, paging, long Unicode lines and escape sequences.
  [Rune](../desktop/src/tests.rs) and [PTY](../tests/terminal.py) exercised
  enabling capture, undo, redo, preserving a draft and rejecting a later edit.
- **Installation.** Backed up the three Linux executables and compared
  replacements to the release build. The Mac passed staged checksums,
  `bin/check-mac` in a temporary home, rollback, an ad hoc upgrade, PTY and
  strict signature verification. Both installed clients passed `--check-ui`
  and produced 28 frames with `--check-render NEW_DIRECTORY` on Intel Vulkan
  and M2 Metal. Inspected the system list and black comparison on Linux.
  SHA-256 prefixes for CLI and desktop were `e99b564bfd40`, `2fb47e25e6da`
  on Linux and `404849fa48ad`, `f027373c6567` on Mac.
- **C2.** Rechecked the installed widget after the upgrade. Six live
  windows and seven enabled profiles matched. Both displays reported a
  visible widget. The isolated reset credit tests passed again.

Run bin/check-recovery with the absolute path to
the installed CLI. It alternates capture off and on with a local shell
provider on a disposable Git tree of 256 files, checks each version and
verifies the staged tree after 22 pairs. Results below are median and
95th percentile wall milliseconds for 21 pairs after a warmup, including
process launch. Linux load was high. These are local measurements only.

| System | Send with capture off | Send with capture on | Preview | Undo | Redo |
| --- | --- | --- | --- | --- | --- |
| Omarchy x86_64 | 12.12 / 25.54 | 24.96 / 52.43 | 3.89 / 8.62 | 4.02 / 7.93 | 3.85 / 7.31 |
| macOS 27.0.1 arm64 | 13.87 / 16.36 | 62.81 / 71.44 | 5.37 / 6.17 | 9.57 / 11.33 | 8.86 / 10.07 |

## Tasto usage panel, December 12

Strixy has a local release build from master at `027573e` plus the shared
edits. Replaced the CLI, Rune desktop and user plugin only. No change to
the packaged Omarchy files, bar placement, Mac, iPhone or GitHub.

- **C2.** The [Tasto widget](../omarchy/parkerrdev.omarchycode/BarWidget.qml)
  adapts Omarchy Agents with the native keyboard panel, header, plan names,
  marks, meters, model ticks, relative times and tooltips. Daily totals
  count a dated source account once. Click the terminal glyph for a new
  draft with that provider or the plus button for provider settings.
  Refresh requests new readings for supported enabled collectors.
- **Reset.** The circular arrow on a direct Codex profile queries its live
  account. The default choice is Cancel. A second read must match the
  reviewed account, balance, profile and credit within two minutes.
  [Redemption](../src/provider/discovery/reset.rs) sends that exact credit
  with a stable idempotency key. No automatic retries. A timeout has an
  uncertain outcome. Other providers only show reported reset information.
  An isolated Codex home selects the login independently of its meter ID.
- **Installed checks.** `omarchy plugin validate` and `omarchy agent look plugin`
  passed. In an isolated desk, a four-provider fixture showed the weekly
  tick, cancel by Return, one confirmed redemption followed by refresh,
  and a Codex draft launch. A plugin reload kept old QML cached. After
  `omarchy restart shell`, `qs -p /usr/share/omarchy/shell ipc show` included
  `parkerrdev.omarchycode` and `omarchy-shell shell debugBarGeometry` reported
  a visible 69 by 40 widget on both displays. The original Agents panel
  remains separate. `node omarchy/check-installed.mjs` matched seven enabled
  profiles and six live windows from 23 local collector records.
  Over 21 consecutive installed `tasto panel` subprocesses with captured
  stdout, wall time was 7.93 ms median and 9.19 ms at the 95th percentile.
  This measures local data reads only.
- **Tests.** `bin/test` passed with 157 workspace and 24 integration Rust
  tests. Both separately provisioned tests passed via
  `bin/check-agents ~/.local/bin/tasto --desktop --history` and
  `bin/check-brainshell ~/.local/bin/tasto --desktop --analysis`.
  `python3 tests/reset_credit.py ~/.local/bin/tasto` covered account,
  count and credit changes, disable, expired credits, replay and a dropped
  connection. The installed read-only `tasto reset-credit Codex` returned
  `noCredit` on Codex 0.177.3. Live redemption remains untested. No real
  credit was spent. Other provider redemption needs supported interfaces.
- **B3.** [Recovery tests](../tests/recovery.rs) passed for Git and ordinary
  folders. Tested a failed provider, dirty staged and unstaged changes,
  separate message undo, creation, binary deletion, permissions, redo, purge,
  later edits, link substitution and root replacement after reconnect.
  See the later [desktop checks](#desktop-file-history-december-12).

## Paired desktop settings, December 12

Installed from the shared master worktree at `027573e` plus local edits.
The code includes the Tasto branding in this checkout. No release or
hosted CI result is claimed for these edits.

- **D1 and D4-C.** [Devices](../desktop/src/devices.rs) in Settings
  reviews a paired profile locally. Sync now uses the same Rust exchange
  as the CLI. A changed file requires another review. The page also lists
  incoming grants by number, scope and creation time and confirms revocation
  individually. Start the gateway and pair using the [CLI](../remote/README.md).
- **A2.** SQLite backups of the installed stores passed quick and foreign
  key checks. Compared the model fields from `tasto preferences` on each
  copy against its local T3 import. Omarchy retained 831 conversations,
  18,336 messages, 34 favorites, 25 custom entries and 85 ordered models.
  The Mac retained four conversations, 15 messages and five favorites.
  Opening and closing the installed Rune app on a network-isolated copy
  of the Omarchy store preserved the same model sets and exact order.
  No personal catalogs or history crossed devices during these tests.
- **A2, incremental at 05:28 Pacific.** Saved a second private backup on
  Omarchy under `~/.local/share/omarchycode/backups/before-t3-uyfnz13a`.
  Rehearsed the archive and configuration import using a copy of that
  backup. The repeat added zero messages, events or work records. The live
  import added 50 messages, updated 415 activity records and processed
  two work records. Integrity and foreign key checks passed. All existing
  message IDs, roles, bodies and thread assignments still matched the backup.
  The settings, configuration archive and `tasto preferences` stayed the same.
  Omarchy now had 18,386 messages in 831 threads, 50 files and 781 work
  records. Comparing by source ID, role, thread and text matched all 18,385
  completed messages in active source conversations on Omarchy and all nine
  on the Mac. The extra imported message on Omarchy belongs to an older
  conversation no longer active at the source. Future T3 edits need another
  import.
- **D4-C.** [Store tests](../tests/interface.rs), [import tests](../tests/migration.rs),
  [Rune tests](../desktop/src/tests.rs), [gateway tests](../remote/src/tests.rs)
  and [sync tests](../remote/tests/sync.rs) passed. They cover startup
  before import, stale writes, explicit conflict choices, review before
  sending, draft isolation, revoking only one grant, and retry after a
  lost response. `bin/check-preferences TASTO NEW_GATEWAY OLD_GATEWAY`
  passed in both directions using the installed Linux release and the
  previous gateway (SHA256
  `bd0538c4d3525808233ee0a0c6c8ae395d5fc05909dfb04558506bd3a5931549`).
  Only supported preferences crossed versions.
- **D4-N.** bin/check-lan mac used the two installed
  releases, disposable homes and a reverse SSH tunnel on the LAN. The Mac
  redeemed a single-use QR grant. Each desktop changed settings offline.
  The gateway restarted. Both retained additions, a removal, a hidden
  model, a custom ID, width, density, text size and the send shortcut.
  Both conflict directions, prompt reuse, alert deduplication, remote
  control, history paging and revocation passed. Measured on the Mac,
  including CLI launch, the initial exchange took 85.8 ms and reconnection
  took 71.3 ms. Nine unchanged exchanges took 41.53, 46.31, 46.75, 48.34,
  48.90, 49.68, 49.83, 50.92 and 53.08 ms in sorted order. These are
  measurements of this fixture over the LAN. WAN continuity remains open.
- **D4-N, route change.** A second `bin/check-lan mac` run opened a new
  loopback forward and removed the first during an active turn. The Mac
  synced the new prompt over the fallback address. Preferences kept their
  revision and the same turn ID was running. A stop addressed to that turn
  succeeded. A stale stop against the next turn was refused. Both routes
  used the same physical LAN and the control requests used a separate
  test key. This did not exercise a physical network switch on iPhone.
- **D4-S.** bin/check-device-sync mac ran
  both installed `tasto tool sync apply` commands against a private
  disposable Git hub on the Mac. Two skill owners published revisions to
  eight skill directories per machine. Thirteen MCP client configurations
  per machine received the right command, agent name, home path and local
  test secret. The test checked preservation of an unrelated registration,
  the losing manifest in the conflict directory, absence of secret values
  and local paths in Git history, and a repeat with no new commit. Provider
  detection used inert executables. Live client reads, Claude Code's own
  registration command, enrolled profiles and OAuth remain separate checks.
- **D1-L and D1-M.** `bin/test` passed 178 Rust tests including integrations,
  the script suites and both Bend checks. Both excluded live tests passed
  via `bin/check-agents "$HOME/.local/bin/tasto" --desktop --history` and
  `bin/check-brainshell "$HOME/.local/bin/tasto" --desktop --analysis`.
  Ran `bin/install`, `bin/mac-build`, `bin/apple-stage mac`, then
  `python3 check-mac` and `python3 apple-install mac-local` in verified
  staging directory `apple.6vBWYLUy`. Mac backup, rollback, PTY, aliases
  and deep signature verification passed. The installed Rune builds
  passed `--check-ui` and rendered 24 fixtures each with `--check-render`
  on Intel Vulkan and M2 Metal. Desktop SHA256 on Omarchy was
  `5e823ffa9486d0279938dd73f9ec0d068e5dfe90b5f5e491f7a3bdcea0079c7e`
  and on the Mac was
  `92659f3feed242b931cbd9b861cd4a179ede522f8aae4a8b8f261aeab8fa1a07`.
- **D2-sign.** Rechecked the physical iPhone 14 Pro Max through the
  Mac with `xcrun devicectl device info apps`. Tasto 0.1.0 remains installed.
  This check did not launch the app or change Keychain permissions.

## iPhone, T3 import and desktop typography, December 12

Shared master at `027573e58b858273ff70f3e712f6cfa9b5a5bc59` with the
local changes. These checks cover installed builds. They do not establish
upstream parity or a published revision.

- **D2-sign, verified on iPhone.** Built the Rune release with
  `remote/phone/unsigned-ipa --release`. The unsigned IPA SHA256 was
  `007a255cdcb6f3f26dfa5b46ee1513031e2d25c1e660211511a1b01c8884ef18`.
  Xcode checked the executable and icons, then provisioned on the owner's
  existing team with explicit consent. The Mac's verified staging directory
  `apple.3GesAt86` passed `python3 apple-job iphone-xcode`, including the
  signing identity, entitlements, device and signature checks. The profile
  expires December 12, 2027. A separate `xcrun devicectl device info apps`
  query on the paired iPhone 14 Pro Max running iOS 27.0.1 returned Tasto
  0.1.0, bundle `dev.parkerr.OmarchyCode.Rune`. Keychain permissions were
  unchanged. Launch, actual camera pairing and live use on the phone remain open.
- **A2.** On each machine, rehearsed with `bin/check-migration` and
  `--config`, saved a private SQLite backup and existing local JSON under
  `~/.local/share/omarchycode/backups/before-t3-*`, then used
  `tasto import-t3 "$HOME/.t3/userdata/statev2.sqlite" --archive --config`.
  Each source stayed on its own machine. The first Omarchy import added
  831 conversations, 18,303 messages, 132,234 activity summaries, 50 files
  and four configuration documents. The rehearsal compared file hashes
  and roots. Of the 831 selections, 828 had configured adapters at import.
  The Mac added three conversations, nine messages, 38 activity summaries,
  three model choices and four configuration documents. The existing
  conversation and six messages remained. The second Mac pass added zero
  records, SQLite integrity passed and there were no foreign key errors.
  See [migration limits](decisions.md#t3-preferences-and-recovery).
- **A2-models.** Restored the two Grok selections and one Antigravity
  selection through local profiles for the installed CLIs. Verified model
  and effort arguments with [isolated provider tests](../tests/provider_sessions.rs).
  The next comparison matched 831 of 831 saved model IDs on strixy and
  three of three on the Mac. There were 691 and two saved efforts respectively.
  An isolated, network-disabled Rune session with a copy of the real Omarchy
  profile opened and closed with 34 favorites, 25 custom models and 85
  ordered entries intact. Enabled profiles determine picker availability.
  Archived Cursor favorites need a compatible local profile. No external
  provider received an imported message during verification.
- **A2-work.** An initial rehearsal found that some historical T3 agent IDs
  exceeded 512 bytes. The longest measured 734 bytes. The new bound is
  4,096 bytes. [Migration tests](../tests/migration.rs) cover long IDs,
  ownership, pagination, closed tasks and absence of executable links.
  A [Rune test](../desktop/src/tests.rs) navigates to a child and back
  with an unsent draft. The real snapshot rehearsal recovered 780 records,
  then added zero on a second pass.
- **A2-live, final check at 04:54 Pacific.** The two incremental imports
  on strixy added 33 messages in total. Tasto now has 831 imported threads,
  18,336 messages, 132,928 activity summaries, 1,788 prompt entries, 50
  attachments, 220 plans and 560 agent records. 558 records link to 522
  distinct child conversations. Two have no local destination. Reading
  `tasto t3-work THREAD` in both directions and paging through 237 records
  returned no duplicates. One previously copied conversation with one message
  was no longer active in the T3 source. The remaining 830 threads and 18,335
  completed messages all matched by source ID, thread, role and body.
  All 50 file hashes and four JSON snapshots matched. Integrity and foreign
  keys passed. The installed Mac CLI reported four conversations, including
  all three from T3. Both sources are still live and can change after this
  check. This is a local import on each machine. It does not mirror the
  private archives between machines.
- **D1-L and D1-M.** `bin/test` passed 169 Rust tests across the workspace
  and integrations plus the script suites and Bend proofs. Both isolated
  desktop provider tests passed separately. The final `bin/install` and
  Mac staging directory `apple.QnKVySjk` passed the desktop checks below.
  The Mac also passed the isolated rollback test, strict signature check,
  PTY and alias checks. Desktop SHA256 on strixy was
  `8ed786863a27ebfa08a5546836a45bca02b276b12860edee6ac12a44c91e1ef8`
  and on the Mac it was
  `14cb9a9dd6c072a86818c66325c6a85ef61394ddb5808ff5cb05e6364b77936b`.
  The installed CLI hashes are in [the benchmark data](attachment-samples.json).
- **A1.** The [picker](../desktop/picker.png) and
  [Mac frame](../desktop/mac-titlebar.png) use the T3 font references in
  [desktop decisions](../desktop/DECISIONS.md). Both installed builds passed
  `--check-ui` and rendered 22 fixtures via Vulkan on Intel and Metal on M2.
  `bin/check-lan mac` paired disposable profiles, checked offline access,
  Actions receipts, conflicts and revocation. This test shared no personal history.

## Files in a turn, December 12

- **A1.** [Desktop attachments](../desktop/attachments.png) support drafts,
  removal, reattachment and saving a copy. The CLI accepts
  `tasto send-file THREAD PATH PROMPT`. Native attachments follow a branch
  replay. Files imported from T3 require an explicit reattachment. Tests
  cover provider isolation, snapshot bytes, failure cleanup and branching.
  The installed GUI was exercised in an isolated workspace. The selected
  file could be removed without discarding the draft.
- `bin/check-agents "$HOME/.local/bin/tasto" --desktop --history` ran
  four Codex panes with 4,096 messages each. The selected pane received
  one image and cancellation cleaned up. `bin/check-actions` exercised a
  local image with active steering. `bin/check-brainshell` with
  `--desktop --analysis` exercised live Qwen selection, tools and recovery.
- `bin/bench-files "$HOME/.local/bin/tasto"` alternated 30 pairs after
  warmup and verified payload digests with a local reader. See
  [samples and CLI hashes](attachment-samples.json). Median plain and
  1 MiB turns took 22.24 and 27.84 ms on Omarchy and 29.67 and 39.81 ms on
  the Mac. The p95 pairs were 26.59 and 31.55 ms, and 32.51 and 45.06 ms.
  This measures local file handoff. Provider inference and comparisons
  against other products remain separate.
- Open work includes paste, previews, phone and remote uploads, larger
  transfers and collecting orphaned file drafts after a hard crash.

## Window frame, chooser, accounts and Actions, December 12

Shared master checkout at `027573e58b858273ff70f3e712f6cfa9b5a5bc59`
plus local Tasto and desktop changes. Installation and checks cover the
combined checkout. This entry records an unpublished build. The rename,
site and app edits overlap in this checkout. No release commit was made.

Compared [T3 desktop window options](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/desktop/src/window/DesktopWindow.ts)
and [picker behavior](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/apps/web/src/components/chat/ModelPickerContent.tsx)
with its onboarding, provider authentication, model preferences, keyboard
bindings and Codex server. See [desktop controls](../desktop/DECISIONS.md#conversation-and-settings).

- The [Mac frame](../desktop/mac-titlebar.png) uses Rune's custom title bar
  with native controls at x 16, y 19 in a 52-point band. A themed inset
  border disappears in fullscreen. `--check-ui` exercises drag, double
  click, a clickable sidebar toggle, revealed menu bar, collapsed sidebar
  and [compact settings](../desktop/mac-settings.png) at the minimum size.
  These checks exercise Rune with simulated window insets. AppKit buttons
  and physical pointer interaction still need a live Mac window check.
  The Linux build uses Rune's frame and the desktop's button layout.
  The isolated desk showed the header adapting to the Omarchy layout.
  Checks also cover right-side buttons in the workspace and panels.
  The frame regression run caught an obscured onboarding button and a
  saved scroll position jumping to the bottom on redraw. The welcome
  header now keeps the local option visible. Restored history follows
  new text once the reader returns to the bottom.
- The [picker](../desktop/picker.png) supports eligible account search,
  provider shortcuts, visible row shortcuts, favorites, custom IDs,
  visibility and per-thread reasoning. The store saves model and effort
  together and rejects cross-provider changes after a message. On an
  isolated Linux desktop, a draft switched between Claude and Codex,
  retained its text and never ran a provider. A new Codex profile started
  signed out. A read-only check found both existing Codex and Claude
  sessions connected. Live discovery returned 9 Codex models with 53
  effort options and 47 OpenCode models on this machine.
- `cargo test --locked --test provider_sessions` covers paginated discovery,
  login, device flow, cancellation, redirect rejection, credential isolation,
  sign-out, separate private homes, model arguments, draft locking and
  read-only history. Login and sign-out tests use disposable protocol
  fixtures. No real provider login or logout was performed.
- [Actions](../desktop/actions.png) reads project-scoped metadata through
  `actions`, `history` and `inspect`. The bundled engine showed two
  revisions from distinct providers and two recorded examples. Unrelated
  or replaced roots and mismatched records are rejected. Unknown authors
  remain unrecorded. Inspection displays no training samples.
- `bin/test` passed 131 workspace Rust tests including 41 desktop tests,
  24 integration Rust tests, both Bend proofs, browser and GitHub checks.
  The two external desktop cases passed separately with
  `bin/check-agents ~/.local/bin/tasto --desktop --history` and
  `bin/check-brainshell ~/.local/bin/tasto --desktop --analysis`.
- `bin/install`, `bin/mac-build`, `bin/apple-stage mac`, staged
  `python3 check-mac` and `python3 apple-install mac-local` passed.
  The Mac verified backup, rollback, deep signature, both legacy links
  and ten native browser host checks. `bin/check-lan mac` passed QR
  pairing, alert receipt deduplication, conflict handling and revocation.
  Both installations passed `--check-ui` and `--check-render NEW_DIRECTORY`
  with 21 images each. The picker is the Linux Vulkan chooser fixture.
  The two Mac frame examples are from the Apple M2 Metal run.
- Desktop SHA-256 on strixy was
  `e88da5c6ca86013d20f40ac9bc1e2eb11d89874ea008cffe4b685fdd42ae5530`.
  On the Mac it was
  `821ef1484c051a284d9a6b5e092a9a691b963512f2e3e6c777d4f7d0143e6bbe`.

A1 and C1 remain partial. T3 Connect hosted sign-in, other provider
authentication drivers, complete settings and session parity, synced
model preferences and live interactive Mac verification remain open.
The sign-in and chooser work here targets desktop. The previous entries
record the behavior of their respective revisions.

## Tasto rename, December 12

The installed command is `tasto`. The previous commands `pbraincode` and
`omarchycode` resolve to the same binary. A disposable project created by
the prior executable kept its transcript, account and theme through the
upgrade. All three names read the same data. A turn sent with `tasto` was
visible through `pbraincode`. The original desktop ID, plugin ID, Apple
bundle IDs, GitHub repository and [website address](website.md) stay in place.

`bin/test` passed, including both reflog prefixes and a legacy pairing link
redeemed through the fallback gateway. The installed desktop opened on an
isolated desk with the Tasto title. Both Apple packages cross-compiled.
Local filesystem tests simulated migration and rollback from both older
Mac bundle names. Native signing and device installation were outside this
check. See the [Mac rehearsal](apple.md#install-on-the-mac).

## Desktop redesign, December 12

Application revision `cc75d99fd85a9f49e5078c236176158a851bb45b` includes
`e71c0e3`. See the [workspace and settings guide](../desktop/DECISIONS.md#conversation-and-settings).
I compared T3 Code at `3cc5aa2` with the old Rune workspace, including
the sidebar, composer, picker, conversation hierarchy and settings
navigation. The [four-pane view](../desktop/workspace.png), [Git sidebar](../desktop/conversation.png),
[provider picker](../desktop/picker.png), [usage meters](../desktop/usage.png)
and [appearance controls](../desktop/settings.png) are installed Rune renders
with synthetic content. The screenshots illustrate layout and interaction.
They make no claim about provider availability or a real account's usage.

- `bin/test` and network-isolated `bin/port-ci` passed on separate
  source exports. The standard run passed 119 workspace Rust tests
  including 34 desktop tests, 24 integration Rust tests, browser and
  service fixtures, both Bend proofs and the GitHub Actions routing check.
  The two Rust tests that require external programs passed separately.
  `bin/check-agents ~/.local/bin/pbraincode --desktop --history` used
  four installed Codex processes against a loopback fixture and four
  4,096-message histories. It checked focus, scrolling, resize, zoom,
  account routing, cancellation and draft retention.
  `bin/check-brainshell ~/.local/bin/pbraincode --desktop --analysis`
  selected Qwen4 Low through Artificial Analysis and exercised live
  Brainshell progress, tool reads, denial, cancellation and recovery.
- `bin/install` on strixy and the Apple Silicon package from
  `bin/mac-build` passed. The paired Mac verified checksums, performed
  two isolated upgrades, migration and rollback with `bin/check-mac`,
  installed the ad hoc signed application and passed deep strict signature
  verification. Both installed copies passed `--check-ui` and
  `--check-render NEW_DIRECTORY` (15 images each, Intel Vulkan and
  Apple M2 Metal). The Mac also passed terminal, GitHub, delegation,
  knowledge and incident fixtures. `bin/check-lan mac` passed QR pairing,
  remote control, conflict resolution, alert receipt deduplication,
  prompt reuse and revocation.
- Real desktop on strixy, 1580 by 980 in an isolated agent desk. Typed a
  draft, opened settings with Ctrl+Comma, filtered for font, enabled larger
  messages and switched from Pure black to Light. Pressed Escape, split
  with Ctrl+T, typed another draft, filtered the picker to Claude and
  opened workspace details on the local git checkout. After Ctrl+Q and
  relaunch, the first pane kept Codex, the second kept Claude, the
  inspector and text preference persisted and new text appended only to
  the second draft. Closed the test desk. The installed user's theme
  setting was left as found. See the [resource sample](startup.md#desktop-resource-sample).
- Desktop executable SHA-256 on strixy was
  `88280c45026b3d7d3f89b9c49331e9f65809be3178f777fe169f7653fb098dbe`
  and on the Mac was
  `b7f5651ae3bc8b2952d2f29aadc24e5d9942c3a33872e09734d81de30105f081`.
  These builds use the committed Omarchy logo. The separate branding
  and website work was outside the export.

A1, B1, B2 and C2 remain partial. The recent picker is scoped to one
profile's thread history. The paperclip inserts a path. Binary attachment
upload, full upstream workflow coverage, non-desktop parity, accessibility
checks and direct performance comparisons are still open. The new
window preferences stay local. Only theme and default provider use the
existing shared preferences path.

## Shared integration

The owner of Tasto handles all changes, compatibility, packaging,
installation, CI and master publication here. The coordinating project
owns pbrain, pbrainshell, the protocol and cross-app evaluation. The
repository was renamed in place from ParkerrDev/omarchycode to
ParkerrDev/pBrainCode. Its GitHub ID 1493441243, private visibility,
master branch and published head `6142e40` were unchanged at cutover.
The local checkout, state directories, current installations and all
existing history stay usable. Earlier evidence uses the original name.

- C1 and P3. Ownership agreed. Use installed executables only, keep account
  policy and context in the host and keep privileged operations behind
  the existing Elevate broker. No changes here to the two sibling repos.
- V1 and I3. Start with two independent verified counts by a non-shell
  provider. Require explicit consent for a structured observation. Replay
  on an unseen file in the opposite product with inference disabled,
  repeat after restart, then reverse the direction and check real output.
- I2. Negotiate JSONL v1 for bs behind an advertised help entry. The
  legacy CLI interprets an unknown subcommand as a task. Preserve that
  client's normal invocation without attempting a JSON probe. Never retry a
  dispatched task through a different transport.
- I1 and I4. Expose review, reuse, explanation and record undo with scope,
  permission and failure feedback. Check both terminal and Rune clients.
- V5. Check the installed protocol versions, recovery and local CI before
  publishing master. Verify the remote object ID after publication. The
  shared checks are additional gates, separate from the original 42 rows.

### Integration checks on strixy and the paired Mac

- Shared runtime report, December 12. The runtime owner reports that
  pbrain `177492b` passed 106 tests on each platform and was installed on
  Mac, with the strixy rollout following a benchmark. A replaced project
  directory now invalidates long-lived sessions. The reported Qwen run
  used 127 training tokens and nine network-disabled, zero-inference
  reuses in both directions. V1 operations and request shapes stayed
  unchanged. These are the owner's measurements, separate from the
  installed host checks below.

- I2, `c7e28a1`. `python3 tests/structured.py APP PREVIOUS_APP` used the
  installed pre-RPC `ed63f70` to write a legacy profile and history. The
  new CLI reopened both, refused false help prefixes and incompatible
  v1 replies, sent each raw prompt once, resumed after restart and abandoned
  an edited session. It rejected early EOF, changed session or request ID,
  extra events and nonzero exit after a result. The final reply wins over
  different streamed text. Denial, cancellation and stale or repeated
  approval left the test file absent. An exact approval created it.
- I2 live. `bin/check-brainshell ~/.local/bin/pbraincode --desktop --analysis`
  used the installed shell, a disposable home and loopback Qwen4. A denied
  edit produced a failed tool event and no file. Cancellation after a read,
  two new files, persisted usage, PTY and Rune all passed. The initial probe
  of the legacy executable was interpreted as a task and attempted a local
  command lookup. No files changed. The host now reads the two exact command
  names in help first and only then asks for the JSON capabilities.
- V1. `python3 tests/brain.py ~/.local/bin/pbraincode --live` passed with
  pbrain `42c587f`, then `031c9df`. Separate 3 and 2 line files yielded
  candidate and active revisions. The counter executable was removed.
  Revision 2 returned 4 on a third file with two total provider starts,
  zero inference and zero tokens. Undo disabled replay. The coordinating
  project reports both directions passing its own transfer test. Keep its
  network denial and restart evidence separate from this provider counter.
- I3. `bin/check-knowledge APP` tested private roots, scoped export, a
  file transport fixture, locally staged knowledge, explicit review,
  conflict preservation and forget. With native `031c9df` on both devices,
  use `bin/check-knowledge APP --emit` on one and pass its single synthetic
  object to `bin/check-knowledge APP --receive` on the other. Both directions
  passed through paired OpenAir command transport. The return payload was
  byte-identical. Wrong channel, corrupt digest, extra account field and
  unknown operation failed. Repeated import was idempotent. Neither a
  manual verify nor a single local observation activated the action. Two
  independent observations enabled replay. This exercise used no Downloads
  access. Direct delivery into the Mac Downloads folder remains unverified.
- D2. The new iPhone bundle passed `bin/check-phone` on iOS 27.2 in the
  simulator. The first boot was refused at high host load. Normal startup
  succeeded once load fell. Shutdown and automatic GPU selection restored.
  Xcode checked the unsigned executable and resources. Physical signing
  remains open.

### Installed release 3399fda

- C1 and V5. `bin/test` passed on strixy including locked workspace builds,
  strict Clippy, Rust, PTY, model cache and provider fixtures, launcher and bar
  validation, both Bend proof files and the integration suite. Release
  workspace and gateway tests passed. After `bin/install` all three commands
  in `~/.local/bin` matched their release binaries byte for byte. The original
  names and state directory remain usable. No hosted CI workflow was present.
- Migration. `bin/check-migration ~/.t3/userdata/statev2.sqlite ~/.local/bin/pbraincode`
  imported 17,661 messages, 127,477 events and 404 worktrees on a disposable
  snapshot. All 50 attachments matched by hash. Integrity, foreign keys and
  root mapping passed. The next import added zero messages or events.
- I1 and I3. With pbrain `6a882f7`, `bin/check-knowledge ~/.local/bin/pbraincode`
  rejected a symlink, an altered file and a revised answer even after undo.
  The four recording and learning switches blocked new facts when set to
  off, no, false or 0. Cancelled, failed and unknown feedback left verified
  reuse intact. Nine paired trials and ten edge cases kept revision 2
  active in this run. No optimization speedup was assumed.
- V1. `bin/check-cross ~/.local/bin/pbraincode` ran the installed shell,
  pbrain and host in an isolated Linux network namespace. A non-shell
  provider solved two line counts, then its executable was removed. Separate
  `bs do` invocations answered a new wording on two new paths and saw a
  changed file. In the opposite direction, the shell observed word counts
  computed from two files. The host reused them for two different files.
  All answers matched independently computed counts. Two total provider
  starts, zero tokens and inference reported by host replay. Literal
  `count lines in c.txt` collided with LLVM's `/usr/bin/count` on the
  initial shell build. The shell owner fixed precedence in `4fffbf0`.
  The final check passed both literal and held-out wording on all three
  reads with LLVM still on PATH.
- I4. `bin/check-knowledge ~/.local/bin/pbraincode --clients OUTPUT` used
  two real panes in Rune and foot on disposable agent desks with the
  provider executable removed. Reviewed the screenshots. The displayed
  counts were 4 and 11 with revision 2, zero model tokens and the history
  command. The other pane and the transcript were unchanged. Slash commands
  are local composer actions and never run on model output.
- I2 and I4. The installed CLI, PTY and Rune each rejected a real
  write request from the local Qwen4 provider with no file left behind.
  The first Rune follow-up timed out while waiting for a permission.
  The test now waits for the previous turn to settle and checks that the
  new send and the exact decision both dispatch. Repeated with profile
  default and live Artificial Analysis selection. Both passed.
- B1. Installed `bin/check-agent-terminal`, `bin/check-agents APP --history`
  and the latter with `--desktop` passed against four individual Codex
  profiles and 4,096 earlier messages per account. The original server
  could finish a stream before the stop assertion on a loaded machine.
  The fixture now keeps streams running until the explicit release signal
  with a bounded deadline. A timeout fails the test. After stopping pane
  two it still requires all three remaining providers to be running.
- P3. The installed Elevate MCP status and audit endpoints responded.
  `integrations/check` exercised the broker modes with a fixture, rejected
  direct commands and extra arguments. `tests/brain.py` confirmed that a
  mock account key and broker token do not reach pbrain. No real privileged
  action was issued. The broker authorization and cancellation row is open.
- Apple. `bin/apple-stage mac` verified both archives. `python3 check-mac`
  passed the new install, simulated legacy migration, settings, CLI pair,
  injected failure rollback, 10 browser host tests and protocol fixtures.
  `python3 apple-install mac-local` installed an ad hoc signed app with a
  backup. The legacy app link and registered Brave host resolved into
  `pBrainCode.app`. Metal on Apple M2 rendered both themes. The installed
  OpenAir plugin runner, live pbrain, native import and Xcode unsigned
  device check passed. See [Apple checks](apple.md) for the commands.
- D4. `bin/check-lan mac` passed a paired SSH tunnel run with offline
  changes, both conflict choices, stale and fresh stop IDs, edited prompt
  reuse, older message undo and key revocation. This does not prove WAN
  access or deliver pbrain records through settings sync.
- V5. Pushed `6142e40..4a7beff` on master and verified remote head
  `4a7beffb38404645618e446c9d93da87ef6e5bb0` using `git ls-remote`.
  The GitHub API still reported private repository 1493441243 with master
  as the default branch. The installed code is unchanged from `3399fda`.
- I3 and V1. Retested the installed clients with pbrain `af6205b` on both
  hosts. Verified the native Mac SHA-256
  `213a91d5a368ee93762266870a1e1142e4e44b3b4ad5f5a5157366b29934c65d`.
  Repeated `bin/check-knowledge APP`, `python3 tests/brain.py APP --live`
  and the two-way OpenAir export and receive checks above. The serialized
  bundles matched and both receivers required two fresh local observations.
  Both optimizers retained revision 2 after nine pairs and ten edge cases.
  Feedback, zero-token replay, opt-outs and undo passed. The isolated
  `bin/check-cross APP` passed again on strixy.
- I3 and V1, final shared runtime `c2df03b`. Repeated both native suites
  above, both directions of the paired OpenAir transfer and the isolated
  cross-app test. All passed with the installed clients. Both devices kept
  revision 2, with two provider starts and zero inference and tokens on
  the held-out replay. SHA-256 of the installed pbrain executables was
  `5f70febd77fa82b0fb1c7342276f14e7a4bb3f16b4e942ff78a16598a8372d13`
  on strixy and
  `3de159ada2205e600e5606c155917ab39aba01dc423a7094531f7bc6d6dd3bcd`
  on the Mac.
- V5, `d259369`. An inherited `PBRAINCODE_HOME` could redirect a check
  that specified only `OMARCHYCODE_HOME`. The new variable was unset
  in the original run. Reproduced with an inaccessible path in
  `tests/analysis.py`. After the fix, ran
  `PBRAINCODE_HOME=/dev/null/never-use OMARCHYCODE_HOME=/dev/null/never-use bin/test`.
  All local checks passed, including the two distinct theme databases in
  `tests/shell.sh`. Repeated the guard with the installed migration, LAN,
  folder terminal, OpenAir package and staged Mac installation checks.
  The last migration copied 17,706 messages, 127,785 events and 404
  worktrees, verified all 50 files and added zero events and messages on
  repeat. The Mac recovered after the injected installation failure.
  The simulator was off for this follow-up.
- F3, `b04e366`. The [loaded run](startup.md#published-pbraincode-under-host-load)
  recorded both warmup failures, all 14 measured misses and the IDs of
  successful trials. Recomputed medians, p95 and population deviations
  from each sample array. The default three-trial pBrainCode check passed.

- B1-loaded, `cd89d8b`. `bin/check-agents target/debug/omarchycode --history`
  passed with and without `--desktop`. Each of four installed Codex CLIs
  used a separate private loopback endpoint and 4,096 prior messages.
  The Rune test waited for the asynchronous reload before checking the
  reader's restored position. `bin/check-agent-terminal target/debug/omarchycode`
  exercised actual foot key events, page navigation, zoom, resize,
  cancellation of the second process, closing its pane and retained draft.
  No authenticated model endpoint was involved.

## GitHub Actions alerts, December 12

The [setup instructions](../README.md#github-actions-alerts) apply to
`bc2d2fe`. This is an additional A1 notification workflow. Full A1 remains
open. On strixy, project 1 matched the verified root and origin.
`pbraincode alerts enable 1 ParkerrDev/pBrainCode`, `alerts check` and
`alerts list 1` succeeded. This repository had zero workflow runs.
No GitHub settings, comments, jobs or workflow definitions changed.

- A1 routing. [The isolated check](../bin/check-actions) ran against debug,
  release and installed builds. An actual Git commit on master made by
  a launched provider reached only its owning thread. A linked PR reached
  its own thread. The exact SHA won over another thread's PR. Unmatched
  and ambiguous events appeared in Project changes and the project list.
  Late linking worked. Successes, cancellations and another repository's
  results were ignored. Retrying a failed read worked, the next attempt
  was distinct, and a page of successes did not obscure the next failure.
- A1 delivery. Installed Codex 0.177.3 ran against a loopback Responses
  fixture in a separate network namespace. With the first response held,
  `alerts watch` picked up the failure, the app server accepted a steer
  and the second model input contained the original task and run link.
  It excluded the supplied foreign URL. A failed provider launch kept a
  queued alert pending across restart. The following successful send
  consumed it once. The prompt catalog stayed clean. A count submitted
  with a pending alert still referenced its answer in the evidence table.
- Live reads. The public check set a disposable
  subscription start time to a recent GitHub CLI failure and sent it to
  a local capture provider. [Run 48882722442](https://github.com/cli/cli/actions/runs/48882722442/attempts/1)
  had no jobs. [Run 48845001529](https://github.com/cli/cli/actions/runs/48845001529/attempts/1)
  included the failed govulncheck job in the provider input. These IDs
  will age out of the latest 100 runs. Use the default selection then.
- D1. The [gateway test](../remote/tests/sync.rs) exchanged 601 receipt
  hashes across restarts. On both installed machines, `bin/check-lan mac`
  queued the same synthetic failure. Linux consumed it, the Mac synced
  and its next offline turn omitted it. Reconnect, independent settings
  changes, conflict resolution, remote control and key revocation passed.
- V5. With both workspace paths pointed at `/dev/null/never-use`, `bin/test`
  passed strict Clippy, 109 Rust tests, both Bend files, terminal, provider,
  integration and plugin checks. Release builds passed for Linux and
  arm64 macOS. All three Linux programs matched the release binaries.
  The staged Mac passed signature, upgrade, failed-install rollback, PTY,
  Rune layout and legacy link checks. Both installed copies passed
  `bin/check-knowledge`. Installed `bin/check-cross` passed in an isolated
  network namespace with two total provider launches.
- Separate Rune gates. `bin/check-agents ~/.local/bin/pbraincode --desktop --history`
  passed four Codex processes with 4,096 prior messages each. In the live
  shell test, Qwen finished a terminal turn without a permission prompt,
  and a separate CLI run missed the requested tool call. With `2c26ecc`,
  all three checks ask explicitly for the edit tool. The terminal check
  also reports early completion immediately. The full installed
  `bin/check-brainshell ~/.local/bin/pbraincode --desktop` passed real
  denial in all three clients, cancellation, fresh file reads and usage.
- Background polling, `6baad00`. Verified the [user unit](../omarchy/pbraincode-alerts.service)
  with `systemd-analyze --user verify`. Enabled it on strixy for the
  existing subscription. The next poll moved forward with zero failed
  polls. Repeating `bin/install` restarted the running service on the
  installed executable. The Mac had no matching local project to enroll.
  No system service or account configuration changed.
- Limits. Live steering is specific to the standard Codex profile and its
  accounts. Other adapters receive queued alerts on the next turn.
  Programs outside pBrainCode need an explicit link. Remote receipts
  suppress repeats after sync. Disconnected simultaneous deliveries
  remain possible. Polling has a bounded history window and requires
  a running client or watcher. Extend live delivery only where a provider
  can acknowledge input for the exact active turn.

## GitHub and delegation, December 12

Application revision `5657553564f8df1040d68409f89c3fe516667825`.
The December 12 scope includes first-class GitHub parity across all T3
clients and a selection of Hermes workflows. The [GitHub inventory](github.md)
and [delegation inventory](delegation.md) split the acceptance work under
A1 and C3. Both rows remain partial.

- A1 audit. Rebuilt the [T3 inventory](t3-baseline.json) from the installed
  archive and pinned upstream source. The result matched byte for byte.
  Reviewed the source control guide and API contracts. Added GH1 through
  GH11 and H1 through H7, including issue workflows, saved views, watches,
  review guides, scheduling, messaging, skill curation and context controls.
- GH1, GH3 and GH4 live. On both installed desktops in an isolated
  `PBRAINCODE_HOME`, create a Git repository with an HTTPS origin for
  `cli/cli`. Use [these read commands](github.md#terminal) with the project
  ID, PR [15293](https://github.com/cli/cli/pull/15293) and issue
  [15316](https://github.com/cli/cli/issues/15316). Both returned 20 pulls,
  five issues on the first page, an issue and PR overview, 16 checks, one
  changed file, two reviews, one inline comment, no conversation comments
  and two commits. These counts are time dependent.
- GH5 and GH6. `python3 tests/github.py ~/.local/bin/pbraincode` passed on
  strixy and the Mac with an isolated Git repo, a recording GitHub CLI
  fixture and real jq filters. Verified the issue, PR, comment, inline
  review and squash requests. Rejected an unconfirmed action, unknown
  fields, invalid repository, stale head and invalid request for changes.
  A lost response produced one submission. No live GitHub write was used
  for these tests. Other merge modes and permission failures need live
  verification in a dedicated repository.
- GH7 and GH8. The Rune tests under `cargo test -p omarchycode-desktop
  github` exercised filtering, late result rejection, details, checks,
  back navigation, unsent link insertion and exact merge confirmation.
  The first live worktree attempt failed during fetch. Shallow checkouts
  now fetch one commit and network fetches have a separate timeout.
  On strixy fetch `cli/cli` HEAD into a fresh depth-one repository, add a
  marker file, check PR 15293 and use `github PROJECT worktree cli/cli
  15293 b0c7667e97d824e98b07c67592e9c5c385cb757d` while that is still
  the head. The previously absent object was fetched, the new project
  used that exact commit and the marker was unchanged. The fixture
  covers a modified tracked file, duplicate branch and stale head.
- C3 and H1. Before the change a child received a synthetic parent API
  key and could read a later revision of a parent message. The [new
  test](../tests/delegation.py) runs with a temporary home and synthetic
  providers on each machine. It covers an edit before delegation, private
  edits and messages afterward, separate worktree and task-only modes,
  simultaneous children, progress, denial, cancellation, errors,
  collection by the right parent and nested delegation with `here`.
  Rune checked provider selection, focus and return into the parent's
  unsent draft. Test real authenticated cross-provider accounts, host
  restart during a running child and isolated workspace selection in
  the TUI before closing C3.
- V5. Rebuilt from a Git archive of the application revision to exclude
  unrelated in-progress icon work. With both workspace variables set
  to `/dev/null/never-use`, `bin/test` passed 111 Rust tests, Clippy,
  PTY, GitHub, delegation, integrations, plugin and both Bend checks.
  `bin/check-actions` passed on the Linux release, including real Codex
  steering against the local model fixture. The installed release passed
  `bin/check-agents ~/.local/bin/pbraincode --desktop --history` with
  four 4,096-message histories, independent cancellation and resizing.
  The other opt-in test, `bin/check-brainshell ~/.local/bin/pbraincode
  --desktop`, passed the installed shell and loopback Qwen4 in CLI,
  terminal and Rune, including tool denial, cancellation and recovery.
- Installation. `bin/install` on strixy produced three programs matching
  the release files and the Actions service remained active. Cross-built
  arm64 macOS, verified the staged checksums, ran `python3 check-mac`
  through OpenAir and installed with `python3 apple-install mac-local`.
  Verification included signature, upgrade, legacy links, failed-install
  rollback, PTY, native host and Rune. Installed CLI SHA-256 values were
  `34aee6abff48971f41e1b2dde48b0c54f03d6e37d7de8618772cf40cfb2d7a8a`
  on strixy and
  `281360eb3ba249bb5e3a87f864fce761dbc7263ca6fef8e77c4fcb3aae56a72f`
  on the Mac.
- Paired checks. `bin/check-lan mac` suppressed a duplicate Actions
  alert on the receiving device and passed remote control, conflict
  resolution and revocation. Both installed CLIs passed `bin/check-knowledge`.
  `bin/check-cross ~/.local/bin/pbraincode` passed both directions with
  two provider processes and network access disabled.

### GH7 linked items, December 12

- Application `e9d1fe61e6fef4171369c7e2ecca7b46c09112fa`. The [linked
  items guide](github.md#linked-items) covers local links and automatic
  association after confirmed publication. The CLI and Rune client
  share the same table. The TUI lists links with `/github links`.
  A fresh read uses the current GitHub account. Links have no effect
  on the separate Actions subscription or delivery receipts.
- Rebuilt the application from its Git archive. `bin/test` passed 112
  Rust tests and all other default checks. Both release builds and the
  isolated Mac upgrade and rollback passed. On the installed copies,
  `python3 tests/github.py ~/.local/bin/pbraincode` verified duplicate,
  shared and removed links, cross-project refusal before a write, offline
  unlink and independent alert ownership. The test fixture recorded
  automatic association after issue and PR creation. Rune opened an
  issue with no PR-only controls and inserted the canonical link.
  Both copies passed the delegation fixture again. The installed
  `bin/check-lan mac` suppressed the previously delivered alert again.
- Installed CLI SHA-256 values were
  `39b33fbf221f3ad5b1c7fa447fdbb0a5ea754f4acd361c72b307e5537a81c665`
  on strixy and
  `4c696b9b5268570f22e0076eb243a946102aac0844902b8f30927b274a2718aa`
  on the Mac. The original commands remain installed.
- Live check on both machines linked,
  reopened and unlinked the same two public items. It left the
  transcript empty. Run `bin/check-github-links ~/.local/bin/pbraincode`
  with authenticated gh. [Samples](github-links-samples.json) cover
  30 local CLI launches reading two links including JSON parsing,
  after the network requests. Median and nearest-rank p95 were 2.38
  and 2.67 ms on strixy, 5.21 and 13.00 ms on Mac. This covers one
  local lookup with warm caches. The fork comparison remains open.
- GH7 status refresh, `3f3088c`. Opening a saved link refreshes its title,
  state and last check time for subsequent offline reads. A delayed
  response cannot relink a removed item. The GitHub fixture passed on
  both installs. On strixy at 10:22 UTC, `github link`, `github linked`
  and then `github links` with an empty PATH retained the merged state
  of pingdotgg/t3code PR 54184 and open state of issue 54223. A live
  status refresh on the Mac still needs a usable gh login. Local CI,
  port checks, the Actions fixture and paired LAN delivery passed.
  CLI SHA-256 on strixy was
  `20fc0855b6e1fbdb1aad220c021e8a669abd46fbd52ad32153e18d4a8f89f828`
  and on Mac was
  `d5667a91f1286a2df790529a1bf66a548ee6644795277308c285b8430b848cc7`.
- Continue with external PR creation detection, review watches,
  paired-device link sync and offline details.

### D2 simulator follow-up, December 12

The unsigned phone build from `7bec3a5` has SHA-256
`9f1fb3ec6469a9983b254ad80efcbd327030d7c1f81ecfbbfe955639745abf05`.
Two Nvidia runs stalled. With `simbox-iphone --gpu intel` on iOS 27.2,
`simbox dev test "$PWD/remote/phone" --device iphone18max` and
`bin/check-phone --qr` passed. The fixture now retries a failed typing
command once only when the field stayed unchanged. Coverage included QR
cancel, reopen and claim, three history pages, stale edits, draft retention,
redo, regeneration on a branch with the four original messages intact,
delegation, stop, desktop cancellation and disconnect. Restored automatic
graphics selection after stopping the simulator. The December 12 D2-sign
entry above records the subsequent physical install.

## Installed builds and new workflows, December 12

The executable revision is `722dedb`. These checks used an export of master
without the separate website and logo edits in the working tree. The
[conversation guide](branches.md), [crash guide](crashes.md),
[upstream guide](upstream.md) and [pairing guide](../remote/README.md#pair-with-a-qr-code)
describe the entry points. These tests extend the original 42 rows. The
new workflows remain partial wherever a device or real action is outstanding.

### Installation and integration

- **A3-package, I2, V1.** Both installers include pBrain
  `7f7e2027b2916fa15fdc3aa10f433dbfba9fa474` as `pbraincode-engine`.
  A preexisting pbrain command is preserved. The app prefers its packaged
  copy. With pBrainShell and standalone pbrain absent from the test PATH,
  `python3 tests/brain.py APP --live --bundled` passed on both platforms.
  Two observations produced a four-line result on an unseen file, two
  provider processes in total, zero inference on reuse and working undo.
  On strixy, `bin/check-cross APP` passed both directions with the optional
  shell, a removed provider and no network. Both machines passed
  `bin/check-knowledge APP`, including rejection of bad imports, local
  revalidation, human review and no promotion of a slower optimization.
- **D1-L.** Ran `bin/install` on strixy. Checked all three release binaries
  byte for byte and verified the old command aliases. Installed CLI SHA256
  `a5ec21be309f6828a12686f4d900b911fbba6dd85cdbfbb7dd31f9167bc29325`.
  The crash watcher, Actions monitor and upstream service are active.
  A clean Omarchy host and real display checks are outstanding.
- **D1-M.** Ran `bin/mac-build`, `bin/apple-stage mac`, manifest verification
  and `python3 check-mac` on the physical ARM64 Mac. In a disposable home,
  the first install, upgrade from old names, backup, failed upgrade rollback,
  settings and native browser host passed. Used paired OpenAir to run
  `python3 apple-install mac-local`. Verified the installed app with
  `codesign --verify --deep --strict`. The signature is local. The existing
  browser host was left in place. The CLI SHA256 is
  `af06ce4164112886cf95a3b483af27a790aab695fd10d86721f6f5cb7632a836`.
  Terminal, GitHub fixtures, delegation, incidents, remote gateway and Rune
  layout passed. Native window use, browser enrollment and a distribution
  signature remain separate.
- **V5.** `bin/test`, `bin/port-ci` in the offline sandbox, the locked
  Linux workspace release build excluding the phone, `bin/check-actions`
  on release and the ARM64 Mac build passed. The offline sandbox reads
  the public CA file with networking disabled. The real Codex CLI accepted
  a failure during a turn against a local model fixture. The next request
  contained it. No GitHub notification settings changed. Two opt-in Rune
  tests skipped by ordinary cargo test passed separately. Run
  `bin/check-agents APP --desktop --history` for four concurrent Codex
  profiles with 4,096 messages each and `bin/check-brainshell APP --desktop
  --analysis` for the live local Qwen4 model selected from Artificial
  Analysis. Both were offscreen. This leaves authenticated multi-provider
  display trials open.

### Workflow checks

- **A1-upstream**, `864207f`, `33bd412`, `722dedb`. Ctrl+I opens the local
  review list. Strixy watches both default branches. Twelve real reviews
  were ready at 02:13 PST, including T3 Code
  [eca46b2](https://github.com/pingdotgg/t3code/commit/eca46b27d3c30c25e766103e9d888b0007e2af7c)
  and Herdr [fc0f99a](https://github.com/herdrdev/herdr/commit/fc0f99a5c54e40e60270c4f91c20ebaef03bb924).
  The reviewer suggested adapting per-checkout retry pacing and skipping
  the Herdr documentation update. `python3 tests/upstream.py APP` exercised
  catch-up, restart, retries, stalled feeds and inert metadata. Rust tests
  checked the single write and push decision, replay rejection, protected
  renames and publication of only the checked tree in a disposable repo.
  No real port was approved, implemented or published. The first live port
  and provider failure recovery still need verification.
- **D1-inbox**, `6ebd677`. Ctrl+U opens local crash and tool reports.
  `python3 tests/incidents.py APP` passed on both machines. The installed
  Omarchy adapter routed 30 synthetic notifications to one report with
  count 30 in a temporary home. The final notification sink was a fixture.
  Median intake took 4.80 ms and p95 5.79 ms. Rune tests covered an unsent
  repair and publication of an exact reviewed issue through a fake GitHub
  client. No public issue was created. Verify a real diagnosis, repair and
  authorized publication. A crash alone cannot establish upstream ownership.
- **B3-tree**, `618989f`, `7bec3a5`. Store, Rune, PTY and gateway tests
  cover selecting either speaker, editing, redo, retry, a branch from a
  branch, reimport, stale writers and returning to a draft. See
  [history checks](history-review.md), [terminal checks](terminal-review.md)
  and [pairing checks](../remote/pairing-review.md). The copy includes
  stored attachments. Files remain shared. Tool side effects, safe file
  rollback and independent filesystem snapshots remain open.
- **B3-measure.** `bin/bench-branches ~/.local/bin/pbraincode` launched
  30 fresh CLI processes per run against a warm private store. Each forked
  a 1,000-message thread with 256 bytes per message. All 31 histories
  retained 1,000 rows and the catalog retained 500 prompts. On strixy
  median and nearest-rank p95 were 4.93 and 5.55 ms. An initial Mac run
  gave 7.99 and 8.26 ms. The [recorded repeat](branch-samples.json) gave
  7.78 and 8.04 ms. These include process startup and storage. They
  exclude rendering and inference. The machines were under different
  loads. This is no evidence for a competitive speed ranking.
- **C4-source**, `722dedb`. The connector omitted the index version. A
  response-only capture of the [public leaderboard](https://artificialanalysis.ai/leaderboards/models)
  was inspected with REA. The evaluation link named Intelligence Index
  v5.0.2. At 10:09 UTC a fresh `pbraincode models` displayed the missing
  connector version separately from that website label. Tests reject
  ambiguous, malformed and unrelated text. The fallback has a fixed URL,
  time and size bounds. It sends no model query to the page. The live Rune
  selection, price units, cached results and rate limit tests passed.
- **D4-N**, `9a3170c` through `722dedb`. The QR grant is scoped and
  single-use. The client tries LAN before an optional second route.
  `python3 tests/pairing.py APP` verified races, expiry, identity, revoked
  grants, local preference and fallback. `bin/check-lan mac` paired the Mac
  over an SSH tunnel, synced a failure receipt, suppressed duplicate
  delivery, exercised controls and cancellation, resolved conflicts both
  ways, reused edited prompts, restored an older reply and verified
  revocation. TLS and HTTP errors do not replay writes. See
  [T3 remote access at the audit cutoff](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/docs/user/remote-access.md).
  No compatible standalone sync endpoint was established. Direct pairing
  requires transport setup. Test WAN handoff and real certificate changes.
- **D2-sign.** The unsigned ARM64 build passed. The paired phone had
  Developer Mode on. Two identities were present. The matching profile
  covers the device and certificate through December 9, 2027. Xcode chose
  the other certificate. Direct signing with the matching identity in
  the Mac login session failed with `errSecInternalComponent`. Both
  temporary jobs were unloaded. No Keychain settings changed. The physical
  iPhone remains uninstalled. See [signing steps](apple.md).

## Current coverage

Of 42 product, port and comparison rows below, four have passed their acceptance
checks, 30 have partial evidence and eight
comparisons remain unverified under the full performance criteria. The
[signed iPhone install](#queued-replies-numbered-actions-and-device-sync-december-12)
passed. Physical camera pairing and control on a real network remain open.
The eight owned project retirements are pending. The third-party source
stays in place. The separate baseline contains 354 contract, guide and CLI
entries. None has been certified for full parity in isolation. Individual
checks below describe the parts that do work.

## Baseline

- The installed `t3 --version` reports `0.1.9-nightly.20261110.4491`.
  The corresponding [upstream cutoff](https://github.com/pingdotgg/t3code/tree/3cc5aa270d81899ec1b9820df9de7791886d0f6f)
  is the last commit before this goal started. Keep the union of both.
- Inspected `t3 --help`, `t3 thread --help`, the local read-only v2 schema
  and the [Herdr reference](https://github.com/herdrdev/herdr/tree/fc0f99a5c54e40e60270c4f91c20ebaef03bb924).
  The unmodified checkout passed `bin/test`. Those tests cover only part
  of the product. Recheck against each release candidate.
- The first import missed worktree paths, attachment contents and runtime
  history. Many threads have their own checkout. Test with private temporary
  storage and discard the temporary data when done.

- [Contract inventory](t3-baseline.json) includes 218 common server methods,
  56 upstream additions, 59 user guide sections and 21 installed CLI commands.
  Rebuild with `bin/audit-t3 UPSTREAM_CHECKOUT INSTALLED_APP_ASAR`. The stable
  identifiers are the RPC names, guide names and CLI commands, prefixed with
  A1-rpc, A1-guide and A1-cli respectively. A method count cannot establish
  workflow parity. UI-only actions, defaults, changelogs and integration
  tests still need to be reconciled.

## Release checks on strixy

### C2, installed account meters on December 12, 2026

- `b4f8225` runs on both desktops. Linux `bin/test` passed with both
  inherited workspace variables pointing into `/dev/null`. Release builds
  passed and `bin/install` produced three byte-identical Linux binaries.
  On the paired Mac, `bin/apple-stage mac`, `python3 check-mac` and
  `python3 apple-install mac-local` verified the archives, fresh install,
  migration, injected rollback, ad hoc signature and legacy link.
  SHA-256 of the CLI on strixy was
  `74dc84d7b1d027aa4a5b4a52cb7647d5f38d91f950297693938d3c4050200151`
  and on Apple Silicon it was
  `b10ab5d252b0d250ef7f83cbe5ea5b3754fde57610d6007ce03f4605d19edeb7`.
- `node omarchy/check-accounts.mjs ~/.local/bin/pbraincode` exercises the
  CLI and the exact parser used in the bar. The fixture has two IDs in
  one file. A third profile has no binding. It checked the badge after
  disable and re-enable, free reset expiry, offline, stale, missing and
  zero readings. The [storage test](../tests/workspace.rs) also rejects
  duplicate IDs. A prior binary failed at the new ID discovery command.
- `node omarchy/check-installed.mjs` verified that the installed plugin was
  enabled and matched the checkout, and compared all five enabled profiles
  to the parsed panel. With a disposable configuration it checked 23
  real collector files and six current windows including remaining
  percentages and reset timestamps. Counts vary as new reports arrive.
  No usage records or account identities were copied into the repository.
- The [Rune test](../desktop/src/tests.rs) set and reopened an account ID,
  then observed changed limits on disk. `python3 tests/terminal.py APP`
  passed on both installed clients. A 47-column PTY scrolled through eight
  windows, refreshed without a keystroke and recovered the original draft.
  `bin/check-limits OUTPUT` captured the installed Rune and foot views on
  separate private desks on strixy. Reviewed the fixtures with a 0% account,
  an Office account at 35% and 68% with two credits and a local provider
  without metering. Replacing the report removed the Office values and
  displayed Offline. Both desks closed after capture.
- The built-in `omarchy.agents` plugin uses its own visibility settings,
  collector identities and account grouping. The checks above cover
  pBrainCode's button and clients. Matching that separate panel and
  verifying all live account types, including issued reset credits, remain
  open. Older builds reject the new optional `usage_account` field if present.

### Earlier release checks

- D3-grants, `00ad99a`. Browser fixtures exercise the native handshake, stale
  document IDs, grant changes and revoked permissions. Check a real browser
  separately. See [integration checks](../integrations/check).
- D4-loop, `8af4674`. [Local gateway tests](../remote/tests/sync.rs) exercise
  competing writes, offline changes, denied writes and paging through more
  than 600 prompts. [Transport tests](../remote/src/tests.rs) drop a receipt.
  These checks use loopback and temporary stores.
- B1-G-layout, `58fb574`. Tested the Rune desktop on an isolated Wayland desk
  with four streaming fixture processes. Stopping the second left the others
  running. [Desktop session](../desktop/src/session.rs) covers persistence.
  Repeat with four authenticated agents and physical displays.
- B1-T-layout and B3-T-edit, `1a91ee8`. The
  [PTY test](../tests/terminal.py) checks split, mouse focus, resize, zoom,
  draft recovery, editing both roles, undo, prompt reuse and a failed save
  followed by retry at 80 by 10. Each run uses a private temporary home.
- F1-model, [six Bend laws](../proofs/README.md). Run `bin/test` to check the
  abstract laws and the concrete regressions. The models assume serialized
  successful updates. Account separation beyond preference sync stays open.

- B3-conflict, `fd83f05`. The Rust suite rejects stale edits on either side of
  a conversation, including after undo, and the PTY finds an old message
  behind 4,200 newer entries. `bin/test` passed. Ten repeats of
  `cargo test --locked -p omarchycode --test workspace` passed after fixing a
  lock that could outlive a turn during a concurrent process launch.
- D2-sim, `fd83f05`. Simulator check passed on a virtual
  iPhone 18 Pro Max running iOS 27.2 using the debug Rune build. Checked
  stale edit retention, refresh, undo, catalog reuse, send, delegation,
  independent child stop and disconnect. The release ARM64 IPA passed ZIP
  integrity checks. It is unsigned.

- C1-route and B1-T-process, model selection changes after `f609329`.
  [Four-process check](../bin/check-agents) passed using Codex CLI 0.177.3
  on strixy inside Bubblewrap. The four profiles had separate homes, model
  IDs and fixture endpoints. With all four active the test resized, zoomed,
  stopped and closed pane two, then verified three final replies, layout
  and draft persistence. No external network or live credentials were used.
- C4-metrics and C4-select. Live public `omarchycode models` returned the
  [leaderboard](https://artificialanalysis.ai/leaderboards/models) source,
  retrieval time, speed, both latency measurements and token prices. Version
  was absent. [Rune tests](../desktop/src/tests.rs) verify setting the model
  before a first send without losing the draft. See C4-routing for the
  account mapping and live execution test.

- D1-M-install, D1-M-upgrade and D1-M-tty. Installed on Apple Silicon macOS
  27.0.1 using a local ad hoc signature. The first install at `8b2f275` passed
  the PTY suite but the symlink could not find its tools. The next build
  resolves the executable path. The [upgrade](apple.md) retained a backup and
  passed strict signature checks, the PTY suite, CLI symlink, gateway help
  and [Rune layout](../desktop/src/check.rs) on the Mac. No physical Mac
  window or Metal paint was observed. The same checks and four-agent
  scenario passed on the updated Linux release.
- D2-sign, earlier attempt before the verified install above. Xcode 27.1 found one paired physical iPhone 14 Pro Max
  over Wi-Fi with Developer Mode enabled. The development certificate,
  profile, bundle and device match. The initial app inventory was empty.
  The temporary login-session signing job timed out in codesign after 300 s
  and was unloaded. The physical app is uninstalled. Resume at [signing](apple.md).
- D2-Xcode. The release IPA at `a5e4a58` passed the Mac's Xcode 27.1 unsigned
  device build. Xcode bundled the same ARM64 executable and four icons,
  checked byte for byte. The managed profile required automatic signing.
  The separate Xcode signing attempt ran in the login domain. The build
  reached codesign, with SecurityAgent running, then exceeded 180 seconds.
  Confirmed that Xcode and codesign exited and removed the temporary job.
  Retry when the Mac owner can respond to local signing authorization.
  No Apple credentials, developer portal updates or access changes were used.
- D3-L-grant. [Real Chromium checks](browser-check.md) passed in a disposable
  profile on strixy. Both physical desktops have a Brave native host
  registration. Extension activation in the normal profiles remains open.

- D4-lan, `a0428e3`. Installed machine test passed between
  strixy and the physical Apple Silicon Mac with an encrypted private SSH
  forward. Both wrote offline. The Mac retained a new prompt through a
  failed sync, merged independent edits after gateway restart and retried
  without duplicates. It launched a synthetic child on strixy, cancelled
  that child, observed the result and lost access after key rotation.
  No real workspace, credential or external provider was used.

- D5-local and F1-stop, `d332df2`. The [OpenAir check](../bin/check-openair) passed
  ten production runner cases on strixy with a private HOME and plugin
  library. Run `bin/check-openair target/debug/omarchycode OPENAIR/scripts/check-plugin`.
  The [turn regression](../tests/workspace.rs) rejects an expired grant even
  after the next turn is authorized. Both additional [Bend laws](../proofs/README.md)
  and `bin/test` passed. See D5-host for package checks.

- B4-route, `f359f38`. [Two Git repositories](../tests/workspace.rs) have different
  branches and dirty files of the same name. Verified selected diff,
  checkout, provider directory, child inheritance, missing folders, a
  symlink replacement, and independent recovery. The [Rune panel test](../desktop/src/tests.rs)
  preserves an unsent draft while choosing the second folder. The
  [PTY](../tests/terminal.py) selects and resets the scope across restarts.
  `bin/test` passed. Exercise the external terminal's working directory
  and a physical disconnected volume separately.

- D5-host. The [OpenAir package checker](../bin/check-openair) passed
  ten cases on both installed releases, starting at `f359f38`. This runs
  OpenAir's real runner in a temporary library. The live paired host's
  plugin grant was unavailable. No approval was added.
- D1-render and B2-frame, `a5e4a58`. Ran [GPU readback](../desktop/src/check.rs) at
  1420 by 900 on Intel Vulkan on strixy and Apple M2 Metal on macOS.
  Both drew four local tasks and a draft, verified foreground and background,
  then zoomed and verified a changed frame in System and Pure black.
  Run `omarchycode-desktop --check-render NEW_DIRECTORY`. See the
  [Mac commands](apple.md). No native window was opened.
- C2-data, `a5e4a58`. [Usage tests](../tests/workspace.rs) cover expired windows and
  reset credits, a recently written stale payload, malformed and offline
  data, a zero usage report and enablement. [Bar tests](../omarchy/check.mjs)
  cover badge selection and the next expiry. Verify live account changes
  and all supported provider formats.
  Local CI, release builds, installed PTYs, OpenAir, four-agent loopback
  and LAN checks passed after these changes.

- D2-sim and C2-phone, `a5e4a58`. The virtual iPhone 18 Pro Max on iOS
  27.2 passed launch and interaction tests. Checked
  current and offline limits, reset credits, edit conflicts, undo, prompt
  reuse, delegation, stop and disconnect. The first attempt lost the
  simulator graphics service during input. Restarted the device with
  `simbox-iphone --gpu intel`, launched the same installed binary, ran
  the test successfully, stopped the simulator and restored automatic GPU
  selection. The test retries address entry only if the field stayed empty.

- C1-settings, `0e4af2b`. The [Rune settings test](../desktop/src/tests.rs) adds and
  tests a local command, edits arguments and toggles the account. The
  [storage tests](../tests/workspace.rs) reject a failed command and a
  stale definition. A [process check](../tests/shell.sh) verifies that an
  account-specific launch clears inherited API keys and fails with a missing
  account home. `bin/test` passed. Check sanctioned routing, real sign-in
  and provider-specific cache, session and credential isolation separately.
  Installed and checked the release on strixy and the M2 Mac, including
  native GPU rendering and the OpenAir plugin check on both machines.

- B1-G-process, `131df49`. On strixy run
  `bin/check-agents target/release/omarchycode --desktop`. The Rune test
  launched four installed Codex CLI 0.177.3 processes with four separate
  local Responses fixtures. Verified resize, zoom, stop, restore and close
  during overlapping turns, peer replies and draft recovery after restart.
  This exercises Rune input handlers without opening a Wayland window.
- C5-B-local, `131df49`. Brainshell check
  passed against Brainshell 0.1.0 and local `qwen4-35b-a3b-geode-q4i` on
  port 8082. The test stopped a turn, ran two more on the same thread,
  checked the temporary tool trace for each fresh file token, then matched
  the answers against saved history. Test account setup and per-pane model
  selection used an isolated home. Check visible live tool progress separately.

- D2-stop and D4-control, `4b2c664`. [Gateway tests](../remote/src/tests.rs)
  verify missing, stale and unauthorized stop requests, including a different
  gateway on the same workspace. Phone checks on iOS
  27.2 in the simulator stopped both a delegated gateway job and a turn started
  separately by the CLI. `--stop-local` requires `--control`. Both permissions
  were confined to the temporary test servers. `bin/test` passed.
- D4-conflicts. LAN checks passed on the physical M2 Mac
  running `0e4af2b` with the updated strixy release. Conflicting theme edits
  stopped sync before a write. Each explicit choice converged on both hosts
  after retry, retaining the independent provider change. The Mac stopped
  a gateway job and a subsequent local turn on strixy. Replaying the first
  turn ID failed. The old key failed after rotation. No WAN traffic was used.

- B3-history and B3-reuse, `a21112b`. [Rune tests](../desktop/src/tests.rs)
  inspect two earlier replies and recover the unsaved draft. An edited user
  prompt is searchable after restart behind 150 newer prompts. [PTY checks](../tests/terminal.py)
  on both desktops open history with Ctrl+R and preserve the draft on Esc.
  [Store tests](../tests/workspace.rs) verify undo order, the next provider
  context, version mismatch rejection and the catalog after restart.
  Simulator checks inspect an older reply, return to
  an unsaved edit, undo and reuse a prompt behind 105 newer entries on iOS
  27.2. Hardware checks edit a strixy prompt from the Mac,
  retrieve its previous text and reuse the synced revision in a new Mac
  conversation. The original remains searchable and the old thread receives
  no extra turns. See B3-pages for longer histories.
- D1 and D2-release, same changes. `bin/test`, both four-process checks,
  live Brainshell and both desktop installs passed. Ran the [Apple procedure](apple.md)
  again, including ad hoc signature verification, PTY, CLI, gateway and
  Rune layout on the M2. Offscreen Metal and Vulkan and the private OpenAir
  package library passed on their respective hosts. The new ARM64 IPA passed
  ZIP checks and the unsigned Xcode build. The physical phone remains unsigned
  and uninstalled. No new signing request was made.

- C5-B, `ed49116`, verified on strixy. Run `bin/install` and
  `bin/check-brainshell ~/.local/bin/omarchycode --desktop`. The local
  Brainshell 0.1.0 binary (SHA-256 `639126f11d9d6926066e2db82f5cbd340172c6396daf46bd1a3bff10dfda79df`)
  used the Qwen model above. Stopped the live process after a read, checked
  retained activity, resumed the same thread and verified two fresh reads,
  then checked tool progress and result delivery in the PTY and Rune.
  [Decoder checks](../src/provider/brainshell.rs) cover both observed timing
  formats, failed tools and split chunks. Tool names and status are saved
  separately from the response to keep provider diagnostics out of future
  context. This result covers the local CLI and model on strixy.

- D1-M-recovery, D3-M-host and E5-turn, `298b0a2`.
  [Mac recovery rehearsal](../bin/check-mac) found an incompatible Python
  annotation on the Xcode 27.1 host running Python 3.9. Moved offline
  [turn extraction](../integrations/chat/src/turn.rs) into the signed Rust
  binary. `python3 check-mac` in the [verified build directory](apple.md)
  passed clean install, upgrade, backup, forced failed upgrade, rollback
  and ten host and chat checks. Verified the restored directory identity,
  CLI target, preserved settings, signatures and the original backup.
  Native messaging used a simulated extension port. A signed-in chat
  still depends on the existing helper. The subsequent real M2 installation
  passed PTY, Metal, gateway, layout, plugin and offline turn checks.
  The unsigned Xcode package check, Linux CI, installed four-agent tests,
  live Brainshell and updated Mac and strixy LAN checks passed.

- F1-proof, `1f18a7b`. Bend 2.0.40 checked all 13 [abstract laws](../proofs/README.md).
  `bin/test`, `cargo test --locked --release -p omarchycode --test workspace`,
  `cargo test --locked --release -p omarchycode-remote` and
  `tests/shell.sh ~/.local/bin/omarchycode` passed. The shell suite initially
  resolved an absolute path relative to the checkout. It now tests both
  installed and local builds. Reopening an abandoned lease preserved the
  transcript and cleared the stop permission. Reopening an active one kept
  its owner. Two account homes were selected against conflicting inherited
  directories. The proofs concern model states and assume working filesystem
  locks and identifier comparison.

- B4, `ec058e7`, verified on strixy with the B4-route suite above.
  `bin/check-mount ~/.local/bin/omarchycode` initially read the wrong file
  when a Linux bind mount was absent. Now the underlying directory is
  rejected, the original mount resumes automatically and an explicitly
  accepted replacement works. This test uses private mount namespaces.
  `bin/check-folder-terminal ~/.local/bin/omarchycode` opens the installed
  Rune client on a stock 1600 by 1000 agent desk and clicks Terminal.
  A real foot PTY verified the directory, branch and file from the second
  repository. All 23 release workspace tests passed, including separate
  project approvals and refusal during live work. Checks occur at use time.
  They cannot prevent a mount changing during an operation or detect reuse
  of the same device and inode numbers. Older roots are learned on first use.
  Repeated `bin/test`, `bin/install`, both four-process tests, live Brainshell,
  Mac recovery and installation, Vulkan and Metal checks, both private
  OpenAir package suites, the unsigned Xcode check and `bin/check-lan mac`.

- B3-pages, `75de3b4`. [Store checks](../tests/workspace.rs) paged through
  4,200 messages while a new turn arrived, rejected a cursor from another
  thread and preserved the route past a 2 MiB reply full of JSON escapes.
  The [Rune desktop check](../desktop/src/tests.rs) opened a 258-message
  thread, edited the second message, restarted, undid the edit and returned
  to the latest page with the unsent draft. Three separate runs and the
  full suite passed. The desktop reads up to 128 messages per pane.
  Phone testing found the visible rows missing from
  the iOS accessibility tree after scrolling. The fixed viewport passed on
  the iOS 27.2 simulator. It read three pages, edited and undid message
  two of 82, refreshed, returned to the latest page, retained the composer
  and disconnected. The phone requests up to 40 messages and 2.5 MiB of
  text per page. The LAN check exercised the new
  endpoint from the physical M2 and restored an older reply without adding
  a turn. D2-sign subsequently passed on the physical phone.
- D1 and D2 release checks, `75de3b4`. Passed `bin/test`, the release
  workspace and remote suites, `bin/install`, both installed B4 checks,
  the four-process checks, live Brainshell, LAN and both desktop OpenAir
  package suites. Rehearsed Mac recovery and installed the verified ad hoc
  build. Checked both GPU backends offscreen. The updated unsigned device
  archive passed ZIP checks and Xcode's byte-for-byte executable comparison.

- B3-search and B3-size, `42c801b`. [PTY checks](../tests/terminal.py)
  crossed 501 matching replies in both directions, changed the query,
  edited and undid the oldest match, kept the unsent draft and checked
  the exact turn count. A 2 MiB UTF-8 replacement through CLI stdin
  matched the database byte for byte. [Store checks](../tests/workspace.rs)
  covered sparse matches, stale versions, restart, undo and catalog isolation.
  [Gateway checks](../remote/src/tests.rs) sent a 128 KiB prompt and edited
  a 2 MiB reply with six-byte JSON escapes. A user edit of that size
  was rejected. The iOS 27.2 simulator passed `bin/check-phone` including
  its three-page edit, undo and unsent draft. No full-size touch test or
  physical phone result is implied.
- C4-routing, `3875aeb`. [Model scores](../desktop/src/models.rs) binds an
  exact variant to an explicit model ID on one configured account. Run
  `bin/check-brainshell ~/.local/bin/omarchycode --desktop --analysis` on
  strixy with the local Qwen4 35B A3B geode Q4I endpoint at port 8082
  and the uv installation of the public MCP. The [live Rune test](../desktop/src/tests.rs)
  retrieved Qwen4 35B A3B (Low) from the [public board](https://artificialanalysis.ai/leaderboards/models),
  checked ID `4151e667-9456-4c94-907f-2526f9dc88af`, applied `local/measured`
  with the default model unavailable, and got a new random file value via
  a Brainshell tool read. This verifies routing. It does not equate the
  local quantized model's performance with published scores. The public
  result provided performance v3, retrieval time, source and both prices.
  Index version was unavailable and displayed as `n/a`. Fixture coverage
  includes published versions, true zero prices, missing scores, profile
  changes, matching slugs and a stale mapping. Reopening the panel on a
  private agent desk showed the saved ID only on Low and no new turns.
- C4-offline, `3875aeb`. Run `python3 tests/analysis.py ~/.local/bin/omarchycode`.
  Both desktops passed transport, absent server, exact cache keys and
  HTTP 429 delay checks across CLI launches. Mac uv tool installation
  used the matching Artificial Analysis MCP 0.1.0 wheel and pinned
  dependencies. A fresh Mac lookup at 06:49:50 UTC on December 12 survived
  relaunch with the helper absent from PATH and kept the original timestamp.
  The local cache holds 32 successful queries. No paid API calls were used.
- Release `3875aeb`. Passed `bin/test`, 27 release workspace tests, 12
  gateway tests and four sync tests, `bin/install`, `bin/check-mount` and
  `bin/check-folder-terminal`. All three installed executables matched the
  release files. Both four-process runs, the live model test, Vulkan and
  Metal rendering, both OpenAir suites and `bin/check-lan mac` passed.
  Staged the signed-on-device upgrade through the private Mac build folder.
  Mac checks passed install, upgrade, rollback, PTY, signature, native host
  and gateway before installation. Xcode verified the unsigned iPhone
  executable byte for byte. The [history rerun](startup.md) records 30
  paired release reads. Physical phone signing remains open.

## Import rehearsal

Run `bin/check-migration "$HOME/.t3/userdata/statev2.sqlite" target/release/omarchycode`
after a release build. The tool takes a private disposable SQLite snapshot.
On strixy the rehearsal at `75de3b4` imported 17,474 messages, 403 worktree thread
assignments, 126,485 activity summaries and 50 attachments. The repeat added
zero messages and zero events. Both integrity checks passed. Every root matched
the source and every attachment matched its SHA-256 digest. The tool deletes
the disposable workspace. Counts change as the source evolves.

- A2-file, verified on Linux with [migration tests](../tests/migration.rs).
  Repeat import, file recovery, refusal to overwrite and rollback on corrupt size.
- A2-root, verified on Linux with the same suite and [rehearsal](../bin/check-migration).
  A missing working directory prevents launch.
- D4-page and D4-race, verified by [store tests](../tests/workspace.rs).
  Paging crosses the 100-item snapshot cap. A stale merge preserves the newer
  local setting. The full network matrix remains open.

## Product

| ID | State | Evidence and next acceptance check |
| --- | --- | --- |
| A1 | Partial | [GitHub GH1 to GH11](github.md) and [Hermes H1 to H7](delegation.md) extend the installed and upstream inventory. Verify each workflow with T3 unavailable. |
| A2 | Partial | [Import](../src/history.rs) and [paused T3 state](../src/history/pending.rs). History, files, plan and agent records, model choices and supported preferences exercised. Provider sessions import as resumable references. Open runs, waiting requests, side effects, goals, background tasks and limit continuations import as paused records that close when T3 finishes them. Scheduled tasks import paused without webhook credentials, and unsupported settings and fields are kept and counted ([what still requires T3](decisions.md#what-still-requires-t3)). [State tests](../tests/migration_state.rs) cover repeat, killed, conflicting and rolled-back imports. Duplicate native imports, applying kept thread and project state, and refreshing settings after the first snapshot remain open. |
| A3 | Partial | [Boundaries](boundaries.md) list all 871 tracked files outside Rust by class, and `tests/boundaries.py` keeps the list complete. The watcher refresh and themed icon now run in the Rust CLI behind one-line entry points. pBrain passed `tests/brain.py --live --bundled` with pBrainShell absent. Port or replace the bundled agent-sync (Python) and agent-workspace (Bash). |
| B1-G | Partial | [Four Codex profiles](../bin/check-agents) streamed against local fixtures during [long history searches](history-search.md). Exercise authenticated models, focus and narrow windows on both displays. |
| B1-T | Partial | [Foot test](../bin/check-agent-terminal) passed four streaming CLI processes, resize and independent cancellation. Verify real provider streams and long-history scrolling on both desktops. |
| B2 | Partial | [Themes](../src/appearance.rs). Verify both themes, scaling, focus and accessibility on every client. |
| B3 | Partial | B3-pages, B3-search, B3-size, cross-device reuse and [file rollback](#desktop-file-history-december-12) passed. Verify physical touch editing, branching and reuse. |
| B4 | Verified | [Folder routing](../tests/workspace.rs), [disconnected mount](../bin/check-mount) and external terminal passed on strixy. |
| C1 | Partial | [Profiles](../src/accounts.rs). Test custom edits, separate authenticated homes, usage, allowed routing and all audited providers. No impersonation or control evasion. |
| C2 | Partial | [Installed meter checks](../omarchy/check-installed.mjs) and [subscription tests](../omarchy/check-accounts.mjs) passed. See [Tasto usage panel](#tasto-usage-panel-december-12). Native panel reconciliation and live credit redemption remain open. |
| C3 | Partial | [Parallel children](../tests/delegation.py), Rune draft return and [stopping just one child](delegation.md#on-iphone) in the simulator passed. Test authenticated accounts and host recovery. |
| C4 | Verified | [Comparison](../src/analysis.rs), C4-routing and C4-offline passed with explicit provider mappings. |
| C5-B | Verified | Live Brainshell test passed through CLI, PTY and Rune. |
| C5-E | Partial | Verify allowed, denied and cancelled Elevate requests through the broker. |
| D1-L | Partial | [Activation recovery and crash review](activation-checks.json) passed in temporary homes and the installed desktop. Check the real service and notification click through activation and undo on clean Omarchy. |
| D1-M | Partial | [Mac build](../bin/mac-build) installed and upgraded. Rollback and Metal offscreen paint passed. Check native window activation and the physical display. |
| D2 | Partial | [Ten simulator checks](phone-recovery-checks.json) and [signed physical installation](#physical-iphone-installation-december-14) passed. Exercise launch, camera pairing, input and reconnect on the [physical phone](../remote/README.md). |
| D3-L | Partial | [Real Brave and a local model](browser-check.md) passed in a disposable profile. The default profile lacks the extension entry. Verify activation and separate signed-in accounts. |
| D3-M | Partial | [Installed host](browser-grant-checks.json) and registration passed. Check activation, tab lifecycle and account separation in Brave on the Mac. |
| D4-C | Verified | [Paired desktop settings](#paired-desktop-settings-december-12), prompt reuse and [three interrupted exchanges](#d4-c-interrupted-desktop-sync-december-12) with concurrent writers, restart, fallback, repeat delivery and revocation passed on the installed LAN pair. |
| D4-S | Partial | Disposable Mac and Omarchy skill and MCP sync, conflicts and local secrets passed. Verify live clients, enrolled profiles and OAuth. |
| D4-N | Partial | LAN tunnels, active turn route change, control, QR pairing and revocation passed. Verify real WAN handoff. |
| D5 | Partial | [Host-approved launch](#d5-host-approved-openair-launch-december-12) and production runner checks. Paired Mac plugin permission refused. Live MCP discovery, control and reconnect remain open. |
| F1 | Verified | [Twenty-six Bend laws and mapped regressions](../proofs/README.md) passed. Scope limited to the stated abstract invariants. |

## Consolidation

Use the exact revisions in the [inventory](../integrations/DECISIONS.md).
All originals remain intact. Require a clean install without each source,
an upgrade, migration of callers and verified restores before any retirement.

| ID | Project | Port | Retirement |
| --- | --- | --- | --- |
| E1 | dot-code | Partial | Pending |
| E2 | mcp-lazy | Partial | Pending |
| E3 | agent-sync | Partial | Pending |
| E4 | elevate-mcp | Partial | Pending |
| E5 | chatgpt-agent | Partial | Pending |
| E6 | agent-browser | Partial | Pending |
| E7 | agent-workspace | Partial | Pending |
| E8 | shared-workspaces | Partial | Pending |
| E9 | browser-control | Partial | Third-party upstream retained |

## Performance

Use the same release settings, input data, machine, viewport and scripted
streams per comparison. Alternate order. Use cold and warm groups separately.
Require lower median and p95 time to usable input and lower p95 latency for
each shared interaction, reproducible across repeated groups. Record resource
use, sample counts and raw observations. Track unmeasurable workloads.

| ID | Comparison | State |
| --- | --- | --- |
| F2-1 | Original T3 | Partial, [desktop input and idle resources](desktop-input.md) and [repeated edits](composer-benchmarks.md) on Omarchy. Cold start, other platforms, history, streaming and pane switching remain open. |
| F2-2 | E3-Code | Partial, [command search](e3-terminal.md) with a fresh local T3 Code server. Test reconnection, conversation history, active panes and concurrent streams. |
| F2-3 | T1 Code | Partial, [command search](startup.md) with [first trials](terminal-samples.jsonl), [resource trials](terminal-resources.jsonl), [repeat](terminal-repeat.jsonl) and [incomplete searches under load](pbraincode-terminal-loaded.jsonl) |
| F2-4 | T3.5 Code | Partial, [repeated edits](composer-benchmarks.md) passed in both groups after the [loopback trial](t35-input.md) failed. Test cold launch, history, pane switching and streams. |
| F2-5 | T3Libre | Partial, [repeated edits](composer-benchmarks.md) passed both groups on the local Linux build. T3Libre used less GPU time for repeated edits. Check cold launch, busy panes and long conversations. |
| F2-6 | T3Kanban | Partial, [repeated edits](composer-benchmarks.md) in a task description passed both groups. Compare task and chat workflows and multiple streams separately. |
| F2-7 | Phoenix | Partial, [repeated edits](composer-benchmarks.md) missed two targets. Phoenix had lower p95 for an added letter and repeated edits in the first group. Isolate background load and improve tail latency. |
| F2-8 | T3 Code Copilot | Partial, [repeated edits](composer-benchmarks.md) in a new thread passed both groups. Copilot used much less render time. Check cold launch, history and streams. |
| F2-9 | Orca | Partial, [repeated edits](composer-benchmarks.md) passed both groups in an empty chat. Measure active agent streams, pane switching, long transcripts and cold launch. |

F3 repeat, `75de3b4` on strixy. Both warm command search groups met the
median and p95 criteria against T1 on this workload. The installed binary
matched the release benchmark input. See [commands and limits](startup.md).
The [history benchmark](../examples/bench-history.rs) verified identical
initial messages in each of four conversations before timing 30 paired
reads. [Samples](history-reads.json) measure storage work only. Run the
separate loaded and cold comparisons before making a general speed claim.

## Resume

Send `/goal resume` in the thread with the paused goal. For a fresh goal,
use the [full command](goal.md#finish-p3-code). Read the latest evidence
above before choosing the next open check.

The [desktop update](#organizer-replies-and-github-delivery-december-12) follows the earlier [P3 Code build](#p3-code-december-12) on the iPhone.
The previous desktop command names still work. Inspect `git status -sb` before working around
the shared edits. Check that `tasto upstream list` still advances. A port needs
the user's combined approval for its exact source revision. Continue A1
with the [timeline gaps](#timeline-parity), GH7 active OpenCode delivery, the Mac login check,
GH3 candidate filters and the open
[GitHub checks](github.md#parity-checks). The December 14 installation
of [the current reference package](phone-recovery-checks.json) passed
the device inventory check. Test launch,
camera pairing, message editing and branching on the physical phone.
Continue D4 with a real LAN to WAN
transition. Repeat the F3 comparisons at controlled load with cold starts.
The earlier T1 run missed 14 deadlines. Keep all originals until the
per-project migration and recovery checks pass.
