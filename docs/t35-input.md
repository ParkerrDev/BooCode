# Desktop input against T3.5 Code

The [later run with a private dummy interface](composer-benchmarks.md) reached the composer and finished both groups. This page preserves the earlier loopback-only attempt.

## What counts

Use the [original desktop workload and decision rule](desktop-input.md#decision-rule).
Run two groups of 20 pairs. Alternate which application goes first
and reverse the opening order in the second group. Count a win only
when P3 Code has a lower median and nearest-rank p95 for launch to
a visible prompt, a lower p95 for the phrase and a lower p95 for the
next letter in each group. A tie misses the target. A failure to display
the expected text or an incomplete group prevents a win. Keep failed
attempts and account for them separately.

Start each trial in a fresh copy of a prepared home with a single empty
Git project on master. Use the same 1600 by 1000 isolated Hyprland desk,
1580 by 980 window, system fonts, graphics driver and local desktop for
both programs. Leave networking off. No providers are signed in. Use the
default appearance. Neither application sends the text.

The [fork runner](../bin/bench-fork) loads the [desktop timing code](../bin/bench-desktop).
It measures from process launch to an image showing `Measure this input`.
Then it appends `w` and verifies the entire prefix and new glyph.
Record the capture cost separately. The total includes the simulated
keyboard and capture overhead. The software clock cannot tell when
a person would see a pixel on a physical panel.

Report idle CPU and memory independently. Sample process ticks for a
second after two seconds of settling time. Omit CPU when the process
tree changes during the sample. Count shared pages proportionally
for PSS. RSS can count them repeatedly. This test measures a warm,
single-pane composer. It excludes cold disk, GPU load, switching,
long chats, agent streams and network inference.

## Reproduce

Use the [pinned release](comparison-builds.md) on strixy with Python,
Pillow, Bubblewrap, Git and agent-ws. Download the Linux x86-64 AppImage
and set `appimage` to its local path. The runner checks the file size
and SHA-256 before extracting it in an offline directory.

```sh
work=$(mktemp -d)
chmod u+x "$appimage"
bin/bench-fork "$HOME/.local/bin/omarchycode-desktop" "$appimage" "$work/first" --group 1
```

The check stops at setup if it sees the recorded connection error three
times. It waits 12 seconds after the first window opens, 12 after Reload
and another 12 after reopening the same profile. Each capture compares
the centered message against the [template](t35-connecting.png). The
300 by 64 pixel region starts at (650, 440). A mean absolute grayscale
difference below two matches. Inspect the full screenshots when changing
display scale, fonts or the reference.

## December 12 outcome

**No timing result.** The installed P3 build accepted the phrase and
appended letter during calibration. T3.5 Code v0.0.45-t35.2 showed
the same message on [first launch](t35-fresh.png), after
[Reload](t35-reload.png) and on [restart](t35-restart.png). All three
comparisons measured a difference of 0.006 grayscale levels. The
[setup record](t35-input-build.json) includes the capture hashes.
The [attempt](t35-interrupted.jsonl) has a build record and a failure
before the first timed pair. No second group ran.

In separate setup checks the packaged launcher, a standard Bash login
shell and a private D-Bus session also reached the connection screen.
The desktop reported that the backend was ready. These observations
do not establish the cause or how the app behaves on a connected
machine. We made no changes to the reference program or its stored
onboarding decisions.

Run `bin/goal --benchmarks` for the evidence check. The following
command must reject the interrupted attempt as incomplete.

```sh
bin/input-results docs/t35-interrupted.jsonl --t35 --verify
```

The later comparison verified both composers with an empty local
project. The [new runner](../bin/bench-local) uses the same private
network setup for both applications.
