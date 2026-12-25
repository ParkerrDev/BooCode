# Usage limits

Press Ctrl+L in the writable Kern workspace to open Usage limits. Without a
feed it opens **Accounts**, lists all configured Codex profiles, including
hidden ones, and leaves quota, sign-in and credits unknown. A supplied
snapshot opens **Windows**. Switch to **Accounts** to manage the picker.

- Open a local profile and choose **Show** or **Hide** to change availability
  in the model picker. Hiding preserves the profile and its history. The
  last enabled provider must stay enabled.
- Choose **Add Codex**, enter a unique name and press Enter or **Add profile**.
  Use letters, numbers, spaces, periods, underscores, parentheses or hyphens
  within 48 UTF-8 bytes. The store checks duplicates across all providers.
  A rejected name stays in the editor. Cancel or Escape discards the edit.
- Escape backs out of a review or card before closing the page. Ctrl+L
  closes the list or card. Ctrl+R reloads profiles and the optional file
  outside the name editor. A failed reload leaves the old renderer in
  place. Ctrl+U and Ctrl+H still open Usage and Settings from the workspace.

## Read linked Codex accounts

Use a trusted workspace and a trusted absolute executable. This mode
starts Codex when you open Ctrl+L. It is mutually exclusive with file
snapshots and offline reports. It grants no prompt delivery permission.

```sh
kern/desktop/window.py --workspace /absolute/workspace --limits-codex /absolute/path/to/codex
```

1. On first open the desktop accepts the workspace's existing Codex
   folders for this session. With no links it shows **Accounts**.
2. To keep the original Codex preset available for sending, choose
   **Add Codex** and give the new profile a name. Open its card, choose
   **Link folder**, select an existing signed-in Codex home and confirm.
   The current launcher rejects any profile with a custom home.
3. Open **Windows** to compare the remaining shares. The first results
   appear while slower accounts are still checking. The page identifies
   partial totals. Open a card for plan, reset time and banked credits.
   Hiding an account changes picker visibility. It still contributes to
   the pool. **Unlink** stops future reads without removing local files.
4. Ctrl+R reloads. A new check starts five minutes after the previous
   batch finishes while the page stays open. The name editor defers
   replacements. Closing the page cancels the active read.

The [desktop host](../desktop/codex_limits.py) approves up to 64 Codex
profiles. It accepts canonical directories under
the user's home, owned by that user and without group or world write
access. It pins their filesystem identities and the resolved executable
for the session. Repeated paths, moved directories and externally added
links require review. Reopen the page after a concurrent profile change.
The workspace and executable must remain trusted for the entire session.
The identities are checked around launches. They cannot prevent a path
replacement during a launch.

The [native reader](probe.kn) starts `app-server` in its own process
group with a fixed path and locale, the selected folder as both
`CODEX_HOME` and `HOME`, and the working directory set to `/`.
It initializes, asks `account/read` with token refresh disabled, then
asks `account/rateLimits/read` only for a ChatGPT account. The program
may contact its service or update its own files. P3 requests no sign-in,
reset or purchase. Its renderer receives display fields, profile versions
and status codes. Emails, credit identifiers, raw replies and paths
stay out of its input. Readings last only for the life of the page.

The deadline is 20 seconds per home. The transport accepts up to 256
lines per request, 1 MiB per line and 4 MiB in total. The caller holds
stdin open and closes it to cancel. Exit 10 means signed out, 11 another
account type, 12 unavailable, 13 no usable reading, 14 cancellation and
15 timeout. On success stdout contains the two display tables. The
[SlopLang page builder](../desktop/limits_page.kn) renumbers owners in
ready-account order and adds `limit_sources` before the profile table.
It accepts at most two windows per reading. A truncated batch, excess
byte or invalid owner fails before any page bytes are written.
Each row carries `id version state`. The renderer checks the order,
version, exact name, visibility and signed-in state before pooling.
Windows already past reset at load time are omitted. The next credit
expiry considers the first 128 entries. Counts must fit a signed 64-bit
integer. Live cards show no spending controls.

The [Rust reference](../../desktop/src/accounts.rs) refreshes signed-in
profiles with an assigned cache file. This port deliberately reads
status first and keeps readings in memory. The [reader comparison](reading_test.py)
compiles the original Rust projection functions for 111 synthetic
responses. The [transport tests](probe_test.py) use an isolated
[protocol child](peer.py). The [desktop tests](../desktop/live_limits_test.py)
exercise partial results, 64 profiles, refresh, cancellation, stale
responses, duplicate homes and draft isolation. Real service behavior remains unverified.

## Local profile contract

