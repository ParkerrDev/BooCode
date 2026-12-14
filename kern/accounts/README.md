# Provider profiles

The native profile manager stores ordered, nonsecret provider definitions in
the same Kern store as the picker visibility rows. It uses no profile
directory, account lookup or provider process. The [build](build.py)
combines the [store](../store/store.kn) with the validator, Unicode rules,
built-ins and record formatter from [core](../core/core.kn). It checks the
insertion sites and procedure names. The result also accepts ordinary store
commands. The standalone store can read and compact the same tables.

## Offline use

Use disposable data. These commands compare the committed fixtures and
exercise the store without touching installed configuration.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
. kern/env.sh
bin/guard kern/accounts/check --check-rust
bin/guard kern/accounts/check
work=$(mktemp -d /var/tmp/profiles.XXXXXX)
cp -r kern/store/reference/store "$work/data"
bin/guard python3 -B kern/accounts/build.py "$work/accounts"
"$work/accounts" "$work/data" list
printf '=4:Work 5:codex [4:exec] - - -\n' | "$work/accounts" "$work/data" add
"$work/accounts" "$work/data" resolve Work 1 codex
"$work/accounts" "$work/data" hide Work 1
"$work/accounts" "$work/data" picker
"$work/accounts" "$work/data" show Work 2
```

## Interface

Run `accounts DIR COMMAND` once per call. Reads take a shared store lock.
Writes read bounded stdin first, then take the exclusive lock through
replay, validation, version checking and sync. Successful writes have no
output. Rejections return status 2 and a diagnostic on stderr.

| Command | Result or input |
| --- | --- |
| `list` | All configured profiles, including hidden rows |
| `picker` | Enabled profiles in configuration order |
| `resolve NAME VERSION COMMAND` | One enabled row for this exact display name, version and harness command |
| `get NAME VERSION` | One full definition, including settings, also available while hidden |
| `export` | All definitions, including hidden ones. Visibility and versions are separate |
| `import` | Install one validated list from core on stdin, only before the first profile write |
| `add` | Append one definition from stdin |
| `update NAME VERSION` | Replace one definition from stdin, preserving its name and visibility |
| `hide NAME VERSION`, `show NAME VERSION` | Change picker availability without deleting history or configuration |

For the limits page, read `picker` and retain the returned name, version
and command. For a supported selection use `resolve` with all three.
Read the same version with `get` if a caller needs nonsecret settings.
A changed profile requires a fresh read. No read reserves a later launch.

The first three commands return a Kern table with columns
`id version name command enabled supported lean`. The integer ID is the
one-based position. Name and command are exact text. The last three
columns are bits. `supported` means the command supports P3 Code lean
(`claude` or `codex`). `lean` reflects the current harness setting read
under the same lock, or zero for other commands. A setting change is
independent of the profile version. `resolve` accepts only `codex`,
`claude`, `grok`, `opencode`, `bs` and `tasto`. A custom command can be
configured but cannot be resolved as a different executable by label,
basename, case folding or a shell expression.

`get` and `export` use core's decoded `providers_file` response. Input
accepts this same value with or without a single little-endian u32
byte count. The value starts with one literal `=` followed by records
of this form, each terminated by LF.

```text
NAME COMMAND [ARG ARG] HOME USAGE_FILE USAGE_ACCOUNT
```

Each field or argument is decimal UTF-8 byte length, a colon, then that
many bytes. Separators are single spaces. Empty arguments are `0:`, no
arguments is `[]`, and absent optional fields are `-`. Parse lengths
before consuming separators or newlines. The last three fields are
optional. Paths and the collector label are opaque metadata. No command
opens those paths. Only supply nonsecret values, including arguments.
There is no credential handling, discovery, sign-in, reset, usage lookup,
notification file, UI binding or execution of custom commands here.

## Storage and limits

The five Rust built-ins are implicit at version zero until the first
change. A new or imported profile starts at version one. Every update or
visibility change increments that row's version, even if an update
restores an older definition. Repeated visibility requests at the right
version are free. Hiding the last enabled profile fails. The existing
`disabled(rowid name)` table keeps exact names, including unmatched names
from the old store. Legacy visibility is applied on import. A list with
every name already disabled can be repaired with `show`.

- `provider_profiles.ktb` has columns `id version name command argc home usage_file usage_account`.
- `provider_args.ktb` has columns `id value`. The key is
  `64 * (profile_id - 1) + ordinal` for argument ordinals 1 through 64.
  Shortening a list deletes surplus arguments in the same transaction.
- Only empty schemas are installed before the first KTL1 commit, arguments
  first. Each is written, synced, renamed and directory synced. An interruption
  before commit leaves the built-ins effective. Ordinary `store DIR compact`
  checks the merged argument counts, keys and profile rows before replacing
  touched tables and retiring the log.

Names follow Rust's character rules and 48-byte bound. Duplicate checks
use Unicode lowercase including final sigma. Exact case is required for
lookup. There are 1 to 64 profiles and at most 64 arguments per profile.
Commands and arguments are at most 4096 bytes each. The collector label
is at most 128 bytes. The writer checks the 1 MiB Rust pretty serialization
budget by counting escaped bytes. No configuration document is persisted.
The wire input cap is 1 MiB plus five framing bytes. Import uses this same
write budget, so a compact legacy definition that expands past the Rust
write limit must be reduced first. The general store limits still apply.

## Evidence

[The Rust example](../../examples/store_reference_accounts.rs) creates a
fresh disposable store. `bin/guard kern/accounts/check --refresh` replaces
the [frozen answers](reference/profiles.out) intentionally. Use
`--check-rust` to compare without replacing them. The [native tests](check.py)
compare six snapshots and thirteen Rust errors. They also cover three
core import frames, hidden names, stale selections, Unicode duplicates,
argument resizing, exact size bounds, mode changes, preset safety and
three concurrent writer pairs with readers. Recovery tests cut six log
prefixes, damage a final record, inject an orphan argument and interrupt
eight empty schema installation steps and sixteen table and log compaction
steps. The tests replay through separate processes and compare compacted
images with Kern's independent log implementation. The [store check](../store/check)
includes the native tests.
