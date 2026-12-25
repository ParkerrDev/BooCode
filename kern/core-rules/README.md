# Core domain rules in Kern

> A second port of the core rules, beside [core](../core). Merged from `t3/port-core-domain-rules`. `rust/` holds the code that
> recorded its references. It is kept to read and is not built.

The pure rules of P3 Code (no I/O): thread links, model names, citations,
send grace, drafts, branches and the model catalog. They live in one Kern
program, `core.kn`, so the text helpers are shared. `core RULE` reads framed
cases on standard input and writes framed results, so one build checks
thousands of cases.

## Pieces

| Rule | Rust source | Cases |
| --- | --- | --- |
| `pull_label` | `src/thread_link.rs` `pull_label` | 654 |
| `link_parse` | `src/thread_link.rs` `ThreadLink::parse`, `at_start` | 1,569 |
| `link_markdown` | `src/thread_link.rs` `ThreadLink::markdown`, `url` | 444 |
| `link_find` | `src/thread_link.rs` `find`, `labelled` | 3,045 |
| `case_table` | Rust's `char::to_uppercase` and `to_lowercase` for every code point | 1 (the whole table) |
| `model_name` | `src/names.rs` `model_name` | 2,670 |
| `short_name` | `src/names.rs` `short_name` | 5,524 |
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
| `providers_file` | `src/accounts.rs` `Store::configured`, `builtins`, `validate`; `src/accounts/usage.rs` `valid_id`: reading the old `providers.json` | 547 |
| `model_args` | `src/model.rs` `Profile::apply_model`, `apply_effort`, `apply_speed`, applied in turn order | 6,343 |
| `interface_read` | `src/interface.rs` `read` (serde into `Interface`, then `Interface::validate`) and the body `write` stores | 737 |
| `draft_sync` | `src/drafts.rs` `Store::import_drafts`, `merge`, `eligible` and `Store::draft_changes`: draft sync pages between devices | 541 |
| `draft_wait` | `src/session/drafts.rs` `DraftSave` (`record`, `remaining`, `failed`, `saved`): when a private draft save runs after typing | 1,525 |
| `legacy_interface` | `src/interface.rs` `Store::interface` with nothing saved: the old window file `desktop-1.json` (`Legacy`, `WindowModels`, `LegacyDisplay`) through `src/session.rs` `read` | 474 |
| `message_edit` | `src/branches.rs` `revise`, `point`; `src/store.rs` `Store::edit`, `undo`, `redo`, `revise_if_unchanged` and the title an edit of the first message sets | 519 |
| `draft_manage` | `src/drafts/edit.rs` `Store::manage_drafts` (`list`, `save`, `revise`, `remove`, `insert`, `undo`, `forget`): editing a project's drafts with one undo per project | 651 |
| `branch_start` | `src/branches.rs` `Store::branch` (`point`, `retry`, `create`, `copy_prefix`, the edit of the copied message), `Store::snapshot_branch` and `Store::branches`, with `Store::edit` before them: forks, resends, regenerates and merged snapshots | 658 |

`kern/core/check` builds `core.kn` with `--include "$KERN_TREE"`, so its
`include` lines bring in Kern's `text/case.kn` (the Unicode case tables)
and the seven `text/props/*.kn` property functions from the Kern
checkout, then compares every rule. Build errors name the file and line
the text was written in.

A piece counts as ported when `check` passes every frozen case, including
malformed UTF-8, empty and oversized inputs.

## Reference cases

`examples/kern_core_reference` (a Rust example in this repository) freezes
the reference. For each piece it writes `reference/NAME.in`, `NAME.out` and
`NAME.jsonl` (the same pairs, readable). Regenerate only when the Rust rule
changes on purpose:

```sh
cargo run --example kern_core_reference -- kern/core/reference
```

Most rules take text. `image_type` and `palette` take raw bytes, as the Rust
code does, so their fields are never tagged `!`; `palette` checks UTF-8
itself, as Rust's `read_to_string` does. The example compiles
`src/attachment_type.rs` itself through `#[path]`, since the module is
private, and runs again with a private, empty `XDG_STATE_HOME` so the palette
cases write their own theme file and never read the user's.

