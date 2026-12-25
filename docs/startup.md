# Measurements on strixy

P3 Code was previously named Tasto, pBrainCode and OmarchyCode. The logs retain the names used during testing.

For the December 12 comparison with T3 Code 0.1.16, see
[desktop input on Omarchy](desktop-input.md). It times the first typed
prompt in a prepared local project.

On December 11, 2026, the release terminal build reached the first identifiable
content in a median 8.00 ms. T1 Code 0.0.24 reached its marker in 186.51 ms.
Both ran locally on Linux on an Intel Core i9-14900HX.

| Program | Median | Minimum | Maximum |
| --- | ---: | ---: | ---: |
| OmarchyCode | 8.00 ms | 6.83 ms | 9.55 ms |
| T1 Code | 186.51 ms | 178.33 ms | 195.15 ms |

The [test](../bin/bench-terminal) creates a new 132 by 38 pseudo-terminal,
an empty temporary home and a Bubblewrap sandbox without network access.
Timing starts before spawning Bubblewrap. It ends when the terminal emits
the first pane's provider and thread number or T1's new-thread label.
It excludes the package download. Two warmups per app precede ten measured
runs each. Order alternates each round. Filesystem caches stay warm.

Since December 24 the terminal is the program `omarchycode-terminal`, which
draws only what changed. The test reads its words off a small terminal screen
and waits for `Ask anything` in the message box, then for the command search.
The time to follow the screen counts against BooCode. T1 Code is still read
from its bytes. The numbers on this page are from the earlier terminal.

These markers represent different UI states. This measures time to those
markers only. It establishes no ranking for input readiness, provider
latency, rendering, real projects or any other fork.

## Reproduce on Linux x86-64

From the repository root, with Rust, Python 3, npm and Bubblewrap installed,
run the following in a shell.

```sh
cargo build --locked --release -p omarchycode -p omarchycode-terminal
bench=$(mktemp -d)
(
  cd "$bench"
  npm pack @maria_rcks/t1code@0.0.24 --ignore-scripts
  tar -xzf maria_rcks-t1code-0.0.24.tgz
  npm install --no-audit --no-fund --ignore-scripts \
    @oven/bun-linux-x64@1.4.5 @opentui/core@0.2.7 @opentui/react@0.2.7 \
    @opentui/core-linux-x64@0.2.7 react@19.3.1 ws@8.18.0 \
    web-tree-sitter@0.25.10 react-devtools-core@7.0.1 effect@4.2.1
)
bin/bench-terminal "$bench"
```

## Desktop resource sample

The previous four-pane Linux sample used 75,124 KiB RSS and 63,696 KiB PSS.
On December 12 the installed `cc75d99` desktop used 79,916 KiB RSS,
67,667 KiB PSS and 20,552 KiB private dirty memory. Both samples consumed
two CPU ticks in ten seconds at 100 ticks per second, about 0.2% of one
core. These are single observations with different content. No competing
desktop was measured.

To repeat the new observation, use an empty `TASTO_HOME` with
`[{"name":"Echo","command":"/usr/bin/cat","args":[]}]` in `providers.json`.
Launch `tasto-desktop` on a private agent desk, System theme, at
1580 by 980. Open four panes with Ctrl+T, submitting one short Markdown
prompt in each. Verify four completed replies. Wait two seconds, read
the process user and system tick counts from `/proc/PID/stat` ten seconds
apart, and take memory totals from `/proc/PID/smaps_rollup`. This excludes
the compositor and provider processes.

For a separate interaction check, time the installed desktop executable
with `--check-ui` from process creation through successful exit. Discard
one warmup. The [check](../desktop/src/check.rs) opens a temporary store,
types in pane two, maximizes and restores it, changes reading size and
opens the model field from the picker. It does not open a GPU window or
measure time to first frame. Ten runs took the following times in ms.

| Device | Consecutive runs |
| --- | --- |
| strixy | 64.44, 64.88, 64.56, 64.36, 63.82, 63.89, 64.10, 63.79, 63.99, 63.87 |
| Apple M2 | 77.32, 77.32, 77.25, 77.28, 75.44, 77.11, 77.43, 77.41, 77.25, 77.08 |

## Time to command search

The terminal in `1a91ee8` and T1 Code 0.0.24 both have Ctrl+K command
search. With the prepared directory above, run
`bin/bench-terminal --interactive --runs 30 "$bench"`.
[Raw trials](terminal-samples.jsonl) include each launch, query echo and
number of Ctrl+K attempts. The p95 uses nearest rank. SD is the population
standard deviation of each set of 30 trials.

| Process | Launch through query, median / p95 / SD in ms | Query echo, median / p95 / SD in ms |
| --- | --- | --- |
| OmarchyCode | 8.298 / 10.761 / 1.147 | 0.035 / 0.206 / 0.065 |
| T1 Code | 868.111 / 1126.483 / 93.482 | 15.222 / 16.161 / 0.550 |

On the same host, each process starts with a fresh home and empty project.
The filesystem cache stays warm. After two warmups per program the harness
alternates launch order. It waits for the provider header or branch selector,
checks that terminal echo is off and sends Ctrl+K. It retries after 250 ms
if no menu appears. One T1 run needed a retry. That delay is in the results.
After menu output appears it sends `ocprobe` in one write. Both timers stop
when the entire query appears in the pseudo-terminal output. The first timer
starts before Bubblewrap, the second starts immediately before typing.

These times include differences in startup work such as local server launch.
The endpoint is terminal output. Compositor paint, typing one character at
a time, existing histories, provider traffic and active panes require separate
tests. Neither the cold disk test nor a speed ranking across forks is complete.

