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
