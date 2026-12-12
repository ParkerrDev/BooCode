# OmarchyCode verification record

The [goal](goal.md) is active on master. The initial checkout is `9e51313`.
Checks refer to strixy on December 11, 2026 unless otherwise stated. This
inventory is still expanding. Only rows with a reproducible pass count.

## Baseline

- The installed `t3 --version` reports `0.1.9-nightly.20261110.4491`.
  The corresponding [upstream cutoff](https://github.com/pingdotgg/t3code/tree/3cc5aa270d81899ec1b9820df9de7791886d0f6f)
  is the last commit before this goal started. Keep the union of both.
- Inspected `t3 --help`, `t3 thread --help`, the local read-only v2 schema
  and the [Herdr reference](https://github.com/herdrdev/herdr/tree/fc0f99a5c54e40e60270c4f91c20ebaef03bb924).
  The unmodified checkout passed `bin/test`. Those tests cover only part
  of the product. Recheck against each release candidate.
- The first import missed worktree paths, attachment contents and runtime
  history. Many threads have their own checkout. Test with private temporary
  storage and discard the temporary data when done.

## Import rehearsal

Run `bin/check-migration "$HOME/.t3/userdata/statev2.sqlite" target/release/omarchycode`
after a release build. The tool takes a private disposable SQLite snapshot.
On strixy the second rehearsal imported 17,239 messages, 398 worktree thread
assignments, 124,339 activity summaries and 48 attachments. The repeat added
zero messages and zero events. Both integrity checks passed. Every root matched
the source and every attachment matched its SHA-256 digest. The tool deletes
the disposable workspace. Counts change as the source evolves.

- A2-file, verified on Linux with [migration tests](../tests/migration.rs).
  Repeat import, file recovery, refusal to overwrite and rollback on corrupt size.
- A2-root, verified on Linux with the same suite and [rehearsal](../bin/check-migration).
  A missing working directory prevents launch.
- D4-page and D4-race, verified by [store tests](../tests/workspace.rs).
  Paging crosses the 100-item snapshot cap. A stale merge preserves the newer
  local setting. The full network matrix remains open.

## Product

| ID | State | Evidence and next acceptance check |
| --- | --- | --- |
| A1 | Partial | [CLI](../src/main.rs) and [TUI](../src/tui.rs). Expand the upstream workflow inventory and exercise each workflow with T3 unavailable. |
| A2 | Partial | [Import](../src/history.rs). Rehearse a repeat import, local edit, recovery and rollback with attachments and historical worktrees. |
| A3 | Partial | [Manifest](../Cargo.toml). Rust core and Rune clients. Replace remaining service scripts and audit each platform boundary. |
| B1-G | Partial | [Desktop decisions](../desktop/DECISIONS.md). Verify resizing, draft recovery, scrolling and cancellation during four concurrent runs. |
| B1-T | Partial | [PTY test](../tests/terminal.py). Verify the same interactions in a real terminal. |
| B2 | Partial | [Themes](../src/appearance.rs). Verify both themes, scaling, focus and accessibility on every client. |
| B3 | Partial | [Revision tests](../tests/workspace.rs). Exercise inspection, edit, undo and catalog reuse from every client. |
| B4 | Partial | [Git](../src/git.rs). Verify non-primary root selection, missing roots and conflicting paths. |
| C1 | Partial | [Profiles](../src/accounts.rs). Test custom edits, separate authenticated homes, usage, allowed routing and all audited providers. No impersonation or control evasion. |
| C2 | Partial | [Plugin checks](../omarchy/check.mjs). Validate every enabled profile, fresh, stale, unsupported and expired limits and free resets against the panel. |
| C3 | Partial | [Runner](../src/run.rs). Verify cross-provider delegation, isolation, return, progress, cancellation, approval and reconnect. |
| C4 | Partial | [Comparison](../src/analysis.rs). Verify metric coverage, offline behavior and selection through to execution. |
| C5-B | Partial | Verify a Brainshell task end to end with cancellation and recovery. |
| C5-E | Partial | Verify allowed, denied and cancelled Elevate requests through the broker. |
| D1-L | Partial | [Activation](../bin/activate) and [shell tests](../tests/shell.sh). Recheck install, upgrade, undo and crash action on clean Omarchy. |
| D1-M | Untested | [Mac build](../bin/mac-build). The linked Mac was reachable. Verify install and launch on hardware. |
| D2 | Partial | [Phone](../remote/README.md). Simulator initially off. No USB iPhone detected. Verify signing and run the full physical device matrix. |
| D3-L | Partial | Verify installed browser host and actual granted tab lifecycle on strixy. |
| D3-M | Untested | Repeat browser lifecycle on the physical Mac. |
| D4-C | Partial | Test sync convergence and races across separate stores, including offline edits and reconnect. |
| D4-S | Partial | Verify skills and MCP on two enrolled devices and each provider. Check conflicts and local secrets. |
| D4-N | Partial | Verify pairing, revocation and session continuity on LAN and WAN. |
| D5 | Partial | [OpenAir package](../openair/adapter/SKILL.md). Verify named operations with the production runner and on paired hardware. |
| F1 | Partial | [Bend](../proofs/revisions.bend). Add sync, identity separation and task ownership and link to implementation tests. |

## Consolidation

Use the exact revisions in the [inventory](../integrations/DECISIONS.md).
All originals remain intact. Require a clean install without each source,
an upgrade, migration of callers and verified restores before any retirement.

| ID | Project | Port | Retirement |
| --- | --- | --- | --- |
| E1 | dot-code | Partial | Pending |
| E2 | mcp-lazy | Partial | Pending |
| E3 | agent-sync | Partial | Pending |
| E4 | elevate-mcp | Partial | Pending |
| E5 | chatgpt-agent | Partial | Pending |
| E6 | agent-browser | Partial | Pending |
| E7 | agent-workspace | Partial | Pending |
| E8 | shared-workspaces | Partial | Pending |
| E9 | browser-control | Partial | Third-party upstream retained |

## Performance

Use the same release settings, input data, machine, viewport and scripted
streams per comparison. Alternate order. Use cold and warm groups separately.
Require lower median and p95 time to usable input and lower p95 latency for
each shared interaction, reproducible across repeated groups. Record resource
use, sample counts and raw observations. Track unmeasurable workloads.

| ID | Comparison | State |
| --- | --- | --- |
| F2-1 | Original T3 | Untested |
| F2-2 | E3-Code | Untested |
| F2-3 | T1 Code | [First marker only](startup.md), input readiness open |
| F2-4 | T3.5 Code | Untested |
| F2-5 | T3Libre | Untested |
| F2-6 | T3Kanban | Untested |
| F2-7 | Phoenix | Untested |
| F2-8 | T3 Code Copilot | Untested |
| F2-9 | Orca | Untested |

## Resume

Run `git status -sb`, inspect recent commits and start with unfinished tests.
Next, verify terminal interaction under load and close the remaining
provider and session gaps. Preserve
existing work and keep device-specific checks separate from local tests.