Build the [accounts executable](../accounts/README.md) alongside the
desktop, using `python3 -B ../accounts/build.py build/accounts` from
`kern/desktop` under the same guard as the desktop build. Both checks
below do this. For offline pages the [host](../desktop/limits.py) reads
`accounts DIR list` once per page. Live pages use `accounts DIR limits-plan`
to read the same public list and the private usage plan under one lock.
The account manager marks all profiles sharing a Codex home as unavailable.
The [Metal worker](../desktop/limits_batch.kn) checks profiles in order.
It verifies the private plan, folder and executable before and after
each read. It sends the host a row index, status and optional reading as
soon as that row finishes. Closing the control pipe cancels the current
reader and stops further launches. The host rechecks the plan before
displaying updates.
Only the public list and display results reach the page builder. It wraps
the list as `limit_profiles` and appends the clock and snapshot tables.
Its reply gives the snapshot offset and supplied flag so the host can
reuse the exact snapshot after a profile change. The
[renderer](../desktop/src/limits_profiles.kn) accepts up to 64 rows in
configuration order and filters on the exact command `codex`. Only the
store supplies picker visibility, profile names for writes and versions.
The list has a 512 KiB transport budget, including other adapters' escaped
commands. An oversized list fails the load without showing partial data.

A linked reading with the exact same name appears on a local card under
**Snapshot**. This is a display match only. Names with other casing,
unconfigured names and readings for other adapters get no local controls.
Snapshot-only cards show reported visibility. A reading never changes
the actual picker. No file proves a current sign-in or authorizes a credit
operation. Sign-in and redemption are unavailable.

The native action for Show or Hide carries a list position for paging,
the displayed version and the exact UTF-8 name bytes. The host sends the
name and version to `accounts DIR show` or `hide`. A concurrent change
requires a reload and a fresh choice. Add sends a single length-prefixed
name with the built-in Codex command and arguments to `accounts DIR add`.
It creates a local definition with no home, usage path or collector ID.
The accounts binary validates the new list and commits under its store
lock. The accounts command itself starts no provider and opens no home.

After a write, the page reads the updated list and reuses its validated
file snapshot or starts a fresh linked-account check. A refresh failure
after a successful write is reported separately.
The name field uses the limits renderer's private editor. The workspace
prompt, selection and undo history remain in the parked renderer.

## Convert offline Codex reports

