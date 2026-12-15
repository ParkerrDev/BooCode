# Provider profiles

The native profile manager stores ordered, nonsecret provider definitions in
the same Kern store as the picker visibility rows. It uses no profile
directory, account lookup or provider process. The [build](build.py)
combines the [store](../store/store.kn) with the validator, Unicode rules,
built-ins and record formatter from [core](../core/core.kn) and the
[branch planner](../core/branch.kn) for handoffs. It checks the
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
Writes take the exclusive lock through replay, validation, version checking
and sync. Commands with input read bounded stdin before locking. Profile
writes are silent. Thread assignment returns the destination thread.
Rejections return status 2 and a diagnostic on stderr.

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
| `codex-links` | All exact Codex profiles and their optional home paths |
| `link-codex NAME VERSION` | Set one Codex home from a framed UTF-8 path on stdin |
| `unlink-codex NAME VERSION` | Clear one Codex home without reading stdin |
| `selection THREAD` | Inspect the saved provider and the effect of choosing another one |
| `assign THREAD PROJECT VERSION PROVIDER PROFILE ACTION LAST REVISION NAME TARGET_VERSION COMMAND` | Save a provider default against the exact picker snapshot |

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

## Codex home links

`accounts DIR codex-links` takes no input and returns exactly one named
Kern text table on stdout, including the header and closing brace even
when there are no matches. For example, a hidden sixth profile can appear
immediately after the first.

```text
table codex_links {
id version name enabled home
1 0 "Codex" 1 ~
6 3 "Café 工作" 0 "/synthetic/雪 \"one\"\\two"
}
```

Every line ends in LF. Cells have a single ASCII space between them.
ID, version and enabled are decimal integers. Names and non-null homes
are always double-quoted UTF-8 strings with the store's JSON escaping.
Quote and backslash become `\"` and `\\`. Backspace, tab, LF, form feed and
CR use `\b`, `\t`, `\n`, `\f` and `\r`. Other ASCII controls below 32 use
lowercase `\u00xx`. Slashes and non-ASCII text remain literal. A bare
`~` means unlinked. The table includes all 0 to 64 definitions whose
command is exactly `codex`, including hidden rows (`enabled = 0`). IDs,
versions and order match `list`. The ID is only a list position.

* Pass the exact name and decimal version from that row as separate
  arguments. For `link-codex`, write one little-endian u32 byte count,
  then exactly that many UTF-8 bytes, then close stdin. Add no terminator,
  quoting or newline. The path must be absolute, 2 to 4095 bytes, with
  components of 1 to 255 bytes. Root alone, repeated or trailing slashes,
  `.` and `..` components, NUL, C0, DEL and C1 controls are rejected.
  Whitespace within a component, case and Unicode spelling are preserved.
* The caller obtains consent and supplies the authorized canonical path.
  The command never resolves, opens or creates that path. It checks
  every other exact Codex profile for a duplicate, including hidden ones.
  As with Rust path equality it skips redundant separators and single
  dots in legacy definitions. Only the caller can check symlinks, parent
  traversal in legacy data, filesystem aliases and ownership.
* `unlink-codex` clears the home without touching files. Either operation
  refuses a home change if `usage_file` or `usage_account` is set. Changing
  the home alone could associate an external reading with the wrong
  profile. Review such settings separately. Both operations require the
  current version even when unchanged. Setting the same unique home or
  clearing an absent one is a successful no-op.
* A change increments only that profile's version and writes the home
  under the existing exclusive lock in one synced KTL1 frame. The first
  write also materializes the implicit defaults. Arguments, visibility,
  saved choices, threads and history stay intact. Launcher policy is
  unchanged. A linked built-in no longer qualifies for the home-free
  preset until safely unlinked. No cache, sign-in or usage read occurs.
* Success is silent. On stale state or a lost reply, read `codex-links`
  again before acting. The write checks the exact version, command and
  bindings after replay. Invalid input and conflicts leave the log intact.
  The dedicated link checks do not change the general profile import and
  replacement formats. Existing ambiguous definitions can be inspected
  and an eligible duplicate can be unlinked explicitly.

## Desktop picker contract

Use the composed accounts binary for both calls. Neither reads stdin.
Keep integers as signed 64-bit values. Pass strings as individual arguments
with exact spelling and whitespace. Never run the command field.

