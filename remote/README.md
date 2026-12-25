# Connect a phone or second computer

The iPhone and the desktop use the same workspace on the computer. BooCode
lets phones in only after you turn it on.

## Connect a phone

1. On the computer, press the **devices** button at the bottom left. The code is there.
2. In BooCode on the phone, tap **Scan code** and point it at the screen.

The same code is under **Settings > Sharing & access**. After you turned
**Phone access** off, **Show code** turns it on again. A new one follows as soon as a phone used it.
**Copy code** and **Paste a code instead** do it without a camera.

Once is enough. The phone finds the computer again after either one restarts,
at home and through Tailscale. The code works once, for five minutes. A phone
that stays away for 90 days has to be connected again.

### Several computers

Scan the code of each computer, up to eight. The phone shows all threads in
one list and names the computer under each. The pill above the list opens the
computers: look at one, add one or remove one.

The phone also introduces the computers to each other, so they sync settings,
prompts and thread names by themselves. It asks one for a code at
`/v1/introduce` and hands it to the other at `/v1/meet`. Both need a phone
with control. Computers that sync already are left as they are.

**Phone access** keeps every phone out while it is off. **Authorized clients**
lists each phone and can lower it to viewing or remove it. A connected phone
can start agents, change threads and answer tool requests, so an agent it
starts can spend credits and change files.

If the computer runs `ufw`, phones on the same Wi-Fi need one port.
**Open port** adds the rule for private networks after the system asks you.
Tailscale works without it.

`boocode remote phone control` prints the same code as a link. Use `view`
for a phone that may only look.

### How it stays private

The computer makes one certificate and keeps it in its own data folder. The
code carries that certificate, the computer's private addresses and a
one-use invitation. The phone trusts this certificate and no other, so it can
try every address of the computer safely. It installs nothing on the phone.
BooCode has no server in between. iOS lets no app stay connected in the
background, so the phone shows news when you open it and sends no
notifications.

## Configure a gateway for other networks or desktop sync

The command-line gateway listens only on 127.0.0.1.

Use the installed `boocode remote` command. For a source build, substitute
`target/release/omarchycode-remote` after running `cargo build --release -p omarchycode-remote`. Create a key **once** in a private directory
outside the project. This example refuses to overwrite an existing key.

```sh
key="$HOME/.config/omarchycode/remote.key"
(umask 077 && mkdir -p "$(dirname "$key")" && set -C && openssl rand -hex 32 > "$key")
p3code remote "$key"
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
| `--sync` | Merge preferences, saved project drafts, prompt catalogs and Actions delivery receipts in both directions |
| `--control` | Run agents, attach files and change conversations |
| `--control --review-tools` | Also answer tool requests for runs started through this gateway |
| `--control --stop-local` | Also stop turns started by other clients on this computer |
| `--control --sync` | Both permissions |

For example, enable phone control with the following command.

```sh
p3code remote "$key" --control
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

## Review a tool request

P3 shows the tool request when the provider asks through the shared
permission flow. This includes the structured `bs` and Grok paths.
Providers with their own interactive prompts still require their own UI.

A phone connected from **Settings > Sharing & access** can review tools.
On a configured gateway the host must enable it separately with
`--control --review-tools`. This grants every control client on that
gateway permission to answer requests for its runs. View access excludes
live previews, tool requests and decisions. Even with `--stop-local`, you
must review a desktop or terminal run on the computer.

1. Open the running thread. **Refresh** on Projects shows which threads
   need review. The latest page shows tool counts and a rolling preview
   when the provider streams text. The final answer can differ.
2. Tap **Review tool request**. Check the thread, prompt and full request.
   **Back** leaves it pending. **Allow once** and **Decline** apply only to
   that request. Your draft stays in the composer.
3. If someone answered on the computer, the run stopped or the connection
   failed, tap **Refresh**. P3 never retries a decision automatically.

A control client can read the newest 1,200 bytes of UTF-8 preview from
`/v1/history/{id}/0` for a gateway run. This temporary copy disappears when
the job ends. Tool arguments appear only when part of the provider's
permission request. A decision at `POST /v1/decision` names the thread
(`id`), exact `turn`, request `ticket` and boolean `allow`. A stale,
stopped or already answered request returns HTTP 409.

## Pair through a configured gateway

On a configured host, choose **Connect a phone** during setup or
**Settings > Sharing & access**. Create a code with the least access needed.
The desktop checks the local gateway identity, workspace and scope before
displaying a short-lived code. Scan it with iPhone Camera. Open the link,
check the computer and permissions, then choose **Pair with computer**.

