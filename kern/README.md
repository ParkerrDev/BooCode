# P3 Code in Slop

[Slop](https://github.com/ParkerrDev/slop-lang) is the new name for Kern.
P3 Code keeps its private `kern-port` branch and `kern/` directory.
The Rust application remains the working reference. Each port has to
pass the same checks as the Rust feature it replaces.

## Folders

| Folder | What it ports | Rust reference |
| --- | --- | --- |
| [core](core) | Domain rules with no I/O: thread names, thread links, citations, drafts, send grace, branches, the model catalog | `src/names.rs`, `src/thread_link.rs`, `src/citation.rs`, `src/drafts*`, `src/send_grace.rs`, `src/branches.rs`, `src/model.rs` |
| [provider](provider) | Provider runs: starting the agent command lines, reading their event streams and turning them into thread events | `src/provider*`, `src/run.rs`, `src/turn.rs`, `src/harness.rs` |
| [store](store) | The thread store and history on Slop's own tables, storage and queries, with a one-time import of the SQLite file the Rust build writes | `src/store.rs`, `src/schema.sql`, `src/history*`, `src/recovery*` |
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
| [terminal](terminal) | Split panes, search, wrapped history, private editing, recovery and opt-in delivery with attachments | `src/tui` |
| [desktop](desktop) | The desktop window, built on the Rune port in Slop | `desktop/src` |

The [offline desktop](desktop/README.md#offline-window) opens saved panes or selected conversations from an imported store. The [local workspace](desktop/README.md#local-workspace) can start from a folder without importing a database. It saves pane order, creates threads, edits and forks messages, and searches sent prompts. It also opens [reports as unsent drafts](desktop/README.md#crash-diagnosis) and shows [usage and launch choices](desktop/README.md#usage-and-launch-choices). The [send controls](desktop/README.md#sending-a-prompt) require private recovery and an explicit provider executable. The [terminal](terminal/README.md) opens the same local tables read-only by default. [Direct text turns](terminal/README.md#opt-in-direct-text-turns) require a private editor and an explicit provider. The [terminal file picker](terminal/README.md#attach-files-to-a-draft) keeps unsent copies local. The remote gateway, phone app, GitHub, brain, agent workspace and analysis still need ports.

The port uses Slop records, tables and queries for local data. The store
imports existing SQLite data once. External interfaces keep the formats
their clients expect, including JSON for provider commands.

Keep P3 Code, its fixtures and its assets in this private repository.
Only general language, runtime and Rune work belongs in the public
Slop repository. Use independent examples and tests there.

## Build and check

The [desktop host](desktop/window.py) still uses Python, GTK, Cairo and
Pango. The [terminal task](terminal/terminal.kn) reads keys, tracks
window size and writes frames directly. The [Metal launcher](terminal/viewer.kn)
creates and opens workspaces, edits drafts and manages attachments
without Python. [Native delivery](terminal/relay.kn) handles the
countdown, queues, provider processes, receipt checks, live previews
and Grok permission review. The [file relay](terminal/file_relay.kn)
handles queued files and archived retries. The [standalone bundle](terminal/bundle.py)
contains only Metal executables and their notices and checksums. Tests
create the [reference adapter](terminal/test_host/) in temporary directories.
Run `bin/guard python3 -B tests/boundaries.py` for the current source
counts and [counting method](../docs/boundaries.md#slop-port).
The [completion rule](../docs/goal.md#completion-rule) measures verified
workflows, including work that has no Slop source yet.

Each folder has an executable `check` script. It builds the folder's Slop sources and compares their results with reference outputs frozen from the Rust code.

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
Slop's cross compiler, its solver and qemu-aarch64-static.
Use a temporary directory outside any Git checkout. On Linux an empty
`.git` in an ancestor also interferes with the Rust recovery tests.

### Slop compiler compatibility

[The build environment](env.sh) accepts `./slop` and the legacy `./kern` alias.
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
- A Slop piece counts as ported when its check passes every reference case and the negative cases.
- Each folder's README lists the ported pieces, the Rust source each replaces and the check that proves it, plus the Slop gaps found and the Slop commit that closed each one.
