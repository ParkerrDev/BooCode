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

## Local profile contract

Build the [accounts executable](../accounts/README.md) alongside the
desktop, using `python3 -B ../accounts/build.py build/accounts` from
`kern/desktop` under the same guard as the desktop build. Both checks
below do this. The [host](../desktop/limits.py) reads `accounts DIR list`
once per page from the writable workspace. It passes the native table
as `limit_profiles` before the clock and the two snapshot tables. The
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
lock. No provider process starts and no account home is opened.

After a write, the page reads the updated list and reuses its validated
snapshot. A refresh failure after a successful write is reported separately.
The name field uses the limits renderer's private editor. The workspace
prompt, selection and undo history remain in the parked renderer.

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
