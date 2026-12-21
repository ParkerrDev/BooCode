# Platform boundaries

The shipping build's application logic, rendering, orchestration, storage, device sync
and integrated services are Rust. The core, CLI and terminal are in
[`src`](../src), the Rune desktop is in [`desktop`](../desktop), the gateway
and iPhone client are in [`remote`](../remote), and the lazy MCP proxy,
browser host and chat adapter are Rust crates in
[`integrations`](../integrations). pBrain is a Rust engine built from
ParkerrDev/pbrain at a pinned revision by [`bin/build-pbrain`](../bin/build-pbrain)
and installed beside the CLI as `pbraincode-engine`, so BooCode and pBrain
ship as one product. pBrainShell is optional.

This page lists every tracked file that is not Rust, what kind of boundary it
is and why it stays outside Rust. Run `python3 -B tests/boundaries.py` to
check that the list is complete: it fails when a tracked file outside Rust
matches no row, or when a row decides no file. The first matching row
decides, so specific rows come before general ones.

## Classes

- **Slop** implements the [rewrite](../kern). The Rust build supplies the
  reference behavior while the two versions run side by side in tests.
- **Slop host** runs alongside the native tasks. It includes Python code
  for drawing, input, window state and desktop process control.
- **Packaging** builds, installs, signs, upgrades or describes the product.
  It runs once from a checkout or an update package, or it is an asset.
- **Platform binding** is a format or entry point that the host dictates:
  systemd units, Hyprland's Lua, Omarchy hooks, a freedesktop entry, SQL for
  SQLite, GraphQL for GitHub.
- **Extension glue** is code that another program loads in its own language:
  browsers run JavaScript, the Omarchy shell runs QML, agents read Markdown
  skills, OpenAir runs an adapter by path.
- **Proof** checks a property formally or replays recorded evidence.
- **Dev tool** tests, benchmarks or measures the product. It never ships.
- **Documentation** is prose, screenshots and recorded evidence.
- **Belongs in Rust** is run-time product logic that is still outside Rust.
  Each one is open.

<a id="kern-port"></a>

## Slop port

The [inventory check](../tests/boundaries.py) follows local Python imports
from the desktop entry point, including conditional imports.
It flags any difference between that set and the host rows below. It
counts nonblank lines in those files and the Slop sources outside
reference directories, including new nonignored files under `kern/`.
The [terminal bundle test](../kern/terminal/bundle_test.py) checks the
native executables and rejects extra files and script replacements. This includes comments, tables and native command
drivers. It excludes build scripts, Python test programs, Rust, external
Rune and platform libraries. The result describes the languages in this
checkout. Work that has no implementation contributes no lines.

| Files | Class | Purpose |
| --- | --- | --- |
| `kern/*/reference/*` | Dev tool | Frozen inputs, outputs, font metrics and imported tables for comparisons with Rust. |
| `kern/*.kn` | Slop | Application source, including the desktop layout, domain rules and native storage. |
| `kern/desktop/window.py`, `kern/desktop/host.py`, `kern/desktop/paint.py`, `kern/desktop/gtk_ime.py`, `kern/desktop/ime.py` | Slop host | GTK, input methods, drawing and renderer transport. |
| `kern/desktop/catalog.py`, `kern/desktop/diagnose.py`, `kern/desktop/project_form.py`, `kern/desktop/recovery.py`, `kern/desktop/reply.py`, `kern/desktop/revision.py`, `kern/desktop/rewind.py`, `kern/desktop/search.py` | Slop host | Workspace pages, message actions and private sessions. |
| `kern/desktop/limits.py`, `kern/desktop/codex_limits.py`, `kern/desktop/picker.py`, `kern/desktop/handoff.py`, `kern/desktop/harness.py`, `kern/desktop/usage.py` | Slop host | Provider settings and asynchronous usage displays. |
| `kern/desktop/delivery.py`, `kern/desktop/delivery_editor.py`, `kern/desktop/delivery_preview.py`, `kern/desktop/delivery_review.py`, `kern/desktop/delivery_wire.py`, `kern/desktop/grok_review.py`, `kern/desktop/outbox.py`, `kern/desktop/preview.py`, `kern/desktop/queue_page.py` | Slop host | Send scheduling, previews, queues and permission controls. |
| `kern/check`, `kern/verify`, `kern/*/check`, `kern/env.sh`, `kern/store/refresh`, `kern/watch/build.sh`, `kern/*.py` | Dev tool | Build the port, compare it with Rust, refresh fixtures and inventory Rune calls. |
| `kern/store/.gitattributes` | Dev tool | Treat binary table fixtures as binary data in Git. |
| `kern/desktop/.gitignore` | Packaging | Keep local desktop builds out of version control. |
| `kern/rune-needs.md`, `kern/rune-needs/usage.txt` | Documentation | Rune features and their use in the Rust desktop. |

