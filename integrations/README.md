# OmarchyCode integrations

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
| `omarchycode tool list` | Show command names and arguments. |
| `omarchycode tool sync status` | Read the previous hub report without starting sync. |
| `omarchycode tool sync apply` | Apply and publish the trusted hub's manifests. |
| `omarchycode tool lazy --name NAME -- PROGRAM ARGS...` | Serve MCP stdio with cached startup responses. The first run populates the cache. |
| `omarchycode tool browser install brave` | Register the native host for Brave and print the unpacked extension directory. Also accepts `chrome` or `chromium`. |
| `omarchycode tool browser mcp` | Serve the shared tab as an MCP tool. |
| `omarchycode tool browser snapshot` | Read the shared tab's visible paragraph excerpts and eligible link IDs. |
| `omarchycode tool browser click LINK_ID` | Ask the user to approve a link from the latest snapshot. |
| `omarchycode tool chat ask` | Send a prompt on standard input through the installed chatgpt-agent adapter. |
| `omarchycode tool chat turn` | Read one normalized JSON chat turn from standard input offline. |
| `omarchycode tool workspace help` | List desk and workspace commands on Omarchy. |
| `omarchycode tool shared install` | Enable shared Hyprland workspace layout and keybindings. Undo with `shared uninstall`. |
| `omarchycode tool elevate mcp` | Start the owner's provisioned Elevate MCP broker with its existing policy. |
| `omarchycode tool openair mcp` | Start the installed OpenAir MCP service. Inventory commands are `status` and `devices`. |
| `omarchycode tool brainshell --help` | Inspect the installed Brainshell interface. |

## Browser

Install the bundle in its final location before registering its host. In the
browser's Extensions page, enable developer mode, choose **Load unpacked** and
select the printed folder. Click OmarchyCode on an HTTP or HTTPS page to
share that document. The ON badge indicates a grant. Click again, navigate
or close the tab to revoke. Only one grant is active on the machine.

While sharing, local processes running as the user can request
`omarchycode tool browser snapshot`, `up`, `down`, `top` or `bottom`.
These return an untrusted page title, visible headings, paragraph excerpts
and up to 20 visible same-origin links. Form controls, editable content,
downloads, credentials in URLs, query strings and fragments are excluded.
Only share a tab whose visible text may be seen by the current provider.

A link request sets the badge to **?** and returns a pending result. Click the
extension icon within 45 seconds to review the exact destination. Choose
**Open link**, **Deny** or **Stop sharing**. The extension checks the original
document, element, label, visibility and destination again. It then follows
the approved URL directly and stops sharing. An expired request, changed
target or dismissed prompt grants no permission. The agent has no action to
approve its own request. Server redirects after navigation are outside this
grant. Page content and link labels must be treated as untrusted.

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
  "omarchycode-browser":{"agents":"all","any":{"command":"omarchycode","args":["tool","browser","mcp"]}},
  "elevate":{"agents":["codex"],"any":{"command":"omarchycode","args":["tool","elevate","mcp"]}}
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
