# Rewind in the terminal

Run `bin/bench-rewind ~/.local/bin/p3code` on each machine with the
installed release. Use two groups of 20 measured pairs with a warmup
pair per group. Alternate the order and reverse it in the second group.
Each run opens a fresh workspace and a 132 by 40 terminal. Seed two or
1,000 messages of 256 bytes each. Complete one additional local turn.
Open Commands, type `rewind`, then press Enter.

Measure from writing Enter to receiving the final success notice on
the PTY. Report the median and nearest-rank p95 per group and size.
Use 100 ms at p95 as a local responsiveness target in both groups.
Keep each machine separate. Require an exact match of every message,
role and order in both conversations and no additional provider call.
Preserve all samples including warmups. Exclude fixture creation, typing,
provider execution and physical display latency. Filesystem caches are
warm. This is a local regression test. It cannot establish a lead
over another program.

## December 13, release title update

The [installed builds](installed-checks.json) passed [160 timed branches
and eight warmups](title-rewind.json). Each rewind kept both transcripts
intact and made no additional provider request. Run `bin/check-website`
to verify the samples and the executable hashes.

| Host | Prior messages | Group 1 median | Group 1 p95 | Group 2 median | Group 2 p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Omarchy | 2 | 3.37 ms | 4.80 ms | 3.46 ms | 4.73 ms |
| Omarchy | 1,000 | 7.51 ms | 9.19 ms | 6.13 ms | 8.77 ms |
| macOS | 2 | 4.41 ms | 4.95 ms | 4.13 ms | 4.53 ms |
| macOS | 1,000 | 8.01 ms | 8.53 ms | 7.83 ms | 7.98 ms |

## December 13, project skill update

The [tested builds](phone-agent-release/installed-checks.json) passed [160 timed branches
and eight warmups](skill-output-rewind.json). The test checked both
transcripts after each branch. Only the initial request reached the
fixture provider. No group reached the 100 ms p95 limit.

| Host | Group | Two messages, median / p95 ms | 1,000 messages, median / p95 ms |
| --- | ---: | ---: | ---: |
| Omarchy | 1 | 2.926 / 4.267 | 4.910 / 5.700 |
| Omarchy | 2 | 2.638 / 3.718 | 4.591 / 7.132 |
| Mac | 1 | 4.459 / 4.932 | 7.816 / 8.347 |
| Mac | 2 | 4.263 / 4.641 | 7.685 / 8.492 |

## December 13, installed release under load

The [browser release](browser-release-checks.json) and the queue editor
build account for [800 timed branches and 40 warmups](rewind-load.json).
The longest p95 in this run was **10.779 ms**. The queue editor build that
missed the target earlier also met it this time. The old miss remains in
the table below. These checks do not identify its cause.

Each row covers two groups of 20 timed pairs. The two values in each
cell are the first and second group, in milliseconds. The terminal always
used the same local echo provider. The competing requests ran independently.

| Condition | 2 earlier messages, p95 | 1,000 earlier messages, median | 1,000 earlier messages, p95 |
| --- | ---: | ---: | ---: |
| Installed Omarchy, no added load | 4.167 / 4.024 | 6.222 / 5.661 | 9.079 / 8.142 |
| Installed Mac, no added load | 4.431 / 4.470 | 7.827 / 7.408 | 8.162 / 7.849 |
| Omarchy, local model | 4.642 / 5.100 | 8.197 / 8.015 | 9.023 / 10.116 |
| Omarchy, simulator at pairing | 3.755 / 3.535 | 4.542 / 4.622 | 6.855 / 6.929 |
| Queue editor, both running, first run | 4.658 / 4.853 | 7.746 / 7.893 | 8.093 / 8.825 |
| Installed Omarchy, both running, first run | 4.652 / 4.829 | 8.079 / 8.002 | 8.819 / 8.322 |
| Installed Omarchy, both running, second run | 4.484 / 4.772 | 7.999 / 8.220 | 8.543 / 9.210 |
| Queue editor, both running, second run | 4.833 / 5.303 | 8.089 / 7.990 | 9.681 / 8.700 |
| Installed Omarchy, model and phone scenario, completed turn | 5.161 / 5.502 | 8.541 / 8.377 | 10.779 / 9.498 |
| Installed Omarchy, model and phone scenario, live turn | 4.971 / 4.660 | 8.335 / 8.052 | 9.429 / 9.078 |

The two builds split the four long-history comparisons evenly by p95.
The differences are too small to establish a consistent lead. The
simulator ran on the Omarchy host. The Mac ran the terminal test alone.

### Reproduce the workload

1. Run `bin/bench-rewind ~/.local/bin/p3code` on each computer. Save the
   output separately. The [installed client hashes](installed-checks.json)
   identify both binaries.
2. On Omarchy, use a local OpenAI-compatible server on port 8082 with
   `qwen4-35b-a3b-geode-q4i`. Run
   `python3 -B tests/rewind_load.py model.json --model` before starting the
   simulator. Use a new output path for each run.
3. Start the iOS 27.2 simulator on this machine with `simbox-iphone` if it
   is off. Launch `simbox native launch iphone18max dev.parkerr.OmarchyCode.Rune`.
   Leave it on the pairing screen. Run
   `python3 -B tests/rewind_load.py simulator.json --simulator`.
