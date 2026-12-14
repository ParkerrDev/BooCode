<a id="pbraincode-integrations"></a>

# P3 Code integrations

From the repository root, run `integrations/build` to compile locally or
`integrations/build "$HOME/.local/share/omarchycode/integrations"` to install
only this bundle. The installer replaces only a marked bundle or an empty
directory. Desktop settings, browser registration and hub sync are separate
actions. Run `integrations/check` with Rust, Python 3.11+, Node 22+, Git,
Bash and Lua on Linux. The tests use local hubs, temporary home directories,
a simulated native browser port and an offline chat adapter.

## Commands

| Command | Behavior |
| --- | --- |
| `tasto tool list` | Show command names and arguments. |
| `tasto tool sync status` | Read the previous hub report without starting sync. |
| `tasto tool sync apply` | Apply and publish the trusted hub's manifests. |
| `tasto tool lazy --name NAME -- PROGRAM ARGS...` | Serve MCP stdio with cached startup responses. The first run populates the cache. |
| `tasto tool browser install brave` | Register the native host for Brave and print the unpacked extension directory. Also accepts `chrome` or `chromium`. |
| `tasto tool browser mcp` | Serve the shared tab as an MCP tool. |
| `tasto tool browser snapshot` | Read the shared tab's visible paragraph excerpts and eligible link IDs. |
| `p3code tool browser follow LINK_ID` | Ask to open a link from the latest snapshot and wait for the decision. |
| `p3code tool browser click LINK_ID` | Request review and return immediately with a pending result. |
| `tasto tool chat ask` | Send a prompt on standard input through the installed chatgpt-agent adapter. |
| `tasto tool chat turn` | Read one normalized JSON chat turn from standard input offline. |
| `tasto tool workspace help` | List desk and workspace commands on Omarchy. |
| `tasto tool shared install` | Enable shared Hyprland workspace layout and keybindings. Undo with `shared uninstall`. |
| `tasto tool elevate mcp` | Start the owner's provisioned Elevate MCP broker with its existing policy. |
| `tasto tool openair mcp` | Start the installed OpenAir MCP service. Inventory commands are `status` and `devices`. |
| `tasto tool brainshell --help` | Inspect the installed Brainshell interface. |

## Cancelling an MCP call

When the lazy proxy starts a server, it holds client requests until the
server finishes initialization. A cancellation received while a request
is waiting removes that request, even if the queue is full. A numeric
ID and a text ID stay distinct. Once the server has the request, the
proxy forwards the cancellation. The server decides whether it can stop.
Task requests use the separate task cancellation method.

Run `python3 -B integrations/lazy/tests/starting.py ~/.local/bin/p3code tool`
from the repository to exercise the installed proxy with a local test
server. The test never needs elevated privileges.
Run `python3 -B integrations/lazy/tests/profiles.py ~/.local/bin/p3code tool`
to check the default cache with two temporary homes each for Codex, Claude
and Grok. If you specify a cache directory yourself, choose a different
directory for each account.

## Browser

Install the bundle in its final location before registering its host. In the
browser's Extensions page, enable developer mode, choose **Load unpacked** and
select the printed folder. Reload the extension after updating it.
Click P3 Code on an HTTP or HTTPS page to
share that document. The ON badge indicates a grant. Click again, navigate
or close the tab to revoke. Only one grant is active on the machine.

While sharing, local processes running as the user can request
`tasto tool browser snapshot`, `up`, `down`, `top` or `bottom`.
These return an untrusted page title, visible headings, paragraph excerpts
and up to 20 visible same-origin links. Form controls, editable content,
downloads, credentials in URLs, query strings and fragments are excluded.
Only share a tab whose visible text may be seen by the current provider.

The suggested shortcut is Ctrl+Shift+Y (Command+Shift+Y on Mac).
If another extension uses it, choose a shortcut in the browser's extension
settings. Both the shortcut and icon open the review when a link is waiting.