`model_args` needs `apply_model`, `apply_effort` and `apply_speed`, which are
crate-private and change a profile's arguments that only a spawned provider
sees. The example compiles the real `src/model.rs` through `#[path]`, with
`shim.rs` standing in for the crate items it names (`Profile`, `check`, the
store, which those rules never touch). Generation stops unless that copy
agrees with the crate's public `Profile::accepts_model` and `accepts_speed`
on every case. The fields are the command, the arguments (each ended by a
NUL byte), the model and effort (`-` to skip, `=` and a value) and fast
(`0` or `1`); the result is the final arguments or the first error.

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
  UTF-8 validation. Every piece repeated them while Kern had no way to share
  code between files; one program for all rules removed the repeats, and
  Kern's `include` (Kern `364b3e32`) now brings in Kern's own text files.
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
  Since Kern `e02f0a54`, `json` returns the element count even past the
  rows it holds; a file of more than 65,536 elements is answered
  "Invalid JSON" without reading them, since in 1 MiB some element must
  be shorter than the shortest profile. Cases at 65,535 to 349,000
  elements pin it.
- Provider names must be unique after Rust's `str::to_lowercase`, which
  applies Final_Sigma, so Kern gained Cased and Case_Ignorable (Kern
  `4029d34`).
- `interface_read` reads the interface settings the store keeps as JSON
  (`interface.body`) into Kern words and arena text, and writes the body
  Rust would store. Serde accepts more than the canonical form, and the
  cases pin each: every struct as an object or as a positional array
  (missing trailing fields take their defaults where Rust has them), a
  unit variant as `"Full"` or `{"Full":null}`, escaped member names, and
  sets that sort and drop repeats before the size limits count them.
  Rust's error adds serde's detail after "Invalid JSON"; the reference
  keeps only that prefix.
- Kern's `json` checks the whole body as member `v` of a wrapper object:
  an object or array value is copied into the text arena, so the check
  compares its length with the trimmed body, which rejects trailing
  content. Model keys (pairs of strings) have no record shape, so the
  scanner reads them and decodes each string alone. Sets sort with a
  bottom-up merge sort over word indexes and `cmpbytes`, which orders
  bytes as Rust orders `String`.
- `legacy_interface` reads the old window file users already have,
  `desktop-1.json`, which seeds the settings when the store has none. Its
  structs skip unknown names and default every field, and the model
  preferences are flattened beside `imported_t3`: serde then takes them
  only as an object, still rejects repeated known names and ignores
  unknown ones. The reference runs the public `Store::interface` on a
  fresh private store per case, so the T3 import it may add never
  applies (no T3 configuration is stored); that import belongs to the
  store slice. A file over 16 MiB is refused by Rust before reading and
  past Kern's 4 MiB capacity, so neither size is in the cases.
- Capacities: a body of at most 4 MiB, 524,288 model keys (more than a
  4 MiB body can hold) and an arena of twice the body after the input.
  Past them the task fails with a message rather than answering. One
  mutant survives and is equivalent: the merge taking the right run on
  ties, since equal keys are dropped.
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
- `model_args` keeps no argument list: it scans the field for each check,
  finds where turn flags go (the first `-` or `--`, which no added
  argument can be) and writes the arguments around the added ones. A model
  ID is the one added argument a later check can see: `service_tier` and
  `model_reasoning_effort` are valid model IDs, and the cases include
  both. One mutant survives and is equivalent: an empty provider before
  the `/` of an OpenCode model, which a valid model ID can never have.
- `draft_sync` keeps the merge rules of draft sync: a page is checked
  whole (cursor, size, every shared project known here), each change in
  order (sequence, id, project, body, the 384 KiB budget, family), and a
  failed page rolls back. Removal wins over any older copy, equal text
  may gain a family once, and other differences are conflicts. The
  reference runs the public `import_drafts` and `draft_changes` on a
  fresh private store per case whose projects have fixed names; scripts
  name projects by alias, so Kern never needs the BLAKE3 keys. Kern
  holds the rows in words with SQLite's behavior the reference shows: a
  replaced draft gets the next AUTOINCREMENT number, and its family row
  goes with it (the foreign key cascades on REPLACE), and a rollback
  restores the counter. Writing those rows to the database is the store
  slice's work.
- `draft_wait` is a small clock rule: typing waits 400 ms for a pause
  but never more than 2 s from the first keystroke, and a failed save
  waits 5 s. The example includes `src/session/drafts.rs` with
  `include!` inside its own module, so its private clock-taking
  functions run with chosen instants; `failed` reads the clock, so the
  driver sets its state to a retry at the chosen time instead. Times are
  nanoseconds below 2^63, so Kern words hold them.
