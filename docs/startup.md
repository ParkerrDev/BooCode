# Measurements on strixy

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

These markers represent different UI states. This measures time to those
markers only. It establishes no ranking for input readiness, provider
latency, rendering, real projects or any other fork.

## Reproduce on Linux x86-64

From the repository root, with Rust, Python 3, npm and Bubblewrap installed,
run the following in a shell.

```sh
cargo build --locked --release -p omarchycode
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

The Linux release build displayed the [four-pane fixture](../desktop/system.png)
in an isolated 1580 by 980 Wayland window. With the window idle, the process
used two CPU ticks over ten seconds at 100 ticks per second, about 0.2% of
one core. Linux reported 75,124 KiB RSS, 63,696 KiB PSS and 19,636 KiB of
private dirty memory via smaps_rollup. This single sample excludes agents
and the compositor. No competing desktop was measured.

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
