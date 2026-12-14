# P3 Code in Kern

This folder holds the rewrite of P3 Code in [Kern](https://github.com/ParkerrDev/kern). The Rust code remains the reference. It keeps building and running until the Kern replacement for a part passes the same checks.

## Folders

| Folder | What it ports | Rust reference |
| --- | --- | --- |
| [core](core) | Domain rules with no I/O: thread names, thread links, citations, drafts, send grace, branches, the model catalog | `src/names.rs`, `src/thread_link.rs`, `src/citation.rs`, `src/drafts*`, `src/send_grace.rs`, `src/branches.rs`, `src/model.rs` |
| [provider](provider) | Provider runs: starting the agent command lines, reading their event streams and turning them into thread events | `src/provider*`, `src/run.rs`, `src/turn.rs`, `src/harness.rs` |
| [store](store) | The thread store and history on Kern's own tables, storage and queries, with a one-time import of the SQLite file the Rust build writes | `src/store.rs`, `src/schema.sql`, `src/history*`, `src/recovery*` |
| [projects](projects) | Local projects, ordered folder identities and opening a new conversation | `src/folder.rs`, `src/store.rs` |
| [sync](sync) | Offline exchange of explicitly saved project drafts, parallel edits and removals | `src/drafts.rs` |
| [branch](branch) | Durable forks, edits, retries, snapshots and rewinds using the store lock and log | `src/branches.rs`, `src/history*` |
| [recovery](recovery) | Private per-window editors and autosave timing | `src/session.rs`, `src/session/drafts.rs`, `desktop/src/session.rs` |
| [watch](watch) | Run one saved text turn through the provider, reduce output and persist its receipt | `src/run.rs`, `src/turn.rs` |
| [send](send) | Countdown, queued follow-ups and private interrupted release recovery | `src/send_grace.rs`, `desktop/src/session.rs` |
| [statistics](statistics) | Usage, cost, model rankings and first-request averages | `src/statistics.rs` |
| [accounts](accounts) | Local provider definitions, picker visibility and version checks | `src/accounts.rs` |
| [limits](limits) | Pooled usage windows, account cards, optional Codex queries and offline reset review | `desktop/src/limits.rs` |
| [rune-needs](rune-needs) | Layout, text measurement, navigation and direction checks for shared Rune | Both pinned Rune versions |
| [terminal](terminal) | Split panes, search, wrapped history, private editing, recovery and opt-in text delivery | `src/tui` |
| [desktop](desktop) | The desktop window, built on the Rune port in Kern | `desktop/src` |

The [offline desktop](desktop/README.md#offline-window) opens saved panes or selected conversations from an imported store. The [local workspace](desktop/README.md#local-workspace) can start from a folder without importing a database. It saves pane order, creates threads, edits and forks messages, and searches sent prompts. It also opens [reports as unsent drafts](desktop/README.md#crash-diagnosis) and shows [usage and launch choices](desktop/README.md#usage-and-launch-choices). The [send controls](desktop/README.md#sending-a-prompt) require private recovery and an explicit provider executable. The [terminal](terminal/README.md) opens the same local tables read-only by default. [Direct text turns](terminal/README.md#opt-in-direct-text-turns) require a private editor and an explicit provider. The remote gateway, phone app, GitHub, brain, agent workspace and analysis still need ports.

Kern replaces SQLite, JSON, CSV and TOON with its own data forms, tables and queries, so P3's data becomes Kern records and tables. JSON remains only where outside programs speak it, such as the provider command lines, and old SQLite, JSON and TOML files get one-time readers.

New language features, runtime pieces and Rune widgets belong in the Kern repository. Kern is public and this repository is private, so nothing about P3 goes into Kern: Kern changes are general capabilities with their own Kern tests and documentation.

## Build and check

The [desktop host](desktop/window.py) still uses Python, GTK, Cairo and
Pango. Python also connects the [terminal](terminal/terminal.py) to POSIX.
Run `bin/guard python3 -B tests/boundaries.py` for the current source
counts and [counting method](../docs/boundaries.md#kern-port).
The [completion rule](../docs/goal.md#completion-rule) measures verified
workflows, including work that has no Kern source yet.

Each folder has an executable `check` script. It builds the folder's Kern sources and compares their results with reference outputs frozen from the Rust code.

```sh
kern/check          # every folder
kern/core/check     # one folder
kern/verify         # recheck the Rust references first
```

`kern/verify` uses the build guard and two Cargo jobs by default. It
recreates the core cases, private sessions, synthetic store, imported tables, desktop scenes,
provider traces and Rune layout results and compares them with the checked-in
files. The desktop generator needs an offscreen GPU backend. The
[Rune checks](rune-needs/README.md) need the locked Rune revision,
Kern's cross compiler, its solver and qemu-aarch64-static.
Use a temporary directory outside any Git checkout. On Linux an empty
`.git` in an ancestor also interferes with the Rust recovery tests.

### Slop compiler compatibility

P3 Code keeps its private `kern/` directory and command paths during the
rename. [The build environment](env.sh) accepts either executable.
To use a particular checkout, set `SLOP_TREE` or `KERN_TREE` to its root.
It prefers `slop` there and accepts `kern`. For a specific executable,
set `SLOP` or `KERN` before sourcing the script. Relative paths become
absolute before any check changes directories.

```sh
SLOP_TREE=/path/to/checkout
export SLOP_TREE
source kern/env.sh
bin/guard python3 -B kern/compiler_test.py
```

When both names are set, the Slop spelling takes priority. The script
exports both pairs with the resolved paths. Without overrides it tries
`slop` beside a Rune tree on `PATH`, then `kern` on `PATH`, then the
local shared checkout. Rune replay tries `slop-cross` and `kern-cross`
in that order. Use the compiler and libraries from the same revision.
The discovery check runs the selected build under both names in private
temporary directories and compares its core output with Rust.

## Rules

- Reference outputs live in `<folder>/reference/`. A Rust program or test in this repository generates them, and they are committed. Regenerate them only when the Rust behavior changes on purpose.
- A Kern piece counts as ported when its check passes every reference case and the negative cases.
- Each folder's README lists the ported pieces, the Rust source each replaces and the check that proves it, plus the Kern gaps found and the Kern commit that closed each one.
