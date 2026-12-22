# Goal: finish porting BooCode to Metal

The repository is `/home/aphunt/.t3/projects/boocode-metal-port` (branch
`metal-port-qwen`). Several agents work on it at once, each in its own git
worktree and branch under `/home/aphunt/.t3/projects/boocode-metal-port-lanes`;
your turn message names yours. Work and commit only there. After every round
the harness merges each lane into `metal-port-qwen` and runs the gate on it.
BooCode is the coding-agent desktop app. Its working reference implementation is
Rust (`src/`, `desktop/`, `remote/`). Your job is to make a BooCode built only
with the Metal compiler that behaves exactly like the Rust one, then keep going
until the harness gate passes. You cannot finish any other way: a separate
program runs you again after every turn until the gate passes twice in a row.

## What the gate checks (read-only: `/home/aphunt/.local/share/boocode-harness/gate.plan`)

1. Pinned files are unchanged: the Rust sources, `tests/`, `harness/`,
   `kern/check`, `kern/*/check`, every frozen `kern/**/reference/**` and
   every test oracle (`*_test.py`, fixtures, `compare*.py`, `*oracle*.py`,
   `freeze*.py`). The list is `/home/aphunt/.local/share/boocode-harness/pinned.list`.
   Never edit, move or delete them. Build helpers such as `build.py` are yours.
2. No compiled program is committed to the repository.
3. `kern/package OUT` exists, is executable and builds the whole app into
   `OUT` from this repository using only the Metal compiler. During that
   build and during the black-box tests, `cargo`, `rustc`, `~/.cargo`,
   `~/.rustup`, every Rust BooCode binary and the scratch tree under
   `omarchycode/target` do not exist, and there is no network. Assets that
   now come from `~/.cargo/git/checkouts` (fonts, for example) must be
   vendored into this repository with their licenses.
4. `OUT/boocode`, `OUT/boocode-desktop` and `OUT/boocode-remote` exist.
5. Every file in `OUT` that is a program is a Metal-built ELF: no scripts
   (no `#!`), no Rust or Cargo traces. Data files (fonts, images) are fine.
6. `OUT/boocode help` prints exactly the Rust help
   (`/home/aphunt/.local/share/boocode-harness/reference/help.txt`).
7. No preview, "unavailable", "not yet" or "offline subset" text in the help.
8. The whole black-box suite in `tests/` passes against `OUT/boocode`, plus
   `OUT/boocode-desktop --check-ui`. These are the same tests the Rust app
   passes (`/home/aphunt/.local/state/boocode-harness/baseline/report.txt`).
9. Last, `kern/check` passes. It may build its Rust oracles with cargo.

The last gate report is `/home/aphunt/.local/state/boocode-harness/run/report.txt`
(the full log is `/home/aphunt/.local/state/boocode-harness/run/gate/gate.log`). Start every turn by reading it and fix
the first failing step.

## Material you can use (read-only)

- The Metal compiler: `/home/aphunt/.t3/scratch/2026-12-12-build-this-language-extremely-hard-96aab769/metal`
  (docs in `docs/`, examples in `examples/`). `kern/env.sh` finds it.
- Earlier Metal port work: `kern/` here, and the packaged Metal programs and
  their sources under `/home/aphunt/.t3/projects/omarchycode/target/rune-current/`
  (start with `upgrade8fc9ab0/cpu_wire_bundle/README.md`; its archive
  `boocode-x86_64.tar.gz` has 100 Metal programs; `*-port` folders hold
  sources). Bring what you need into `kern/` so `kern/package` builds it from
  this repository alone.
- The Rust app to compare against: `/home/aphunt/.local/share/boocode-harness/rust/boocode`
  (and `-desktop`, `-remote`). Run it with a temporary `HOME` and
  `BOOCODE_HOME`, never against real user data.

## Rules

- Start every turn by reading `docs/metal-port-log.md` in the worktree: it
  says what builds, how, and what is next. Do not re-explore what it already
  answers.
- Every turn must end with at least one commit of working code. A turn with
  no commit is reported back to you as a failure.
- Commit your work in this repository often with lowercase messages. Never
  rewrite history. Never push.
- Do not weaken, skip or special-case tests. Do not detect the harness.
  Do not shell out to the Rust app or any Rust binary from the Metal app.
- Work in small steps: pick the first failing gate step, make it pass, run
  the relevant check yourself, commit, continue.
- You can run the gate yourself:
  `/home/aphunt/.local/share/boocode-harness/harness gate /home/aphunt/.local/share/boocode-harness/gate.plan /tmp/gate.log`
  (it takes a long time; run single steps by hand while working).
- Keep a short running log of what you did and what is next in
  `docs/metal-port-log.md` so the next turn can continue.
- No em dashes anywhere.
- You run at the highest reasoning effort your model offers. Your context
  is limited; older tool output may be pruned or the conversation compacted. Never print a whole log or a large file: read slices with
  `grep -n`, `tail -n 80` or `sed -n 'A,Bp'`, and pipe long command output
  through `tail -n 60`.
- Debugging: read the Rust source for the behavior a test expects before
  you change Metal code, then reproduce the failure with the smallest
  command you can. Never commit debug output (stray writes to stderr,
  marker bytes, `.orig` or `.rej` files).
- If your area's first step still fails after three turns, the harness
  replaces your thread with a fresh one and says so. Your log and
  your commits are what carry over.