## Runs while BooCode is in use

| Files | Class | Why it stays outside Rust |
| --- | --- | --- |
| `bin/refresh-watchers` | Packaging | Installed as `~/.local/share/omarchycode/refresh-watchers`. Three lines that run `omarchycode refresh-watchers`, which holds every check. Kept so both installers and the documented recovery step keep their path. |
| `omarchy/theme-icon` | Platform binding | Omarchy's theme-set hook directory runs executables. One line that runs `tasto icon install`, which draws and replaces the icon. |
| `omarchy/pbraincode-alerts.service`, `omarchy/pbraincode-upstream.service` | Platform binding | systemd user units. Each starts the Rust CLI's `alerts watch` or `upstream watch`. |
| `omarchy/watch.conf` | Platform binding | systemd drop-in for Omarchy's crash watcher. It puts the crash adapter first on that service's search path, the only hook Omarchy offers into its crash notifications. |
| `omarchy/crash/omarchy-notification-send` | Platform binding | The adapter records crashes with Rust `inbox capture` and routes the click to Rust `diagnose` or an explicitly configured Slop workspace. All other notifications pass through unchanged. |
| `omarchy/key.lua` | Platform binding | Hyprland's configuration language. Binds Super+Ctrl+Shift+A to `tasto open` while the binary exists. |
| `omarchy/parkerrdev.omarchycode/Usage.js` | Extension glue | Script for the bar widget, in QML's JavaScript. It revalidates the JSON from `tasto panel` and arranges rows for drawing. Moving that arrangement into `panel` would make it smaller. |
| `omarchy/parkerrdev.omarchycode/*` | Extension glue | Omarchy shell plugins are QML with a JSON manifest. The widget runs `tasto panel` and `tasto reset-credit` and draws the result. |
| `skills/*/SKILL.md` | Extension glue | Agent skills are Markdown that providers read. Installed under `share/omarchycode/skills`. Organize threads is also compiled into the CLI. |
| `openair/adapter/activity` | Extension glue | OpenAir runs an adapter executable by path. It runs `tasto openair-plugin`, which is Rust. |
| `openair/adapter/*` | Extension glue | OpenAir's plugin manifest and the skill it shows agents. |
| `integrations/run` | Extension glue | `p3code tool` hands its arguments here, except `workspace`, which the CLI runs itself. A command table that runs the bundled Rust binaries or another installed product (Elevate, OpenAir, chatgpt-agent, Brainshell) and allows only their supported modes. It keeps no P3 state. The bundle's own tests run it without an installed CLI. |
| `integrations/browser/extension/*` | Extension glue | Chromium extensions run JavaScript and HTML. The native host they talk to is Rust. |
| `integrations/sync/agent-sync`, `integrations/sync/lib/*` | Belongs in Rust | Bundled copy of agent-sync in Python, run by `p3code tool sync`. It commits, fetches and merges the trusted Git hub, links skills and writes each provider's MCP and rule files. Open: port it to Rust or call an installed agent-sync. |
| `integrations/workspace/hypr/desk.lua` | Platform binding | The Hyprland configuration for an agent desk. `p3code tool workspace new` starts each desk's Hyprland with it. |
| `integrations/shared/hypr/*`, `integrations/shared/examples/config.lua` | Platform binding | Shared workspace layout and keys in Hyprland's Lua. |
| `integrations/shared/install.sh`, `integrations/shared/uninstall.sh`, `integrations/shared/lib.py` | Packaging | Explicit, reversible activation of the shared layout. Links the Lua files and adds or removes marked blocks in `hyprland.lua`. Runs only when someone asks for it. |
| `bin/port-ci` | Dev tool | Compiled into the CLI. When the upstream feature implements a port, it runs BooCode's own `bin/test` on that port inside Bubblewrap without network access. It is local CI for this repository, not application logic. |
| `src/schema.sql`, `src/catalog.sql` | Platform binding | SQLite's language, compiled into the binary. |
| `src/github/watch/query.graphql` | Platform binding | GitHub's GraphQL API, compiled into the binary. |
| `assets/omarchycode.desktop` | Platform binding | freedesktop launcher entry. |
| `assets/Info.plist` | Platform binding | macOS application bundle description. |

