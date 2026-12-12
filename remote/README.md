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

Every client with the key can read the entire workspace, including paths,
conversation text and prompts. Protect the key in transit and at rest as
described in [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750.html#section-5).
Use a private channel to transfer it and verify the destination hostname.
The gateway reads the key once at launch. Stop it and replace the key to
revoke access. The key must be a regular file with mode 0400 or 0600.

To allow changes, stop the read-only process and launch it with control enabled.

```sh
target/release/omarchycode-remote "$key" --control
```

Control permits creating threads, editing or undoing changes to messages,
running configured providers and cancelling this gateway's jobs. A provider
can spend credits or change files with its usual permissions. Anyone with
this key has the same access. At most four gateway runs can be active at once.
Ctrl+C or SIGTERM requests cancellation during shutdown.

## On iPhone

The phone app uses Rust and Rune. On strixy, check the simulator's state
first. Boot with `simbox-iphone` when it is off. Run from the repo root.

```sh
CARGO_TARGET_DIR="$PWD/target/iphone-rune" CARGO_PROFILE_DEV_DEBUG=0 \
  simbox dev test "$PWD/remote/phone" --device iphone18max
```

Use the computer's private HTTPS origin without a path, and enter the 64 hex
digits from the key file. Only simulator builds also accept HTTP on
127.0.0.1 for local tests. The app keeps the key in memory for this
connection. Disconnect to end the session. A physical installation
requires signing and a provisioned device.

Tap a project's **New thread** to choose a provider. In a thread, use
**Delegate** to open a child thread with another provider. **Prompts**
searches recent prompts and inserts one in the draft. **Edit** and **Undo**
work on either side of the conversation. Edits change the stored text used
in future turns. They cannot reverse a provider's file changes.

Tap **Refresh** to check for changes. The app checks a running job every two seconds
while visible. It displays the final answer when the job finishes. A send is
acknowledged only after its prompt is saved. If the connection fails, refresh
before sending again. Drafts survive navigation within a connection, and
disconnecting with drafts asks before discarding them. The phone caps each
response at 16 MiB and shows up to 100 recent prompts.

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

The default output is `target/iphone-rune/OmarchyCode-release-unsigned.ipa`.
Use `--debug` for a development build. Sign and provision the app before
installing it on an iPhone running iOS 17 or later. The packager does not
use an Apple account, connect to a phone or submit a build for distribution.

## On a second Linux or macOS computer

With the key in a private file on the receiving computer, pull preferences
and recent prompts explicitly. This works with a read-only gateway.

```sh
target/release/omarchycode-remote pull "$HOME/.config/omarchycode/remote.key" https://computer.example
```

Each pull replaces the local theme and preferred profile name, clearing the
preference if that profile is unavailable. It adds missing prompts from the
newest 500, up to 4 MiB of text, and leaves existing prompts in place.
The command reports when it reaches the limit. No credentials, executable
profiles, threads or account homes are copied. Settings and prompt imports
are separate writes. It is safe to repeat a partially completed pull.
The client rejects redirects and allows plain HTTP only at 127.0.0.1
for local tunnels.

## Checks

Run `cargo test -p omarchycode-remote -p omarchycode-phone` and
`cargo clippy -p omarchycode-remote -p omarchycode-phone --all-targets --no-deps -- -D warnings`.
Tests use temporary stores and local programs without contacting providers.
