# Local projects

Build with `source kern/env.sh` and `bin/guard python3 -B kern/projects/build.py /var/tmp/projects` from the checkout. The builder checks each insertion site in a private copy of the existing store. Use an existing trusted native workspace directory for DIR except with `init` and `init-blank`. No command migrates a store.

## Native commands

* `projects DIR check-format` checks the change log and up to 92 known
  table headers before opening a workspace. The 87 imported tables and
  five optional native tables (profiles, arguments, assignments,
  retry receipts and delivery tickets) share this check. Exit 0 has no output.
  Exit 2 reports one reason. The check takes a shared lock when one
  exists. It creates no files, even for an imported store with no lock.
  It requires a thread table, allows absent optional tables and accepts
  an incomplete first KTL1 header for the normal torn-write recovery path.
  It checks the KTB1 version, column count, ordered names and encoded
  types of each known table. A renamed, reordered or retyped column
  prevents opening even if the count stays the same. Newer numbered
  versions require an update. Columns with no non-null values carry no
  type. A new table in the [workspace namespace](../store/README.md#opening-an-existing-workspace)
  or an incompatible committed change also stops startup. A change of
  meaning within one type can pass. Readers verify rows and checksums on load.

  The [shared header reader](../store/store.kn) also runs for `create`, `open`,
  `plan-open`, `save-open` and `roots`. It runs before creating a missing
  lock and again under the store lock, before log replay or preview.
  The staged form still requires an existing lock. The original status
  2 and one-line diagnostic stay the same for interactive callers.
  [Draft sync](../sync/README.md#workspace-compatibility) uses the same
  schema list with its own service exit status. The
  [store](../store/README.md#opening-an-existing-workspace) checks all
  known headers even when a command reads only a subset of the tables.
* `projects DIR private-view /PRIVATE/DIR` checks the private directory
  or its existing parent before acquiring the write lock. Use a trusted
  stable directory outside the workspace. After `check-format`, the
  native desktop uses this command to open a private editing session.
  The worker reads or creates `sync-id` and returns 32 lowercase hex
  digits, LF and the saved `desktop-view` under the same lock. Discard
  all output on failure, even if a complete identity line arrived. The
  separate session task owns private file creation and slot reservation.
* `projects DIR init` creates a first workspace under a trusted existing parent. Use the same request and preview handshake as `open`, without thread arguments. The preview activates thread 1 in the first pane of project 1. The thread starts idle on Codex. No provider runs.
* `projects DIR init-blank [PRIVATE]` uses the same request and preview handshake as `init`. It previews a single blank pane for project 1 with no provider and activation 0. It records only project and folder rows. When PRIVATE is set, read the 32 lowercase hexadecimal digits of the workspace ID and a newline after acceptance. Require EOF and a successful worker exit. Use `blank-created PRIVATE EXPECTED32` for this first read so the worker can reject a replaced store before session setup. The first promotion creates thread 1. A cancellation byte of 0x00 exits successfully without publication.
* `projects DIR blank-created PRIVATE EXPECTED32` holds the directory open and requires the expected ID before returning the normal blank workspace reply.
* `projects DIR blank-providers` returns four bytes. IDs 1 through 4 stand for Claude, Codex, Grok and OpenCode. Zero pads unused positions. Enabled compatible presets follow the preferred provider in profile order. Clients must still check their own launch mappings.
* `projects DIR create` reads one request followed by EOF. It returns the new decimal project id and a newline. This matches the scope of Rust's Store::project.
* `projects DIR open [THREAD ...]` takes the current saved order, at most three thread ids. It adds the project, an idle Codex thread and the updated layout together. It requires an enabled default profile and starts no process for that profile. The answer is a little-endian u32 length and a desktop-view snapshot focused on the new thread. The caller must render it with the old handover and return byte 1 to commit. Keep the original renderer until the process exits successfully. On an uncertain save outcome reopen the workspace before retrying. EOF, refusal or death before acknowledgement leaves no project. The host must bound the preview lifetime because it holds the store lock.
* `projects DIR roots ID` verifies each saved path and device/inode using the store's no-follow directory walk. It returns a Slop table body with position, path and identity. It refuses imported projects.
* `projects DIR compact` checkpoints the native images. The shared store compactor accepts project and folder inserts too. For a log containing delivery tickets, use the composed desktop store or projects binary. Ordinary desktop reads and pane edits can replay the log directly.

A request contains two little-endian u32 byte lengths followed by UTF-8 name and folders. The name is at most 128 bytes before trimming. `open`, `init` and `init-blank` accept an omitted name and use the first folder's final component. Supply 1 to 32 absolute paths, one per line, with at most 4095 bytes each and 131072 bytes total. A single final newline is optional. Spaces in paths are literal. NUL, CR, blank lines, relative paths, the filesystem root and overlap with the workspace data directory are refused. The writer resolves only the supplied folders via Linux directory descriptors and procfs, checks duplicates after resolution and checks the spellings and identities again before publication. It never lists, initializes or writes a project folder. As with the store, this assumes a stable trusted data directory. Concurrent filesystem changes after the last check remain possible. Recheck identities before future use.

## First workspace

The [desktop](../desktop/README.md#local-workspace) uses this protocol for `window.py --new-workspace DIR`. Use `--workspace DIR` on subsequent launches. The workspace path is separate from the folder paths entered in the form.

For `init` and `init-blank`, supply a new absolute UTF-8 directory name, up to 4026 bytes to leave room for table filenames. Use ordinary components without links, repeated slashes, dot components or a trailing slash. The parent must exist and remain trusted throughout the operation. Like other native store commands, this assumes Linux with procfs and local filesystem locking and sync. Keep the workspace separate from the project roots. The task checks resolved roots, their identities and the destination before preview and again before creation. It holds the parent open across the preview and refuses a changed parent. The task never creates a missing parent or reuses an existing workspace, empty directory, file or dangling link.

Supply the optional absolute PRIVATE path to `init-blank` to validate the private recovery location before the preview and again on acceptance. Use a directory you own with mode 0700 or a missing leaf under an existing trusted parent. Choose a path outside the new workspace and all selected project folders. These checks resolve aliases but do not create the recovery directory or test whether later writes will succeed. Keep parent paths stable until the session opens.

The reply is a little-endian u32 byte count and that many desktop-view bytes. Keep stdin open. Render the preview, send the single byte 0x01 only on acceptance and wait for exit 0 before using DIR. EOF, a different byte or termination before acknowledgement leaves no directory. Multiple callers can preview the same name. Only one can win the exclusive directory creation. A rejected or uncertain attempt must never delete the destination.

The new directory uses mode 0700 and files use 0600, subject to umask. The winner creates and holds the store lock, syncs the parent, then installs 87 empty KTB1 images. Each image is written to an exclusive temporary file, synced, closed, renamed and synced in the new directory. After a final folder check, the same procedure publishes `log.ktl` with one complete transaction for all user rows. The compiler embeds only the names and ordered columns from [schemas.kn](schemas.kn). The standalone binary needs no previous store, import, Python or Rust. The ordinary `workspace-id` and `send-target` calls create recovery identity and ticket metadata on demand.

After acknowledgement, interruption can leave the name reserved with no files, a lock, some or all empty images and a private staging file. A staging file can contain part of a request. Readers ignore it. Until the log rename no project is committed. Between rename and the final directory sync a power failure can lose that name. On uncertain exit, check `desktop-view` and `roots 1` before proceeding. If incomplete, preserve the directory for inspection and choose a fresh destination. Initialization never resumes, repairs or cleans up an existing path. Keep other writers away until startup succeeds.

## Storage and limits

One KTL1 record inserts projects(id, name, roots, source) and ordered folder_identities(rowid, project, path, identity) rows. The roots text is the literal table name `folder_identities`. The ordered rows hold the paths, with no second serialized list. Source is null. Prior imported values remain unchanged. The [desktop](../desktop/README.md#new-local-project) opens the form with Ctrl+O. The [watcher](../watch/README.md) uses the first directory as the working directory and passes all verified folders in order. The standalone `begin` command returns one root and refuses a longer list. No cloning, remote sources, discovery or editing existing root lists.

The Rust desktop selects a blank target and its dialog takes one folder. The Metal desktop accepts multiple folders and stores blank panes privately. The legacy open command requires a free pane and adds an empty thread. The direct create command leaves panes and threads alone.

## Terminal project plans

The [terminal form](../terminal/README.md#start-a-workspace-or-add-a-project)
uses `plan-init` and `save-init` for a first workspace. In an existing
editor it calls `plan-open THREAD ...` and `save-open THREAD ...` with
the current saved order. Each takes the same name and folder packet as
`init`. Existing workspaces require a lock and workspace identity.

The planning task returns a binary preview and exits without publishing.
The saving task builds another preview under the same transaction rules.
The terminal compares every byte, including resolved paths, filesystem
identities, the new thread and the proposed transaction. Only then does
it send one byte with value 1. After that point, a missing success status
leaves the result uncertain. Reopen before attempting another operation.

All offsets and numbers are little-endian. Offset 0 holds the complete
length as u32. Project and thread IDs occupy offsets 4 and 12 as u64.
Offset 20 holds the display length as u32. Three u64 values at 24, 32
and 40 hold the directory inode and device numbers. For initialization
these describe the parent. For an existing workspace they describe the
store and are followed by 32 ASCII hex bytes identifying it. The display
text begins at 48 or 80, followed by the exact proposed transaction
payload. The terminal limits the preview to 350,000 bytes. The project
commands for desktop callers retain their existing response format.

## Checks

Run `TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true P3_VERIFY_GUARDED=1 bin/guard kern/projects/check` at the repository root. Without P3_VERIFY_GUARDED it uses the checked-in capture. The isolated Rust example freezes 12 positive and negative cases, including symlinks, order, duplicate paths, missing paths, files, multibyte byte limits and 0, 32 and 33 roots. The native suite uses disposable directories, independent Slop readers, a separately compiled unmodified store and actual process interruption. It checks malformed frames and tables, cancellation, stale pane order, alias redirection, directory replacement, every truncated prefix of a multi-table open, retries, complete corrupt records, and successive mixed old and checkpointed images. It simulates interruption at those boundaries without simulating hardware failure.

The same check runs competing acknowledged initializers, EOF, refusal, killed previews, late symlink substitution, parent and folder replacement, and write interruptions via Linux file size limits. It compares all empty KTB1 bytes to independently encoded imported schemas, replays the only transaction, checks the preview after restart, and exercises the desktop picker, send target, synthetic begin and finish, compaction and a second project. No windows or provider process are involved. With `P3_VERIFY_GUARDED=1` the check also rebuilds a disposable Rust store, imports it and compares all 87 schemas. To inspect the declaration list from the frozen Rust capture, run `bin/guard python3 -B kern/projects/schema.py kern/store/reference/store` after sourcing `kern/env.sh`.

### Open from a running desktop

The Metal desktop uses `editor-blank-locked WINDOW`. It waits for byte
82 after the writer obtains the store lock. It sends the project form,
provider and previous private view, receives the proposed project ID
and renders the replacement. Before acknowledging it, the desktop saves
a private claim. The writer receives the claim revision and random token
with the acknowledgment. `resolve-project` checks that token on restart.
A project can be registered without creating a thread or sending a prompt.

The first send uses a separate claim and the same lock handshake through
`promote-locked`. A lost reply can be checked with `resolve-blank`.
The desktop repeats a confirmed promotion with the original token to
sync the receipt before changing private editor ownership. A blank with
files keeps the original copy until the new editor is bound.

The older desktop command is `editor-open THREAD...` with the visible thread
IDs and the same name and folder packet as `open`. The desktop then sends
the workspace identity, physical pane numbers and private editor keys.
The writer validates the visible threads and slots under lock. It offers
a staged scene and waits for a one-byte acknowledgment. Only byte 1
commits. The desktop renders and validates the replacement before sending
that acknowledgment. On lost confirmation it requires a verified reload.
