# Core domain rules in Kern

The core rules cover thread links, model names, citations, send grace,
drafts, branches and the model catalog. `core.kn` shares text helpers across
29 rules. `core RULE` reads framed cases on standard input and writes framed
results. The suite checks 21,226 frozen cases, six window size checks and
55 negative controls. [Branch transactions](#branch-transactions) add 69
operations over native tables and separate controls.

## Pieces

| Rule | Rust source | Cases |
| --- | --- | --- |
| `pull_label` | `src/thread_link.rs` `pull_label` | 654 |
| `link_parse` | `src/thread_link.rs` `ThreadLink::parse`, `at_start` | 1,569 |
| `link_markdown` | `src/thread_link.rs` `ThreadLink::markdown`, `url` | 444 |
| `link_find` | `src/thread_link.rs` `find`, `labelled` | 3,045 |
| `case_table` | Rust's `char::to_uppercase` and `to_lowercase` for every code point | 1 (the whole table) |
| `model_name` | `src/names.rs` `model_name` | 2,698 |
| `short_name` | `src/names.rs` `short_name` | 5,584 |
| `local_prompt` | `src/send_grace.rs` `local_prompt` | 849 |
| `body_valid` | `src/store.rs` `validate` | 350 |
| `image_type` | `src/attachment_type.rs` `image_type` (raw bytes) | 906 |
| `palette` | `src/appearance.rs` `palette`, `parse` (raw theme file bytes) | 1,315 |
| `char_props` | Rust's `char::is_alphabetic`, `is_lowercase`, `is_uppercase`, `is_whitespace`, `is_numeric` for every code point | 1 (every run) |
| `model_key` | `src/interface.rs` `Interface::validate`, `valid_key`; `src/accounts.rs` `valid_name`; `src/model.rs` `valid_model_id` | 525 |
| `preset` | `src/interface.rs` `Interface::validate` presets, `valid_effort` | 21 |
| `pref_limits` | `src/interface.rs` `Interface::validate` collection limits | 12 |
| `quote_location` | `src/citation.rs` `Citation::validate` (location, hash and span; `src/work.rs` `valid_turn`) | 53 |
| `quote_prefix` | `src/citation.rs` `Citation::prefix` and `validate` (text checks, UTF-16 limits, the 128 KiB budget) | 594 |
| `providers_file` | `src/accounts.rs` `Store::configured`, `builtins`, `validate`; `src/accounts/usage.rs` `valid_id`: reading the old `providers.json` | 535 |
| `message_action` | `src/branches.rs` point, revise, branch and retry, `src/store.rs` title | 486 |
| `edit_trace` | `src/branches.rs` revise, undo and redo sequences | 69 |
| `snapshot_title` | `src/branches.rs` snapshot_branch | 52 |
| `send_grace` | `src/send_grace.rs` and the countdown decisions in `src/tui/hold.rs` | 326 |
| `draft_op` | `src/drafts/edit.rs` manage_drafts | 344 |
| `draft_sync` | `src/drafts.rs` import_drafts and merge | 386 |
| `draft_pages` | `src/drafts/edit.rs` list and `src/drafts.rs` draft_changes | 56 |
| `interface_import` | `src/interface.rs` read, Legacy and Store::interface | 68 |
| `interface_save` | `src/interface.rs` Interface::validate and Store::save_interface | 105 |
| `rewind` | `src/branches.rs` rewind_preview and rewind_checked | 154 |
| `interface_seed` | `src/interface.rs` Interface::import and Store::interface | 24 |

`kern/core/check` compiles `core.kn` with `--include "$KERN_TREE"` to load
Kern's Unicode case tables and seven character properties. The same
includes apply to the negative controls. Diagnostics use expanded lines.

A piece counts as ported when `check` passes every frozen case, including
malformed UTF-8, empty and oversized inputs.

## Conversation decisions

Rust at `bf27a81` supplies the reference. The generator creates its own
temporary workspace, seeds synthetic rows, invokes public Rust operations
and stops on unexpected storage errors. The product code stays in Rust.
No provider runs. The Kern task returns decisions and has no database.

- `message_action` receives the action, status, role, expected revision,
  prior prompt, old text, optional replacement, undo and redo heads,
  current revision and title. A dash stands for a missing prior prompt
  or revision. A replacement starts with `=`. Empty stack heads mean
  exhausted. The result records the new revision, redo flag and title
  or the fork action, prefix count, title and exact retry text. Cases
  cover live snapshots, stale editors, unchanged branches, 128 KiB
  prompts, 2 MiB replies and the first user's 72-scalar title. The
  transcript has at most one prior user message. Stack persistence,
  attachments and full transcript copies remain outside this rule.
- `edit_trace` follows one message through 16 actions. The Rust
  generator reads back the revision, edited and redo flags, body and
  title after each attempt. The commands `undo`, `redo` and `stale` are
  reserved in this fixture. Other fields are proposed text. The 51
  complete traces exercise all three roles. Another 18 cases corrupt
  one UTF-8 field at a time.
- `rewind` compares the latest local request's 96-scalar preview,
  retained prefix count and title or exact rejection, and both stop
  flags afterward. It checks prompt, turn and revision independently.
  The tail can be the prompt, its saved reply, an unrelated error or
  a later user message. The fixture varies live turn identity, permission
  and stopping state without running an agent.
- `snapshot_title` checks empty sources and folder, project and identity
  constraints. Combined titles stop at 96 scalars even inside the separator.
- `send_grace` takes text, attachment count, event and elapsed milliseconds.
  The generator uses Rust validation, local command detection and
  `SEND_GRACE` with a simulated clock. It projects one event on a pending
  send, including escape, second submit, closed desk and deadline ticks.
  It also checks recovered drafts at 131,072 and 131,073 bytes.
  It does not run the TUI, save a session, arm a real timer or dispatch.

## Draft decisions

- `draft_op` projects one operation with zero or one live save and an
  optional undo. The inputs describe current text, undo kind, prior
  text, seconds until expiry, target, replacement and list cursor.
  The ids `live` and `retired` stand in for random keys. Outputs include
  undo availability, sequence numbers and byte-exact visible text.
  Tests distinguish expiry at zero, repeated saves, stale targets,
  invalid edits, forgetting and undoing edits versus removals.
- `draft_sync` starts with at most one known row and two mapped projects.
  Its header and up to 33 groups each use five fields (cursor or
  sequence, project, id, tagged body and family). An empty sequence ends
  the page. Each new Kern record points into this input. Rejecting a page
  discards all pending records. The check compares the returned cursor
  or error and all committed rows, including tombstones, after each case.
  It covers 32 changes, 384 KiB of text, malformed hex, replay,
  family upgrades, conflicting parents, ownership, deletion and rollback.
  The Rust wire decoder constructs private Change fields in the fixture.
  Project hashing, project discovery and persistent undo are host work.
- `draft_pages` compares selected sequence numbers for up to 34 rows.
  A local page lists 16 live saves newest first. A peer batch includes
  removals, takes 32 changes oldest first and stops at 384 KiB. A live
  sibling on a different page still sets the parallel flag.

## Interface preferences

`Interface` holds the revision and six display flags. `ModelChoice`
holds provider, model and optional effort slices. An index keeps
favorites, hidden and custom keys in Rust tuple order without repeats.
Order and preset rows preserve duplicates. Each collection has room for
its largest valid size plus at least one excess row to detect overflow.

- `interface_import` takes a window marker or a stored revision plus the
  old JSON body. It checks required and duplicate members, ignored
  window state, boolean and width types, string pairs and preset fields.
  Serde decoding errors become `Invalid JSON`. Validation errors retain
  their original text. Named objects up to the Rust session limit of
  16 MiB and an empty window array are supported. Positional struct
  encodings remain outside the reader. `reference/window-limits.txt`
  stores a template, byte counts and Rust outcomes. The checks generate
  an ignored draft above 1 MiB, at 16 MiB and one byte over 16 MiB for
  both window import and initial seeding.
- `interface_seed` projects one initial import into an existing window
  configuration. It takes the old window, three optional display flags
  and four lists of pairs from already decoded T3 preferences. The sets
  inspect their first 256 inputs. Order takes its first 256 valid keys.
  Tests cover existing favorites, hidden precedence, retained display
  flags and the marker that prevents a second import.
- `interface_save` takes current and expected revisions and two canonical
  fixture values. The fixture adapter renders six bits followed by
  tagged rows with byte-counted fields. It exists only for comparison.
  The rule checks stale edits before accepting the proposal, handles
  no-op saves and rejects revision overflow. The Rust generator reads
  the result back after both accepted and rejected writes. Kern runs
  in memory. Persistent settings, sync receipts and concurrent database
  access remain outside the core task.

## Branch transactions

[branch.kn](branch.kn) implements the branch writes from `src/branches.rs`
and the associated metadata copies from `src/handoff.rs`. Its input is a
locked view of 19 native tables. Its output is one pending transaction and
a dispatch result. [branch_driver.kn](branch_driver.kn) is a read-only test
host. It has no lock, append, compaction or provider code.

### Store interface

Include `branch_state.kn` before the native reader globals. Include
`branch.kn` after the native write, keys and row helpers and the host's
`side(n)`. The latter loads the table named in `want[0..n)` with all
committed changes applied by first-column key. Use the Unicode
`text/props/white_space.kn` include once at file scope. The checker stages
these includes in one private temporary root.

For a fresh task, place any request text in `arena`, advance `arena_used`
past it and take the store's exclusive lock with `begin_write()`. Call
`br_plan(verb,target_id,expected_v,other,option_bit,off,n)` once. All
arguments are signed integers. Text is the UTF-8 slice at `off` with byte
length `n`. A length of -1 means absent. Use zero for unused numbers.

| Verb | Target | Expected version | Other | Option bit | Text |
| --- | --- | --- | --- | --- | --- |
| 0 fork | Message | Message version | | Check version | Optional edit |
| 1 retry | Message | Message version | | Check version | Optional replacement |
| 2 snapshot | Thread | | Second thread | Include second | Absent |
| 3 rewind | Thread | | | | Current turn |
| 4 checked rewind | Thread | Context revision | Prompt ID | May stop | Previewed turn |

A rejection ends the task before publication. On success, call
`tx_commit()` once under the same lock. Only after it succeeds, return
`br_thread` and, for retry, the prompt at `br_prompt` of length
`br_prompt_n` and the first `br_count` row indices in `br_files`.
Those rows in `br_attachments` contain the original token, name, MIME and
byte count in columns 2 through 5. Copy them before releasing the arena.
Rewind callers can load the new thread by its ID. A live rewind changes
both stop flags in the same transaction as the copy. Dispatch remains a
separate action. The [branch-enabled CLI](../branch/README.md) runs
this sequence through the store's exclusive lock and durable append.
Its check compares fresh `threads` and `messages` output with Rust reads
after each successful write.

### Comparisons and limits

The Rust example edits and undoes messages, then runs 69 calls against one
disposable workspace. It checkpoints after each success and checks the
database change counter after each rejection. `freeze_branches.py` reads
those temporary images using the column layouts from the store fixtures.
It checks that the other tables stay unchanged. Only the starting KTB1
tables, the expected KTL1 changes, calls, results and Rust readbacks are
kept in `reference/branches`. Citation cells preserve their imported text
and original source coordinates. No new quote encoding is introduced.

`branches.py` checks all 32 successful transactions and 37 exact errors
twice. One run replays the actual log from the previous call. The other
writes fresh table images after each success. The checker requires the
returned ID, prompt and ordered file descriptors, one complete checksummed
record with each key changed once, every changed cell and the entire
resulting table state. Rejections must emit zero output bytes and exit 2.
Cases cover interleaved and 64-bit IDs, forks of edited forks, a child
with frozen handoff revisions, stale versions, mismatched folders and
projects, two-source order, running turns, stop permission, 100 and 101
retry files, null and empty blobs, and nullable transfer details.
Fifteen further controls exercise corrupt layouts, competing changes,
ID exhaustion, invalid text, request bounds and an incomplete input log.
Another check replaces and removes metadata in the replayed state.
Two edits exercise the exact 128 KiB prompt and 2 MiB reply limits.

The planner assumes imported store invariants, including positive generated
IDs, valid foreign keys and unique sources. It reserves the new thread's
`fork:<thread>:` namespace and fails on exhaustion or collision. Prefix
copies assign attachment IDs in message and binary source order, matching
the observed SQLite index scan. Retry uses attachment ID order. This order
should be rechecked if the Rust query plan changes. The native reader's
160 MiB arena holds the request, log, table images and pending record.
The writer permits 65,536 changes and a 16 MiB payload per transaction.
There is no split write for larger histories. This check covers committed
snapshots and in-memory planning. It does not run a provider or simulate
a crash during a store append.

## Reference cases

`examples/kern_core_reference` (a Rust example in this repository) freezes
the reference. For each text rule it writes `reference/NAME.in`, `NAME.out` and
`NAME.jsonl` (the same pairs, readable). Regenerate only when the Rust rule
changes on purpose:

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
work=$(mktemp -d /var/tmp/p3-core.XXXXXXXX)
bin/guard rustfmt --edition 2024 --check examples/kern_core_reference/main.rs
bin/guard cargo test --locked --offline --test drafts --test interface
bin/guard cargo test --locked --offline --test workspace -- branches_survive redo_is_persistent rewind_keeps_the_original rewind_preview_expires
bin/guard cargo clippy --locked --offline --example kern_core_reference -- -D warnings
bin/guard cargo run --locked --offline --example kern_core_reference -- "$work/core"
bin/guard diff -qr kern/core/reference "$work/core"
bin/guard kern/core/check
```

The two legacy window rules accept a 32 MiB batch so headers, seeds
and a full 16 MiB session fit. A separate 16 MiB is reserved for
decoded bytes. Other rules accept less than 16 MiB of framed input.
The original branch comparison on x86-64 Linux used Rust product revision
`e293f08` with locked dependencies and the shared Kern working tree at
`4074c5e`. The compiler SHA-256 before and after the run was
`7be16ae267ed7dc0f0d1da24fab3a3330b05f3c85dfe757afeb2c9cceb0100f5`.
All four selected workspace tests passed. The fresh example output
matched every fixture. The earlier run also passed the draft and
interface tests. The repository inventory passed with
`bin/guard python3 -B tests/boundaries.py`.
The check compares exact output, exit status and stderr.
`controls.py` then builds deliberate mistakes.
Each must run normally and change at least one framed answer. Controls
cover title length, CRLF, stale and running edits, revision stacks, reply
size, retry restrictions, merged titles, withdrawal and deadline equality.
They also test redo truncation, rewind flags, draft expiry, page size,
rollback, family conflict, set order, import precedence and revision checks.

Most rules take text. `image_type` and `palette` take raw bytes, as the Rust
code does, so their fields are never tagged `!`; `palette` checks UTF-8
itself, as Rust's `read_to_string` does. The example compiles
`src/attachment_type.rs` itself through `#[path]`, since the module is
private, and runs again with a private, empty `XDG_STATE_HOME` so the palette
cases write their own theme file and never read the user's.

Framing: a case is a fixed number of fields, each a little-endian u32 length
and its bytes. A result is one field whose first byte is a tag: `=` a value,
`-` none, `!` a field that is not UTF-8. Rust rejects such a field at the
`&str` boundary before the rule runs, so the Kern piece must reject it too.

## Text in Kern: findings

First experiment: `pull_label` written as task code over byte buffers. It
passed all 654 cases on its first build, and two mutants (a narrowed digit
range, a missing surrogate check) each fail the check.

- Decision: text in Kern is task code over UTF-8 byte slices, with
  general byte operations as built-ins. No separate text type is needed
  for these rules. The missing piece was validation, now the `utf8`
  built-in. Kern's `docs/text.md` describes the shared form, which also
  serves table text cells and decoded JSON strings (arena bytes, start and
  length words, null as length -1).
- Task code over byte buffers is enough for the rule itself: `rfindbyte`,
  byte loops, `put` and `copybytes` cover it in 25 lines.
- About 70 of its 100 lines are not the rule: reading the stream, framing and
  UTF-8 validation. The combined task shares this code across rules.
- Procedures take only numbers, so text helpers name their buffer directly.
  One input arena plus slices (offset, length) works for read-only text.
- `is(b,n,"literal")` compares only at offset 0. Rules that compare a slice
  in the middle of a buffer with a literal (aliases, prefixes) need a copy
  first: `cmpbytes(inp,s,lit,0,put(lit,0,"claude-"))` writes the literal to
  a scratch buffer and uses its length in one expression.
- Model names capitalize with Rust's full Unicode uppercase, where one
  character can become two or three. `case_table` pins Kern's tables
  against Rust's own mapping for all 1,114,112 code points, byte for byte;
  `model_name` adds slugs whose first letter uppercases to one, two or
  three characters of every UTF-8 length.
- Word lists (the 29 variant words of `short_name`) are one buffer of
  space-separated words; a word is a member when `findbytes` finds it with a
  space on each side. That works because words never hold spaces.
- Provider names accept any Unicode letter or number (`is_alphanumeric`),
  so Kern gained the Unicode 17 properties Rust's `char` methods use.
  `char_props` pins all five against Rust for every code point, and
  White_Space in `core.kn` now comes from Kern's `is_white_space`.
- Settings: `providers_file` reads the `providers.json` users already have
  into Kern `Profile` records with Kern's `json` (Kern `0219c46`, the
  provider agent's, which keeps strings in the shared text form), then
  applies P3's validation. Serde is stricter than `json` in four ways the
  reader checks with a scanner over the accepted source: unknown members,
  duplicate members (`json` keeps the last), `"args": null` (indistinct
  from a missing `args` in the record) and a top-level object. Arrays of
  strings have no record shape, so each argument is decoded alone. The
  built-in profiles are emitted from literals whose lengths `put` counts.
- Provider names must be unique after Rust's `str::to_lowercase`, which
  applies Final_Sigma, so Kern gained Cased and Case_Ignorable (Kern
  `4029d34`).
- The preference rules are the pure half of P3's interface settings,
  which live as JSON in the store (`interface.body`, with a legacy window
  form). The legacy reader checks the outer document with `json` and
  decodes each pair using the same string helper as `providers_file`.
- Quotes are the first rule that builds a long prompt: `quote_prefix`
  writes the prefix straight into the output and rolls back to an error
  on the budget check, as Rust drops its partial `String`. UTF-16 lengths
  are a byte count: every lead byte is one unit and a four-byte lead is
  two.
- Rust parses quote numbers as `i64` and spans as `usize`. The cases stay
  within `i64`; a span above that is a parse failure in Kern and a
  validation failure in Rust, and both reject it.
- Two Kern rules cost debugging time: strings have no escapes (`"\n"` is a
  backslash and an `n`; use `chr(10)`), and a procedure called as a
  statement must return 0, or the task stops with only "task failed (I/O,
  range or overflow)".