The gateway still needs a private HTTPS route and a certificate trusted by
the phone. The desktop reads the host key from ~/.config/omarchycode/remote.key
and derives the LAN name from the computer hostname and .local. Set another
LAN origin and an optional second route under **Address in pairing codes**, or
with P3CODE_LAN and P3CODE_FALLBACK, which apply while those fields are empty. The key stays on the host.

### Generate an invitation from the CLI

To automate invitations for an existing deployment, supply its private
HTTPS endpoints when generating the QR file.

```sh
key="$HOME/.config/omarchycode/remote.key"
qr="$(dirname "$key")/phone.svg"
p3code remote invite "$key" view https://desk.local "$qr" https://desk.example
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
reachable. A phone that stays away for 90 days has to pair again.

An invitation expires in five minutes. Issuing another with the same key
invalidates the previous unused one. Delete the SVG after pairing. Choose
a new filename if it already exists. Never post a code or decoded link.

On the host, list device IDs and revoke a lost device by its ID. Use
`revoke 0` to cancel all unclaimed invitations for this workspace.

```sh
p3code remote devices
p3code remote revoke 3
```

## On iPhone

The phone app uses Rust and Rune. On strixy, check the simulator's state
first. Boot with `simbox-iphone` when it is off. Run from the repo root.

```sh
CARGO_TARGET_DIR="$PWD/target/iphone-rune" CARGO_PROFILE_DEV_DEBUG=0 \
  simbox dev test "$PWD/remote/phone" --device iphone18max
```

Scan the computer's QR code with iPhone Camera. The app uses a temporary
grant for this connection. Disconnect to end the session. Only simulator
builds accept HTTP on 127.0.0.1 for local tests. A physical installation
requires signing and a provisioned device.

Tap a project's **New thread** to choose a provider. In a thread, use
**Delegate** to open a child thread with another provider. Tap **Agents**
beside the provider name to [follow the group](../docs/delegation.md#on-iphone).
The project list uses the same arrows to expand and collapse groups.

**Prompts**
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
before sending again. After a restart, pair again by QR for control
access to the same workspace. The phone [restores private drafts](../docs/phone-composer.md#pick-up-where-you-left-off)
in their original conversations. Confirming disconnect discards the
local drafts and queues. The phone caps each
response at 16 MiB and shows up to 100 prompts per search.

Tap **Queue** to line up messages during a running turn. Tap the count
to change the order or edit the text without replacing your draft.
**Take back** moves a message into an empty composer. **Undo** recovers
the latest message. See
[phone follow-ups](../docs/phone-composer.md#queue-a-follow-up) for
restart and disconnect behavior.

For a control connection, the latest page at `/v1/history/{id}/0`
includes a `delivery` value and a `succeeded` flag. The phone copies
`delivery` into a queued `/v1/run`. Under the thread lock the gateway
checks the destination, preceding turn and conversation revision. An accepted
queued request returns the next delivery value as JSON. A regular send
keeps its empty 202 response. On an uncertain response, refresh and
review the transcript before sending again. Older gateways lack these
fields, so the phone keeps the regular Send control for idle threads.

On that same page, `rewind` identifies a local turn by thread, prompt,
turn and conversation revision. **Branches** sends that object unchanged
to `POST /v1/rewind` after the user chooses Rewind. The gateway returns
the new thread. A live request requires the same authority as Stop.
Older pages and view-only connections omit this option. If an edit
or another turn intervened, refresh and review the current prompt.
After a lost response, check the branch list before trying again.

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

BooCode handles direct `p3code://pair` invitations along with existing
`tasto://pair` and `pbraincode://pair` links.
The default output is `target/iphone-rune/Tasto-release-unsigned.ipa`.
Use `--debug` for a development build. Sign and provision the app before
installing it on an iPhone running iOS 17 or later. The packager does not
use an Apple account, connect to a phone or submit a build for distribution.

## Save a project draft for later

On desktop, click **Save prompt for later** and open **Prompt catalog**.
On iPhone with control access, use **Prompts > Save for later** or
**Prompts > Project drafts**. Select a draft to insert it, or use the
pencil on desktop and **Edit** on iPhone to revise the saved text in
place. **Save a copy** keeps both. Editing leaves the composer alone.
After a restart you can tap **Resume edit** in the same thread. A
changed or missing revision can be saved as a copy. Discarding the
phone edit leaves the computer's version alone. These actions run
without a provider. Files and quotes stay local.