## Packaging

| Files | Class | Why it stays outside Rust |
| --- | --- | --- |
| `bin/install`, `bin/activate`, `bin/update-linux`, `bin/package-update`, `bin/build-pbrain` | Packaging | Build, install, activate and upgrade on Omarchy. They run once. `bin/activate` edits Hyprland bindings, enables the widget and adds the crash drop-in, and restores the previous state if a reload fails. |
| `bin/mac-build`, `bin/mac-icon`, `bin/apple-stage`, `bin/apple-install`, `bin/apple-job` | Packaging | Build, sign and install on the Mac and iPhone with Apple's own tools. |
| `remote/phone/ios-release.pbxproj`, `remote/phone/unsigned-ipa` | Packaging | Xcode project and unsigned iPhone archive builder. |
| `integrations/build` | Packaging | Builds the integration binaries and replaces the marked bundle in one step. |
| `openair/package` | Packaging | Installs the OpenAir adapter. |
| `Cargo.toml`, `Cargo.lock`, `clippy.toml`, `.cargo/config.toml`, `*/Cargo.toml`, `integrations/Cargo.lock`, `integrations/clippy.toml` | Packaging | Rust build manifests, the compiler limiter setting and lint thresholds. |
| `.gitignore`, `integrations/.gitignore` | Packaging | Repository ignore lists. |
| `desktop/assets/*`, `desktop/providers/*.svg` | Packaging | The Inter font and provider marks compiled into the desktop. |
| `assets/brain/build.py` | Dev tool | Render the legacy brain references. |
| `assets/*` | Packaging | Icons, marks and the script that renders the BooCode assets. The symbolic icon and Boo bitmap are compiled in. |
| `desktop/providers/LICENSE`, `integrations/*/LICENSE` | Packaging | License notices for the provider marks and adapted sources. The Auto Hillclimb notice is compiled into the CLI. |

## Never ships

