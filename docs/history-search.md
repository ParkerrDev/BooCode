# Search with four active panes

On December 13, 2026, we tested the optimized Rune desktop test build
on Omarchy with four installed Codex clients. Each client streamed a
fixture response over loopback in a private network. Each pane started
with 4,096 short assistant messages. The synthetic text has a unique
numeric label on each row.

The clock starts immediately before pasting into the focused search
field in pane four. It stops when Rune reports the requested row in
that pane’s visible set. The check also requires all four jobs still
running and focus still in search. Each query starts on the latest
page. Each group gets a new workspace and four new streams. The first
query, message 11, warms up the workspace. The next 20 targets span
messages 88 through 3,950. The runner saves all 21 readings. The
summary uses the last 20, nearest-rank p95 and population standard
deviation.

The test drives Rune in memory. It includes the work to find a result,
fetch the page, update the layout and center the match. It excludes
physical display latency and model inference. The group duration and
host load provide context. The child CPU counters cover the launcher
and any descendants it accounts for. They cannot isolate CPU time
spent on an individual search. Full resource comparisons and the same
workload on competing apps remain open.

## What changed

Previously a match outside the latest page triggered a refresh of
settings, the project overview and every open history. For a single
match the search worker now fetches the destination page, including
its attachment metadata, citations, work details and handoff markers.
The desktop checks the message version, active search, pane and any
outstanding refresh before using the page. Ambiguous results use
normal navigation. The [Rune tests](../desktop/src/find/tests.rs)
cover cancellation, stale results, formatting, focus, draft retention
and the neighboring pane.

## First measurements

| Build | Group | Median ms | p95 ms | Max ms | Standard deviation ms |
| --- | --- | ---: | ---: | ---: | ---: |
| Before | 1 | 172.06 | 307.75 | 312.38 | 54.72 |
| Single page | 1 | 138.86 | 186.68 | 227.93 | 27.46 |
| Before | 2 | 173.70 | 294.65 | 304.70 | 55.93 |
| Single page | 2 | 133.13 | 209.76 | 236.73 | 32.71 |

The [first two groups](history-search.json) preceded both
[single-page groups](history-search-page.json). The single-page build
was faster for 31 of 40 matching targets. The one-minute host load
at group start was lower for the second build in both cases.

## Repeat with alternating build order

The [second experiment](history-search-pairs.json) used the same two
test executables, CLI and query sequence. The first group ran the new
build first. The second reversed the order. Other local checks were
running concurrently. Each row excludes its one warmup.

| Group | Build | Median ms | p95 ms | Max ms | Standard deviation ms | Faster targets |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | Single page | 142.73 | 184.97 | 211.41 | 24.81 | 11/20 |
| 1 | Before | 142.06 | 195.39 | 241.53 | 29.37 | 9/20 |
| 2 | Before | 126.02 | 196.81 | 218.08 | 27.68 | 6/20 |
| 2 | Single page | 120.99 | 169.99 | 187.19 | 26.20 | 14/20 |

The new path lowered p95 in both groups. Its median rose 0.67 ms in
group one and fell 5.03 ms in group two. The slower tail improved more
consistently than typical search time. This comparison covers two P3
builds. No other client was timed on these searches.

## Check after the project skill revision

The [December 13 samples](revision-history.json) use the installed
Omarchy CLI and the optimized Rune test executable. Each group ran
after compilation, with a fresh workspace and four active streams.

| Group | First query ms | Measured queries | Median ms | p95 ms | Max ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 122.74 | 20 | 157.64 | 217.34 | 242.53 |
| 2 | 116.05 | 20 | 168.47 | 213.88 | 218.74 |

The earlier paired measurements used different binaries and host loads.
These two groups check that search still works during streaming. They
do not isolate the performance effect of the skill revision.

## Check after binding first sends to a destination

The [saved first-send samples](phone-queue-release/installed-history.json) used the same 21
queries per group, including one warmup. The fourth pane found every
requested row while all four streams were active.

| Group | First query ms | Measured queries | Median ms | p95 ms | Max ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 93.45 | 20 | 96.19 | 103.85 | 104.15 |
| 2 | 91.16 | 20 | 96.01 | 104.45 | 107.54 |

There was no alternating build order in this run. It cannot establish
a speedup over the earlier build.

## Search during the project skill comparison