- `message_edit` keeps the edit, undo and redo rules: a running thread
  refuses changes, a body is checked against its role's limit (2 MiB for
  a reply, 131,072 bytes otherwise, no NUL, not blank), an edit pushes
  the old text on the undo stack and clears redo, undo and redo move text
  between the two stacks, the version counts each change of text, and a
  revision at a stale version is refused. Editing the first user message
  sets the title: the first line of the trimmed body (a carriage return
  before its line feed dropped), at most 72 characters. Only provider
  turns add messages, so the reference inserts three with SQL into a
  fresh private store per case, registering the store's `reusable` SQL
  function through the public `validate_body`. One mutant survives and
  is equivalent: counting a version even when the text is unchanged,
  since an undone or redone text always differs from the current one.
- `draft_manage` edits a project's drafts as `manage_drafts`
  does: save skips a body the project already holds, an edit or removal
  replaces the draft (a removal row with the next sequence number) and
  keeps the project's one undo, which names the old draft, its text and
  family and any replacement; undo removes the replacement and brings the
  text back as a new draft of the same family. A page lists at most 16
  drafts below a cursor, each flagged when another draft of the project
  shares its family; a draft only has a family row once an edit or a
  sync gave it one, so a seeded draft whose family is another's id is
  not that draft's sibling. Seeds go in with SQL, unchecked, so undo can
  meet a body `validate` refuses and the whole operation rolls back.
  Drafts are named by the order they were made in, since their ids are
  random. The ten minute undo is not a clock in Kern: the cases expire it
  by SQL (`T`), and every operation deletes expired undo first, so an
  expired undo is the same as none. Three mutants survive and are
  equivalent: the cascade that drops an undo when its replacement is
  removed (an edit or undo then replaces or forgets that undo anyway),
  removals in the save check (a valid body is never empty) and the
  absent family test written with `&&`.
- `read_int` counts digits down from zero, as Rust does, so it reads
  the most negative i64 (a draft cursor the cases use).
- `branch_start` forks a conversation: a branch copies the messages up
  to the chosen one (a running thread may be copied, not edited), a
  resend runs a user message (or its replacement) again, and a
  regenerate runs the user message before a reply or an error message,
  copying the messages before that prompt. The prompt must pass
  `validate` and `local_prompt` (shared as `is_local`). A branch with a
  different replacement edits the copy with the role's limit, so the
  copied first user message renames the new thread, and a failed edit
  rolls the whole branch back. Message and thread ids are global and
  rowids, so the Kern rows are indexed by them. The listing is
  `branches(1, 0)`: thread 1 and the branches whose root it is, so the
  root a branch of a branch inherits shows. Copies of attachments,
  citations and provider transfers are the store slice's: the fixture
  has none. `snapshot_branch` copies a whole thread and, merging a
  second thread of the same project and folder, appends its messages
  and names the branch "A + B", cut to 96 characters. That title is new
  text, so Kern writes it into the input buffer past the input and keeps
  it as a slice like every other title. A thread may be merged into its
  own snapshot when the second id is the one the snapshot takes; SQLite
  then copies its rows once, and so does Kern. The cases put threads in
  both projects, though not in folders (the folder check is the same
  comparison). Two mutants survive and are equivalent: a thread's first
  user message is already a user message, and the copy loop's bound,
  since copies get ids past the cutoff.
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
| JSON into records cannot reject unknown or duplicate members, tell null from absent for arrays, or decode arrays of strings (Kern's `json`, owned by the provider agent) | null from absent closed by Kern `e02f0a54` (a `present` field); the rest open, worked around with a scanner in `providers_file` and `interface_read` |
| JSON operations build only for x86-64 (AArch64 gives E09) | open |
| No code sharing between Kern files | closed by Kern `364b3e32` (`include` with `--include DIR`); `check` includes Kern's text files instead of joining them with `cat` |
| Literal comparison only at offset 0 | open: worked around with a prefix buffer and `cmpbytes` |
| A procedure called as a statement that returns nonzero stops the task with the generic "I/O, range or overflow" message, which does not name the call | open |
| `len`, `open`, `close`, `arg` and `bytes` are reserved in tasks and report only "E03 expected a name" | open |
| A local that shadows a global or procedure reports "E15 duplicate name or shadowing" without the name or the first declaration (hit with `slot`, `back`, `count`, `sp`, `depth`, `known`, `pe`) | open |
