# Offline project draft exchange

The native task exchanges only text explicitly saved with [project drafts](../store/README.md#explicit-project-drafts). The workspace commands open one trusted native workspace or a pair of them. It has no network, discovery, installation, home lookup, provider or editor integration. It reads the workspace log and decodes projects, project_drafts and draft_families. Other known workspace tables, including local undo, contribute only their five header bytes. Private editor recovery and queue files stay closed. It never sends paths, local project numbers, messages, attachments or undo text. A removed save travels as a tombstone.

For two accessible local workspaces use [checkpointed pairs](#checkpointed-offline-draft-exchange) and [a private caller pin](#private-caller-pin). The native host holds the independent generation across restarts. Callers with their own durable evidence can still [run both directions](#run-both-directions) directly. The commands below retain their original caller-managed protocol.

Build from the repository root with a private temporary directory.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
source kern/env.sh
work=$(mktemp -d /var/tmp/draft-peer.XXXXXXXX)
bin/guard python3 -B kern/sync/build.py "$work/sync"
```

[build.py](build.py) composes the real [store](../store/store.kn) with the [core](../core/core.kn) immutable merge procedures. Core sees numeric local owners, exact byte slices and negative lengths for absence. At most 32 changes and 32 prior versions enter its tentative log. The binary has the commands below and the paired commands and needs no Python or Rust at runtime.

## Workspace compatibility

On **exit 78**, stop and update P3 Code or check that the intended
workspace was selected. Do not retry automatically. The command writes
one diagnostic to stderr and no reply. It leaves the workspaces, caller
pin and pair checkpoints intact. Use `RestartPreventExitStatus=78` in
a service that runs the native executable. A wrapper must propagate
the status. No unit or schedule is installed by this command.

* The [shared reader](../store/store.kn) checks the four-byte
  change log version and the version, width, names and encoded types of each
  present table in the 87 imported and five optional schemas. A first
  torn prefix of KTL1 is left to the log recovery logic. The build checks
  names against [the imported list](../projects/schemas.kn). Renaming,
  reordering or changing the type of a column stops exchange with status
  78 before either workspace is changed. A new table in the
  [workspace namespace](../store/README.md#opening-an-existing-workspace)
  also stops a full scan. Committed changes to unknown tables, changes
  to key length, width or type and complete checksum-valid frames with
  unreadable payloads stop exchange before either side can publish.
* [Single-store commands](format.kn) check before creating a missing
  lock and again after locking. Read-only commands on directories
  without a thread table need only the three shared table headers and
  the log. Writes scan all present known headers. Paired operations
  require a thread table and hold both locks during the checks.
* The same status applies to a newer or incompatible header on either
  checkpoint copy, either proof or the selected caller pin. A pin is
  local to its caller. Manual pair operations have no access to it.
  `rescan` checks the column names, order and types of present pair
  files before replacing them. It can still repair missing files and
  divergent positions. Keep the originals and recover damaged files
  from a verified copy before retrying a rejected rescan.
* Exit 2 still covers a busy pair, unsafe file types, corrupted data
  and layout failures found only during row decoding. Check the
  diagnostic before retrying. Header checks cannot distinguish
  changes to empty or all-null column types, changes in meaning within
  one type or unused files outside the table namespace. Only decoded
  tables get full layout checks.

## Choosing projects

Rust identifies a project by the lowercase BLAKE3 hex digest of its exact UTF-8 name. Case, normalization and whitespace matter. A repeated local name excludes every instance. Matching works across different project numbers and unrelated folders. Two unrelated projects with the same name also match. Review the exact intended subset on both sides before exchanging text. Hashes of guessable names are not secret.

| Command | Input | Output |
| --- | --- | --- |
| `sync DIR projects` | None | Sorted manifest of all locally unique projects |
| `sync DIR shared` | Peer manifest | Sorted intersection with local projects |
| `sync DIR export AFTER` | Approved manifest | One outgoing page after the local sequence AFTER |
| `sync DIR import AFTER` | Locally approved manifest followed by an incoming page | Last accepted peer sequence in decimal and LF, or AFTER for an empty page |
| `sync DIR reconcile SENT RECEIVED` | Locally approved manifest followed by an incoming page | Eight-byte accepted peer sequence followed by the outgoing page as of entry |

The manifest prefix on a write comes from local policy. Never let a sender supply that prefix. Import checks the embedded manifest against it byte for byte and verifies every key against current, unambiguous local names under the same lock. A renamed or duplicated project requires a new intersection. Cursors are nonnegative signed 64-bit sequence numbers. Start both at zero for each new workspace pair and approved set. The caller holds the cursors. A cursor from another pair, an older restored workspace or a different set can skip saves.

## One round

1. A exports after its last acknowledged local sequence. B receives that page with B's own approved manifest.
2. B reconciles with SENT equal to B's last acknowledged local sequence and RECEIVED equal to A's export cursor. It prepares its own outgoing page before applying A's page. It emits nothing until validation and commit succeed.
3. A checks B's acknowledgement against the last uploaded sequence, then imports B's page with A's own manifest and B's export cursor. Advance the two cursors only after both calls succeed. Repeat until both pages are empty. [peers.py](peers.py) bounds the driver at 128 rounds, like the Rust peer.

An incoming page must start at the expected cursor and its sequences must strictly increase. Gaps are normal. Import assigns fresh local sequences, including for deletions and newly learned family links. Exact duplicates consume the peer sequence without appending another record. Deletion wins even over a delayed live copy. An older peer can omit a family without stripping a known link. A different owner, conflicting body or incompatible family rejects the entire page. Siblings from concurrent edits survive together. The normal store marks them parallel.

## Local binary protocol

Use stdin and stdout. Close input at the end of a request. All integers are little-endian. The maximum request size is 700000 bytes. Lengths count bytes. There is no padding or trailing newline on binary outputs.

* A manifest is ASCII `DSP1`, a u32 count and that many 64-byte lowercase ASCII hex digests in strictly increasing order. Up to 2048 keys are allowed. The native one-chunk hash accepts unique names of 1 to 1024 bytes. Native project creation caps names at 128 bytes.
* A page is ASCII `DSC1`, an i64 starting cursor, a manifest, a u32 row count and 0 to 32 rows. The maximum valid page is 529048 bytes.
* Each row contains an i64 sequence, the 64-byte project digest and three length-prefixed fields in order. These are draft ID, body and family ID. Each field begins with a u32 size. Size 0xffffffff denotes absence and consumes no payload. IDs are exactly 32 ASCII hex bytes, case preserved. The draft ID is required. A family requires a live body and must differ from the draft ID.
* A live body is nonblank UTF-8 without NUL, at most 131072 bytes. The page budget is 393216 body bytes. Export stops before the first row that would exceed either limit. Absent bodies are removals. No trimming, newline conversion, normalization or escaping occurs.

## Durability and boundaries

The task buffers input before locking. Reads hold a shared lock. Import and reconciliation hold one exclusive lock through replay, preflight, the single KTL1 append if needed, sync and reply. These caller-managed commands do not read or update the paired checkpoints. Use the ordinary store compactor. Other validation failures exit 2 with a diagnostic and no response. A lost response or write error can leave a complete commit. Retry at the original cursors. Exchange ignores incomplete final records and refuses suspect complete tails on reads and writes.

This protocol assumes trusted local bytes and a stable workspace. It does not authenticate peers, protect packet integrity or provide encryption. It is separate from Rust's HTTP protocol. Use the paired commands for identity binding and durable progress. Permission UI, transport, discovery and background scheduling remain outside this milestone. A full rescan from zero is safe for unchanged mappings. Keep exchange data private and discard it after use.

## Checkpointed offline draft exchange

Use this mode when the trusted local caller can open **both** workspaces. It takes both store locks itself. There is no transport. The original [single-store commands](#choosing-projects) remain available for callers that own their cursors.

### Approval

Choose the ordered pair A, B. Each must be an existing, private native workspace belonging to the current user, with an existing log, lock and authoritative 16-byte `sync-id`. Use the ordinary store's `workspace-id` during initial workspace setup. Keep the two expected 32-character lowercase hex IDs separately. Pair operations never generate or repair workspace identities. Check the IDs against the trusted originals before resuming a relationship. Equal IDs, including cloned ones, are refused.

Use `projects` and `shared` to discover candidates only. Select and approve the intended names in each workspace. Build a local DSP1 manifest of exactly that subset. The name digests are stable across different project numbers, but names alone do not establish that two projects correspond. Do not accept an offer or a peer-supplied list as approval. Each operation checks the nonempty manifest against both local mappings. A new name match never expands an existing approval.

All commands below take absolute directory arguments. Keep A and B in the original order even when sending from B to A. Close stdin after each request.

| Command | Input | Result |
| --- | --- | --- |
| `sync A approve B A_ID B_ID` | Approved DSP1 | Start with a fresh random epoch, generation 0 and both cursors 0. Refuse existing pair files. |
| `sync A status B A_ID B_ID` | Same DSP1 | Verify identities, both checkpoint copies, local evidence and current mappings. Return position. |
| `sync A run B A_ID B_ID EPOCH LAST_GENERATION [ROUNDS]` | Same DSP1 | Verify the pinned position and sync both ways. Return a run result. |
| `sync A offer B A_ID B_ID EPOCH GENERATION ab` | Same DSP1 | One bounded page from A to B. Use `ba` for B to A. No write. |
| `sync A apply B A_ID B_ID EPOCH GENERATION ab` | Same DSP1 followed by the entire offer | Verify and apply that page under both locks. Return position. |
| `sync A rescan B A_ID B_ID` | Freshly approved DSP1 | Explicitly replace this pair's progress with a new epoch at zero. Leaves the drafts untouched. |

A position is a Slop table body with columns `epoch generation sent received` and one row. The epoch is a 32-character lowercase hex string. Generation is a signed 64-bit counter shared by both directions. Sent is A's last acknowledged outgoing sequence. Received is B's. Only a nonempty page advances the generation, even if its changes have already merged. Use the resulting position for the next operation.

For manual exchange repeat offer and apply in both directions until both pages are empty. Limit a driver to 128 rounds per invocation and resume from verified progress. Keep the exact local approval, expected IDs and the latest trusted epoch and generation. Never accept a lower generation in the same epoch or a new epoch without checking who authorized a rescan. If an acknowledgement is lost, check status before retrying. With unchanged position, replay the page or obtain a fresh offer. A higher generation requires a fresh offer. A replay with old arguments fails without changing any data.

Each offer is ASCII `DPG1`, the two 32-byte hex IDs, the 32-byte hex epoch, an eight-byte little-endian generation, one byte (0 for ab, 1 for ba), the existing DSC1 page and a little-endian CRC32 over everything preceding the checksum. Maximum size is 529161 bytes. The DSC1 starting cursor comes from the checkpoint. Apply regenerates the entire packet from the locked source and compares every byte. Even a correctly checksummed edit, a changed source page or swapping direction invalidates it. Discard offers after use. They contain saved draft text.

### Private caller pin

Choose an existing private directory HOST for exactly one approved pair. Keep HOST outside both stores and their backup or restore lifecycle. Neither store may be inside HOST. Use absolute paths to existing directories owned by this user with mode 0700. No symlinks, dot components, repeated separators or trailing slash are accepted. The commands walk each component by descriptor and compare directory identities. The caller must keep paths, mounts and directories stable and trusted. No default directory is chosen or created.

Use these commands only after approval. Pass each argument separately. Close stdin after the specified bytes. No credentials, environment, home lookup, discovery or network are required.

| Command | Stdin | Successful stdout |
| --- | --- | --- |
| `sync HOST pin A B A_ID B_ID EPOCH GENERATION confirm` | Exact locally approved DSP1 | New pin as one binary KTB1 image |
| `sync HOST pinned` | Empty | Current pin as one binary KTB1 image, with no store access |
| `sync HOST exchange A B [ROUNDS]` | Empty | The [run result](#run-both-directions) with the same columns, limits and outcomes |

1. Obtain explicit user consent for this ordered pair and subset. Supply the trusted workspace IDs and the epoch and generation from the approved position. The final literal `confirm` records that decision at the command boundary. Pin validates the position, both proofs, current mappings and full approved views under both locks. It creates no workspace identity or approval and refuses to replace an existing pin.
2. Keep the HOST location and workspace order. Call `exchange` to run both directions. It checks both authoritative IDs, exact manifest, epoch, generation, cursors and a digest of the entire shared checkpoint against the pin. Either direction of generation mismatch stops the call. The new pin is durable before a successful reply. A caught-up call leaves it unchanged.
3. On `"resume"`, invoke `exchange` again with the same directories. Each invocation spends at most 128 productive rounds. No host-managed cursor, manifest or generation arguments are needed after pinning. A manual `apply`, `run` or `rescan` that advances either store's checkpoint makes this pin stale. Use one writer for the relationship.

The only committed caller file is `draft-pin.ktb`, mode 0600 with one link. Both binary commands return the exact file bytes with no text framing or extra LF. Decode one KTB1 row, bounded to 132096 bytes, with these columns in order.

| Columns | Type and meaning |
| --- | --- |
| `left right epoch` | Three 32-character lowercase hex strings, ordered identities and approval epoch |
| `generation sent received` | Nonnegative signed 64-bit integers matching the paired position |
| `scope` | Binary cell containing the complete approved DSP1 manifest |
| `checkpoint` | 64 lowercase hex characters, BLAKE3 of the exact common checkpoint image including local mappings and both proof digests |

The pin contains no draft text or paths. Treat the manifest and digests as private. `pinned` verifies local file safety, checksum, schema and field constraints. Only `exchange` checks agreement with the actual stores. A standalone read can expose a stale position for review.

#### Interrupted caller publication

The host takes a nonblocking exclusive lock on HOST itself, then both store locks for pin or exchange. A busy result can be retried. Before publishing any planned pages it exclusively creates `draft-pin.pending` with the next KTB1 image, syncs it and syncs HOST. After syncing the logs and installing both checkpoint sets it rechecks the old and pending files, renames the pending file over the pin and syncs HOST. The three directories commit separately. A pending file, including a partial one, blocks all three commands. Nothing automatically promotes it or deletes it.

* After a lost reply, ignore incomplete output. Read `pinned` and retry `exchange` with the original directories if the record is intact. It revalidates the position under lock. A completed exchange can safely be repeated. After a lost pin reply check the returned IDs, epoch, generation and manifest against the approval before proceeding.
* On missing, corrupt, pending or divergent evidence, stop. Preserve all files. Check the trusted identities, approved subset and last independent position against `status` and review any authorized interrupted run. Never trust an older generation, or a newer one solely because both stores agree. Recover torn logs or damaged data first. If the current position is independently verified, explicitly pin that position in a fresh private directory. Otherwise re-establish trust, obtain fresh consent for the exact subset and use the [explicit rescan procedure](#durability-and-recovery) before pinning again.
* A rollback of both stores can be detected while HOST remains intact. Restoring all three together defeats this protection. The local owner and underlying filesystem are trusted. These commands provide no authentication, transport or automatic repair.

### Run both directions

A host with an approved pair can invoke one native process. Pass separate argv entries and the original approved DSP1 bytes on stdin, then close stdin. No credentials, environment variables, home directory or external helpers are needed at runtime.

```text
sync A run B A_ID B_ID EPOCH LAST_GENERATION [ROUNDS]
```

Both paths are absolute. IDs and epoch are pinned lowercase hex strings. LAST_GENERATION is the exact decimal generation from the host's independent record. Both older and newer disk generations fail. ROUNDS is optional, 1 to 128 inclusive, default 128. The command never approves, resets, discovers projects or substitutes a newly read generation.

Exit 0 returns exactly one Slop table body on stdout, LF after each line. For example, a left save with sequence 5 can become sequence 8 on the right and be acknowledged in both directions in one round.

```text
left right epoch generation sent received rounds pages_ab pages_ba rows_ab rows_ba outcome
"11111111111111111111111111111111" "22222222222222222222222222222222" "33333333333333333333333333333333" 2 5 8 1 1 1 1 1 "complete"
```

* The first three strings echo the ordered IDs and epoch. The next three integers are the new position. Sent and received are absolute source sequences as in `status`.
* A productive round takes up to one nonempty A to B page, then up to one B to A page using the updated B view. The seven counters after generation are decimal integers. Page and row counts cover this call, including duplicate echoes. Generation advances by exactly `pages_ab + pages_ba`. A page that only acknowledges identical saves adds no draft transaction.
* `"complete"` means both cursors cover all approved changes under the locks. A subsequent writer may create more work. A caught-up run still verifies both stores and all evidence. It returns zero rounds, pages and rows without rewriting the checkpoints or logs.
* `"resume"` means the budget was spent with work still pending. The position is durable. Save it and invoke the command again using that generation. No offer, cursor argument or new approval is needed.

Keep the ordered IDs, exact manifest, epoch and last accepted generation in user-private durable state independent of both stores. Serialize host requests for this pair. On success check the exact header, one row, IDs, epoch, generation arithmetic, nondecreasing cursors and outcome before atomically advancing that record. Treat a nonzero exit, missing or partial reply or invalid result as unknown progress. Never lower the trusted generation or blindly adopt the result of `status`.

After a lost reply, verify `status` with the pinned IDs and manifest. Reject a different epoch or lower generation. If unchanged, retry with the original evidence. A higher generation requires independent confirmation that an authorized operation could have advanced it. For one outstanding run the increase cannot exceed twice its round budget. Only after resolving this discrepancy should the host explicitly adopt the verified position and run again. If the independent record is missing, re-establish trust separately. The driver cannot establish trust from the stores themselves.

The driver holds both nonblocking locks throughout. Before publishing it checks both full approved views, including acknowledged counterparts, cross-project collisions, immutable text, families and combined checkpoint capacity even beyond the requested rounds. It stages and replays the bounded pages in memory and checks the resulting views again. Other validation failures return exit 2 with a diagnostic and no response or writes. The ordinary reader and replay limits apply to both views and staged transactions together. A lower round budget can reduce staging space.

The stores commit separately in page order. Each changed page gets a synced KTL1 frame. The run installs one final set of proofs and checkpoints after the log writes. A process killed between complete appends can leave a prefix of merges with the old position. Retry after verification. The same immutable versions merge idempotently. Torn logs and inconsistent checkpoint sets require the recovery steps below. A new run will never silently rescan.

### Durability and recovery

The pair uses two files per workspace, both 0600 in the existing 0700 directory. The filenames use only the other verified workspace ID. The task checks ownership, file type, permissions and single links. It pins the directories with Linux descriptors and takes nonblocking exclusive locks. Retry a busy pair. Keep path components and both workspaces trusted throughout the operation.

* `draft-peer-ID.ktb` is the same single-row KTB1 table at both ends. It stores both identities, epoch, generation, cursors, the approved manifest, the ordered local project numbers at both ends and both BLAKE3 proof digests. Each mapping is an array of little-endian i64 values in manifest order.
* `draft-peer-ID-proof.ktb` holds one local row per approved draft, ordered by sequence. It records sequence, project, immutable ID, a BLAKE3 digest of the exact live text or null for deletion, family, epoch, generation and both positions. Treat even the hashes as private. The checkpoint contains no draft text or paths. Ordinary store compaction leaves these files alone.

Before offering or consuming a page, each saved ID must still exist in the same project. An unchanged sequence must retain its exact digest and family. Later sequences can retire a live version or supply its previously missing family without changing its text. Tombstones cannot be revived. Newly seen IDs must lie above the previous sequence range. Missing evidence, rollback, reused sequences, divergent copies, changed mappings and damaged tables stop the exchange. Checkpointing is bounded to 4096 approved drafts including tombstones and 16 MiB of approved live text per workspace. Both stores also share one invocation's native reader limits.

A page is merged using the normal draft transaction. The task checks replay and prepares the new checkpoint images before appending to the receiver's KTL1 log. It syncs both logs and directories before installing the two proofs and checkpoint copies. Each file uses a new private temporary, file sync, rename and directory sync. The four replacements are separate. A failure after the log append may leave the receiver ahead of its old checkpoint. Repeating the page is idempotent. If only some replacements succeeded, verification fails closed. A torn store log needs ordinary store recovery before pairing.

If progress is missing, inconsistent or untrusted, verify the actual stores and recover any damaged data first. Explicitly select the subset again, run `rescan` and reconcile from zero. Rescan trusts current contents, including current tombstones. It cannot recover records lost from both stores. A coordinated rollback of both workspaces and all evidence cannot be detected without an independent trusted generation. There is no authentication, encryption, background scheduling, permission UI or protection from a malicious local owner. The caller is responsible for trusted paths, identity pinning, project approval, rollback checks against its last observed generation and any decision to reset progress.

## Supervised startup

After building with the exports above, run the Linux user manager check
from the repository root.

```sh
P3_VERIFY_GUARDED=1 bin/guard kern/sync/check --systemd
```

[The integration test](service_test.py) runs the native `exchange` on
synthetic stores under transient user services. It reads the restart
rules from [alerts](../../omarchy/pbraincode-alerts.service) and
[upstream](../../omarchy/maintenance/pbraincode-upstream.service). A newer format,
a renamed column or a changed type in the workspace or private pin must
each yield zero restarts, one diagnostic and an unchanged fixture.
The control omits the status exception and must hit a two-start limit.
The test shortens the delay to 100 ms, removes every temporary unit
and checks recovery after the compatible file returns. It never runs
the installed watchers or changes the user's settings. Use the ordinary
check without this option on machines without a systemd user manager.

[The file tests](format_test.py) check each table on each side, lost
compatibility while waiting for a writer, changed proof layouts, busy
pairs and the exact bytes, names, inodes, modes and modification and
change times on refusal. No test reads a real workspace.

## Linux ARM64 read checks

With `qemu-aarch64-static` on PATH and `make cross` built in the Slop
checkout, add `--cross` to `kern/sync/check`. [The probe](format_cross.py)
compiles the header reader, log replay, project matching and draft export
procedures from the assembled task. The read-only probes drain skipped
bytes in bounded reads because seeking requires the file write feature
in this compiler. The full native reader seeks past long literals. The
same code checks lengths, tags and ordered names and handles short reads.
The probe compares exit status,
stdout and stderr against the regular x86-64 sync executable on the
same disposable data. Each target also replays the 30 Rust export cases.

Only the full x86-64 executable acquires the workspace lock. The two
readers run sequentially against frozen fixtures. They have no write
adapter, no concurrent writers and no ability to publish changes.
They are test programs. Use the full sync executable for live stores.

## Reproduce the exchange timings

Use one Linux machine, one Slop build and the same disk for both
versions. From the private repository root set `SLOP_TREE` to the
absolute path of the built compiler checkout. These commands create
only synthetic stores and temporary binaries.

```sh
set -euo pipefail
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export SLOP="$SLOP_TREE/slop"
source kern/env.sh
work=$(mktemp -d "$TMPDIR/p3-draft-times.XXXXXXXX")
trap 'rm -r "$work"' EXIT
mkdir "$work/base" "$work/new"
bin/guard git archive c6e4cd46ab6ef8f5bc0f8d18dac25f617c6cf39f | tar -xf - -C "$work/base"
bin/guard python3 -B "$work/base/kern/sync/build.py" "$work/earlier"
bin/guard python3 -B kern/projects/build.py "$work/new/projects"
bin/guard "$SLOP" build kern/store/store.kn --include "$SLOP_TREE" --files --io -o "$work/new/store"
bin/guard python3 -B kern/sync/build.py "$work/new/sync"
bin/guard python3 -B kern/sync/measure_exchange.py "$work/new" "$work/earlier"
```

[The driver](measure_exchange.py) starts with two private workspaces
and a separate pin. One project is approved. Each side has a new saved
draft. The second workload starts after the two drafts have converged.
Each trial copies the same files into a new directory, reads their
contents to warm the cache, then times one native child from launch
through exit. Each pair must give identical stdout and file names and
contents. Setup, comparison and cleanup fall outside the timer.

Four warm-up pairs precede 32 measured pairs per workload, alternating
launch order. The Slop tables include binary hashes and nanoseconds.
Build 0 is the earlier one. Median and p95 (the 31st smallest time)
go to stderr. The storage work includes directory syncs and, for a
productive exchange, the log append and checkpoint and pin publication.
No network, cold-cache trial or comparison with another product is
included.

## Offline checks

Run `bin/guard kern/sync/check` with the exports above. Use `P3_VERIFY_GUARDED=1 bin/guard kern/sync/check` to rebuild the focused [Rust reference](reference.rs) in disposable state and compare the project hashes and both core captures byte for byte.

The CLI comparison replays 216 Rust import cases with committed rows and errors, and 30 Rust export selections. The latter give valid full family IDs to the page model's short labels and omit links on tombstones. The core framing adapter's 170 invalid text cases have no direct binary counterpart. The peer tests exercise malformed binary requests separately, including invalid UTF-8. They cover differently numbered projects, stale scope and cursors, independent edits, byte preservation, deletion, competing writes, replay, interrupted appends, lost replies, corruption, restart and store compaction. No real accounts, private user data or network are involved.

[Pair tests](pair_test.py) run the actual workspace creation, identity, save, edit, discard and compaction commands. They check explicit approval, malformed and rechecksummed pages, swapped directions, stale generations, rollback, private files, two-way pagination, repeated pages, interrupted publication, lost replies and explicit rescans. The fresh Rust probe also checks the exact big-endian workspace identity bytes. The two-store checkpoint and offer format is native to this offline implementation.

[Run tests](run_test.py) exercise the native process with an empty environment. They check exact replies, no-op stability, stale independent evidence and coordinated rollback, conflicts beyond a one-round budget, combined limits, mixed byte and row pagination, family enrichment and concurrent edits. A 4096-row case reaches 128 rounds, compacts, resumes and verifies every row. A private instrumented build pauses after the first synced frame to test a killed process, a competing run and a waiting store writer. The ordinary binary also loses a reply after publication and recovers through explicit status verification.

[Host tests](host_test.py) run fresh processes against disposable stores and independent private directories. They verify explicit consent, malformed or missing pins, an impossible generation, directory overlap and links, competing callers, limited rounds across compaction, coordinated rollback and different proofs at the same position. They force a short pending write, pause before the first append, kill after both stores commit, remove a pending name in the fixture and lose both pin and exchange replies.