The phone reads the computer’s list when you open it. After an edit or
removal, **Undo edit** or **Undo removal** restores the previous text
under a fresh ID. Each project on the computer has one recovery slot.
It survives restart and expires after ten minutes or the next edit or
removal. **Forget** clears it immediately. Expired entries are cleared
on the next workspace open or draft management request. A newer change
to the replacement invalidates its undo. Recovery text stays on the
computer where the change happened. A phone controlling that computer
can also undo the change. Older hosts only offer temporary removal undo.

Between computers, use **Sync now** with a project name that appears
exactly once on each computer. An edit creates a new version and
retires the original ID. Sync sends the retired ID without its text.
Two offline edits both survive. When both computers support version
tracking, **Parallel edit** identifies the alternatives. Remove the one
you no longer need and sync again. A removal only affects the version
you saw. If an open editor becomes stale, use **Save a copy** to keep
your changes. Ordinary typing stays in the local composer.

For scripts, `boocode drafts PROJECT` returns JSON with `rows` and
`undo`. Use `list BEFORE` to page back with the last row’s `seq`.
`save` and `edit ID` read plain text from standard input. `edit ID` and
`remove ID` use a row’s ID. `undo ID` and `forget ID` use the current
`undo.id`. The control API accepts the same operations as a nested
`change` when the workspace reports `draft_edits` version 1.

```json
{"action":"manage","project":2,"change":{"op":"list","before":0}}
```

See [Undo a phone message](../docs/phone-composer.md) for what happens
when you leave the app or step back before the countdown ends.

## Attach a file from iPhone