[The converter](report.kn) reads explicitly named nonsecret collector
reports on Linux x86-64. It writes the two [Usage limits tables](#snapshot-contract-for-the-account-workstream)
to standard output. It never opens a workspace, profile directory, CLI
session or network connection. It cannot discover accounts, authenticate,
refresh a report, redeem a credit or set a picker preference.

### Try it on a disposable copy

Run from the repository root. The examples use a synthetic clock at
2030-01-01 00:00 UTC. Set modification times on **copies** so the input
files and clock agree regardless of when the checkout was created.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
. kern/env.sh
work=$(mktemp -d /var/tmp/limits.XXXXXXXX)
bin/guard "$KERN" build kern/limits/report.kn --io --include kern/limits -o "$work/snapshot"
cp kern/limits/reference/{direct,shared}.json "$work/"
touch -d @1893456000 "$work/direct.json" "$work/shared.json"
bin/guard "$work/snapshot" 1893456000 \
  Café 1 1 - "$work/direct.json" \
  Hidden 0 1 id:north "$work/shared.json" \
  Other 1 0 active "$work/shared.json" \
  Absent 1 1 - - > "$work/new.kn" &&
  mv "$work/new.kn" "$work/limits.kn"
```

To inspect the output in the writable desktop, first run
`bin/guard kern/limits/check` to build its dependencies. Use an isolated
copy of the synthetic workspace and open the page with Ctrl+L.

```sh
cp -r kern/store/reference/store "$work/workspace"
kern/desktop/window.py --workspace "$work/workspace" --limits-snapshot "$work/limits.kn"
```

The desktop uses its own wall clock for countdowns. A snapshot contains
a point-in-time reading. Regenerate it and use Ctrl+R to load a replacement.
For contemporary synthetic data pass `"$(date +%s)"` as the clock. Keep
the temporary output and the destination on the same filesystem and
replace the destination only on success.

### Read reports in the desktop

The writable desktop can convert the reports on the worker when you open
**Usage limits** with Ctrl+L or refresh it with Ctrl+R. No intermediate
snapshot file is needed. Use one `--limits-report` per account, up to 32.
Choose this option or `--limits-snapshot` for the whole window.

After building with `bin/guard kern/desktop/check`, try the following
with the disposable workspace above. Use fresh copies of the examples
so their file dates match the desktop clock.

```sh
cp kern/limits/reference/{direct,shared}.json "$work/"
kern/desktop/window.py --workspace "$work/workspace" \
  --limits-report Café 1 1 - "$work/direct.json" \
  --limits-report Hidden 0 1 id:north "$work/shared.json" \
  --limits-report Other 1 0 active "$work/shared.json"
```

The desktop sends the same timestamp to the reader and the view.
An unreadable file cancels a refresh and keeps the previous page open.
Changing local picker visibility reuses the displayed snapshot. It does
not modify the report. Credit use and sign-in remain unavailable here.

### Input and selection

Pass a Unix clock in seconds from 0 through 4294967295 followed by one
to 32 groups of five arguments in display order.

| Argument | Meaning |
| --- | --- |
| `NAME` | Unique display name, up to 48 UTF-8 bytes |
| `ENABLED` | Reported picker bit, 0 or 1 |
| `SIGNED_IN` | Explicit reported sign-in bit, 0 or 1 |
| `SELECTOR` | `-` for a direct report, `id:LABEL` for an exact collector label or `active` to require one active row |
| `FILE` | Stable regular file of at most 256 KiB, or `-` with no selector for an absent reading |

Use only synthetic, nonsecret display names and collector labels. Arguments
are visible in the process list. Use separate files for direct readings.
An explicit shared selector reads only the selected object. The container
cannot fill in a missing window or credit. A nonempty shared list with
no selector reports **Select an account**. All entries must have distinct
nonempty IDs up to 128 bytes with no leading or trailing whitespace.
At most 64 are accepted. A missing selection reports **Account unavailable**.
The converter emits no IDs or paths. Matching a profile name in the desktop
is for display only. Local picker writes still use versioned store metadata.

See [direct.json](reference/direct.json) and [shared.json](reference/shared.json)
for the external JSON format. Never supply raw provider sessions. The command
expects collector fields such as `tierLabel`, `limits` and `resetCredits`.
The raw app-server response uses a different schema.

### Validation and differences

- A missing file argument, unreadable path, directory, final symlink,
  oversized input, invalid argument, duplicate display name or repeat of
  the same selected file row fails the batch before any output. A literal
  `-` file is the only request for **No reading**. The converter checks
  file identity, size and modification time before and after each read.
  Supply stable local files. These checks do not guarantee a filesystem
  snapshot or prevent concurrent path replacement.
- A malformed report or ambiguous account list produces **Invalid reading**
  on that card. Offline, disconnected and stale cards retain no measurements.
  A reported signed-out account keeps the Rust **Signed out** status even
  when an otherwise valid reading has windows. No sign-in is inferred.
- The chosen record uses `limitsFetchedAt` before `fetchedAt`, in Unix
  milliseconds. Missing or invalid fetch time falls back to the file's
  modification time. Either clock one hour old or more than 60 seconds
  ahead, or a true `stale` or `limitsStale`, makes the reading stale.
  For shared reports these fields come from the selected row. A top-level
  `offline` flag applies to all rows. A top-level `ready: false` blocks
  direct and active selection. An explicit ID uses that row's readiness.
  **Current** describes freshness, even when there are no measured limits.
- Among the first eight limits, only numeric fractions from 0 through 1
  count. A missing measurement is skipped. Zero usage and zero credits
  survive. Valid durations are 1 through 525600 minutes. RFC 3339 resets
  at or before the supplied clock are omitted with their windows. Unknown
  timestamps become null. Credit counts and expiry are independent, as in
  the linked Codex account model. A past expiry never implies redemption.
- The linked Rust reader takes direct reports. This tool also applies the
  Rust shared collector selector before the linked account projection.
  Explicit `active` never falls back to an aggregate if the array is absent
  or empty. The converter rejects duplicate file selections to avoid double
  counting. It accepts no more than 32 groups instead of silently truncating.
  Credits above signed i64 invalidate the card. UTC timestamps outside the
  snapshot range cannot be displayed. As in the pinned Rust time parser,
  month-end UTC leap seconds map to the preceding second and a single
  printable ASCII separator may stand between the date and time.
  The snapshot format excludes Unicode line and paragraph separators.
  Decimal percentages use a bounded significand and binary64 arithmetic.

### Evidence

`bin/guard kern/limits/check` builds a disposable converter, checks
[the frozen tables](reference/reports.kn) and [edge cases](reference/report_edges.kn),
exercises refusals and opens the result in the real offscreen renderer at
480 and 1420 pixels.
`bin/guard kern/limits/check --rust` also compares against a freshly built
[probe](report_reference.rs). Its [builder](report_oracle.py) takes the
private report, selection, freshness and window functions from
[usage.rs](../../src/accounts/usage.rs) and
[codex.rs](../../src/accounts/usage/codex.rs) at the checked-out revision.
It substitutes a fixed clock and caller-supplied sign-in in a disposable
source file and composes the selector with the account reader. The original
Rust product stays unchanged. The tests use no installed settings.

## Snapshot contract for the account workstream

The optional `--limits-snapshot FILE` argument to the writable
[desktop host](../desktop/window.py) names a local file with the two
native tables below, in this order. Supply the same path directly to
[limits_page](../desktop/limits.py) in an offscreen host. Write a complete
replacement file before refreshing. Only display data belongs here.
Never include credentials, IDs from an account service or home paths.

```kern
table limit_accounts {
  kind name enabled signed_in plan status credits expires
  0 "Alpha" 0 1 "Pro" "Current" 1 1893888000
  0 "Beta" 1 0 ~ "Signed out" ~ ~
  1 "Other" 1 1 ~ "Current" ~ ~
}
table limit_windows {
  owner label used minutes reset credit
  1 "Weekly" 80 10080 1893888000 0
  3 "Daily" 0 ~ ~ 0
}
```

- Kind 0 rows are linked accounts, first in display order, at most 32.
  Reported visibility (`enabled`) is independent of `signed_in`.
  Hidden accounts still contribute to pooled usage. A signed-out account
  without a reading still has a card. Keep names unique among linked rows.
- Kind 1 is a fallback provider. Kind 2 is a fallback with the Codex command.
  Use one row per provider. The page excludes names already linked and
  omits kind 2 when linked accounts exist. The first 16 providers with
  measured windows each have their own section. Their credits must be null.
- `owner` is the one-based account row. `used` is the rounded whole percent
  used, from 0 through 100, as returned by the Rust account reader.
  Omit credit-only readings or mark them with `credit = 1`. Such rows and
  null percentages are skipped. Flags use 0 and 1. `minutes` is a duration
  from 1 through 525600, or null. For fallback providers it is ignored.
- `reset` and `expires` are UTC Unix seconds from 0 through 4294967295.
  The producer should normalize RFC 3339 and use null for unparseable times.
  The host supplies the clock separately, on open and every 30 seconds.
  Passing a reset time does not invent a fresh reading. Reload for new data.
- Use `~` for a missing plan, credit count, expiry, measurement, duration
  or reset. A zero credit count means none banked. Counts fit signed i64.
  Names, labels and status text must be nonempty. Text fits 160 UTF-8 bytes
  per field and excludes controls and line separators. The input is bounded
  to 256 KiB, 64 account rows and 768 window rows. A page draws at most
  32 member rows.

[Pool calculation](pools.kn) follows [Rust](../../desktop/src/limits.rs).
Select the first eight measured windows of each account, group by exact
label, and sort stably by the first member's duration, unknown last.
Keep eight groups per section and display 32 members per group. A pool's
percentage is its rounded mean remaining. A credit restores the member's
used percentage divided by the full member count, rounded. The pace
comparison uses the mean of known, individually rounded even percentages.
Exactly five points either side still means on pace.

## Review protocol

The native [actions](../desktop/src/limits_actions.kn) send
`limit-review ACCOUNT REQUEST` and only after a positive reply and an
explicit click, `limit-confirm ACCOUNT REQUEST`. The two ordinals are
local to the renderer. No offer data is accepted from a file. The host
always returns unavailable. Only the [test backend](../desktop/limits_test.py)
approves a synthetic offer. Action 77 carries the request number and
result. Code 1 enables confirmation. Codes 3 to 7 end a review with no
reset needed, no credit, already used, unsupported or failure. Codes 12
to 17 finish confirmation with success or the same five outcomes. Code 9
means unavailable. A late or repeated reply cannot authorize another
request. Tests suppress another reset on success until the page reloads.
A future backend must bind the live offer to its account, request and
renderer, and replace stale readings after success.

## Offline checks

From the repository root, run one guarded command at a time.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard kern/limits/check --rust
bin/guard kern/desktop/check
```

The [profile tests](../desktop/limits_profiles_test.py) run the actual
accounts and desktop binaries against disposable KTB1 stores. They exercise
both sizes, hidden and unmatched rows, Unicode names, 64 profiles, rejected
updates, concurrent version changes, stale readings and parked draft undo.
The [snapshot tests](../desktop/limits_test.py) cover the separate review
protocol and the no-feed state.

The optional Rust check uses the workspace lockfile at P3 `054b2c5`
and Rune `30b9bd6` on Linux x86-64. It compiles a disposable test with
the original desktop sources, runs the original pooling test and mounts
the original limits view and dialog directly in Rune at 480 and 1420
points. The full workspace requires a store even to draw its settings.
The reference instead has no store, worker or window. It compares the
fixed 2030-01-01 UTC [sample](reference/sample.kn) to the
[frozen output](reference/limits.out) and exercises focus, review and cancel.

The native page stacks member bars, pages long lists and opens a separate
detail card. Rust uses horizontal segments, a popover and a scrolling
settings page. The checks compare values and transitions, without claiming
pixel parity with Rust or operating-system keyboard and window coverage.
