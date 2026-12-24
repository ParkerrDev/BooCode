# Terminal launch and first edit

On strixy the four-pane editor showed the first saved keystroke in
33.15 ms at the median, down from 38.52 ms. A first edit without an
existing workspace identity took 42.84 ms, down from 46.05 ms. Startup
improved on this local fixture. The single-pane keystroke itself took
longer in the first run. Median pane switching and editor reloads
regressed in both runs.

The earlier private revision is `5f8f538ea3f1bd9d4fc1dcc5e993abc7cf77b300`.
The new revision is `72a61ab4b989b7e497d59b096240a49094abdfa1`. Both used published
Slop `e99bd8376cc9e5879d875d93d564e635e64103da`. The renderer now
checks the workspace, obtains the identity and loads the opening
snapshot in one process. The adapter delays loading its temporary
file helper until it saves an attachment. The separate store and
preflight processes are gone from ordinary launches.

## Launch through a saved edit

[Raw pseudoterminal results](terminal-startup-pty.kn) include executable hashes,
architecture, kernel and Python version. A fresh Python process enters
a 132 by 38 pseudoterminal on each run. The adapter and its two native
children run at low priority. Each trial uses a new local copy of the
same [87-table fixture](../kern/store/reference/store). The first case
opens thread 2 with no lock, identity or private draft directory.
The second prepares private drafts in threads 2 through 5 and restores
all four panes with the last pane active.

The timer starts just before launching the adapter. After seeing the
first frame's quit hint and checking that local echo is off, the
driver types λ and waits for the edited text and caret. It switches
to the first pane in the second case, checks for its focused caret,
quits, checks terminal restoration and verifies the exact private
drafts on disk. These times include the Python interpreter and private
autosave. They end at terminal output. They exclude emulator painting,
display refresh and login. The filesystem cache was left warm.

Each row uses 32 pairs after four warm-up pairs, alternating build
order. The 31st smallest observation gives p95. MAD is median absolute
deviation from that build's median. All values are milliseconds.

| Workload | Earlier median | New median | Earlier p95 | New p95 | Earlier MAD | New MAD |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| One pane, opening | 42.8101 | 36.6668 | 56.3504 | 51.2259 | 7.4263 | 7.798 |
| One pane, first key | 2.1627 | 2.3567 | 16.8712 | 19.8208 | 0.4013 | 0.4943 |
| One pane, launch through edit | 46.0489 | 42.839 | 58.4889 | 56.4195 | 8.0961 | 9.0136 |
| Four panes, opening | 35.7554 | 30.2742 | 36.559 | 30.8283 | 0.6024 | 0.4068 |
| Four panes, first key | 2.9622 | 2.7941 | 3.9261 | 3.9206 | 0.4541 | 0.3779 |
| Four panes, launch through edit | 38.5177 | 33.1466 | 40.0287 | 34.1598 | 1.07 | 0.525 |
| Four panes, pane switch | 0.2684 | 0.3569 | 0.6712 | 0.5984 | 0.1275 | 0.1324 |

The single-pane launch times varied substantially. Its median gain was
smaller than the variation around either median. The four-pane first
edit improved more consistently. The slower single-pane keystroke and
mixed pane-switch results merit another run with filesystem contention
measured. The tests cannot isolate individual causes for these changes.

| Resource | Earlier median | New median | Earlier p95 | New p95 |
| --- | ---: | ---: | ---: | ---: |
| One pane, CPU, ms | 33.2005 | 28.6675 | 44.951 | 38.391 |
| One pane, RSS, KiB | 17588.0 | 16088.0 | 17688.0 | 16096.0 |
| One pane, PSS, KiB | 9652.5 | 8976.0 | 9672.0 | 8997.0 |
| Four panes, CPU, ms | 40.461 | 34.2085 | 43.228 | 36.593 |
| Four panes, RSS, KiB | 17616.0 | 16114.0 | 17688.0 | 16120.0 |
| Four panes, PSS, KiB | 9701.0 | 9015.5 | 9717.0 | 9032.0 |

CPU time covers the adapter and its reaped children from process startup
through shutdown. The driver sampled the three live processes after the
edit and any pane switch. RSS counts shared pages in each process. PSS
divides shared pages across the processes using them. In the first three
measured pairs per workload, no process accrued a full CPU tick over
its one-second idle interval. Sub-tick CPU use remains unknown.

## Inside the adapter

[Frame results](terminal-startup-frames.kn) use a separate 120 by 22
replay. [The driver](../kern/terminal/measure_opening.py) starts the
timer at the Python launch call, after module import, and stops when
the frame arrives through the pipe. A second timer covers Ctrl+R in
that session. All frame bytes matched. The driver alternates the same
number of pairs on a reused workspace. Values are milliseconds.

