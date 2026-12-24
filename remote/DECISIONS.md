# Remote client decisions

The starting tree contained a readme and an icon. The nearby OpenAir SDK models
device capabilities, and its plugin approval receipt applies to an exact
installed package. Neither an OpenAir pairing nor a file transfer grant gives a
device permission to read coding history or run agents. Do not reuse those
grants, inject a shell command into a device adapter, or copy its identity.

- Keep one authoritative store on the computer. Duplicating the database or
  runner on a phone would couple schema changes and provider credentials to the
  mobile release. The gateway calls the same store as the desktop. The phone
  keeps the last fetched view and in-memory composer state. Explicitly saved
  drafts live in the computer’s store.
- Keep the configured gateway on loopback. An existing private HTTPS tunnel handles LAN
  and WAN access. Reject client redirects and keep the bearer key out of URLs,
  project files, logs and provider environments.
- Separate inspection from control. Reading a workspace must not accidentally
  enable spending provider credits. The computer opts into control at launch.
  There is no API for adding a directory, executing a shell command, changing
  a provider definition or installing a plugin.
- Long runs can outlive a wireless connection. A request starts one bounded
  job. The client reads its status and can cancel it independently. Refresh
  after a failed write before retrying. Never automatically replay a send.
- The phone shares Rune and the Tasto logo with the desktop. Its Rust
  client consumes the versioned HTTP interface and decodes only the fields
  its screens use. Storage, provider processes and access to the host file
  system stay on the computer. Each view requests one operation at a time
  on a worker and preserves drafts until the gateway confirms a send.

## Device sync review

The following findings describe the original pull command and gateway.

- Give each pair of stores an agreed settings value and separate prompt
  positions in each direction. Merge each changed field against the agreed
  value. Ask which side to keep only when both changed one field differently.
  - `src/sync.rs` replaces local settings on every pull. No state tells it
    which computer changed the provider or theme while disconnected.
  - The client reads before a network round trip and writes without checking
    for a concurrent edit. A second client can silently overwrite the first.
  - A missing profile clears a preference and could propagate that deletion
    back to another computer. Keep unmatched preferences local in two-way sync.
- Let the store provide ordered pages and compare settings atomically.
  Persist progress privately after a confirmed exchange. Prompt imports
  must tolerate redelivery after either side disconnects.
  - `src/sync.rs` borrows the search UI's newest 500 entries, then truncates
    them to 4 MiB. Repeating the request never reaches older work.
  - The catalog moves a reused prompt to a new ID. Offsets and wall clocks
    cannot account for that move. Inserting an existing prompt again would
    create an endless exchange.
  - The settings and prompt writes can be interrupted independently.
    A successful HTTP send alone cannot establish a common checkpoint.
- Make two-way sync a separate permission from agent control. Keep the old
  pull route for older peers and clients that only need a one-way snapshot.
  - `src/access.rs` assumes all writes imply control over provider execution.
  - `src/api.rs` flattens the full desktop snapshot into the phone response,
    including project root paths the phone never uses.
  - `src/main.rs`, `src/access.rs` and `src/sync.rs` all inspect the process
    arguments, each relying on a different offset and command convention.
- Exercise the full connection and resulting workspace contents in tests.
  - The original pull test calls transport and storage separately. It would
    miss incorrect CLI dispatch, dropped checkpoints and conflict handling.
  - Two job tests repeat a sleep and retry sequence tied to a particular
    machine speed. Await completion of the relevant operation with a deadline.
- Keep protocol ownership with sync and group permission defaults at the
  key-loading boundary.
  - The one-way export points from the chat API back into sync, even though
    sync already shares its storage worker. Moving that route keeps the
    dependency in one direction.
  - Callers pass the same initial permission and port when opening a key.
    The job reservation and shutdown paths each spell out the same limit.

## Saved work and phone pairing

- Keep unsent editing state local to each pane. The catalog stores and exchanges
  only text that someone explicitly saves for later. Otherwise, typing in a
  second window could clear the first window's composer or send private quotes
  and local file paths to another machine. Successful saves clear only the
  exact text and target that initiated the save.
- Give each saved draft an independent ID. A deletion leaves only a marker,
  so replay after a network interruption or an offline peer cannot revive it.
  The project's database ID only means something on its own machine.
  Match exact, unique project names across trusted sync peers, and skip
  ambiguity. A change in eligible projects starts a fresh draft exchange.
- Keep view and control distinct. The phone uses the host's saved drafts
  through the control API. It never needs a desktop sync grant.
- Replaced on December 23, 2026 by the entry at the end: allow a desktop
  to serve one temporary phone session directly on its private LAN address,
  only on a user's request. Existing QR setup depended
  on a separately provisioned proxy and key, which excluded a new install.
  Use one in-memory TLS identity per invitation, trusted for that session
  through its QR code. Retain ordinary platform trust for configured routes.
- Pair a phone once. The computer keeps one certificate, one port and one key
  per phone, so a restart on either side needs no new code. The earlier
  session lived in memory for a day at most, and a phone that asks for a code
  each morning is not used. The phone still trusts only the certificate from
  the code. Whichever BooCode process gets the port serves it, so the desktop,
  the sync service and the terminal can take over from each other.
