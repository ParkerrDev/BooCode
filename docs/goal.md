# Finish BooCode

OmarchyCode was renamed to BooCode. The original scope below, all
compatibility requirements and the checks in [progress](progress.md)
remain active. Include the consent-based actionshellengine and actionshell integration
checks recorded there. Paste this into a new goal in the same checkout.

```text
/goal Finish BooCode on master against every requirement in docs/goal.md. Audit the current build, then implement, install, measure and verify the remaining work. Keep docs/progress.md current so another session can resume. Work through independent tasks when blocked. Claim 100% only when every requirement has reproducible evidence and no unresolved gaps remain.
```

## Establish the baseline

Use the December 11, 2026 brief. Preserve working features and local changes.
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
`$openair-plugin`, `$artificial-analysis`, `$reverse-engineer-anything` and
`$untangle-codebase` in their
respective areas. Both optional cleanup passes are selected. Remove comments
that restate code, remove tests that cannot catch a real regression and repair
tests that fail on correct behavior. Keep meaningful coverage. Follow the
machine's agent workspace and Elevate rules for GUI and privileged operations.

## What must work

### A. Replace T3 Code

- **A1.** Implement all audited T3 workflows in OmarchyCode. Cover projects,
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
  Ship Action Shell Engine and BooCode as one product. Test with ActionShell absent.

### B. Design the workspace

- **B1.** Use [Herdr](https://github.com/herdrdev/herdr) as the interaction
  reference for both GUI and TUI. Run at least four real agents concurrently.
  Split, switch, resize, zoom, restore and close panes while other agents stream.
  Preserve drafts, scroll position, focus, layout and thread identity. Verify
  keyboard use, small windows, long histories and independent cancellation.
- **B2.** Make System the default. Follow Omarchy's theme, icons, accent and
  logo on theme changes. Keep a white `>_` inside the Omarchy mark. Preserve
  Parker's optional Pure black appearance with OpenAir's black canvas, neutral
  controls and white content. Check contrast, focus, motion, scaling, touch and
  legibility across clients. Capture both themes on real workflows.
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
- **C5.** Exercise ActionShell from setup through a live task, tool use, progress,
  cancellation, recovery and result delivery. Verify Elevate MCP's allowed,
  denied and cancelled paths through its existing privilege boundary.

### D. Devices and Omarchy

- **D1.** Build, install, upgrade, launch and verify the GUI and TUI on strixy
  and Parker's physical Mac. Verify a clean Omarchy installation too. Make
  Super+Ctrl+Shift+A and the default bug diagnosis action open OmarchyCode.
  Show a reviewable diagnosis draft before sharing logs. Preserve other bindings
  and provide a tested undo path. Leave system-managed Omarchy files untouched.
  - **D1-inbox.** Accept application crashes, BooCode failures and tool
    failures into BooCode. Allow a user to start a scoped repair. Draft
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
the following sources into OmarchyCode.

| Source | Workflows to exercise |
| --- | --- |
| [dot-code](https://github.com/ParkerrDev/dot-code) | Agent commands, orchestration and existing entry points |
| [mcp-lazy](https://github.com/ParkerrDev/mcp-lazy) | Discovery, lazy launch, caching and account boundaries |
| [agent-sync](https://github.com/ParkerrDev/agent-sync) | Rules, skills, MCP, ownership, conflicts and recovery |
| [elevate-mcp](https://github.com/ParkerrDev/elevate-mcp) | Broker installation, scoped operations and approval handling |
| [chatgpt-agent](https://github.com/ParkerrDev/chatgpt-agent) | Session selection, task execution and turn delivery |
| [agent-browser](https://github.com/ParkerrDev/agent-browser) | Extension, host and agent control |
| [agent-workspace](https://github.com/ParkerrDev/agent-workspace) | Isolated desks, window lifecycle and cleanup |
| [shared-workspaces](https://github.com/ParkerrDev/shared-workspaces) | Layouts, bindings, sharing and rollback |
| [browser-control](https://github.com/TheSethRose/browser-control) | Licensed browser actions and content handling |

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

## Completion rule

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
