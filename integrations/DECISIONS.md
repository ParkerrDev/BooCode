# Integration decisions

- Give every client the same command table and leave desktop activation explicit.
  - Several unrelated installers write directly to the user's bin directory, browser flags or shell, and some assume the source checkout will stay in place.
  - The existing chat and browser commands share a service. Replacing just one breaks both.
- Keep one skill and MCP manifest, with provider translations in the sync adapter. Defer local MCP launch only where necessary.
  - The sync hub already knows provider paths, remote merge policy, machine ownership, conflict backups and native lazy clients. A second settings writer could clobber the first.
  - Personal seeds belong to the enrolled hub. New users must explicitly select a trusted hub. Shared sign-ins came in with the rest on December 23, 2026, and stay off until a machine is enrolled.
- Build browser control around an explicit grant on one tab. Share framing with agent-browser and protect returned text using browser-control.
  - A native host name, extension ID, tab helpers and client protocols are otherwise coupled across multiple installers.
  - An index or a selector can point to a new element after an update. Keep an exact anchor reference in the isolated world and bind its random ID to the latest document snapshot. Only a trusted extension popup can approve navigation, with a fresh identity and visibility check.
  - The upstream browser-control package requires a separate private dependency. Direct browser debugging, arbitrary scripts, identity manipulation and credential automation exceed what a tab review needs.
- Keep the password manager, the signed-in browser and the sync in this repository, on the owner's request, and install them with the app.
  - They were three programs with an installer each, so BooCode could be newer than what it depended on. One build now makes them agree.
  - Their commands keep their names and places. MCP registrations, hooks and the browser's native host point at `~/.local/bin` and go on working.
  - twofa and OpenAir stay separate programs.
- Run root commands from the app itself, on the owner's request. elevate is now the `boocode-sudo` library in `sudo/`, and `boocode sudo` its command line.
  - The saved password, the policy and the log stay where elevate kept them, so nothing has to be set up again. `elevate` stays as another name for the app, because hooks and MCP settings outside it call that.
  - The access level of a thread decides who says yes: the person for each command, or nobody. An agent whose own settings start `elevate mcp` gets the level of its thread too.
- Import shared workspace layout and desk operations separately, since their activation and rollback differ. Keep existing installations until users switch.
  - dot-code already includes agent-workspace and chatgpt-agent. Shipping a duplicate copy would give two different implementations the same names. Adapt the turn parser separately from the provider's own browser session.

## Source inventory

Each entry records the source revision inspected. Adapted sources are included
in this private checkout. Existing service dependencies keep their own setup.
No remote, session state, credential, user-supplied hub seed or Git history is
embedded in the bundle.

| Repository | Revision | Included behavior |
| --- | --- | --- |
| ParkerrDev/dot-code | `cedb8a2f0fc28b3c5059cb7fc3bae6eef0ee8d26` | Workspace implementation and chat adapter contract from the consolidated deputy tree. |
| ParkerrDev/mcp-lazy | `c710b9a18bdd10b2dea04d5a64eacdbb1b74c3ea` | Rust shim, cache and tests. Partition selected account homes, reject excessive arguments and publish private temporary files atomically. |
| ParkerrDev/agent-sync | `12ca438` | Skills, rules, project and MCP sync with a trusted hub, and encrypted sharing of MCP sign-ins. Exclude private seeds and fleet setup. |
| ParkerrDev/keep | `c1964a3` and later local work | The whole password manager. Its tests now write to a folder of their own. |
| ParkerrDev/elevate-mcp | `a44dbb5c97472f90620c438610ec30abd5c32632` | The whole broker as a library: keystores, policy, terminal, hooks and MCP tools. Its command line is `src/sudo_cli.rs`. |
| ParkerrDev/chatgpt-agent | `eeed65976611ec6b173535f8a6c83c0efa988e7a` and later local work | The chat helper with its skill and tests, Rust offline turn extraction and the provider. |
| ParkerrDev/agent-browser | `45c0bf4c288f7f33dd99f3707564b5f0cc8135a0` and later local work | The whole extension, native host and MCP server. Its framing is also in the separately permissioned shared tab extension. |
| ParkerrDev/agent-workspace | `b9b5bc9e5cf7f287562d3c4c9832aed4ac105652` | Desk and window controls shared with dot-code, now ported to Rust in `src/agent_workspace`. The desk configuration stays here. MIT notice in workspace/LICENSE. |
| ParkerrDev/shared-workspaces | `b9a31f054d588cda38b380e6b0c0763bea4d6ed8` | Layout, keybindings, reversible installer and tests. MIT notice in shared/LICENSE. |
| TheSethRose/browser-control | `ccc45a17065eacf2fc56fa1cb7e07036c766e499` | Adapted control character, prompt marker and payment number sanitizers from src/safety.ts. MIT notice in browser/LICENSE. |

Several of these checkouts held unpublished work, and what was copied is the
work as it stood. The original repositories are left as they were.
Browser-control belongs to its upstream author.

## Browser review

- Send one ready frame once the native host owns its private socket. Advertise
  the same actions to the extension and MCP. Clean up the socket on failed
  frames as well as normal disconnects.
  - The badge previously advertised sharing before the host had acquired the
    lock. Tests guessed when startup finished by polling for a file.
  - A stale host may never signal readiness. End that grant with a visible
    reinstall hint instead of leaving the tab in a connecting state.
  - The extension and host each had a command list. A failed read could leave
    a dead socket behind, and a duplicate host must leave the first one alone.
- Check MCP arguments against the same rules as the CLI and socket relay.
  - Extra keys and non-string targets could silently turn into a valid
    snapshot. Uppercase target IDs passed validation despite the MCP schema.
- Bind each grant to the document and its original URL in the isolated world.
  Check the request deadline at navigation. Drop references on revocation and
  invalidate the grant on replacement, navigation or host disconnect.
  - A history change can precede a tab event. A delayed approval could run
    after the popup deadline. Stopping left the last DOM references behind.
  - A second tab could leave the old popup's request visible during a switch.
    Only the pending request for the current grant can authorize its link.
- Scroll immediately and move the bounded scan through long documents.
  - A page's smooth scrolling could return the previous viewport. The first
    600 candidates could all be offscreen after a jump to the bottom.
- Keep the adapted browser-control text filters beside the agent-browser
  native transport. Exercise the combined contract through isolated fixtures.
  - The old invalid-call test would pass on any disconnected socket. The
    extension fixture depended on the previous case's grant and mocked
    injected functions with access to imports that Chrome cannot serialize.
  - Keep credit, wire constraints and isolation notes. Drop comments that
    duplicate the implementation.