| Operation | Earlier median | New median | Earlier p95 | New p95 |
| --- | ---: | ---: | ---: | ---: |
| Viewer first frame | 1.8175 | 1.3322 | 2.051 | 1.5012 |
| Viewer reload | 0.7933 | 0.8111 | 0.8633 | 0.9128 |
| Editor first frame | 2.8271 | 1.9216 | 3.1852 | 2.2775 |
| Editor reload | 0.7854 | 0.8093 | 0.9262 | 0.9421 |

The terminal executable grew by 6,216 bytes. Reload still checks every
known header under lock, including tables that a particular frame does
not display. A cache keyed by file size and modification time would miss
a same-size replacement with its timestamp restored.

## Repeat on the same machine

The [second PTY run](terminal-startup-repeat.kn) and [second frame
run](terminal-startup-frames-repeat.kn) repeated the same schedule
with the same binary hashes. Time through the first saved edit improved
at the median and p95 in both workloads again. The one-pane key time
and viewer reload changed direction between runs. The four-pane key
time had a lower p95 but a higher median on repeat. Comparing only the
first frame would hide the pane-switch and reload costs.

| Workload, ms | Earlier median | New median | Earlier p95 | New p95 | Earlier MAD | New MAD |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| One pane, opening | 38.722 | 33.178 | 42.5588 | 37.9681 | 1.9635 | 2.3652 |
| One pane, first key | 1.7432 | 1.7253 | 2.5953 | 2.3635 | 0.2398 | 0.151 |
| One pane, launch through edit | 40.3769 | 34.7656 | 44.1025 | 39.8328 | 1.9994 | 2.9128 |
| Four panes, opening | 34.9013 | 29.7833 | 39.0573 | 33.4129 | 0.4505 | 0.785 |
| Four panes, first key | 2.2612 | 2.3663 | 3.3612 | 3.2287 | 0.4253 | 0.2287 |
| Four panes, launch through edit | 37.0916 | 32.2902 | 40.766 | 35.4518 | 1.1848 | 0.6206 |
| Four panes, pane switch | 0.2507 | 0.261 | 0.4411 | 0.5093 | 0.0878 | 0.0974 |

| Operation, ms | Earlier median | New median | Earlier p95 | New p95 |
| --- | ---: | ---: | ---: | ---: |
| Viewer first frame | 1.9279 | 1.3101 | 2.0963 | 1.4959 |
| Viewer reload | 0.8022 | 0.7886 | 0.879 | 0.861 |
| Editor first frame | 3.0027 | 2.0591 | 3.3209 | 2.1856 |
| Editor reload | 0.8237 | 0.8368 | 0.8919 | 0.9162 |

| Resource | Earlier median | New median | Earlier p95 | New p95 |
| --- | ---: | ---: | ---: | ---: |
| One pane, CPU, ms | 40.1135 | 34.287 | 46.508 | 39.914 |
| One pane, RSS, KiB | 17584.0 | 16088.0 | 17668.0 | 16100.0 |
| One pane, PSS, KiB | 9650.5 | 8976.0 | 9659.0 | 8986.0 |
| Four panes, CPU, ms | 39.6385 | 34.0665 | 43.901 | 37.579 |
| Four panes, RSS, KiB | 17616.0 | 16116.0 | 17700.0 | 16124.0 |
| Four panes, PSS, KiB | 9679.0 | 8999.0 | 9689.0 | 9006.0 |

## Reproduce

On Linux, use the same built Slop checkout for both revisions. From
the root of the private application, set `SLOP_TREE` to its absolute
path. Keep the application and generated fixtures private.

```sh
set -euo pipefail
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export SLOP="$SLOP_TREE/slop"
source kern/env.sh
work=$(mktemp -d "$TMPDIR/p3-launch.XXXXXXXX")
trap 'rm -r "$work"' EXIT
before=5f8f538ea3f1bd9d4fc1dcc5e993abc7cf77b300
after=72a61ab4b989b7e497d59b096240a49094abdfa1
for rev in "$before" "$after"; do
  mkdir "$work/$rev"
  bin/guard git archive "$rev" | tar -xf - -C "$work/$rev"
  bin/guard python3 -B "$work/$rev/kern/terminal/build.py"
done
old="$work/$before/kern/terminal"
new="$work/$after/kern/terminal"
bin/guard python3 -B "$new/measure_startup.py" "$old" "$new"
bin/guard python3 -B "$new/measure_opening.py" "$old" "$new"
bin/guard python3 -B "$new/measure_startup.py" --read docs/terminal-startup-pty.kn
```

The [pseudoterminal driver](../kern/terminal/measure_startup.py) records the
earlier build as candidate 0 and the new build as 1. The summary prints
median, p95 and MAD in the units named by each column. Idle lines give
the sample and CPU percentage. These measurements compare two private
Linux builds. Competitors, macOS, GPU use, cold filesystem caches and
live provider traffic have no measurements in this run.