## Warm terminal search and resource use

On the same strixy host, repeat the comparison with
`bin/bench-terminal --interactive --resources --runs 30 "$bench"`.
[Raw observations](terminal-resources.jsonl) include all measured samples,
population standard deviations and nearest-rank p95. The release executable
at `298b0a2` matched the installed binary byte for byte. The host used
Linux 7.3.6-17-omarchy, Rust 1.99.0 and Bubblewrap 0.13.1.

| Measure | OmarchyCode median / p95 | T1 Code 0.0.24 median / p95 |
| --- | ---: | ---: |
| Launch through command query, ms | 8.409 / 10.376 | 853.269 / 1243.719 |
| Query echo, ms | 0.084 / 0.239 | 15.157 / 16.208 |
| Next character echo, ms | 0.077 / 0.141 | 16.096 / 17.764 |
| Idle proportional memory, KiB | 4526.5 / 4625 | 211825 / 213385 |
| Sum of resident memory, KiB | 10070 / 10196 | 244276 / 245864 |
| Idle CPU, percent of one core | below resolution | 1.485 / 3.946 |

This repeat used the same query and then sent one additional character
(`λ`) in its own write. Timing stops when the character appears in the PTY.
Five of 30 T1 launches required one Ctrl+K retry. None of the OmarchyCode
launches needed a retry. The idle interval starts 250 ms after the last
character appears. Sample the Bubblewrap process and all its descendants
twice, one second apart, requiring the same process IDs. There were three
processes for OmarchyCode and four for T1. CPU uses the elapsed time and
change in user and system ticks at 100 Hz. No observed tick means consumption
below the test resolution. Memory uses the final Linux `smaps_rollup` of
each process. Summed RSS can count shared pages more than once.

This establishes a result for warm command search on empty projects only.
Cold start, terminal emulator paint, GPU, loaded CPU and multi-agent workload
comparisons remain open.

## Rerun after folder checks and paging

The [second resource run](terminal-repeat.jsonl) used the same hardware,
options, warmups and comparison build on December 11. The installed
`75de3b4` executable matched the benchmark input. Its SHA-256 was
`26f3502e9f6dccb06f94b01d08e265ebcb10b30525932f81263f0de41305ed0e`.
There were five Ctrl+K retries for T1 and none for OmarchyCode. The same
limits on interpretation apply.

| Measure | OmarchyCode median / p95 | T1 Code 0.0.24 median / p95 |
| --- | ---: | ---: |
| Launch through command query, ms | 9.047 / 10.831 | 876.192 / 1154.869 |
| Query echo, ms | 0.037 / 0.304 | 15.152 / 16.278 |
| Next character echo, ms | 0.030 / 0.193 | 16.176 / 17.028 |
| Idle proportional memory, KiB | 4748 / 4846 | 212004.5 / 213165 |
| Sum of resident memory, KiB | 10326 / 10408 | 244476 / 245648 |
| Idle CPU, percent of one core | below resolution | 1.982 / 2.972 |

<a id="published-pbraincode-under-host-load"></a>

## Published Tasto under host load

The installed Linux executable from `3399fda` also shipped in `4a7beff`.
Its SHA-256 matched the benchmark input,
`3aa334b8d03988002cc52c74295ca074c3e9e13ef39477785d3bb7d5b3805708`.
The first attempt on December 11 stopped when the T1 command palette
missed the deadline. Repeat the full schedule with the prepared directory
from above and keep the [complete log](pbraincode-terminal-loaded.jsonl).

```sh
bin/bench-terminal --interactive --resources --runs 30 --keep-failures "$bench"
```

The one-minute load averaged 54.52 at the start and 47.13 at the end,
with 30 logical CPUs available. This was incidental host contention.
The test still used empty projects, two warmups and alternating order.
The five-second deadline for command search stayed in place.
The final line maps each array of successful samples to trial numbers.
Failures, including warmups, have individual records and the runner
exits with status 1 if any trial fails.

pBrainCode completed all 30 measured searches. Its median was 36.03 ms,
p95 220.42 ms and population standard deviation 75.51 ms. T1 Code 0.0.24
missed both warmups and 14 measured searches. Seven missed the branch
marker and seven missed the palette. Comparing only the remaining 16
searches would exclude all those misses. This run has no winner.

## Four desktop history reads

Run `cargo run --locked --release --example bench-history` on strixy.
The [fixture](../examples/bench-history.rs) makes four conversations of
4,096 replies each with 1 KiB of text per reply. It checks that the initial
128 visible messages in each pane are identical through both paths. Each
sample times four sequential SQLite reads on the same warm store, keeping
all four results alive. Two warmups precede 30 trials in alternating order.
[Raw times](history-reads.json) are in microseconds.

| Read path | Median, ms | Nearest-rank p95, ms | Population SD, ms |
| --- | ---: | ---: | ---: |
| Previous desktop call, 4,096 per pane | 17.940 | 21.629 | 1.593 |
| Current desktop call, 128 per pane | 1.710 | 2.281 | 0.290 |

This isolates database and allocation costs inside the same release. It
excludes the project index, rendering, scrolling, network and provider work.

### Repeat with filtered history cursors

After `3875aeb`, the same command and hardware produced [30 more paired
samples](history-search-reads.json). The paged path now checks for another
row in the query that reads each batch. The benchmark checks unfiltered
desktop reads. It does not time text searches in the terminal.

| Read path | Median, ms | Nearest-rank p95, ms | Population SD, ms |
| --- | ---: | ---: | ---: |
| 4,096 per pane | 17.877 | 28.477 | 2.884 |
| 128 per pane | 1.430 | 2.294 | 0.318 |
