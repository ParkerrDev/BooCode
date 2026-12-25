# E3 Code command search on Omarchy

## Decision rule

Compare the installed P3 release CLI against the Rust
[E3 Code terminal client](https://github.com/ESHAYAT102/e3code/tree/b572d1ce3ca15e7968d91bf19089766fc07dc7d4).
This is the T3 client we identified from the requested name.
Include the T3 Code 0.1.16 server it launches locally. Neither program
starts with a background process. Measure a fresh home with warm filesystem
caches. These results do not apply to reconnecting to an existing server.

Run one warmup pair then 20 measured pairs per group. Run two groups,
alternating the launch order for each pair and reversing it between
groups. Require a lower median and nearest-rank p95 for launch to a
visible query, plus lower p95 for opening the palette, entering the
query and appending a character. Require all criteria in both groups.
Report ties, losses, errors and missing trials. Keep memory and CPU
separate from the timing decision.

## Measurement

The [runner](../bin/bench-e3) gives both programs a 132 by 38 PTY with
a fresh home, an empty working directory and private network and process
namespaces. E3 uses a disposable T3 server inside the same sandbox.
No provider account is present. Neither program sends a message.

Start the clock before Bubblewrap launches. Wait for the first empty
pane in P3 or the empty project list in E3. Verify terminal echo is off.
Press Ctrl+K once and check the Commands heading. Type `ocprobe` and wait
for the complete query. Append λ and verify the longer string. Use the
same terminal emulator for both programs, including incremental screen
updates. Timings include the emulator's work and the controller's
checks. They exclude a physical display and provider execution. The
older T1 run used byte markers, so its times are separate.

Wait 250 ms and measure the whole process tree over the next second.
Report CPU as a percentage of one core when the process list stays
stable. End each trial by shutting down the sandbox including its server.

## Reproduce

Use Linux x86-64 with Rust, Python 3.11 or later, uv, Bubblewrap, curl
and the T3 AppImage from the [desktop test](desktop-input.md). The
[preparation script](../bin/prepare-e3) checks both downloaded hashes
and builds E3 from the pinned lockfile offline in Bubblewrap. It uses
the T3 server entry point included in the archive. Do not run a separate
server on the host. Give the script a new directory name.

```sh
cargo build --release --locked -p omarchycode -p omarchycode-terminal
work=$(mktemp -d)/e3
bin/prepare-e3 "$work" /path/to/t3.AppImage
"$work/env/bin/python" bin/bench-e3 "$work" target/release/omarchycode "$work/trials.jsonl"
bin/input-results "$work/trials.jsonl" --terminal
```

The runner follows the terminal of December 24 now, which is the program
`omarchycode-terminal`. The runs below are from the one before it, so
`--verify` reports a different runner until they are measured again.

Use `bin/input-results website/e3-original.jsonl --terminal --verify` to
check the [recorded runs](../website/e3-original.jsonl) against the [tested
binaries](desktop-input-build.json). A new build with a different
compiler can have a different digest. The [tests](../tests/desktop_results.py)
cover warmup exclusion, missing pairs, inconsistent measurements and a
slower 95th percentile hidden in the aggregate.

## Measurements on December 12

Each cell gives the median, nearest-rank p95 and population standard
deviation in that order. Each column represents 20 launches. We kept
the same Intel Core i9-14900HX, Linux 7.3.6, Rust 1.99.0, T3 server
and E3 binary. The preparation script rebuilt the E3 executable with
the same SHA-256 before the second experiment. The two tests took
place at different times. Compare P3 and E3 within a group.

### Before the change

E3 had a lower 95th percentile when appending λ in group one. P3 therefore missed the timing target.
CPU samples covered 40 P3 and 40 E3 launches.

| Measurement | P3 first | E3 first | P3 second | E3 second |
| --- | ---: | ---: | ---: | ---: |
| Launch to query, ms | 15.625 / 18.961 / 1.615 | 1,729.680 / 1,755.366 / 78.525 | 15.600 / 18.038 / 1.079 | 1,586.738 / 1,743.393 / 75.477 |
| Open palette, ms | 1.385 / 1.682 / 0.151 | 2.149 / 2.788 / 0.545 | 1.389 / 1.824 / 0.211 | 1.757 / 2.971 / 1.148 |
| Type query, ms | 1.326 / 1.465 / 0.143 | 4.197 / 5.917 / 1.294 | 1.172 / 1.333 / 0.157 | 4.014 / 5.699 / 1.402 |
| Append λ, ms | 1.290 / 1.573 / 0.216 | 1.187 / 1.511 / 0.368 | 1.102 / 1.337 / 0.182 | 1.094 / 1.340 / 0.149 |
| Idle PSS, MiB | 7.268 / 7.520 / 0.133 | 495.393 / 496.910 / 1.229 | 7.232 / 7.391 / 0.092 | 495.163 / 498.899 / 1.885 |
| Idle RSS, MiB | 12.773 / 13.020 / 0.140 | 668.746 / 670.023 / 2.271 | 12.729 / 12.914 / 0.107 | 669.080 / 671.121 / 2.794 |
| CPU, % of one core | 0.000 / 0.000 / 0.000 | 0.000 / 0.988 / 0.452 | 0.000 / 0.000 / 0.000 | 0.000 / 1.975 / 0.662 |
| One minute host load | 4.109 / 5.170 / 0.534 | 4.308 / 5.170 / 0.475 | 3.144 / 4.236 / 0.493 | 3.144 / 4.298 / 0.509 |

### After the change

P3 met the timing criteria in both groups.
CPU samples covered 40 P3 and 40 E3 launches.

| Measurement | P3 first | E3 first | P3 second | E3 second |
| --- | ---: | ---: | ---: | ---: |
| Launch to query, ms | 15.443 / 16.475 / 1.599 | 1,590.116 / 1,741.079 / 66.571 | 15.385 / 17.871 / 1.077 | 1,579.847 / 1,728.779 / 64.247 |
| Open palette, ms | 1.257 / 1.521 / 0.152 | 2.531 / 3.706 / 2.127 | 1.285 / 1.611 / 0.233 | 2.249 / 4.454 / 1.735 |
| Type query, ms | 1.050 / 1.437 / 0.172 | 3.963 / 6.123 / 1.608 | 1.056 / 1.517 / 0.207 | 4.073 / 7.703 / 1.928 |
| Append λ, ms | 0.933 / 1.130 / 0.106 | 1.137 / 1.911 / 0.400 | 0.965 / 1.279 / 0.202 | 1.175 / 1.426 / 0.326 |
| Idle PSS, MiB | 7.783 / 7.864 / 0.075 | 496.450 / 497.950 / 1.980 | 7.737 / 7.832 / 0.057 | 495.644 / 497.845 / 1.627 |
| Idle RSS, MiB | 13.270 / 13.395 / 0.097 | 669.115 / 671.297 / 1.258 | 13.229 / 13.336 / 0.075 | 669.141 / 671.559 / 2.270 |
| CPU, % of one core | 0.000 / 0.000 / 0.000 | 0.000 / 0.988 / 0.453 | 0.000 / 0.000 / 0.000 | 0.000 / 0.988 / 0.530 |
| One minute host load | 3.701 / 4.704 / 0.689 | 3.786 / 5.010 / 0.686 | 2.262 / 2.667 / 0.338 | 2.347 / 2.812 / 0.345 |

The [updated run](../website/e3-terminal.jsonl) used incremental screen
updates for command and search lists. A PTY test detected two full
clears for one typed character in the original build. The updated client
keeps unchanged rows, clears removed results and redraws after resize.
The fresh T3 server explains some of the launch gap. Millisecond
differences in the emulator do not establish physical display latency.
Check the second file with `bin/input-results website/e3-terminal.jsonl --terminal --updated --verify`.