- The three built-in palettes are a native Kern `table` converted from the
  constants in `src/appearance.rs`, so a palette is a row number.
- Theme files are read line by line with `findbyte`; Unicode `trim` on keys
  and ASCII white space splitting on values are separate helpers, as in
  Rust, and the references tell them apart.
- Mutants: every limit (32 parts, 32 pieces, 32 dotted parts, 96
  characters, 25-byte vendors, 12-byte variant words), each family and
  alias, and the third uppercase character fails the check when changed.
  Two surviving mutants are equivalent: a single trailing letter is never a
  version whether stripped or not, and no uppercase is U+07FF or U+FFFF.

## Kern gaps

| Gap | Status |
| --- | --- |
| No UTF-8 validation primitive; each program carried a hand-written decoder | closed by Kern `31b2dc6` (`utf8`, docs/text.md) |
| No Unicode case mapping | closed by Kern `639c03f` (`text/case.kn`, Unicode 17, the version Rust 1.99 uses) |
| No Unicode character properties (alphabetic, numeric, case, white space) | closed by Kern `f503df4` and `4029d34` (`text/props`, Unicode 17) |
| Every pure helper must be called from the task (E16), so a file of helpers cannot be shared unless a program uses all of them | open: one property per file |
| A pure function that reads a table at a searched row exceeds the verifier's capacity (E01) for tables of a few hundred rows | open: properties compile to comparison trees instead |
| JSON into records cannot reject unknown or duplicate members, tell null from absent for arrays, or decode arrays of strings (Kern's `json`, owned by the provider agent) | open: worked around with a scanner in `providers_file` |
| JSON operations build only for x86-64 (AArch64 gives E09) | open |
| No code sharing between Kern files | closed by Kern `364b3e3`. The program imports its Unicode helpers directly |
| Literal comparison only at offset 0 | open: worked around with a prefix buffer and `cmpbytes` |
| A procedure called as a statement that returns nonzero stops the task with the generic "I/O, range or overflow" message, which does not name the call | open |
| `len`, `open`, `close`, `ordered` and `bytes` are reserved in tasks and report only "E03 expected a name" | open |
