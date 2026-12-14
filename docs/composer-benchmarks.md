# Repeated desktop editing

## Protocol, December 12

Use the [existing launch and input criteria](desktop-input.md) for the
currently installed P3 Code desktop. Require 20 pairs in each of two
groups. Alternate the first app and reverse the starting order for the
second group. No pooling to erase a group loss. In both groups require
a lower median and p95 from launch through the prompt, and a lower p95
for typing the phrase and for the first added letter. Then require a
lower p95 for repeated edits in both groups. For that last comparison
use every key in a group, with a single nearest-rank p95 over 160 keys
per application. If a key is missed or a run ends early, the attempt
cannot qualify. Report CPU, graphics and memory separately.

## What each timed launch does

[Run the benchmark](../bin/bench-composer) on an isolated agent desk
using an installed release binary and a pinned Linux desktop AppImage.
Each app starts with a disposable copy of its prepared profile and the
same empty Git project on master. No provider or account is configured.
Neither app sends a message. Each setup uses the normal controls. Look
at the captured images from the pilot to check the project, text and
focus before measuring. The two apps have different composer coordinates.
Use fixed regions per build. Keep the calibration images, error reports
and any partial data from interruptions.

1. Reuse the original [desktop runner](../bin/bench-desktop) to launch
   the app, detect the empty composer and type `Measure this input`.
   Wait until the text appears, then add `w` and check the prefix too.
2. Wait two seconds and take one second of idle process measurements.
3. Delete the last letter and put it back, four times. Each key has to
   change the expected pixels while preserving the initial phrase.
   Capture ends at the first matching screenshot. A key never triggers
   another input until the change is visible.
4. Record the [process measurements](../bin/desktop_cost.py) bracketing
   all eight edits. Keep all eight timings, including capture overhead.

Times include the input driver and screenshot on a 30 Hz virtual desk.
They are upper bounds on paint time. The app process tree excludes the
desk compositor and the driver. CPU uses tick deltas as a percentage of
one core. If membership changes, leave CPU unavailable. Memory includes
summed PSS and RSS after each interval. Prefer PSS for shared pages.