| Files | Class | Why it stays outside Rust |
| --- | --- | --- |
| `integrations/auto-hillclimb/examples/*` | Proof | The recorded Hermes run. `p3code experiments hermes` replays its cases, which are compiled into the CLI, without calling a model. |
| `integrations/auto-hillclimb/*` | Documentation | Upstream Auto Hillclimb source kept as a reference. Nothing here runs. The feature is native Rust in `src/experiments`. |
| `proofs/*.bend` | Proof | Bend proofs of the revision and workspace models. |
| `tests/rewind_proof.py`, `tests/receipt_proof.py` | Proof | Replay recorded rewind and receipt evidence. |
| `tests/*` | Dev tool | End-to-end checks that drive the CLI, desktop and fixtures. The Mac update package copies some of them to verify an installation. |
| `omarchy/check*.mjs`, `omarchy/tests/*` | Dev tool | Checks for the bar widget and installed meters. |
| `integrations/check`, `integrations/*/tests/*` | Dev tool | The integration bundle's test suite. |
| `openair/cases.json` | Dev tool | Cases for `bin/check-openair`. |
| `bin/test`, `bin/guard`, `bin/build-quiet`, `bin/rustc-slot`, `bin/offload`, `bin/goal` | Dev tool | Local CI, resource limits for builds, remote test runs and the goal tracker. |
| `bin/bench-*`, `bin/check-*`, `bin/*-results`, `bin/audit-t3`, `bin/prepare-e3`, `bin/paired-*`, `bin/verify-grok`, `bin/rune-mounts`, `bin/*.py` | Dev tool | Benchmarks, release checks and measurement helpers. |
| `inference-bench/*` | Dev tool | A separate inference benchmark page. |
| `website/*` | Documentation | The public site, published separately. |
| `.claude/*` | Dev tool | The agent command for the standing goal. |
| `README.md`, `*/README.md`, `*/DECISIONS.md`, `kern/desktop/PREVIEW.md`, `kern/desktop/limits_host.md`, `remote/pairing-review.md`, `docs/*`, `desktop/*.png`, `remote/phone/*.png` | Documentation | Guides, decisions, screenshots and recorded evidence. |

## Moved into Rust

- **Watcher refresh.** `bin/refresh-watchers` was 104 lines of Python. It
  read each unit from `systemctl`, checked the unit path, owner and
  drop-ins, the process's executable and arguments, found the watcher's
  store from its environment, took both locks without following links and
  restarted the unit, releasing the locks when the old process exited.
  [`src/services.rs`](../src/services.rs) now does all of it and
  `omarchycode refresh-watchers` prints the result. The installed helper
  only calls that command, so `bin/install`, `bin/update-linux` and the
  documented recovery step are unchanged.
- **Themed icon.** `omarchy/theme-icon` drew the icon, replaced it and
  refreshed GTK's cache in shell. `tasto icon install` in
  [`src/icon.rs`](../src/icon.rs) now does that, and the hook only calls it.
  `tasto icon` still prints the SVG for hooks installed by older versions.
- **Agent workspace.** `integrations/workspace/bin/agent-ws` was 466 lines
  of Bash over `hyprctl` and `jq`. It placed agent windows on the agents'
  workspace, moved windows of other programs there, listed the running
  coding agents and ran desks: a Hyprland of an agent's own with its own
  pointer, keys and screenshots. [`src/agent_workspace.rs`](../src/agent_workspace.rs)
  now holds every command with the same output and exit statuses, and
  `p3code tool workspace` runs it without the bundle's Bash. Every program
  it starts goes through one host trait and every `hyprctl` call through one
  function, so its tests answer with a fake and never touch a real Hyprland
  session. Two things changed on purpose. When `hyprctl` itself fails, desk
  records are kept and the command exits with `hyprctl`'s status, where the
  script deleted them. `watch-window` starts `p3code tool workspace watch`.

## Open

- **agent-sync.** The Python sync adapter is the largest piece of run-time
  logic outside Rust. It writes provider configuration and talks to a Git
  hub, so a port needs the existing sync tests carried over first.
- **Bar widget rows.** `Usage.js` groups scoped limits under their parent
  window and totals today's tokens. `tasto panel` could send ready rows.

## pBrainShell absent

pBrain is the packaged engine. It does not use pBrainShell. With only the
CLI and `pbraincode-engine` on the search path, `python3 -B tests/brain.py
APP --live --bundled` makes two consented observations, replays the third
request with zero inference and undoes it. Without the `bs` command a
Brainshell thread fails with a message that names the missing command, the
thread is marked failed and other providers keep working.
`p3code tool brainshell` reports that Brainshell is unavailable.
