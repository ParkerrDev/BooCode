# Usage statistics

[statistics.kn](statistics.kn) adds two read commands to a separate build of
the native store. Both read a consistent snapshot of local reply history
without opening a provider profile or contacting a provider.

## Run on synthetic data

From the repository root on x86-64 Linux, build in a private directory.
The store reader can create a lock file, so copy the fixture first.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
source kern/env.sh
work=$(mktemp -d /var/tmp/p3-statistics.XXXXXXXX)
bin/guard python3 -B kern/statistics/build.py "$work/store"
cp -r kern/statistics/reference/store "$work/data"
bin/guard "$work/store" "$work/data" statistics day 1710072900 UTC > "$work/day.out"
diff -u kern/statistics/reference/day.out "$work/day.out"
```

[build.py](build.py) stages [store.kn](../store/store.kn), the native
Kern forms library, whitespace data and statistics sources under one
temporary include root. It checks that each insertion point occurs once.
The ordinary store build is unchanged. The staged binary retains the
other store commands. The desktop invokes the fixed `usage-view` verb.

## Writable desktop

Run `bin/guard kern/desktop/check` to build the desktop and both helpers
and run the offscreen regressions. In a writable workspace, choose **Usage**
in the toolbar or press Ctrl+U. Escape, Ctrl+U and the close button return
to the same prompt, selection and undo history. The report covers all
local threads, including replies from closed profiles.

The initial range is 30 days. Choose 24h, 7d, 30d or 90d to read a fresh
snapshot. Selecting the current range refreshes it. Providers and Models
rank by processed tokens. The Timeline table starts with the most recent
period. Its chart runs oldest to newest when there are positive token
counts. It also appears on Overview at heights of 540 points and above.
Previous and Next navigate within the same snapshot. A failed query leaves the old view open.

### Provider shares

Open **Usage** with Ctrl+U and select **Providers**. Each row keeps its
exact processed-token count and reported dollars. At widths of 752 points
and above, **Token share** and **Cost share** sit beside those amounts.
At smaller widths the percentages sit directly below them. An asterisk
marks a partial amount. No missing price or cache saving is estimated.

Both denominators come from the `usage` row for the selected range. The
[Rust query](../../src/statistics/query.rs) selects up to 64 providers in
name order before ranking. All retained providers count, including those
outside the Rust desktop's first 16 rows and those on another Kern page.
A provider's measured rows count even when its models fall outside the
separate 256-model list. Provider 65 and later in name order contribute
to the distinct conversation counts but neither share denominator.

Token and cost shares are independent. A cost-only report contributes to
reported spend. A measured zero shows `0.0%` against a positive total.
An unknown amount or a zero or missing total leaves the share blank.
This preserves the distinction even where the Rust desktop hides both
figures for a provider with no processed tokens and an unreported reply.

The [renderer](../desktop/src/statistics_rows.kn) divides integer counts
or microdollars one digit at a time, using three unsigned remainder steps.
It handles up to 1,048,576,000,000,000,000 processed tokens without
multiplying the full amount by 1,000. It shows one decimal place, rounds
ties to even and uses `<0.1%` and `>99.9%` for nonzero fractions outside
those thresholds. Rounded shares need not add to exactly 100%. Exact
ratios can differ from the Rust UI at floating-point boundaries and
above its token conversion limit of 4,294,967,295,999.

[usage.py](../desktop/usage.py) runs
`build/statistics DIR usage-view PERIODS TAB NOW [ZONE]`. SlopLang accepts
24 hours or 7, 30 or 90 days. Tabs 0 through 3 select Overview, Providers,
Models and Timeline. The helper writes a `usage_view` selection table and
five report tables directly to the anonymous file shared with the renderer.
Use `snapshot` in place of the tab for just the five tables. Both forms
reject reports over 896 KiB before writing any output.

The existing `usage-page RANGE NOW [ZONE]` command takes a named range
and emits the same five tables. Both commands use the same query and lock
as the tagged report below. [page.kn](page.kn) defines the table layout.

| Table | Contents |
| --- | --- |
| `usage` | One total row, with null token fields when no tokens were measured |
| `first_context` | Count and average tokens, Default then Lean. Zero samples means an unknown average |
| `timeline` | Local label, source row count, processed tokens and reported microdollars across retained providers |
| `by_provider`, `by_model` | Provider, optional model, replies, processed tokens, reported microdollars, unpriced and unreported counts |

The page preserves measured zero, unknown tokens, unreported cost and
idle periods separately. Partial ranked totals carry an asterisk. Cost
uses two to six decimal places. The desktop reserves 896 KiB for report tables
and leaves room for workspace declarations and labels. Labels show up to
64 Unicode scalars and can truncate to fit the column. At most 32 rows
render on a page. No transcript, editor history or provider configuration
is sent to the report renderer.

## Tagged report contract

`store DIR statistics RANGE NOW [ZONE]` takes a range and an inclusive end
time in Unix seconds or `now` for the system clock. Pass `month` for the initial range. Without a zone
the command reads the system's `/etc/localtime`. Pass `UTC` or a zoneinfo
name such as `America/Los_Angeles` to override it. It ignores the process
`TZ` variable.

| Range | Civil periods ending with the current period |
| --- | --- |
| `day` | 24 hours |
| `week` | 7 days |
| `month` | 30 days |
| `quarter` | 90 days |

[clock.kn](clock.kn) generates local labels oldest first and converts the
first label back to UTC using SQLite's bounded correction sequence. Both
ends of the query are inclusive. A repeated hour shares one point. A
skipped hour still has a label. The current period excludes future rows.

Read stdout to EOF and use it only on exit 0. Exit 64 means bad arguments.
Storage, time zone and capacity errors return a nonzero status. Keep the
previous report on failure. Output is at most 1 MiB, with a trailing LF.
Each row starts with a tag. Fields use spaces and Kern table literals.
Text is UTF-8 in double quotes with JSON string escapes. A bare `~`
means missing. Zero is a measured value when the field is optional.

| Row order | Fields after the tag |
| --- | --- |
| `usage` | version 1, period count, provider count, model count, launch count |
| `total` | threads, replies, unreported, unpriced, metrics, cache savings |
| `first` per launch present | lean (0 or 1), distinct measured replies, integer average first-request tokens |
| `period` per period | local date or hour string |
| `provider` per harness | harness, threads, replies, unreported, unpriced, metrics |
| `point` immediately after each provider, one per period | processed tokens, cost in microdollars |
| `model` per measured harness and model pair | harness, model or `~`, replies, unpriced, metrics |

**Metrics** are seven integers in order. They give uncached input, cached
input, cache writes, output, reasoning, processed tokens and optional cost
in microdollars. Processed tokens include the first four fields. Output
already includes reasoning. Divide a provider's processed tokens or
reported cost by the corresponding positive total for its share. Leave
the share absent for missing cost or a zero denominator.

## Accounting

[scope.kn](scope.kn) holds the store's shared lock through KTL1 replay
and the query. It joins `reply_usage.message` to `messages.id` and counts
`reply_context` once per included message. The physical replay keys are
the leading `rowid`, `id` and `message` respectively. Only the recorded
harness matters. Disabling an account preserves its history. A message
without a usage row is outside the query, even if it has context.

[aggregate.kn](aggregate.kn) follows [the Rust query](../../src/statistics/query.rs).

- Unreported counts distinct replies with at least one missing input
  measurement. Unpriced counts measured model rows without a cost.
  Cost-only rows contribute to provider spend. Only measured rows enter
  the model groups.
- Provider and model costs stay absent if no cost was reported. Chart
  points use zero for missing cost as Rust does. Cache savings stay
  absent because there is no price list or reported savings figure.
- Select the first 64 providers and 256 measured model groups separately
  in byte order before ranking. Rank both by descending processed tokens.
  Break model ties by reported cost, treating missing cost as zero.
  Equal ranks keep their original order.
- Global metrics sum retained providers. Distinct thread and reply counts
  and first-request averages include the full matching scope. The two
  launch averages use the stored lean bit and include measured zeros.

## Limits and verification

The query accepts up to 262,144 joined usage rows in range. Model names
fit in 200 bytes, harnesses in 4,096. Each token and cost cell must fit
the Rust writer's 0 through 10^12 limit. Each context fits in 100 million
tokens. The reader rejects duplicate logical message and model keys in
scope. The [store's existing limits](../store/README.md) also apply.

For NOW, use `now` to sample the system clock once in the Slop reader or
pass Unix seconds for a reproducible report. Both accept dates from 1970 through 2037.
Zone names fit in 128 bytes.
TZif data fits in 64 KiB with at most 4,096 transitions. Leap-second
tables and dates requiring a recurring POSIX rule after the last
explicit transition are unsupported. Microdollars remain integers.
As in Rust, a group above 4,294,967,295 whole dollars has no representable
cost. Summing integer microdollars avoids binary floating-point rounding
in the final total. Formatting, chart drawing and refresh belong to the
desktop.

```sh
bin/guard kern/statistics/check
bin/guard kern/statistics/check --rust
```

The second command also builds the locked Rust examples offline. It
regenerates the [reference](reference) from [synthetic replies](../../examples/statistics_reference.rs)
using P3 `56c8b50`, `Store::record_reply`, `Store::usage_statistics` and
the one-time importer. The fixture disables Claude after seeding it.
Only the three needed tables are retained. No credentials, account
configuration or local conversation data enter the comparison.
The [share comparison](share_reference.py) compiles the current Rust
desktop's numeric share and percentage helpers in isolation. It checks
the rational test oracle against fresh reports and rounding boundaries.
The [offscreen desktop tests](../desktop/statistics_test.py) use the same
oracle on rendered provider rows at every range, across pages and resizes,
with separate tests for missing reports, measured zeros, partial totals,
ranking limits, large integers and unchanged draft history.

The staged binary also runs the existing store query comparisons.
The statistics check compares both formats against 12 Rust reports on
imported tables, on a partially logged
store with a torn tail and on an empty store populated entirely by the
log. It also probes deletions, damaged tables and logs, concurrent locks,
capacity boundaries and oversized output. The Rust run compares 30 more
reports across system time, UTC and four named zones, including leap day,
a fractional-hour offset and the boundaries around the synthetic replies.
