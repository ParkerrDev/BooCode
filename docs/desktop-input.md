# Desktop input on Omarchy

## Decision rule

Use the same empty project, desktop size and text for both programs.
Time a warm launch through the first verified prompt, then append a single
letter. Run two groups of 20 pairs. Alternate the first app within a group
and reverse the starting order for the second group. Require a lower
median and nearest-rank p95 for launch through typing, and a lower p95
for each typing interaction, in both groups. A missed input or missing
run prevents a win. Record incomplete attempts. Report memory separately.

## Workload

The [runner](../bin/bench-desktop) uses a private Hyprland desk with a
1600 by 1000 output at 30 Hz. Each desktop window occupies 1580 by 980
pixels. Bubblewrap gives each process a private network and a fresh copy
of its prepared home and empty Git project on master. It exposes the
desk's Wayland socket and graphics devices. Neither app gets an account,
an installed provider session or a live inference task.

Prepare both profiles with their normal setup controls. Choose Continue
locally in P3 Code. In T3 Code, skip sign-in, start without an agent and
open the same folder. Close the apps and warm up their saved profiles.
Calibration captures the empty composer, the phrase `Measure this input`
and the same phrase with `w` appended. Compare fixed grayscale regions
that cover the text and avoid the blinking caret. Reject calibration if
the inputs fail to change the pixels. Check the reference screenshots
visually when changing versions, fonts, scale or theme.

Start the clock immediately before launching Bubblewrap. Poll screenshots
until the empty composer matches. Type the phrase once. Stop the launch
clock at the first screenshot showing the phrase. After 250 ms press
`w` and require both the prefix and the new glyph. Never press Enter
in the composer. All timings include the desk driver and screenshot
cost. Report capture time alongside them. A matching image puts an
upper bound on when text became visible. It cannot resolve individual
frame times or measure physical keyboard or display latency.

Wait two seconds. Read user and system ticks across the Bubblewrap
process tree twice, one second apart. Report CPU as a percentage of
one core. A zero sample means no ticks observed. Omit CPU when process
membership changes and report how many samples remain. Sum proportional
and resident memory from the final Linux `smaps_rollup` readings.
Resident totals can count shared pages more than once.

This workload excludes setup, extraction, provider startup on send,
inference, cold disk, long history, streaming, multiple panes and GPU
measurements. Keep the old nightly heading result separate.

## Reproduce on strixy