All four groups below used the same CLI, Rune test executable, queries
and four live streams on Omarchy. The [first two groups](installed-history.json)
overlapped local inference and other release checks. A [second run](skill-output-history.json)
followed the model comparison. The starting one-minute system load was
about 20 in the first run and 6.5 in the second. The difference warrants
testing under controlled load. This run does not isolate the cost of inference.

| Run | Group | First query ms | Median ms | p95 ms | Max ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| During comparison | 1 | 302.24 | 291.17 | 457.81 | 507.61 |
| During comparison | 2 | 192.54 | 263.76 | 413.30 | 447.72 |
| Repeat | 1 | 88.58 | 97.48 | 106.34 | 113.24 |
| Repeat | 2 | 100.02 | 104.80 | 117.12 | 118.24 |

The [preceding build](browser-release/installed-history.json) had
medians of 97.75 and 103.48 ms. Use the paired experiment above for
a comparison that alternates builds.

## Four panes during local inference

The [controlled repeat](skill-output-load.json) kept the same CLI,
desktop test build and 21 queries. After the first group, the harness
asked local Qwen4 for sequences of numbers during two groups. It then
ran one final group without the added requests. A request was in flight
for more than 99.99% of each group with inference. These background
requests never reached a project thread.

| Group | Added local inference | Median ms | p95 ms |
| --- | --- | ---: | ---: |
| 1 | No | 103.98 | 108.69 |
| 2 | Yes | 169.59 | 204.69 |
| 3 | Yes | 183.81 | 222.04 |
| 4 | No | 105.17 | 117.34 |

Both groups with inference were slower. Neither reproduced the full
slowdown seen during the release checks. Background work by other
processes and resource contention can still affect these times.

Run `python3 -B tests/history_load.py` to verify the query order, build
identities, timing samples and overlap. To repeat on the same build with
the local model running, use
`python3 -B tests/history_load.py --measure /tmp/p3-search-load.json`
with a new path.

## Narrower search query experiment

The [experimental patch](history-scan.patch) skips attachment, citation
and work lookups during the initial search and caches the prepared
statement. Opening a match still fetches the full page. All seven Rune
search tests passed. The installed app retains the previous query.

We used one CLI and two optimized Rune test executables. Each pair
ran the same 20 measured targets and one warmup. We reversed the order
for the second pair, first [without](history-scan.json) and then
[with added local inference](history-scan-load.json).

| Added inference | First build | Installed median / p95 ms | Experiment median / p95 ms | Experiment faster |
| --- | --- | ---: | ---: | ---: |
| No | Installed | 116.05 / 127.87 | 106.27 / 118.20 | 16/20 |
| No | Experiment | 98.96 / 105.85 | 97.67 / 106.05 | 13/20 |
| Yes | Installed | 215.20 / 267.63 | 188.77 / 283.90 | 11/20 |
| Yes | Experiment | 242.63 / 482.24 | 240.28 / 462.66 | 11/20 |

The experiment had a lower median in all four pairs. With inference,
its first p95 rose by 16.27 ms and its second fell by 19.58 ms. Neither
workload showed a consistent improvement in p95. The experiment also
changed two things at once. Measure statement caching and the smaller
query separately before adopting either.

Use `python3 -B tests/history_scan.py` to check the recorded builds and
recompute the table. For a new comparison, build the desktop tests with
`cargo test --release --locked -p omarchycode-desktop --no-run` and save
the test executable. Apply `git apply docs/history-scan.patch` in a scratch
copy of the same source tree and repeat the build. Run the comparison
with the installed CLI and two new output paths.

```sh
python3 -B tests/history_scan.py --measure "$BEFORE" "$EXPERIMENT" /tmp/search.json
python3 -B tests/history_scan.py --load --measure "$BEFORE" "$EXPERIMENT" /tmp/search-load.json
```

## Reproduction

Run `bin/goal --benchmarks` to verify the saved observations.
Run `bin/bench-history --measure /tmp/p3-search.json` with the installed
CLI to take two fresh groups. Choose a new filename for each run.

To build the earlier version, copy the tested tree to a scratch directory
without build products. Apply [the reverse patch](history-search-before.patch)
with `git apply` there. In each tree run `python3 bin/rune-mounts --release`
and save the test executable listed before `/desktop-test`. The paired
runner accepts the recorded executables and CLI by SHA-256. Use
`bin/paired-history --measure BEFORE PAGE NEW_JSON` with the two paths.
Use the individual runner for other builds.