With control access, tap **+** beside the message. Review the
[files and photos](../docs/phone-composer.md#send-a-photo-or-file)
before sending. Only names and sizes appear in phone history. Project
drafts share text only. The phone keeps selected files with the unsent
message or queued follow-up until delivery or explicit removal. If you don't see **+**, update both apps and open the
latest messages.

The workspace advertises `file_uploads` to control clients. The client
sends one `POST /v1/run/files` with type `application/vnd.p3code.turn`.
A four-byte big-endian length precedes the JSON [header](upload.rs)
and the raw file bodies in order. The header carries the exact
conversation destination and each file's name, length and BLAKE3
digest. Limits are 1 MiB for metadata, 16 files, 50 MiB of payload
and 10 MiB per image. The gateway checks the bytes and commits the
turn and attachments in the same transaction. A stale destination or
duplicate submission returns a conflict. A client that misses the
response should read history before offering another send.

## Sync a second Linux or macOS computer

On the computer serving the workspace, enable two-way sync.

```sh
p3code remote "$HOME/.config/omarchycode/remote.key" --sync
```

For a separate, revocable profile, issue a sync code on the host.

```sh
key="$HOME/.config/omarchycode/remote.key"
p3code remote invite "$key" sync https://desk.local "$(dirname "$key")/sync.svg"
```

On the second computer, pipe the decoded invitation into `pair`. This
example reads a privately transferred SVG with ImageMagick and ZBar.
Keep the profile outside the project. The destination directory must
exist, and the file must be new. A sync grant lasts until revoked.

```sh
profile="$HOME/.config/omarchycode/desk.json"
mkdir -p "$(dirname "$profile")"
magick sync.svg png:- | zbarimg --quiet --raw - | p3code remote pair "$profile"
p3code remote sync "$profile"
```

The desktop can pair without a file. On the host, open **Settings > Sharing &
access** and create a code under **Sync a computer**. On the other computer,
open **Settings > Environments > Add environment**, paste the code and choose
**Pair**. BooCode saves the grant in an owner-only file under `devices` in its
workspace folder and syncs once. It also gives the host a way back, so each
computer can use the threads of the other. Without it, only the one that pasted
the code can. **Choose profile file** adds a profile made
with the command above instead and leaves that file in place.

Each paired computer shows whether it answered, when it last synced and what
to do about a failure. **Sync now** starts one exchange. Its details hold the
name, addresses, removal and **Sync automatically**, which is off at first and
syncs every five minutes while BooCode is open. The devices button in the
toolbar shows the same state. **Remove environment** ends this computer's access to the
host, there as well. If the host cannot be reached, revoke it there by hand. The
host keeps its access to this computer until you revoke it here. When you opened
threads of the host, you choose whether their copies stay. Copies with something
unsent cannot go.

On the host, **Authorized clients** lists each device with its access, when it
last connected and when it paired. Rename a device, or lower a phone from
control to view and back. A phone that paired for view must pair again to gain
control. Select **Revoke** and then **Revoke access** to block future requests
from one device. For a computer that ends both directions: this one forgets it
and its key as well, so nothing is sent there. Other devices and copies of data
already exchanged stay. Starting the gateway still uses the CLI.

### Use the threads of a paired computer

A code from this version lets the other computer sync and use the threads here:
read them, send, stop, answer requests and start new ones. Each computer in
**Authorized clients** has two choices, **Sync only** and **Sync and threads**.
A computer paired by an older version only syncs until you choose the second.

A thread runs where its files are. The other computer keeps a copy to read,
which follows along while BooCode is open there. Accounts, sign-ins, files,
rules and the access of a thread are never sent. An agent started from
elsewhere has the same reach as one started here, so choose **Sync and threads**
only for computers that are yours.

### Set up by hand

For manual setup on the second computer, use a private copy of the same
key and the server's private HTTPS origin.

```sh
key="$HOME/.config/omarchycode/remote.key"
server=https://computer.example
p3code remote sync "$key" "$server"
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
Actions subscriptions and ownership stay local. [Paired GitHub lists](../docs/github.md#share-linked-items) require an explicit offer and acceptance per thread. The receipt cursor is separate from
the preferences and prompt checkpoint. Older clients can still read the
original checkpoint.

The client compares the theme and preferred provider separately with their
last shared values. On first connection the starting values are the system
theme and no preferred provider. Changes to different fields merge together.
Where a provider is unavailable on one computer, each keeps its own
preference. Sync never installs a provider.

Two current desktops also exchange model favorites, hidden models, custom
model IDs, model order, text size, plain text mode, chat width, the send
shortcut, sidebar sorting and compact rows. The two sides merge additions
and removals per model against the last exchange initiated from that
profile's workspace. Model order is a single list. Inspect the settings
with `boocode preferences`. To edit them from a script, pass a revised copy of
the complete JSON, including its original revision, to
`boocode preferences apply` on standard input. A stale revision fails.

Unsent typing, attachments, local file paths, pane layouts, sign-ins, pairing
keys, executable configuration and the original T3 configuration files
are excluded from the preference exchange. Prompt text can still contain
private material. Only sync with devices you trust. Older clients omit
the optional display and model settings. The new client saves that
baseline in a separate private `.interface` file.

When both computers changed the same setting differently, **Environments**
shows both values. Choose a computer for each conflict. You can keep the
model order from this computer and the theme from the other one. Cancel
before the last choice to discard the review. If either set of preferences
changes while you decide, sync again to review the latest values.

In the CLI, inspect `boocode settings` and `boocode preferences` on both
computers. Rerun sync with **one** of the following flags to use that
computer for **all** conflicting fields. Both flags work with a profile.

```sh
p3code remote sync "$key" "$server" --prefer-local
p3code remote sync "$key" "$server" --prefer-remote
```

The client saves per-workspace progress in private files beside the local
store. A random store identifier survives changing the tunnel address.
Settings and prompt pages commit separately. If another program changes
settings during the exchange, review the values and rerun sync. This
command runs once. The iPhone continues to use the computer's live store.

If a connection drops, reconnect and use **Sync now** again. Updated
computers record each settings change and its receipt together. The
sender keeps a private `.pending` file until it can confirm the result.
It checks the receipt before merging newer edits, even if the gateway
restarted or moved to the other route. A cancelled request cannot apply
later. Keep the file in place and reconnect to the same workspace. This
recovery requires support on both computers. Older peers can still
exchange the settings they understand.

If you disabled a provider during an interruption, the next sync skips
that selection. Your other preferences still sync. Enabling the provider
again lets the next exchange pick up the shared preference.

### One-way pull for a read-only gateway

Use this command to replace preferences from the server and import a
recent snapshot. It also works with older gateways.

```sh
p3code remote pull "$HOME/.config/omarchycode/remote.key" https://computer.example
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

### Phone and two-machine checks

`bin/check-phone`, `tests/phone_trio.py`, `bin/check-lan` and
`tests/paired_recovery.py` drove the iPhone simulator or a second machine
over SSH with fixed waits. They left the suite on December 13, 2026; the
[recorded results](../docs/phone-recovery-checks.json) stay. Restore them
from commit 20ef2c9 to repeat a walkthrough. The rules they exercised run
in the Rust tests under `remote/src/tests` and `remote/phone/src/tests`.

For a repeatable gateway timing without the simulator, run
`python3 tests/phone_review.py target/release/omarchycode --runs 20`.
This uses two loopback listeners and a disposable project.

To test delivery on one computer, use
`python3 -B tests/phone_delivery.py ~/.local/bin/p3code --runs 20`.
Two local gateways try to deliver different messages based on the
same chat. The check requires one saved prompt and one provider call.
It also retries after discarding a receipt, edits the latest reply and
changes provider settings. Each stale request must stay out of the chat.