1. Read `selection THREAD`. Its single row has columns
   `thread project version provider profile action last revision command enabled preset`.
   Keep the first eight fields in order. The provider is the saved name.
   The profile version, command and enabled bit reflect the current definition.
   Hidden names remain visible. A missing definition returns profile -1,
   command `~` and both bits zero. Version zero is valid for built-ins.
   The preset bit reports an enabled match for the store's original preset
   check. The launcher and turn checks still apply independently.
2. Read `picker` and retain the chosen row's **name, version, command**.
   The numeric profile ID is only a list position. Show the effect below
   before applying a change. An enabled custom definition may be saved even
   when its command cannot be resolved or run.
3. Pass the eight saved fields and the three chosen fields to `assign`.
   For example, an idle blank thread 61 in project 3 with the original
   Claude preset could select an added profile with
   `accounts DIR assign 61 3 0 Claude 0 1 0 0 'Café 工作' 1 codex`.
   Success returns one row, `thread version`. Open that destination and
   reread its selection. The store leaves pane layout alone.
4. On conflict, refresh both reads and ask the user to choose again.
   After lost output, inspect the original thread and branches before
   retrying. A stale selection cannot create another branch.

| Action | Effect of choosing another provider |
| --- | --- |
| 0 | Unavailable. Require an idle local root with no live turn or CI owner. An empty branch or a blank thread with children is also unavailable. |
| 1 | Update the blank thread in place. Clear model and effort, retaining speed as in [configure_model](../../src/model.rs). |
| 2 | Create a [handoff](../../src/handoff.rs) through the last saved message. Preserve the original thread and messages. Copy the folder, transcript, files, citations, prompt models and earlier transfers. Record the sender, sender model and recipient at the copy's end. |
| 3 | Retarget the last pending transfer in place. Choosing its sender hides the transfer and preserves the row for a later change. |

Handoffs clear model, effort and speed on the recipient. Explicitly choosing
the current provider on an eligible thread resets model and effort in place
without a handoff. No call selects a specific model, launches a process or
grants execution to a custom profile. Returning to a built-in requires
selecting its current enabled definition explicitly.

The thread version starts at zero. Each assignment advances it, including
on the original of a fork. A new recipient starts at one. The last message
ID is zero on a blank thread. Revision combines the thread context version
with error-message edit counts because handoffs copy errors too. Under one
lock the writer checks these fields, the project, saved name, current
profile version, action and requested profile name, version, command and
visibility. Changes to unrelated profiles do not invalidate the choice.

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
- `provider_choices.ktb` has columns `thread version`. It stores only the
  counter needed to detect competing forks and switches away and back.
  The saved name stays in `threads.provider`. The first assignment installs
  an empty schema durably, then publishes the version, thread and all
  handoff effects in one KTL1 frame. Standalone compaction recognizes it.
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

[Picker tests](selection_test.py) compare 15 tables with the
[frozen results](reference/selection.out) of an isolated
[Rust example](../../examples/store_reference_selection.rs), with and
without compaction after each call. Both Rust commands above also cover the
linkage probe. Cases include a Unicode profile, hidden choices, restoring a
built-in, a revised reply with a citation, an attached prompt, retargeting
and returning to the sender. Additional checks cover missing and updated
definitions, blocked execution, same-name resets, version exhaustion,
stale edits and appends, two writer races with readers, six torn prefixes,
corruption, a missing schema, four interrupted schema installation steps,
twelve interrupted blank assignment compaction steps and every rename
in a handoff compaction. Inspection skips attachment contents. A fork
requires all copy tables and must fit the existing 16 MiB transaction
and store memory limits. Desktop integration and custom execution remain
outside this command.

[Link tests](links_test.py) compare six [frozen snapshots](reference/links.out)
and a stale update with a [disposable Rust probe](links_reference.rs).
It uses `Store::configured`, `profiles` and `save_profile` with synthetic path
strings. It checks the importer’s path equality rule without running
discovery or reading homes. Versions, framing and selector safeguards
are native checks. Additional cases cover zero and 64 matches, quotes,
Unicode, legacy paths and duplicate repair, hidden rows, invalid frames
and components, the 4095-byte boundary, version exhaustion, six torn
prefixes, damaged data, compaction, unchanged history and two competing
writer pairs with readers. Run both commands under [Offline use](#offline-use)
to compare fresh Rust results and exercise the native implementation.