Use Python 3.11 or newer with Pillow, Git, Bubblewrap, Hyprland and
`agent-ws` with the 1600 by 1000 agent desk configuration. Use a
directory with room to extract the AppImage and copy temporary profiles.
The app, launcher, node runtime and support files come from the
[T3 Code 0.1.16 Linux release](https://github.com/pingdotgg/t3code/releases/tag/v0.1.16).
The test pins the release asset by SHA-256 and checks it before extraction.
The installed T3 profile remains outside the sandbox.

```sh
cargo build --release --locked -p omarchycode-desktop
work=$(mktemp -d)
curl -fL https://github.com/pingdotgg/t3code/releases/download/v0.1.16/T3-Code-x86_64.AppImage -o "$work/t3.AppImage"
chmod 700 "$work/t3.AppImage"
bin/bench-desktop target/release/omarchycode-desktop "$work/t3.AppImage" "$work/group1" --group 1
bin/bench-desktop target/release/omarchycode-desktop "$work/t3.AppImage" "$work/group2" --group 2
head -1 "$work/group1/trials.jsonl" > "$work/build1"
head -1 "$work/group2/trials.jsonl" > "$work/build2"
cmp "$work/build1" "$work/build2" || exit 1
cat "$work/group1/trials.jsonl" > "$work/trials.jsonl"
tail -n +2 "$work/group2/trials.jsonl" >> "$work/trials.jsonl"
bin/input-results "$work/trials.jsonl"
python3 tests/desktop_results.py
```

Each new run needs a fresh output path. Keep the output if a check
fails. The runner stops at the first missing input or failed trial.
Inspect the eight setup and calibration images per group alongside the raw
observations. Confirm that each app opens the same project and that
the composer changes from empty to the exact phrase to the phrase
followed by one lowercase w. The runner closes its private desk.

To verify the published figures, run `bin/input-results
website/desktop-input.jsonl --verify` and `bin/check-website`. The
[build manifest](desktop-input-build.json) identifies the local binary.
The checker requires a complete group of pairs in the recorded order.
The [regressions](../tests/desktop_results.py) include a slower p95
hidden by the pooled observations and a tied p95.

## Interrupted attempt

The first controller exited with status 143 after recording the T3
observation in group two, pair 15. The cause is unknown. The checker
rejects these [69 observations](desktop-input-interrupted.jsonl) as
incomplete. They contribute nothing to the charts. The runner gained a
group option so each half can finish in its own process with a fresh
desk and calibration. We restarted from the first pair.

## December 12 results

P3 Code met all four timing criteria in both groups.
All [40 pairs](../website/desktop-input.jsonl) completed on the same Intel
Core i9-14900HX with Linux 7.3.6-17-omarchy. Each group includes
20 launches of each app. Each cell gives the median, nearest-rank p95
and population standard deviation in that order.

| Measurement | First P3 | First T3 | Second P3 | Second T3 |
| --- | ---: | ---: | ---: | ---: |
| Empty composer, ms | 123.83 / 155.24 / 13.53 | 1,894.54 / 1,986.77 / 50.25 | 124.08 / 153.38 / 16.07 | 1,913.84 / 2,071.15 / 73.29 |
| Launch to prompt, ms | 287.68 / 382.83 / 42.12 | 2,259.98 / 2,345.65 / 76.44 | 289.44 / 379.93 / 36.34 | 2,272.17 / 2,418.42 / 80.44 |
| Type phrase, ms | 156.69 / 222.85 / 30.79 | 352.80 / 401.13 / 54.42 | 157.10 / 219.48 / 24.05 | 354.17 / 377.96 / 26.84 |
| Append w, ms | 79.66 / 84.19 / 2.47 | 157.11 / 166.95 / 27.34 | 82.10 / 87.75 / 5.50 | 158.71 / 271.16 / 44.33 |
| Capture, ms | 55.28 / 59.69 / 2.12 | 118.18 / 127.64 / 13.98 | 57.35 / 63.59 / 3.08 | 115.28 / 122.49 / 8.49 |
| Idle CPU, % of one core | 0.00 / 1.00 / 0.36 | 0.97 / 2.90 / 0.77 | 0.00 / 1.00 / 0.40 | 0.97 / 2.90 / 0.94 |
| Idle PSS, MiB | 73.44 / 74.04 / 0.45 | 918.52 / 919.85 / 1.66 | 73.30 / 74.23 / 0.56 | 918.10 / 937.01 / 7.58 |
| Idle RSS, MiB | 102.42 / 103.15 / 0.48 | 1,638.91 / 1,641.79 / 2.49 | 102.31 / 103.35 / 0.57 | 1,637.50 / 1,642.64 / 2.22 |
| One minute host load | 1.98 / 2.97 / 0.51 | 1.98 / 2.94 / 0.53 | 2.41 / 2.95 / 0.49 | 2.49 / 2.98 / 0.43 |

CPU samples covered 40 of 40 P3 launches and 40 of 40 T3 launches.
The host recorded 100 clock ticks per second.
Every P3 trial had five processes and every T3 trial had 17.

Across all pairs the median launch through typing took 288.3 ms for P3 and
2,262.7 ms for T3. Capturing the screen alone took 55.7 ms for P3 and
116.4 ms for T3 at the median. That difference accounts for part of the
gap, especially when appending one letter. We did not subtract it.
These observations do not establish which app paints an individual
keystroke faster.
