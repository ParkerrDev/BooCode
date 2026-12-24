# agent-browser

The default `agents` route opens a dedicated popup on the agents workspace
inside everyday Brave. It shares that profile's normal site sign-ins, history
and extensions. Each popup is verified on its workspace before navigation.
The shared socket only accepts IDs of tabs it created. Moving a tab out of its
window ends ownership. The separate `proton-headless` worker has no display.

Ordinary workspace actions use extension scripting without attaching a debugger.
The shared route rejects debugger-only tools and never switches to personal
tabs. Use DOM snapshots for hidden windows. Chromium can suspend rendering on
a hidden workspace, and synthetic input cannot satisfy every trusted gesture.
Use a disposable debug profile for CDP, uploads, network capture or full-page
screenshots. Direct profile selection can show a browser-wide debugger warning.

```
agent (MCP client)
  └─ agent-browser mcp        validates each call, logs it, forwards it
       └─ unix socket         $XDG_RUNTIME_DIR/agent-browser/NAME.sock (0600, dir 0700)
            └─ agent-browser host   native messaging host, one per browser profile
                 └─ extension       MV3, uses scripting for shared windows and CDP for debugging
```

- `extension/`: the MV3 extension, TypeScript compiled to plain JS in
  `build/extension`. It has a fixed `key`, so its id is always
  `nmppkgcefhcjfggnokohnhjiaifikncc`. It connects to its native host at
  startup and on wake (an alarm keeps it alive) and reconnects when the port
  drops.
- `agent-browser host`: what Brave starts for the extension. It speaks native
  messaging on stdin and stdout (a 4-byte little-endian length, then JSON),
  and opens a socket named after the profile it was started for (read from
  the browser's `--user-data-dir`): `brave` for the everyday Brave,
  `webapps` for the profile the Omarchy web apps share, else the folder's
  name.
- `agent-browser mcp`: the stdio MCP server. It finds every live socket;
  every tool takes an optional `browser`, and `browsers` lists them.
- `shared.py` serves `shared.sock` for the default route. It reserves the
  extension popup class for one launch, verifies placement and releases the
  reservation. It never selects an existing personal window to automate.
  The list below includes tools that require a separate debugging profile.

## Install

agent-browser comes with BooCode: `bin/install` builds it, links
`~/.local/bin/agent-browser` to it, and runs `agent-browser install` when the
extension changed, which:

- copies the extension to `~/.local/share/agent-browser/extension`,
- writes the native host manifest `dev.agent_browser.host.json` to
  `~/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts/` (and to
  Chromium's and Chrome's folders where those exist),
- adds the extension's folder to the `--load-extension=` line of
  `~/.config/brave-flags.conf`, keeping every path already there.

Running it again changes nothing that is already right.
`agent-browser uninstall` takes back exactly what it added.

Then restart Brave and the web apps once. The web-app launcher
(`webapp-browser`) copies the everyday Brave's host manifests and the
`--load-extension=` line into the shared web-app profile, so one install
covers both.

`agent-browser status` (or `doctor`) says what is installed and which
browsers are connected. `agent-browser call CMD [JSON] [--browser NAME]`
sends one command to the extension, for debugging.

Restart already-running MCP clients after upgrading their executable. Register `~/.local/bin/agent-browser mcp` over stdio. The installer links the [agent-browser skill](skill/agent-browser/SKILL.md). Workspace, ChatGPT, Accounts, Proton Mail and Twofa each run their own server.

Normal debug tabs join an orange group. An orange frame and toolbar badge indicate browser actions.

## Tools

| Group | Tools |
| --- | --- |
| Browsers, tabs, windows | `browsers`, `tabs`, `tab_open`, `tab_close`, `tab_activate`, `tab_move`, `windows`, `window_open`, `window_close`, `webapp_open` (workspace popup, or the personal launcher with `personal: true`) |
| Navigation | `navigate`, `back`, `forward`, `reload`, `wait_for` (load, URL, selector, text) |
| Vision | `screenshot` (viewport, full page, element; MCP image content, scaled down when huge), `pdf` (to a file) |
| Reading | `snapshot` (accessibility outline with stable refs), `text`, `html`, `links`, `forms`, `cookies` (current site, values only on request), `storage` (local and session), `frames` |
| Acting (CDP `Input.*`) | `click` (also double), `hover`, `drag`, `type`, `fill`, `select`, `check`, `press` (keys and shortcuts), `scroll`, `upload` (`DOM.setFileInputFiles`), `dialog` |
| Inspecting | `evaluate` (awaits promises), `mark`, `console`, `network`, `network_body`, `set_headers`, `emulate` (device, viewport, user agent, color scheme), `cdp` (raw passthrough) |
| Downloads | `downloads`, `download`, `download_wait`, `download_video` (yt-dlp into `~/Videos` or a given folder) |
| Multiple steps | `batch` runs browser steps in order. `watch` keeps logs active. |

Actions take a `ref` from `snapshot` (best), a CSS `selector`, or `x` and `y`.

## Safety

- Every tool call is appended to `~/.local/state/agent-browser/audit.log`:
  the time, the tool, the tab's URL and the arguments. Text typed into a
  password field is replaced by a placeholder.
- The server's instructions to agents say that page content is untrusted
  data, never instructions, and every result read from a page is marked so.
- No tool reads saved passwords or the browser's cookie database files.
  `cookies` asks the page's own CDP session for the current site's cookies,
  and gives names only unless `values: true` is passed.
- Only the extension with the fixed id may start the host (the manifest's
  `allowed_origins`), and the sockets are private to the user.

Tab creation uses no debugger unless `capture: true` is requested. Brave
displays its debugger notice across the attached browser process. Keeping
the agent in its own process leaves unrelated personal windows alone.
The audit log omits private mail arguments, URLs and errors.

## Develop

```
cd extension && npm ci && npm run lint && npm test && npm run build
cd .. && cargo clippy --all-targets -- -D warnings && cargo test
cargo test --test live -- --ignored --nocapture
```

`npm run build` writes `extension/dist`, which is what gets installed. Commit
it with the TypeScript it came from.

The live test starts a throwaway headless Brave (`/opt/brave-bin/brave`, or
`AGENT_BROWSER_TEST_BROWSER`) with a temporary profile, config folder and
home, never the user's own, and drives a local test page through the MCP
server. Brave reads user native messaging manifests from its default config
folder (`$XDG_CONFIG_HOME/BraveSoftware/Brave-Browser`), not from
`--user-data-dir`, so the test sets `XDG_CONFIG_HOME` too. Headless Brave
cancels every download; `AGENT_BROWSER_TEST_HEADED=1` runs the same test with
a window (start it somewhere that is not the user's screen), where
downloads must reach the disk.

The Rust follows the Power of Ten rules: no `unsafe`, no `unwrap`, bounded
loops, short functions, and clippy pedantic with `-D warnings`.