A link request sets the badge to **?**. Click the
extension icon within 45 seconds to review the exact destination. Choose
**Open link**, **Deny** or **Stop sharing**. The extension checks the original
document, element, label, visibility and destination again. It then follows
the approved URL directly and stops sharing. An expired request, changed
target or dismissed prompt grants no permission. The agent has no action to
approve its own request. Server redirects after navigation are outside this
grant. Page content and link labels must be treated as untrusted.

For agents, use the `shared_tab` MCP tool with action `follow` and the
snapshot link ID as `target`. Only `opened` indicates that the document
requested navigation. Confirm the destination after the user shares it
again. End the task on `denied`, `expired`, `stopped` or `changed`.
Cancelling a pending call withdraws its request. Cancellation cannot
reverse an approval already given. See the [browser checks](../docs/browser-check.md).

The extension has no persistent site permission, arbitrary script endpoint,
debugger or credential API. It does not replace the separately authorized
browser session used by chatgpt-agent. Moving the bundle requires running
browser install again.

## Skills and MCP

The sync command shares the agent-sync configuration, lock, state and
trusted Git hub. It can commit and push files, place projects, run project
setup steps, link skills, update instruction files and register MCP servers.
Only use a private hub whose writers and setup steps you trust. No periodic
service is enabled by this installer.

For a new hub, create `~/.config/agent-sync/config.json` on each machine
with a unique machine name and a Git remote. One local test example is

```json
{"machine":"workstation","remotes":{"hub":"/absolute/path/to/private-hub.git"}}
```

On the first publisher, set `OMARCHYCODE_SYNC_SEED` to a directory containing
`skills.json` and optional `mcp.json`, `files.json`, `projects.json` and
`instructions/*.md`. Use a relative-to-home path on the owning machine.

```json
{"review":{"owner":"workstation","path":"~/skills/review"}}
```

An MCP manifest can use `any`, `linux` or `macos` command specifications.

```json
{
  "omarchycode-browser":{"agents":"all","any":{"command":"tasto","args":["tool","browser","mcp"]}},
  "elevate":{"agents":["codex"],"any":{"command":"tasto","args":["tool","elevate","mcp"]}}
}
```

Include only the services each device should be able to start. Omit an
entry by removing it from the hub. Pre-existing unrelated registrations
remain in place. Set `"lazy":false` on a server if discovery varies within
an account. Account-specific default caches are partitioned by the active
provider configuration directories. The credential service remains separate.
This bundle never enrolls devices or imports login material. It can resolve
existing local secret references. Shared OAuth registrations need the original
enrolled agent-sync service.

Run `bin/check-device-sync mac` from the repository on Omarchy to test
the two installed bundles. Use the Mac's SSH alias in place of `mac` if
needed. Both hosts need Git, Python 3.11 or later for the TOML checks
and a working `~/.local/bin/tasto`. The test creates its own temporary
homes and private Git hub on the Mac, exercises conflicting manifest edits
and verifies that paths and secret values stay local. It uses inert client
executables to check the configuration writers. It leaves real accounts
and their provider directories alone.

## Web chat and desktops

The ChatGPT provider requires a separately installed, signed-in
`chatgpt-agent` compatible with dot-code. It opens a tab in the service's
existing browser workspace for each turn, passes the prompt on stdin and
closes the tab after the answer. Edited local conversation context travels
with the turn. Remote chats and the service's local answer files are kept.
Stopping a local wait may leave the remote turn running. This is a text
provider with no direct project access.

The workspace commands require Omarchy and the relevant Hyprland tools.
The optional shared layout installer changes the user's Hyprland config and
reloads it. It backs up the config and refuses to take ownership of another
installation's links. The desk wrapper supplies its bundled configuration.
The system-wide agent workspace bindings, existing bar widget, account access,
privileged broker and chat session remain owned by their original installations.
