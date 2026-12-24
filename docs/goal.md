<a id="finish-pbraincode"></a>

# Finish BooCode in Rust and Rune

BooCode is the current name for P3 Code. Keep all the original workflows,
compatibility requirements and [verification checks](progress.md), including
consent for pBrain and pBrainShell. Earlier names identify the versions
used in those checks.

Use the private `rust-branch` for the Rust application and Rust Rune UI.
The separate Slop effort owns `slop-branch`. Leave ongoing work on
`kern-port` with its owner. Keep both implementations private. Publish
only reviewed website files with authorization. Preserve the original
release target and verification thresholds.

Keep the desktop responsive. Use `bin/build-quiet` on Omarchy, one
low-priority job at a time, and run tests focused on the changed behavior.
Reuse the local cache. Keep temporary output in the ignored target directory
on disk. Defer heavy work when another measurement is running.

From the checkout, run `bin/goal` for the current evidence inventory or
`bin/goal --open` for outstanding rows and changed upstream files.
For changes to the Rust desktop Usage report, run `bin/build-quiet usage-test`.
This exercises the store and Rune together with disposable profiles.

Some reproduction commands below refer to [retired test scripts](progress.md#g13-tests-test-purge-and-build-guard-december-13).
Check the current tree before running them. The historical scripts are
available at `20ef2c9`. A missing runner leaves its evidence stale until a
current check covers the same behavior.

`bin/goal --benchmarks` checks desktop input, [repeated edits and resource use](composer-benchmarks.md), terminal search,
[Rewind timings under load and paired build checks](rewind-latency.md),
including [160 timed branches on the skill update](skill-output-rewind.json)
and [800 timed branches](rewind-load.json) across the browser release
builds and the earlier queue editor, [Mac uploads](phone-files-checks.json),
[tool review timings](../website/tool-review.json), [interrupted desktop sync](../website/sync.json),
[offline drafts and gateway comparisons](../website/drafts.json),
[settings and drafts on the installed pair](installed-sync.json),
[Action learning and replay](../website/learning.json),
[164 count requests](../website/action-requests.json),
[scripted pick history](choice-checks.json),
[failed count recovery and the cost of verifying results](action-language.md#fix-a-failed-count),
[long history searches in four panes](history-search.md), including
[40 searches with the installed CLI](installed-history.json),
[project naming conventions](../website/naming.json),
[changes to issue branch formats](branch-actions.md),
[release titles before and after a rule change](release-titles.md) and
[reviewed project skills](project-skills.md).
For the [additional history workloads](history-search.md#four-panes-during-local-inference)
run `python3 -B tests/history_load.py` and `python3 -B tests/history_scan.py`.
These check local inference overlap and compare the installed search
with an experimental database query.
`bin/skill-results` checks the [six-project comparison](../website/skill-comparison.json),
the five [earlier runs](../website/skill-transfer-fifth.json)
and the [two-way skill transfer](paired-skills.json). The
[skill output release](skill-output-checks.json) and the
[browser release](browser-grant-checks.json) verify the same Rust suites as
the [desktop test record](draft-restart-checks.json), which lists the six tests
run separately, [OpenCode variant routing](model-rankings.md#opencode-variants)
and both desktop render sets. Use `python3 -B tests/opencode_catalog.py`
to check automatic discovery and routing with two local connections. Compare the [effort picker](effort-live.json)
with `python3 -B tests/effort_desktop.py ~/.local/bin/p3code ~/.local/bin/omarchycode-desktop /tmp/p3-effort`
in a new output directory. The benchmark command
also checks the original six [interrupted desktop sends](countdown-recovery.json),
[three restarts and an active turn on the browser release](desktop-recovery.json)
plus [provider changes during the first countdown](first-send.json)
and [40 simultaneous send trials](phone-delivery.json). The
[skill release checks](skill-output-workflows.json) repeat the send races,
changes of destination, draft recovery and live withdrawal. Reproduce the races
with `python3 -B tests/phone_delivery.py ~/.local/bin/p3code --runs 20`
on each computer. Both clients use local test providers.
Run `python3 -B tests/first_send.py ~/.local/bin/p3code /tmp/p3-first-send`
in a new output directory on either host. Add `--desktop` on Omarchy
to exercise the installed Rune client in an isolated desk.
To repeat one in a private Omarchy desk, run
`python3 -B tests/countdown_desktop.py ~/.local/bin/p3code ~/.local/bin/omarchycode-desktop /tmp/p3-countdown-check`
with a fresh output directory. Use `tests/active_turn_desktop.py` with
the CLI and a new output directory to check Escape during a running turn.
For [repeated Escape](escape-draft.json), use
`python3 -B tests/escape_draft.py ~/.local/bin/p3code /tmp/p3-escape`
on either computer. Use a fresh directory with `--desktop` for the Rune
test on Omarchy. Check deliberate cancellation with
`python3 -B tests/escape_stop.py ~/.local/bin/p3code` in either terminal
and `python3 -B tests/desktop_stop.py ~/.local/bin/p3code` on Omarchy.
Reproduce [private draft recovery](draft-restarts.json) with
`python3 -B tests/draft_restart.py ~/.local/bin/p3code /tmp/p3-draft`.
Use a fresh output directory for each run. Add `--retry` to interrupt a
write and `--desktop` for Rune on Omarchy. To test continuous input and
a new draft during Undo, run
`python3 -B tests/draft_typing.py ~/.local/bin/p3code /tmp/p3-typing`.
Run
`python3 -B tests/terminal.py ~/.local/bin/p3code --countdown-only` for
a terminal restart with an attachment and three failed session writes.
Run `bin/request-results --installed` to compare the installed CLI,
desktop, gateway and engine to the [installed build](installed-checks.json).
It replays 164 count requests and checks failed inputs, explicit retries,
branch rules, rollback, pick history, Grok failures, queue recovery, project
skill approval, terminal draft recovery and context transfer in empty projects.
Run `python3 -B tests/grok_tool_inputs.py ~/.local/bin/p3code` to check
[nested Grok tool inputs](grok-turn-checks.json) and terminal queue
recovery offline. The separate `bin/verify-grok --handoff`
uses real Grok and Codex quota for a temporary file and two replies.
Use `bin/verify-grok --long` to include 40 local messages and an attachment.
On Omarchy, `bin/check-picker-login` stops at the official sign-in request
in an offline home and checks cancellation and retry. Run
`bin/bench-choices` to check the two sets of scripted decisions.
`bin/goal --benchmarks` checks
the [interrupted T3.5 attempt](t35-input.md) separately and
lists the coverage for each [reference app](comparison-builds.md).
`bin/goal --json` includes category counts, comparison evidence and the
separate `workflows` audit. The [T3 comparison](t3-changes.json)
includes the [pinned review](t3-review.json). Run
`bin/audit-t3 UPSTREAM_CHECKOUT INSTALLED_APP_ASAR --changes` with the
four recorded commits and tag v0.1.16 available in the checkout.
Compare the output with `docs/t3-changes.json`. The
[source inventory](progress.md#a1-december-13-source-inventory) lists
acceptance checks for the changed guides, new methods and protocol changes.
Each December 12 workflow has a state,
evidence and an open acceptance check. These overlap the product
inventory and stay out of its totals. The
separate `phone_checks` in `bin/goal --json` track ten simulator
scenarios, device installation and physical reconnection.
Use `python3 -B tests/phone_agents.py` with the installed Omarchy gateway
and the simulator at Connect. Check the [agent tree](delegation.md#on-iphone),
independent cancellation, collapsed status and draft retention.
The [Rune timing pairs](phone-agent-timings.json) cover 36 and 256 threads.
Run `bin/check-phone --countdown-only` on the
[prepared simulator](../remote/README.md#reproduce-the-simulator-control-check)
to check a competing desktop send and a restart before delivery. Add
`bin/check-phone --pending-only` for a separate draft, two photos
and a second paused follow-up after the competing send. Use
`python3 -B tests/phone_trio.py mac` to check shared drafts against
the installed clients after an interrupted sync. A change
to the recorded [phone inputs](phone-recovery-checks.json) reopens
the affected passes. `bin/goal --open` lists the tests to repeat.
Neither a simulator run nor signing alone establishes an installation.
For D4-C and F1 the command checks the recorded sync and proof inputs. A
change reopens the row as `Stale` and lists the affected files in
`changed_inputs`. Reproduce the affected checks before refreshing their
record. These commands only read the local record. They do not change
the active goal or award credit for
matching an upstream method name. For a new thread with no unfinished
goal, `bin/goal --command` prints the following command.

```text
/goal Finish BooCode in Rust and Rune on the private rust-branch against docs/goal.md, both December briefs and the December 13 requests (diagnose straight into a draft, T3's usage window with reset credits for every linked ChatGPT account and easy account management, T3's usage statistics, first-request context per reply, harness default versus P3 Code lean launch). Aim for 100% completion. Keep implementing, testing, measuring and fixing until reproducible evidence supports at least 99.5% completion overall and in every category, with every required outcome verified. Cover Rust/Rune desktop, terminal, iPhone, browser, Omarchy, Mac, sync, providers, Actions, learning, Boo, the site, integrations, migrations and proofs. Close the T3, Herdr, Hermes and OpenCode workflow gaps. Benchmark every category on matched workloads and improve until leading on comparable metrics. Report losses and missing evidence. Preserve data, licenses and originals through verified recovery. Keep approval gates for upstream ports and external submissions. Continue independent work through blockers. Keep docs/progress.md current with evidence, remaining gaps and next actions. Never round up, drop a requirement or declare success from a test count alone. Follow the subsequent December 13 and 14 instructions while completing this checklist. Keep the Slop rewrite with its separate owner on slop-branch. Preserve concurrent edits and keep application sources private. Use a single low-priority job, focused checks and the quiet build limits. Protect desktop responsiveness and leave local-model work until last.
```

## Establish the baseline

Use the December 11 and 12, 2026 briefs. Preserve working features and local changes.
Start with the current checkout, its instructions, [design decisions](decisions.md),
[integration inventory](../integrations/DECISIONS.md), [device setup](../remote/README.md)
and [measurements](startup.md). The first Rune implementation was `9e51313`.
Recheck the live state before deciding what to build.

1. Pin the latest upstream T3 Code revision available at the cutoff and identify
   the user's installed build. Inventory both from source, commands, UI, settings,
   protocols, tests and release notes. Record every user-facing workflow, including
   features absent from the README. Use the union as the parity target.
2. Create or resume `docs/progress.md`. Give each workflow, new requirement,
   platform, source migration and benchmark a stable ID. Split items where the
   outcomes can differ. Record the acceptance test, status, tested revision,
   environment, evidence path and next action. Keep private data out of evidence.
3. Reproduce gaps and fix them in working slices. Run focused tests, exercise the
   actual interface and update the record after each slice. Keep implementing
   after the audit. Carry forward failed tests and unavailable targets. On resume,
   recheck stale results and continue with the highest-impact open work.

Use `$parker-design-taste`, `$enrico-design-taste`, `$power-of-ten-rust`,
`$omarchy-make-app`, `$omarchy-make-plugin`, `$ios-app-dev`, `$openair`,
`$openair-plugin`, `$artificial-analysis`, `$reverse-engineer-anything` `$humanizer` and
`$untangle-codebase` in their respective areas. Both optional cleanup passes are selected. Remove comments
that restate code, remove tests that cannot catch a real regression and repair
tests that fail on correct behavior. Keep meaningful coverage. Follow the
machine's agent workspace and Elevate rules for GUI and privileged operations.

## What must work

### A. Replace T3 Code

- **A1.** Implement all audited T3 workflows in P3 Code. Cover projects,
  threads, search, attachments, context, streaming messages and tool activity,
  approvals, cancellation, retry, resume, model and session controls, settings,
  shortcuts, notifications, background jobs and scheduling. Include embedded
  terminals, Git changes, diffs, worktrees, reviews, PRs and remote workflows.
  Include all [GitHub workflows](github.md#parity-checks) from the installed
  and upstream builds. The December 12 expansion also includes the
  [Hermes workflows](delegation.md#hermes-workflows) in addition to full T3 parity.
  Compare [OpenCode](https://github.com/anomalyco/opencode) as another reference.
  Expand this list from the audit. Verify operation with T3 closed and unavailable.
  - **A1-upstream.** Automatically review new T3 Code and Herdr commits.
    Present the source, independent assessment, port recommendation, risks
    and tests. Require one explicit approval for both writing and pushing
    each port. Keep unapproved changes out of the fork. Verify deduplication,
    catch-up, failure recovery, local CI and exact published revisions.
    [Check both background services after updates](upstream.md#after-a-linux-update)
    and [replay recommendations](upstream.md#checking-a-recommendation-against-the-clients)
    against known local behavior before changing the reviewer.
- **A2.** Migrate existing projects, history, attachments, events, settings,
  sessions and outstanding work safely. Test repeat imports, interrupted imports,
  conflicts, rollback and recovery against representative copies. Preserve source
  data, IDs and local edits. Never replay a side effect or silently drop state.
  Document and track any state that still requires T3.
- **A3.** Rewrite application logic, rendering, orchestration, storage, sync and
  integrated services in Rust. Use [Rune](https://github.com/anomalyco/rune)
  for the graphical UI and a native Rust TUI over the same core. Keep only
  necessary platform bindings, packaging, extension glue and proof files outside
  Rust. Inventory and justify those boundaries. A launcher or shell wrapper
  around another product leaves its replacement open.
  Ship pBrain and P3 Code as one product. Test with pBrainShell absent.

### B. Design the workspace

- **B1.** Use [Herdr](https://github.com/herdrdev/herdr) as the interaction
  reference for both GUI and TUI. Run at least four real agents concurrently.
  Split, switch, resize, zoom, restore and close panes while other agents stream.
  Preserve drafts, scroll position, focus, layout and thread identity. Verify
  keyboard use, small windows, long histories and independent cancellation.
- **B2.** Default to pure black with a blue Send button. Keep the System
  option for Omarchy palette, icon and accent changes. Preserve existing
  preferences. Check contrast, focus, motion, scaling, touch and legibility
  across clients. Capture both themes on real workflows.
- **B3.** Edit any user or agent message, inspect and undo revisions, and show
  how edits affect later context. Save every submitted prompt and user revision
  from every client in a searchable, reusable catalog. Verify cross-device reuse
  and persistence after restart. Editing must never rerun prior tools by itself.
  Support redo, resend, regeneration and persistent branches from messages
  by either speaker. Return to any branch. Verify rollback of conversation
  edits and of file changes separately, preserving unrelated local work.
- **B4.** Open several repositories and folders as one project. Route context,
  terminals, changes, worktrees and agent actions to the selected roots. Test
  duplicate filenames, different branches and a missing or disconnected root.

### C. Providers and agents

- **C1.** Retain every audited T3 provider. Make custom providers addable,
  testable and editable from the UI without rebuilding. Support multiple
  authenticated accounts per provider with separate profiles, app-local IDs,
  configuration, credentials, sessions, caches, usage and authorized proxy
  settings. Test account switching, routing and isolation under concurrency.
  Allow authorized proxy failover. Exclude machine impersonation and rotation
  to bypass provider controls. Record this scope difference explicitly.
- **C2.** Reflect exactly the enabled accounts in the app, Omarchy Agents panel
  and top-bar button. Show each provider's real limits, usage windows, remaining
  allowance, reset times and available free resets. Distinguish unsupported,
  stale and offline readings from zero. Test refresh, disable and re-enable.
  Adapt Omarchy’s native Agents layout for P3 Code. Let users review and
  redeem a supported provider’s free reset from its row. Confirm the
  account and credit before spending it and preserve token history.
- **C3.** Let a user or parent agent delegate work to another provider and
  account, choose context and workspace isolation, follow progress, resolve
  approvals, cancel and collect the result. Test simultaneous children, failure,
  reconnect and return to the right parent without leaking credentials.
- **C4.** Integrate Artificial Analysis into model discovery and selection.
  Compare capability, speed, latency and price with units, metric version,
  source, freshness and missing values. Verify model mapping, selection and
  an actual provider run. Handle offline and rate-limited requests.
  Inspect the public website for missing metric provenance. Distinguish
  the website's current label from the version attached to a score.
- **C5.** Exercise Brainshell from setup through a live task, tool use, progress,
  cancellation, recovery and result delivery. Verify Elevate MCP's allowed,
  denied and cancelled paths through its existing privilege boundary.

### D. Devices and Omarchy

- **D1.** Build, install, upgrade, launch and verify the GUI and TUI on strixy
  and Parker's physical Mac. Verify a clean Omarchy installation too. Make
  Super+Ctrl+Shift+A and the default bug diagnosis action open P3 Code.
  Show a reviewable diagnosis draft before sharing logs. Preserve other bindings
  and provide a tested undo path. Leave system-managed Omarchy files untouched.
  - **D1-inbox.** Accept application crashes, P3 Code failures and tool
    failures into P3 Code. Allow a user to start a scoped repair. Draft
    issues for diagnosed Omarchy bugs and require review and explicit approval
    before publication. Check privacy, repeated crashes and ambiguous delivery.
- **D2.** Deliver a signed, installed Rune client on Parker's physical iPhone.
  Test pairing, pane overview and switching, composing, editing, delegation,
  approvals, cancellation, changes, prompts, settings, backgrounding and
  recovery over Wi-Fi and cellular. Verify safe areas, keyboard and touch.
  Simulator and cross-build results are separate milestones.
- **D3.** Install and exercise the Agent Browser extension and native host on
  both desktops. Complete an agent-driven task in a granted tab. Test reading,
  approved interaction, navigation, permission denial, stale page references,
  revocation, browser restart and isolation from other tabs and accounts.
  Reproduce the [granted tab checks](browser-check.md) on Omarchy with
  `python3 -B tests/browser_grant.py --model --expiry /tmp/p3-grant` in a fresh
  output directory. This uses a disposable Brave profile.
- **D4.** Pair trusted devices, sync settings, prompts, skills and MCP definitions
  across devices and supported providers, and control live sessions over LAN
  and WAN. Verify encrypted connections, explicit grants, conflict handling,
  offline edits, reconnection, idempotent delivery, revocation and recovery.
  Keep machine-local paths and credentials separate. Prove convergence after
  competing edits and continuity when switching networks mid-task.
  Pair via QR. Try the local route before a configured remote route. Check
  T3 hosted sync compatibility and retain direct pairing independently.
- **D5.** Ship an OpenAir plugin using its supported interfaces. Expose useful
  session status and permissioned actions through the app and MCP. Exercise
  discovery, launch, monitoring, approvals, denial and reconnect on paired
  devices. Keep permissions scoped to the requested action.

### E. Consolidate the nine projects

Audit each source at a recorded revision, including local changes and unpublished
commits. Track each capability, its Rust destination, tests and remaining callers.
Reconcile duplicated features. Preserve licenses, notices and history. Integrate
the following sources into P3 Code.

| Source | Workflows to exercise |
| --- | --- |
| [dot-code](https://github.com/ParkerrDev/dot-code) | Agent commands, orchestration and existing entry points |
| [mcp-lazy](https://github.com/ParkerrDev/mcp-lazy) | Discovery, lazy launch, caching and account boundaries |
| [agent-sync](https://github.com/ParkerrDev/agent-sync) | Rules, skills, MCP, ownership, conflicts and recovery |
| `integrations/sudo`, once [elevate-mcp](https://github.com/ParkerrDev/elevate-mcp) | Broker installation, scoped operations and approval handling |
| [chatgpt-agent](https://github.com/ParkerrDev/chatgpt-agent) | Session selection, task execution and turn delivery |
| [agent-browser](https://github.com/ParkerrDev/agent-browser) | Extension, host and agent control |
| [agent-workspace](https://github.com/ParkerrDev/agent-workspace) | Isolated desks, window lifecycle and cleanup |
| [shared-workspaces](https://github.com/ParkerrDev/shared-workspaces) | Layouts, bindings, sharing and rollback |
| [browser-control](https://github.com/TheSethRose/browser-control) | Licensed browser actions and content handling |

Reproduce the [installed MCP checks](mcp-cancellation.json) with
`python3 -B integrations/lazy/tests/starting.py ~/.local/bin/p3code tool`
and `python3 -B integrations/lazy/tests/profiles.py ~/.local/bin/p3code tool`.
Both use a local test server and disposable profiles.

For each owned project, migrate callers, installers, hooks and stored data.
Verify a clean installation and an upgrade with all original checkouts and
standalone services absent. Test restoring backups of source, local work and
repository metadata. Verify the integrated replacement is recoverable from
the destination before deleting any original. Record the exact owner, target,
authority and outcome for each retirement. Only remove verified, authorized
ParkerrDev originals after these checks pass. Preserve third-party upstreams,
including TheSethRose/browser-control. Track independent dependencies and
pending retirements separately from completed ports.

### F. Prove correctness and speed

- **F1.** Run machine-checked Bend proofs for explicit invariants covering
  revisions, sync convergence, account separation and task ownership. State
  assumptions and connect each model to regression tests of the Rust behavior.
  Record what was proved and what remains outside each model.
- **F2.** Benchmark original T3 Code, E3-Code, T1 Code, T3.5 Code, T3Libre,
  T3Kanban, Phoenix, T3 Code Copilot and Orca. Identify and pin actual sources
  and builds. Compare TUI to TUI and GUI to GUI on matched hardware, release
  settings, project history and repeatable provider streams. Include single
  and multi-agent workloads wherever supported.
- **F3.** Define shared speed tests and win criteria before running them.
  Measure cold and warm time to usable input, input-to-paint, pane switching,
  long transcript scrolling and rendering under concurrent streams. Record
  median, p95, variability, idle and loaded CPU, memory and GPU use. Keep raw
  samples, commands, fixtures and environment details. Separate provider delay.
  Optimize and rerun until faster on the agreed comparable speed tests for
  each competitor. Report ties, losses, missing builds and unsupported workloads
  explicitly. First text alone cannot establish interactive speed.

### December 12 additions to A, B, C and D

- A1. Match the T3 Code setup, provider readiness, project selection, import
  and settings flows in Rust. Include Codex, Claude Code, OpenCode and T3
  projects, chats and compatible configuration. Support repeat imports.
- A2. Offer agent organization, logical project folders, short thread titles,
  preview and undo. Preserve execution roots and branch history. Reserve
  lightning for Actions. Organize threads opens a separate thread with
  an editable, unsent `$organize-threads` skill draft. Let the user choose
  the provider, model and reasoning effort before explicitly sending.
- B. Use P3 Code branding with the P3 monogram. Compare type, state feedback,
  gestures, animation, pickers, resizing and support with T3. Simplify the site
  using the T3 Code, Blood and OpenCode references.
- B and C. Open composer actions, prompts and Artificial Analysis in place.
  Retain full sidebar pages. Support a typed action trigger, search, editing,
  management, local execution, model invocation and interactive rankings.
  Ship the Artificial Analysis skill.
- A2. Rename projects, change repository checkouts, fork a live thread and
  combine conversation contexts without interrupting the original agents.
- A and B. Show the active model and reasoning effort in the composer.
  Make pull requests directly accessible and offer a verified in-app update.
- D. Use camera and QR pairing without asking for a network address.
- Hugging Face integration is deferred by request.

## December 12 daily workflows and Actions

- **A1-T10.** Hold sends before dispatch. Undo restores the original draft
  without a message, provider call, tool call or interruption to the active
  turn. Let people reorder, withdraw and edit queued follow-ups. Keep them
  separate by thread and pause after failure, cancellation or restart.
  After dispatch, let the user rewind into a clean branch. Surface limits
  on provider recall and changes outside the transcript. Exercise desktop,
  terminal and iPhone with attachments, pane changes and late events.
- **A1-T11.** Test a provider handoff with a long recent transcript, draft
  and files. Indicate what transfers and when. Verify Grok returns a real
  result or a visible reason for stopping. Verify multiple Codex profiles
  and provider sign-in from the picker through official login flows.
- **B3-drafts.** Save project prompts for later. Test reuse after restarting,
  offline edits on both sides, conflicts, removal, undo and reconnect.
- **C4-plans.** Browse measured models without typing. Show score by effort,
  source, freshness, a compact chart comparison and quick model details.
  Match the reference video against the running effort cards. Compare
  plans using account-specific usage, observed costs and known subsidies.
  Keep sourced commentary separate from scores. Refresh automatically
  and test the default choice against enabled, available providers.
- **Actions.** Record successful tasks, turn reviewed examples into reusable
  parameterized operations and score repeat requests locally. Test exact
  matches, ambiguous input, abstention, compact numbered selection, argument
  binding, failure, improvement, skill updates, revision history and rollback.
  Measure selection, execution and end-to-end latency separately. Count actual
  provider tokens and check result quality against first runs. For
  [project skills](project-skills.md), compare the same unseen requests
  with no guidance, written rules and learned guidance. Check changes
  to those rules, conflicting edits, provider switching and rollback.
- **Website.** Show how an Action is learned and repeated, the other learning
  loops, and differences from T3, OpenCode and Hermes. Test Boo's head turn,
  particle brain, reduced motion and fallback. Connect claims to the measured
  builds and retain comparisons where P3 Code loses or lacks evidence.

## December 13 requests

These came from Parker on December 13, 2026. They join the inventory with
stable IDs and count like every other outcome.

- **G13-diagnose.** "Diagnose with AI", from the crash notification or the
  inbox, puts Omarchy's own crash prompt (the text `omarchy-agent-crash`
  gives OpenCode and Claude Code) and the `coredumpctl` logs straight into
  a new P3 Code draft. No review window, no extra questions, no send.
- **G13-limits.** Settings, Usage limits matches T3 Code's usage window:
  one pooled card per quota window, one bar per account with the even-pace
  line, reset countdown and banked credits, an account card with plan,
  sign-in, left, resets, even pace and restore share, and T3's "Use a reset
  credit?" confirmation. Every linked ChatGPT account shows, including ones
  hidden from the model picker, and each can redeem its own reset credit.
  Adding an account, signing one in and showing or hiding it in the picker
  happen on the same page.
- **G13-statistics.** Match the rest of T3 Code's Usage page: range choice,
  totals (processed, cached and uncached input, output, cache savings), cost
  and token share by provider, the token chart over time and the models table.
- **G13-context.** Under each reply, show how many tokens the first model
  request carried, as the provider reported it, and which launch produced it.
- **G13-harness.** For each agent harness P3 Code can slim (Codex, Claude
  Code), switch between the harness's own default and P3 Code's lean launch,
  from Settings, Providers and from the reply caption. The lean launch keeps
  the user's instructions, sign-in and built-in tools, and leaves out MCP
  servers, plugins, apps and skills. Measure both launches on the same
  prompts and report the difference.
- **G13-voice.** Dictation into the draft with local transcription, never
  sent automatically, Escape discards.
- **G13-recovery.** An older client facing a newer workspace stops once with
  a clear message and leaves the data untouched; services do not restart in
  a loop.
- **G13-t3-parity.** T3 Code's message buttons, new project sources and
  context handoff row, measured against the upstream source.
- **G13-name.** BooCode was selected. Preserve the older command names for upgrades.
- **G13-tests.** Every test in the suite gives a clear signal. A build or test
  run can never starve the desktop: `bin/test` runs under `bin/guard`, and
  the agents' slice has a memory ceiling well under the machine's memory.
  Heavy Rust work can run on the Mac with `bin/test --rust-on mac`.
- **G13-models.** The Artificial Analysis button in the sidebar opens its own
  page or window, where the rankings can be searched and read at length.
  Smaller details stay in popups. Slopalytics, Artificial Analysis and
  Hugging Face are first-class model sources. Intelligence numbers on models
  are gray, because red reads as a warning.

Standing rules for all of the above: no em dashes or their stand-ins, lowercase
commit messages authored as ParkerrDev on rust-branch, no assistant attribution,
commit or push only when asked, root only through elevate, nothing under
`/usr/share/omarchy` edited, agent windows only on the agents' workspace,
Power of Ten Rust, private data never sent to outside services, multiple
accounts without impersonation or rotation to get around provider limits.
Live paid accounts are used only with Parker's consent.

## Completion rule

Aim for 100% completion. Keep working until there is reproducible evidence
for at least 99.5% completion overall and in **each** category. Every required
outcome still has to pass. A high aggregate cannot compensate for an unfinished
workflow, an untested device, a missing comparison or a failed recovery.

1. Reconcile the December briefs, the baseline and the workflow inventory.
   Track independently testable outcomes under A through F, the daily
   workflows, Actions and the website. Include every applicable platform,
   provider, migration and benchmark. Give each outcome a stable ID.
2. Count a verified outcome once. Record the tested build, environment,
   acceptance criterion, reproduction command or steps, result and evidence
   in [progress](progress.md). Reopen checks affected by a regression or
   a changed dependency. Keep partial, blocked, stale, failing and untested
   outcomes in the denominator. Record explicit scope decisions.
3. For each category and for all distinct outcomes together, use
   `verified / total`. Check the threshold with `200 * verified >= 199 * total`
   before displaying a rounded value. An incomplete inventory or an empty
   category has unknown coverage. Do not turn test counts, time spent or
   the coarse inventory into a completion estimate.
4. On every continuation, check the last result against its evidence, then
   work on the highest-impact open outcome. Reproduce, fix, exercise the
   real workflow, rerun affected benchmarks and update the record. If one
   path needs approval or access, keep working on independent items.
   Preserve the approval and recovery requirements above.

Run `bin/test`, new regression suites, local CI, release builds, proofs and
end-to-end device checks on the final candidate. Verify clean installs,
upgrades and recovery. Reconcile the audit against the delivered behavior
and rerun affected checks after fixes. Supply concise installation and usage
instructions, evidence paths, benchmark results and repository outcomes.

Report verified items over total inventoried items, with partial, blocked and
untested items listed separately. Never round up to 100%. Keep scope differences
visible. A missing device, permission, comparator or unverified migration stays
open. Continue independent work and identify the exact outstanding dependency
when nothing else can advance. Only mark complete when every required outcome
has passed and any change to the original scope has been explicitly resolved.