The [Linux DRM client counters](https://docs.kernel.org/gpu/drm-usage-stats.html)
give per-engine execution time. Group repeated descriptors by driver,
device, client and engine. Count each client once. If client counters
change membership, disappear or go backwards, omit the measurement.
Report render time per eight edits. Different apps take different wall
times to finish those edits. Engine time alone cannot establish power
use or whole-device GPU utilization.

## Results on strixy

The first four comparisons used P3 Code desktop `05ed41cc04cb` on
master with local changes at `027573e58b85`. The subsequent batch
uses `58f940b62501` with the revised count parser. Each trial used
the installed build at the time of measurement. Changes to the
Action pick history came later. The [checks](composer-checks.json)
identify each executable and observation file. The files also contain
all the setup coordinates, runner digests and the kernel version.

In each cell P3 Code comes first and the reference second. The table
uses all 40 pairs per release. The verdict uses each group separately.
Time is in milliseconds. Each repeated edit starts with a keypress and
ends at a matching captured image.

| Reference and samples | Launch through phrase, median | Launch through phrase, p95 | Repeated edit, p95 | Capture during edits, p95 | Both groups passed |
| --- | ---: | ---: | ---: | ---: | --- |
| [T3 Code 0.1.16](../website/composer-f2-1.jsonl) | 590 / 3,796 | 638 / 4,285 | 184 / 406 | 149 / 371 | Yes |
| [T3.5 Code v0.0.45-t35.2](../website/composer-f2-4.jsonl) | 500 / 4,624 | 628 / 5,360 | 191 / 382 | 156 / 349 | Yes |
| [T3 Code Copilot v0.1.32](../website/composer-f2-8.jsonl) | 579 / 4,726 | 976 / 11,636 | 387 / 720 | 308 / 660 | Yes |
| [T3Kanban v0.1.2](../website/composer-f2-6.jsonl) | 509 / 5,299 | 596 / 6,099 | 161 / 190 | 128 / 156 | Yes |
| [Orca v1.4.308](../website/composer-f2-9.jsonl) | 464 / 3,731 | 630 / 4,756 | 160 / 460 | 128 / 138 | Yes |
| [T3Libre 0.0.33 local](../website/composer-f2-5.jsonl) | 544 / 5,342 | 632 / 6,809 | 164 / 368 | 132 / 339 | Yes |
| [Phoenix 0.1.21 local](../website/composer-f2-7.jsonl) | 553 / 4,496 | 1,009 / 7,878 | 177 / 206 | 131 / 152 | No |

Capture is a substantial and unequal cost. A faster screenshot can
make an application look faster here. Do not subtract the two p95s
or use the difference to predict physical display latency.

| Reference | Memory during edits, MiB | CPU during edits, % of one core | Idle render, ms | Render over eight edits, ms |
| --- | ---: | ---: | ---: | ---: |
| T3 Code | 70.8 / 944.5 | 2.64 / 21.73 | 0.686 / 0.639 | 2.769 / 3.136 |
| T3.5 Code | 70.9 / 720.8 | 2.73 / 8.15 | 0.670 / 0.982 | 2.712 / 2.799 |
| T3 Code Copilot | 70.9 / 531.0 | 2.78 / 8.94 | 0.946 / 0.064 | 3.814 / 0.516 |
| T3Kanban | 70.7 / 690.3 | 3.11 / 11.12 | 0.964 / 16.019 | 3.853 / 64.676 |
| Orca | 71.1 / 1,023.8 | 3.09 / 10.22 | 0.965 / 1.768 | 3.874 / 7.276 |
| T3Libre | 71.1 / 684.9 | 2.98 / 15.09 | 0.972 / 1.420 | 3.919 / 3.686 |
| Phoenix | 71.0 / 704.7 | 3.11 / 13.69 | 0.970 / 1.075 | 3.892 / 2.322 |

These are pooled medians. Original T3 used less render time while
idle. T3Libre and Phoenix used less render time for the edits. Copilot used less
render time in both intervals. Its first group overlapped local inference and release builds. T3.5 used
slightly less median render time for the edits in the second group.
We timed one reference at a time on the same laptop.
Pilot setups, builds and other checks ran in the background for part
of these measurements. The system load changed between pairs. Compare
each app only with its own paired baseline. A dedicated quiet-machine
repeat, cold disk, physical display, scrolling long threads, switching
panes and concurrent agent streams are still open.

### Where P3 fell behind Phoenix

The Phoenix trial ran from December 12 at 23:50 to December 13 at
00:01 Pacific time. P3 launched faster in both groups. In the first,
the added letter took 391.5 ms for P3 and 166.2 ms for Phoenix at
p95. For repeated edits those figures were 326.5 and 299.1 ms.
P3 also had higher screenshot p95, 289.0 and 248.4 ms respectively.
That group included release compilation, checks and local inference.
The test cannot isolate their individual effects.

In the second group P3 led on the added letter (149.9 and 163.6 ms)
and repeated edits (155.9 and 167.1 ms). Combining the two groups
would hide the first group's losses. We retain the miss and all
80 observations.

## Getting to the input field

The original T3 run used the original loopback-only isolation.
[T3.5 stopped during setup](t35-input.md) in that environment.
T3Kanban also waited for a workspace. For the forks, [the launcher](../bin/bench-local)
creates a new, unprivileged network namespace per launch with a private
dummy interface at `192.0.2.1`. It checks for an absent default route
before launching the sandbox. There is no connection to the host's
network. P3 Code uses exactly the same launcher as each paired fork.
We changed no application files or saved onboarding flags. Both releases
then showed their setup controls. This observation alone cannot identify
the cause of the earlier wait.

T3.5 reopens on an empty composer. T3 Code Copilot reopens on the
thread selector. The launcher waits for the visible selector before
pressing Ctrl+N. T3Kanban opens on the board. The launcher waits for
New task, clicks it and waits for the form before clicking its empty
description. These additional actions count toward launch. Typing
starts after the empty field appears. The Kanban task description and
P3 Code's first chat prompt both accept task instructions. The test
does not establish equivalent chat or task management functionality.
No draft leaves the sandbox.

### Two local Linux builds

T3Libre and Phoenix both reopened on a new thread in the test project.
The [T3Libre setup](f2-5-scene.json) picked a local folder.
[Phoenix](f2-7-scene.json) used the local computer, continued without
signing in and skipped importing old projects. Each launcher then opened
`/project` before saving the disposable profile. See the [Linux builds
and their production dependency checks](comparison-builds.md). The
results apply to these local artifacts.

### Orca setup

The Linux AppImage checksum matched [v1.4.308](comparison-builds.json).
We used the normal **Set up later** option, opened the same Git
directory through Browse folder and selected a new Claude chat.
No account signed in. On the first restart Orca offered bots.
On the next restart it offered session search. The first calibration
failed because the search offer took the keystrokes. It ran in a
disposable home with no account or session data and contributed no
measurements. A second attempt reached an offer to install the CLI,
which also intercepted calibration. We discarded that run and home.
The [setup sequence](f2-9-scene.json) allows additional launches for
the remaining [feature tips](https://github.com/stablyai/orca/blob/793dd75aa78902f328be633ec0dff17550b74cb3/src/shared/feature-education/feature-tips.ts).
It dismisses the offers using the controls in the app. After the application exits the [runner](../bin/bench-release)
omits inactive Unix sockets from the profile copy. The test keeps
the saved files and checks all the expected pixels before timing.

## Reproduction

Use the same strixy dependencies as the original desktop comparison.
The reference argument selects a hash from the pinned builds. Run the
pilot first. Every output directory must be new.

```sh
bin/bench-composer F2-1 "$HOME/.local/bin/omarchycode-desktop" "$appimage" "$work/pilot" --pilot
bin/bench-composer F2-1 "$HOME/.local/bin/omarchycode-desktop" "$appimage" "$work/trials"
```

For the other Linux releases, install the same prerequisites plus
`unshare`, `setpriv` and `ip`. Use the pinned [AppImage](comparison-builds.json)
for the reference. Substitute the ID you are measuring in both commands.

```sh
bin/bench-local F2-4 "$HOME/.local/bin/omarchycode-desktop" "$appimage" "$work/pilot" --pilot
bin/bench-local F2-4 "$HOME/.local/bin/omarchycode-desktop" "$appimage" "$work/trials"
bin/composer-results F2-4 --trial "$work/trials/trials.jsonl"
```

Run `bin/composer-results F2-4` for the published results with release
and script verification, or `bin/goal --benchmarks` for both groups of
every published comparison. Use `--json` with `bin/composer-results`
for sample counts, population standard deviations and extrema.

Use `bin/bench-release` in place of `bin/bench-local` for F2-5, F2-7
and F2-9. The launcher allows multiple setup launches. The desktop
and resource measurement functions are unchanged. For F2-5 and F2-7
see [the local packaging steps](comparison-builds.md).