4. Use both flags for four runs. Use `--cli PATH` with the Linux binary
   from [the queue editor release](queue-edit-checks.json) for runs one and
   four. Use the current installed binary for runs two and three.
5. Start `bin/check-phone --rewind-only` at the pairing screen with the
   debug CLI and gateway built. Repeat the installed terminal test with
   both flags during the completed and live turn scenarios. Stop the
   simulator with `simbox native stop iphone18max` if you started it.

The [load generator](../tests/rewind_load.py) runs a warmup request before
timing. Later requests must overlap at least 95% of the batch. Coverage
measures elapsed time with an inference request outstanding. It does
not measure GPU utilization. The final two batches overlap simulator
activity. They do not time the phone itself. Run `bin/goal --benchmarks`
to check the recorded workloads, hashes, group order and statistics.

## December 12, 2026

Both installed releases met the target. Each row has 20 timed runs.
All 160 measured branches and eight warmups preserved the exact
prefix and original conversation. The local provider received one
request per fixture and none during Rewind.

| Machine | Group | Earlier messages | Median ms | p95 ms | Max ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Omarchy x86_64 | 1 | 2 | 2.896 | 3.504 | 3.614 |
| Omarchy x86_64 | 1 | 1,000 | 4.387 | 5.036 | 5.161 |
| Omarchy x86_64 | 2 | 2 | 2.429 | 3.423 | 3.471 |
| Omarchy x86_64 | 2 | 1,000 | 4.450 | 5.746 | 6.163 |
| macOS arm64 | 1 | 2 | 4.149 | 4.673 | 4.678 |
| macOS arm64 | 1 | 1,000 | 7.540 | 7.963 | 8.275 |
| macOS arm64 | 2 | 2 | 4.004 | 4.554 | 4.663 |
| macOS arm64 | 2 | 1,000 | 7.436 | 8.134 | 8.215 |

Run `bin/goal --benchmarks` to recompute the summaries from the
[raw samples](../website/rewind.json) and check the elapsed times,
trial order and [build identities](rewind-checks.json).
The [runner](../bin/bench-rewind) times the completed turn case.
Cancellation and recovery on real provider accounts remain separate checks.

## December 13, 2026

The [queue editor release](queue-edit-checks.json) uses the same
fixture and 100 ms p95 target. Each installation kept the exact two
transcripts and received no additional provider call during Rewind.

On Omarchy we ran it once during local model inference and an iPhone
simulator session. Both groups missed the target at 1,000 messages.
We retained the [concurrent run](queue-rewind-busy.json), stopped those
workloads and ran the same installed binary again. The [second run and
the Mac run](queue-rewind.json) include all warmups. The concurrent
workloads were independent checks with varying resource use. These
measurements cannot isolate the cost of either workload.

| System | Group | Messages | Median ms | p95 ms | Maximum ms | Target |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Omarchy under load | 1 | 2 | 22.190 | 97.222 | 207.288 | Met |
| Omarchy under load | 1 | 1,000 | 46.283 | 163.292 | 211.427 | Missed |
| Omarchy under load | 2 | 2 | 17.314 | 91.378 | 92.123 | Met |
| Omarchy under load | 2 | 1,000 | 49.732 | 164.083 | 168.399 | Missed |
| Omarchy after checks | 1 | 2 | 6.417 | 7.608 | 7.971 | Met |
| Omarchy after checks | 1 | 1,000 | 11.901 | 13.443 | 13.987 | Met |
| Omarchy after checks | 2 | 2 | 6.657 | 7.797 | 7.962 | Met |
| Omarchy after checks | 2 | 1,000 | 11.720 | 14.265 | 15.599 | Met |
| macOS arm64 | 1 | 2 | 4.073 | 4.645 | 4.669 | Met |
| macOS arm64 | 1 | 1,000 | 7.635 | 7.740 | 7.797 | Met |
| macOS arm64 | 2 | 2 | 4.020 | 4.382 | 4.445 | Met |
| macOS arm64 | 2 | 1,000 | 7.695 | 7.891 | 8.134 | Met |

### Same-session comparison

The December 12 numbers came from a different session. To check for
a regression, we ran the previous Action history build and the queue
editor build on the same Omarchy machine. Both used 1,000 earlier
messages. The simulator and local inference were off. Other regression
checks were still running. Each group started with a warmup pair and
kept 20 timed pairs. The first build alternated on each pair. Group two
started in the opposite order.

| Group | Prior p95 ms | Current p95 ms | Pairs faster on current |
| --- | ---: | ---: | ---: |
| 1 | 14.361 | 13.881 | 14 of 20 |
| 2 | 14.592 | 14.583 | 12 of 20 |

The results offer little evidence of a speed change. The second p95
difference was under 0.01 ms. The earlier misses under load still need
attention. No comparison here includes a competing app.

Run `bin/paired-rewind --measure PREVIOUS CURRENT` with the two Linux
executables recorded in [the earlier release](choice-checks.json) and
[the current release](queue-edit-checks.json). Run `bin/paired-rewind`
to check the [recorded samples](paired-rewind.json). The verifier checks
builds, order, warmups, sample counts and hashes before computing times.
