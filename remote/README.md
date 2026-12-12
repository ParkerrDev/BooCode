# Connect a phone or second computer

The Rust gateway opens the same local workspace as the desktop. It only
listens on 127.0.0.1. Starting the desktop alone never starts the gateway.

## On the computer running the agents

Build from the repository root. Create a key **once** in a private directory
outside the project. This example refuses to overwrite an existing key.

```sh
cargo build --release -p omarchycode-remote
key="$HOME/.config/omarchycode/remote.key"
(umask 077 && mkdir -p "$(dirname "$key")" && set -C && openssl rand -hex 32 > "$key")
target/release/omarchycode-remote "$key"
```

The default port is 7127. Append `--port 7128` to choose a different one.
Use a trusted private HTTPS reverse proxy on this computer to forward requests
from your LAN or encrypted network to `http://127.0.0.1:7127`. Restrict the
proxy to your own devices and disable request header and body logging. The
gateway does not provision tunnels, open firewall ports or change OpenAir
permissions. Avoid public forwarding.

Every client with the key can read project names, conversations, prompts,
provider summaries and presentation preferences. The gateway omits project
roots, account directories, commands and credential files. Anything typed
into a prompt or reply remains visible, including pasted secrets.
Protect the key in transit and at rest as
described in [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750.html#section-5).
Use a private channel to transfer it and verify the destination hostname.
The gateway reads the key once at launch. Stop it and replace the key to
revoke access. The key must be a regular file with mode 0400 or 0600.

Each extra permission applies to everyone using this key. Restart the
gateway with only the permissions your clients need.

| Gateway flags | Additional permissions |
| --- | --- |
| None | Read only, including a one-way pull |
| `--sync` | Merge preferences, prompt catalogs and Actions delivery receipts in both directions |
| `--control` | Run agents and change conversations |
| `--control --stop-local` | Also stop turns started by other clients on this computer |
| `--control --sync` | Both permissions |

For example, enable phone control with the following command.

```sh
target/release/omarchycode-remote "$key" --control
```

Control permits creating threads, editing or undoing changes to messages,
running configured providers and cancelling this gateway's jobs. A provider
can spend credits or change files with its usual permissions. Anyone with
this key has the same access. At most four gateway runs can be active at once.
Ctrl+C or SIGTERM requests cancellation during shutdown.

The phone shows when a desktop or terminal turn is running. To let your
phone stop those turns too, add `--stop-local` to `--control`. Every holder
of this key gains this permission. Stop applies only to the turn shown when
you tapped it. A repeated or delayed request cannot stop its replacement.
With the default control scope, Stop appears only for runs that this gateway
started. Upgrade the phone and gateway together to use Stop.

## Pair with a QR code

Keep the gateway key on the host. With the gateway running, open a second
terminal on the host and issue a one-time invitation. Replace the example
addresses with your private HTTPS endpoints. Each certificate must cover
its hostname or IP address and chain to a root trusted by the client OS.

```sh
key="$HOME/.config/omarchycode/remote.key"
qr="$(dirname "$key")/phone.svg"
target/release/omarchycode-remote invite "$key" view https://desk.local "$qr" https://desk.example
```

The first address must be a private IP or a `.local` name. Omit the last
address for LAN only. Both routes must reach the same gateway. Before each
phone request or desktop sync, the client tries the LAN route first. It
uses the second route only when it cannot reach the first by TCP. TLS
failures and HTTP errors stop the request. Writes never retry automatically.

Display the private SVG locally. Scan it with iPhone Camera, check both
addresses and the permission, then tap **Pair with computer**. For editing
and agent runs, use `control` instead of `view` and start the gateway with
`--control`. If the first workspace read fails, tap **Retry** to keep the
same session. Disconnect releases the phone's grant when the host is
reachable. A phone grant expires 24 hours after pairing. The app keeps
it in memory, so a fresh launch requires a new code.

An invitation expires in five minutes. Issuing another with the same key
invalidates the previous unused one. Delete the SVG after pairing. Choose
a new filename if it already exists. Never post a code or decoded link.

On the host, list device IDs and revoke a lost device by its ID. Use
`revoke 0` to cancel all unclaimed invitations for this workspace.

```sh
target/release/omarchycode-remote devices
target/release/omarchycode-remote revoke 3
```

## On iPhone

The phone app uses Rust and Rune. On strixy, check the simulator's state
first. Boot with `simbox-iphone` when it is off. Run from the repo root.

```sh
CARGO_TARGET_DIR="$PWD/target/iphone-rune" CARGO_PROFILE_DEV_DEBUG=0 \
  simbox dev test "$PWD/remote/phone" --device iphone18max
```

For manual setup, use the computer's private HTTPS origin without a path
and enter the 64 hex digits from the key file. Only simulator builds also accept HTTP on
127.0.0.1 for local tests. The app keeps the key in memory for this
connection. Disconnect to end the session. A physical installation
requires signing and a provisioned device.

Tap a project's **New thread** to choose a provider. In a thread, use
**Delegate** to open a child thread with another provider. **Prompts**
filters recent prompts as you type. Tap **Search all** to look through the
entire catalog. Tap a match to insert it in the draft. **Edit** and **Undo**
work on either side of the conversation. Edits change the stored text used
in future turns. They cannot reverse a provider's file changes. Upgrade
the app and gateway together. Edits and undo include the message version
seen by the client. If another client has changed the text, retain a copy
of the draft and refresh before applying it again.
Choose **Earlier versions** in the editor to inspect the undo history.
Back returns to your draft. Only clients with control can request previous
versions. The server rejects a history request after a competing edit.

Tap **Older** to read earlier messages, **Newer** to retrace your steps
or **Latest** to return to the current conversation. Refresh, edit and undo
keep the page open. The composer keeps your draft. Sending returns to the
latest messages. Older messages outside the agent's recent context remain
in the transcript. Reuse a prompt to bring it back into the conversation.
Upgrade both ends for paging. The phone requests up to 40 messages and
2.5 MiB of message text per page, leaving room for JSON escaping. The last
256 page boundaries are kept for retracing your steps.

Tap **Refresh** to check for changes. The app checks a running job every two seconds
while visible. It displays the final answer when the job finishes. A send is
acknowledged only after its prompt is saved. If the connection fails, refresh
before sending again. Drafts survive navigation within a connection, and
disconnecting with drafts asks before discarding them. The phone caps each
response at 16 MiB and shows up to 100 prompts per search.

[iPhone conversation with synthetic test messages](phone/conversation.png)

### Package for an iPhone

Build an unsigned ARM64 IPA from the repository root. This requires the
`aarch64-apple-ios` Rust target, the device SDK, Python 3.11 or newer and
ImageMagick. On Linux, install Clang, LLD and LLVM. The script finds a
single xtool iPhoneOS SDK or uses `SDKROOT` if set. On macOS it asks Xcode
for the SDK.

```sh
remote/phone/unsigned-ipa
```

The default output is `target/iphone-rune/pBrainCode-release-unsigned.ipa`.
Use `--debug` for a development build. Sign and provision the app before
installing it on an iPhone running iOS 17 or later. The packager does not
use an Apple account, connect to a phone or submit a build for distribution.

## Sync a second Linux or macOS computer

On the computer serving the workspace, enable two-way sync.

```sh
target/release/omarchycode-remote "$HOME/.config/omarchycode/remote.key" --sync
```

For a separate, revocable profile, issue a sync code on the host.

```sh
key="$HOME/.config/omarchycode/remote.key"
target/release/omarchycode-remote invite "$key" sync https://desk.local "$(dirname "$key")/sync.svg"
```

On the second computer, pipe the decoded invitation into `pair`. This
example reads a privately transferred SVG with ImageMagick and ZBar.
Keep the profile outside the project. The destination directory must
exist, and the file must be new. A sync grant lasts until revoked.

```sh
profile="$HOME/.config/omarchycode/desk.json"
mkdir -p "$(dirname "$profile")"
magick sync.svg png:- | zbarimg --quiet --raw - | target/release/omarchycode-remote pair "$profile"
target/release/omarchycode-remote sync "$profile"
```

Repeat only the last command for later exchanges. The same conflict flags
below work with a profile. For manual setup on the second computer, use a
private copy of the same key and the server's private HTTPS origin.

```sh
key="$HOME/.config/omarchycode/remote.key"
server=https://computer.example
target/release/omarchycode-remote sync "$key" "$server"
```

The first exchange combines both prompt catalogs. Identical text appears
once. Later exchanges use saved positions to send additions and reused
prompts. A prompt edit leaves the original in the catalog. Existing prompts
keep their local order. Work offline as usual, then rerun the same command
after reconnecting. A dropped connection can replay a page safely. Each run
processes up to 128 pages per direction, each with up to 64 prompts or
512 KiB of text. If the command reports reaching that limit, run it again.

When both clients support [Actions alerts](../README.md#github-actions-alerts),
sync also exchanges hashes of delivered repository, run ID and attempt
tuples. These hashes prevent repeat delivery after sync. Anyone with the
sync key can submit a receipt, so grant sync only to trusted peers. The
receipt exchange omits workflow details, thread IDs and credentials.
Subscriptions and links stay local. The receipt cursor is separate from
the preferences and prompt checkpoint. Older clients can still read the
original checkpoint.

The client compares the theme and preferred provider separately with their
last shared values. On first connection the starting values are the system
theme and no preferred provider. Changes to different fields merge together.
Where a provider is unavailable on one computer, each keeps its own
preference. Sync never installs a provider.

When the same setting changed differently, the command stops before
writing either choice. Inspect `omarchycode settings` on both computers.
Rerun sync with **one** of the following flags. The choice applies only to
fields in conflict.

```sh
target/release/omarchycode-remote sync "$key" "$server" --prefer-local
target/release/omarchycode-remote sync "$key" "$server" --prefer-remote
```

The client saves per-workspace progress in private files beside the local
store. A random store identifier survives changing the tunnel address.
Settings and prompt pages commit separately. If another program changes
settings during the exchange, review the values and rerun sync. This
command runs once. The iPhone continues to use the computer's live store.

### One-way pull for a read-only gateway

Use this command to replace preferences from the server and import a
recent snapshot. It also works with older gateways.

```sh
target/release/omarchycode-remote pull "$HOME/.config/omarchycode/remote.key" https://computer.example
```

Each pull replaces the local theme and preferred profile name, clearing the
preference if that profile is unavailable. It adds missing prompts from the
newest 500, up to 4 MiB of text, and leaves existing prompts in place.
The command reports when it reaches the limit. Pull ignores the two-way
checkpoints. Avoid using it when you want to preserve local settings.
The client rejects redirects and allows plain HTTP only at 127.0.0.1
for local tunnels.

## Checks

Run `cargo test -p omarchycode-remote -p omarchycode-phone` and
`cargo clippy -p omarchycode-remote -p omarchycode-phone --all-targets --no-deps -- -D warnings`.
Tests use temporary stores and local programs without contacting providers.

### Reproduce the simulator control check

Start the simulator, run the simulator test command above, and leave the
app on **Connect** with the key blank. The address must be empty or set
to the test address. From this repository run the following commands.

```sh
cargo build --locked -p omarchycode -p omarchycode-remote
bin/check-phone
```

For the QR path, run `bin/check-phone --qr` with ImageMagick and ZBar
available. It decodes a generated code, opens the invitation in the
simulator and checks that cancellation creates no grant. It then confirms
pairing and runs the same conversation checks. The loopback simulator test
does not exercise a physical iPhone's HTTPS trust settings.

The check uses only the virtual phone and a temporary loopback gateway on
port 27128. It verifies conflict rejection, refresh, undo, prompt insertion,
sending, delegation to a second fixture, independent cancellation and
disconnect. Temporary data and the key are discarded on exit. Stop a
simulator started for this check with `simbox native stop iphone18max`.

### Verify across a private LAN

With both local user installs present and a trusted SSH alias for the paired
Mac, run `bin/check-lan mac` from strixy. It starts a loopback-only gateway
over an encrypted SSH reverse forward and creates disposable workspaces.
It uses test prompts, local providers and a read-only GitHub fixture.
Both machines queue the same run. After the host delivers it and syncs,
the peer checks that its next offline turn omits the alert. The peer
receives a single-use test key through stdin. The test checks both directions
of catalog exchange, offline writes, a failed offline sync, restart, independent
preference changes, duplicate delivery, remote task control and key revocation.
The tunnel and gateway close after the check. It leaves the ordinary
workspaces and remote-access settings unchanged.
