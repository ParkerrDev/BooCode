# Local projects

Build with `source kern/env.sh` and `bin/guard python3 -B kern/projects/build.py /var/tmp/projects` from the checkout. The builder checks each insertion site in a private copy of the existing store. Use an existing trusted native workspace directory for DIR. This module doesn't initialize or migrate a store.

## Native commands

* `projects DIR create` reads one request followed by EOF. It returns the new decimal project id and a newline. This matches the scope of Rust's Store::project.
* `projects DIR open [THREAD ...]` takes the current saved order, at most three thread ids. It adds the project, an idle Codex thread and the updated layout together. It requires an enabled default profile and starts no process for that profile. The answer is a little-endian u32 length and a desktop-view snapshot focused on the new thread. The caller must render it with the old handover and return byte 1 to commit. Keep the original renderer until the process exits successfully. On an uncertain save outcome reopen the workspace before retrying. EOF, refusal or death before acknowledgement leaves no project. The host must bound the preview lifetime because it holds the store lock.
* `projects DIR roots ID` verifies each saved path and device/inode using the store's no-follow directory walk. It returns a Kern table body with position, path and identity. It refuses imported projects.
* `projects DIR compact` checkpoints the native images. Use this composed compactor for logs containing project creation. The unchanged general compactor refuses unfamiliar table operations. Ordinary desktop reads and pane edits can replay the log directly.

A request contains two little-endian u32 byte lengths followed by UTF-8 name and folders. The name is at most 128 bytes before trimming. Only open accepts an omitted name and uses the first folder's final component. Supply 1 to 32 absolute paths, one per line, with at most 4095 bytes each and 131072 bytes total. A single final newline is optional. Spaces in paths are literal. NUL, CR, blank lines, relative paths, the filesystem root and overlap with the workspace data directory are refused. The writer resolves only the supplied folders via Linux directory descriptors and procfs, checks duplicates after resolution and checks the spellings and identities again before publication. It never lists, initializes or writes a project folder. As with the store, this assumes a stable trusted data directory. Concurrent filesystem changes after the last check remain possible. Recheck identities before future use.

## Storage and limits

One KTL1 record inserts projects(id, name, roots, source) and ordered folder_identities(rowid, project, path, identity) rows. The roots text is the literal table name `folder_identities`. The ordered rows hold the paths, with no second serialized list. Source is null. Prior imported values remain unchanged. A later turn planner needs to support this reference and select a verified working directory before these projects can run turns. No cloning, remote sources, discovery, provider calls, or editing existing root lists.

The Rust desktop selects a blank target and its dialog takes one folder. The Kern desktop can submit multiple folders to match the Rust store. Saved native panes require a thread id, so opening adds an empty thread and refuses a full layout without evicting a draft. The direct create command leaves panes and threads alone.

## Checks

Run `TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true P3_VERIFY_GUARDED=1 bin/guard kern/projects/check` at the repository root. Without P3_VERIFY_GUARDED it uses the checked-in capture. The isolated Rust example freezes 12 positive and negative cases, including symlinks, order, duplicate paths, missing paths, files, multibyte byte limits and 0, 32 and 33 roots. The native suite uses disposable directories, independent Kern readers, a separately compiled unmodified store and actual process interruption. It checks malformed frames and tables, cancellation, stale pane order, alias redirection, directory replacement, every truncated prefix of a multi-table open, retries, complete corrupt records, and successive mixed old and checkpointed images. It simulates interruption at those boundaries without simulating hardware failure.
