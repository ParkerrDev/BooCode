# Comparing account plans

## Decisions

* Keep the Intelligence Index, usage and subscription value separate. The
  original Plans view sorted only by the highest available index. A second
  subscription to the same model can deliver a different amount of work for
  the same price. Neither the index nor the quota percentage measures that.
* Use one settled, unfiltered daily report from T3. The public
  [usage contract](https://github.com/pingdotgg/t3code/blob/64fe9a63cd58b36bf61ef950796c1a2f7fcfcbff/packages/contracts/src/usage.ts)
  describes costs and token categories. [UsageService](https://github.com/pingdotgg/t3code/blob/64fe9a63cd58b36bf61ef950796c1a2f7fcfcbff/apps/server/src/usage/UsageService.ts)
  persists overlapping reports. Adding them would count some work twice.
  Reasoning tokens already count toward output. T3's cost estimate already
  accounts for its cached rates, so cache savings never get added again.
* Match local transcript directories by provider and resolved path. Multiple
  Codex homes can point at the same sessions directory. A shared directory,
  missing path, failed scan or incomplete price cannot support a comparison
  for that account. Keep the reason visible. Never read chats or send usage,
  account names or payments to a benchmark service.
* T3 records API estimates. The invoice comes from the user. Use the monthly
  amount the user pays in USD after credits and subsidies. Keep it local to
  the exact profile and plan tier. Never assume a missing amount is zero.
  Prorate the fee over the displayed calendar days, including any partial
  day. Show the difference as an estimate. It can be negative.
* Reuse one availability rule for automatic suggestions. Previously, fewer
  than two measured efforts triggered a fallback that could bring exhausted
  accounts or signed-out accounts back. Preserve explicit choices and keep
  drag targets in place until the pointer releases them. Before a drag,
  an open slider accepts new scores, provider catalogs and account readings.
* Refresh the visible plans off the UI thread. Both the six-hour benchmark
  cache and the five-minute usage refresh can expire with the panel open.
  Never silently turn a saved comparison into a current one.

## Use the comparison

Open **Artificial Analysis > Plans**. Intelligence ranks each account by
its best measured, visible model and effort. Select **T3 usage** for the
estimated USD cost of model calls in the latest saved report. Input and
output counts appear separately. In **Net value**, select **Set fee**,
enter the monthly amount you pay after credits, then choose **Save**.
A zero fee is valid. Clear the field and choose **Clear** to forget it.
Editing the fee changes neither your subscription nor the selected model.

A $31 monthly plan costs $1 for January 31 and $31 for the full month of
February. For a report covering those dates, $40 in estimated API calls
would leave $8 of estimated net value. The calculation assumes the current
fee applied throughout the period. It includes partial days as full days,
does not estimate unused allowance and does not predict future bills.

The desktop checks the stored T3 report when Plans opens and every five
minutes while it stays open. Editing pauses this refresh. T3 must first
save a report under its standard user data directory. The reader supports
cache version 1, usage contract 6, up to 8 MiB, six summaries and 16,384
daily buckets per summary. It matches Codex, Claude and Grok folders.
A report with a model filter cannot serve as a plan total. The report
dates and timezone appear above the graph. Hover for the scan timestamp.

The app keeps monthly amounts in the local P3 Code database. Changing
profiles or plan tiers starts a separate fee record. Benchmark requests
contain no usage data. Artificial Analysis supplies model measurements,
T3 supplies historical cost estimates and the user supplies the actual
fee. No third-party opinions enter the arithmetic.

## Choose an effort in the composer

Click the model beside Send. Drag along the track to preview the nearest
choice. The thumb follows your pointer, even between stops. The header and
composer preview the same provider, model and effort. The Fast switch
appears for providers that support it. An AA value in the header belongs
to the exact model and effort. Hover for the source and date. Missing,
ambiguous and failed readings leave the header score blank.

Release to select or press Escape to cancel. With the track focused, Up
and Left choose the previous stop. Down and Right choose the next. These
keys stop at either end. The picker leaves the draft and attachments in
the composer. It never submits a message.

A new ranking cannot move a stop under your pointer. If a suggested
provider runs out of quota or a different computer changes the saved
list before release, P3 Code asks you to choose again. **Edit presets**
keeps your manual order separate from the automatic suggestions.
**Reset** returns to suggestions. **Advanced** opens the complete picker.

## OpenCode variants

An [OpenCode variant](https://opencode.ai/docs/models/) can change
several settings. A name such as `high` alone cannot establish the
measured reasoning effort. The picker displays the variant below its
base model and leaves the score blank when it cannot establish a match.

Open **Advanced** and choose **OpenCode**. The picker reads the available
model IDs, then matches the connection and the full model ID to OpenCode's
display name, context limit and named variants. A cold catalog gets two
retries. If details are unavailable, the plain list and saved choices
remain usable. Provider settings and request bodies stay out of the picker.

Choose a variant and press **Done**. **Edit presets** also lists variants
from saved stops for the same connection and model. **Provider default**
removes the suffix. For example, choosing `very-quick` on `lab/neon` saves
`lab/neon#very-quick` with no separate effort flag. Reordering the list
keeps the selected name. Removing a pending choice requires a fresh pick.

Run `python3 -B tests/opencode_catalog.py` on Omarchy to start two
disposable connections with the same model name, select a newly discovered
variant in Rune and check the actual request at a loopback server. These
are synthetic connections inside one OpenCode installation. Separate
OpenCode login homes are still unsupported. A second home timed out when
querying the shared service, and the standalone API returned no metadata.

To check the installed desktop and OpenCode v2.5.1, start with an unused
directory on Omarchy. The [test](../tests/opencode_variant.py) needs
Pillow, Bubblewrap and the agent workspace. It chooses a preset, checks
that no message was sent, closes the window and reads the same thread
from the CLI. A local [compatible provider](https://opencode.ai/docs/providers/)
in an isolated network receives the explicit test request. The test
distinguishes OpenCode's title requests from assistant turns.

```sh
python3 -B tests/opencode_variant.py ~/.local/bin/p3code /tmp/p3-variants
```

## Local checks

Run `cargo test --locked -p omarchycode --lib analysis::` and
`cargo test --locked -p omarchycode-desktop models::`. The fixtures cover
leap years, shared paths, partial prices, duplicate reporting windows,
stale writes and saved versus suggested presets. The Rune test enters
two account fees, checks the new order and verifies the composer still
holds the unsent draft.
