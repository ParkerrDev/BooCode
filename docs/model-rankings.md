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

Open **Model scores**, keep **Artificial Analysis** and choose **Plans**.
Intelligence ranks each account by its best measured, visible model and
effort. Select **T3 usage** for the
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

The OpenCode variant checks, `tests/opencode_catalog.py` and
`tests/opencode_variant.py`, left the suite on December 13, 2026 because
they need an installed OpenCode, Bubblewrap and agent desks. They used
synthetic connections inside one OpenCode installation. Separate OpenCode
login homes are still unsupported: a second home timed out when querying
the shared service, and the standalone API returned no metadata. Restore
the checks from commit 20ef2c9 to repeat them.

## Artificial Analysis

Section 3.3 of the site's
[terms of use](https://artificialanalysis.ai/terms-of-use), read on
2026-12-23, forbids automated requests to the site and mining data from it,
so BooCode has no reader for it and uses none of its keys. Do not add one
without the site's permission.

The page shows the site itself in a browser the person drives. The popup's
chart and every score the app works with come from the snapshot Slopalytics
publishes, which carries Artificial Analysis's numbers under the same names.
Two controls of the site's chart need data that is not in there and are left
out: the split by input kind and adding a model from one provider.

`Store::model_intelligence` returns the index of a model ID or name from the
saved copy.

## Model sources

Open **Model scores** in the sidebar and pick a site with the switch at the
top. Artificial Analysis and Slopalytics open as they are. What follows
describes Hugging Face, and all three without a browser on this computer. Type
in the filter to narrow the list as you type, choose a column to rank by and
click a model to see all of its numbers in a popup. **Compare with…** pins
that model; click a second one and each popup box shows both numbers, the
pinned model's below. Green marks the better of two reported numbers and
nothing else. Red is kept for errors. Every other number is muted gray.

Each number says where it came from. The line above the list names the
source and the date the source gives its data, or the day P3 Code read it
when the source dates nothing. Hover a row, a column or a popup box for the
column's origin and the number's own note: the provider that offers a
price, or the model card, date and verification of a benchmark result.
A number the source does not give reads **not reported**. Models without
one are listed after the ranked ones and get no rank.

A source is read when its page opens and kept for six hours in the local
`source_cache` table. While the page stays open, it is read again when
that copy expires, or a minute after a failed read. **Read again** asks
the source now. When a source cannot be read, the saved copy
stays on screen with a red line such as `Saved results from 2026-12-12 ·
Could not read …`. With nothing saved, the page shows the error and
**Try again**. Requests are plain HTTPS GETs through curl. They carry no
account, model choice, usage or other local data.

### Slopalytics

[Slopalytics](https://slopalytics.com/) compares models by intelligence,
cost, speed and how much they think, from Artificial Analysis runs, and
shows how often T3 Code users pick each model. It has no API and no
model data file. On December 14, 2026 P3 Code read:

* `https://slopalytics.com/`, a 629 byte HTML shell whose module script
  is `/assets/index-<hash>.js`. The hash changes with each deploy, so P3
  Code takes the name from the page and accepts only letters, digits,
  `-`, `_` and `.` ending in `.js`.
* `https://slopalytics.com/assets/index-B0VPEIib.js` (684 KB). It holds
  the snapshot as a JavaScript object literal that starts with
  `{fetchedAt:` and lists `sources` (four Artificial Analysis addresses)
  and `models`. P3 Code reads that one literal as JSON without running
  any script: unquoted keys, template strings, `!0`, `!1` and numbers such
  as `.45` are converted, and anything computed is rejected. The snapshot
  read was dated `2026-12-12T23:32:40.347Z` and had 800 rows.
* `https://slopalytics.com/data/t3-usage.json` (1.7 MB, schema version 4,
  `Access-Control-Allow-Origin: *`). Its `models` rows give, per UTC day,
  harness and model, turns per 100,000 turns that day across all
  harnesses. It covered 2026-11-14 to 2026-12-13 and refreshes daily at
  02:17 UTC.

Columns and fields, all from the snapshot unless noted: Intelligence
(`intelligence`, points), Coding (`code.intelligence`, points), Tokens
per task (`tokens`), Total cost (`costTotal`, USD to run the index),
Speed (`speed`, tokens/s), Time per task (`time`, seconds), Input and
Output price (`inputPrice`, `outputPrice`, USD per million tokens),
Context (`context`, tokens) and T3 Code share. Tokens per task, Time per task and Total cost
are Slopalytics' own names for these fields. The rows
use the snapshot's `variant` name, which includes the effort, and link to
`https://artificialanalysis.ai/models/<id>` as Slopalytics does.

T3 Code share is the average daily share of T3 Code turns: the model's
turns summed over harnesses and days, divided by 1,000 times the number of
days. It counts every effort of a model, because T3 Code reports none. A
usage name matches a snapshot model when the names are equal, ignoring
case, or equal once the snapshot's leading `Claude` is dropped (T3 Code
writes `Opus 5.5` for `Claude Opus 5.5`). Of 41 usage names, 14 matched
current models; the rest are retired models, `Unreported model` and
`Other models`, and show nothing. Rows the snapshot marks `deprecated`
are left out, as Slopalytics hides them by default, which left 301 rows.

If Slopalytics changes its page, the reader stops with `Slopalytics changed
its page format` and the saved copy stays. The usage file is optional: when
it fails, the scores still load and the page says the usage could not be
read.

### Hugging Face

Hugging Face publishes no overall intelligence score, and the page says
so. Its open leaderboards are task specific. P3 Code reads what fits a
model comparison from three public addresses, without signing in:

* `https://router.huggingface.co/v1/models` (297 KB, 103 models). For
  each model served by Inference Providers it lists `providers` with
  `status`, `pricing.input` and `pricing.output` (USD per million tokens),
  `throughput` (tokens/s), `first_token_latency_ms`, `context_length` and
  `provider_name`, plus `owned_by` and `reasoning`.
* `https://huggingface.co/api/models?inference_provider=all&pipeline_tag=text-generation&limit=100&expand[]=downloads&expand[]=evalResults`
  and the same for `pipeline_tag=image-text-to-text`. These give
  `downloads` (last 30 days) and `evalResults`, the benchmark results in a
  model card's `.eval_results/*.yaml` files. Each result has
  `data.dataset.id`, `data.dataset.task_id`, `data.value`, `data.date`,
  optional `data.notes`, `verified` and, for results proposed but not yet
  merged, `pullRequest`. The two lists returned 50 and 42 models; the
  Hub allows 500 API requests per 300 seconds and a read uses three.

Columns: Providers (live ones), Input price, Output price, Speed, First
token and Context, each the best live provider for that model with the
provider named; then GPQA Diamond (`Idavidrein/gpqa`, task `diamond`),
HLE (`cais/hle`, task `hle`) and SWE-bench Verified
(`SWE-bench/SWE-bench_Verified`) as each model card reports them, and
Downloads. Values above 100 are not read as percentages and are left out.
When a card has several results for one benchmark, a merged one beats a
pull request, a verified one beats an unverified one, and then the newest
wins. The note keeps the date, the card or pull request, the verification
and the card's own remark, such as `With web search tool`. Of the 103
models, 45 report GPQA Diamond, 38 HLE and 27 SWE-bench Verified; nearly
all of those results were unverified. Models served only through other
pipelines show no Hub details.

### Checks

`cargo test -p omarchycode --lib analysis::sources` covers the literal
reader, the snapshot and usage join, the provider and model card rules and
the offline cache. `cargo test -p omarchycode-desktop models::sources`
switches sources, ranks with unreported rows last, filters without
starting an Artificial Analysis search, compares two models in the popup
and shows failures and saved copies. To check that both public sources
still parse, run
`cargo test -p omarchycode --lib public_sources -- --ignored`, with
`SOURCES_OUT` set to a folder to keep what was read. The render check
captures `slopalytics-page`, `huggingface-page` and `huggingface-compare`.

## Local checks

Run `cargo test --locked -p omarchycode --lib analysis::` and
`cargo test --locked -p omarchycode-desktop models::`. The fixtures cover
leap years, shared paths, partial prices, duplicate reporting windows,
stale writes and saved versus suggested presets. The Rune test enters
two account fees, checks the new order and verifies the composer still
holds the unsent draft.
