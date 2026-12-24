<a id="pbraincode-integrations"></a>

# BooCode integrations

From the repository root, run `integrations/build` to compile locally or
`integrations/build "$HOME/.local/share/omarchycode/integrations"` to install
only this bundle. The installer replaces only a marked bundle or an empty
directory. `bin/install` then runs the bundle's `enable`, which puts `keep`,
`agent-browser`, `agent-sync`, `mcp-lazy` and `chatgpt-agent` in
`~/.local/bin`, installs the browser extension with its native host, links the
skills that are missing and points an enrolled machine's sync timer at this
copy. A program that was there before is kept in
`~/.local/share/omarchycode/backups`. The shared workspace layout stays a
separate action. Run `integrations/check` with Rust, Python 3.11+, Node 22+, Git,
Bash and Lua on Linux. The tests use local hubs, temporary home directories,
a simulated native browser port and an offline chat adapter.

## Commands

| Command | Behavior |
| --- | --- |
| `boocode tool list` | Show command names and arguments. |
| `boocode tool keep ls` | The password manager: names what is saved, never a value. `keep help` lists the rest. |
| `boocode tool agent-browser status` | The signed-in browser: what is installed and whether it answers. |
| `boocode sync login SERVER` | Sign in to a shared MCP server once for every enrolled machine. |
| `boocode sync status` | Read the previous hub report without starting sync. |
| `boocode sync now` | Apply and publish the trusted hub's manifests. |
| `boocode sync lazy on` | Start MCP servers when they are first used, in every agent but Codex, which does that itself. `off` starts them with the agent. |
| `boocode lazy --name NAME -- PROGRAM ARGS...` | Serve MCP stdio with cached startup responses. The first run populates the cache. |
| `boocode tool browser install brave` | Register the native host for Brave and print the unpacked extension directory. Also accepts `chrome` or `chromium`. |
| `boocode tool browser mcp` | Serve the shared tab as an MCP tool. |
| `boocode tool browser snapshot` | Read the shared tab's visible paragraph excerpts and eligible link IDs. |
| `boocode tool browser follow LINK_ID` | Ask to open a link from the latest snapshot and wait for the decision. |
| `boocode tool browser click LINK_ID` | Request review and return immediately with a pending result. |
| `boocode tool chat ask` | Send a prompt on standard input through chatgpt-agent and print the answer. |
| `boocode tool chat turn` | Read one normalized JSON chat turn from standard input offline. |
| `boocode tool workspace help` | List desk and workspace commands on Omarchy. |
| `boocode tool shared install` | Enable shared Hyprland workspace layout and keybindings. Undo with `shared uninstall`. |
| `boocode tool sudo mcp` | Serve the root tools to any MCP client. The same as `boocode sudo mcp`, and as `elevate mcp`. |
| `boocode tool openair mcp` | Start the installed OpenAir MCP service. Inventory commands are `status` and `devices`. |
| `boocode tool brainshell --help` | Inspect the installed Brainshell interface. |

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

## Password manager and signed-in browser

`keep/` is the password manager behind Settings, Passwords. Agents use what
is saved by name and never see a value. It lives in the login keyring.
`agent-browser/` is the extension, native host and MCP server that let an
agent work in a signed-in Brave on the agents' workspace. Both are for
Omarchy and are left out of the Mac bundle. Each folder has its own README.
The extension is kept compiled in `agent-browser/extension/dist`: after a
change to its TypeScript run `npm ci` and `npm run build` there. twofa stays
a program of its own, and BooCode finds it when it is installed.

## Shared tab

Install the bundle in its final location before registering its host. In the
browser's Extensions page, enable developer mode, choose **Load unpacked** and
select the printed folder. Reload the extension after updating it.
Click BooCode on an HTTP or HTTPS page to
share that document. The ON badge indicates a grant. Click again, navigate
or close the tab to revoke. Only one grant is active on the machine.

While sharing, local processes running as the user can request
`boocode tool browser snapshot`, `up`, `down`, `top` or `bottom`.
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
  "elevate":{"agents":["codex"],"any":{"command":"tasto","args":["tool","sudo","mcp"]}}
}
```

Include only the services each device should be able to start. Omit an
entry by removing it from the hub. Pre-existing unrelated registrations
remain in place. Set `"lazy":false` on a server if discovery varies within
an account. Account-specific default caches are partitioned by the active
provider configuration directories.

A machine is enrolled for shared sign-ins when it has
`~/.config/agent-sync/recipients.txt` and `identity.age`. Then the sync
shares MCP keys and OAuth grants, encrypted with age for the listed machines
and one Git ref each. The installer adds the Node packages the OAuth bridge
needs only on such a machine. It never enrolls one by itself.

The two-machine check, `bin/check-device-sync`, left the suite on
December 13, 2026. Restore it from commit 20ef2c9 to exercise both
installed bundles over SSH; `integrations/sync/tests/test_sync.py` covers
the hub round trip, preserved local files and secret handling locally.

## Web chat and desktops

The ChatGPT provider runs `chatgpt-agent`, which needs one sign-in to
ChatGPT in the agents' browser. It opens a tab in the service's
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
