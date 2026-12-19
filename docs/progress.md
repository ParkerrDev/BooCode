# BooCode verification record

The [goal](goal.md) is active on master. The initial checkout is `9e51313`.
Checks refer to strixy on December 11, 2026 unless otherwise stated. This
inventory is still expanding. Only rows with a reproducible pass count.

## Desktop redesign, December 12

Application revision `cc75d99fd85a9f49e5078c236176158a851bb45b` includes
`e71c0e3`. See the [workspace and settings guide](../desktop/DECISIONS.md#conversation-and-settings).
I compared T3 Code at `3cc5aa2` with the old Rune workspace, including
the sidebar, composer, picker, conversation hierarchy and settings
navigation. The [four-pane view](../desktop/workspace.png), [Git sidebar](../desktop/conversation.png),
[provider picker](../desktop/picker.png), [usage meters](../desktop/usage.png)
and [appearance controls](../desktop/settings.png) are installed Rune renders
with synthetic content. The screenshots illustrate layout and interaction.
They make no claim about provider availability or a real account's usage.

- `bin/test` and network-isolated `bin/port-ci` passed on separate
  source exports. The standard run passed 119 workspace Rust tests
  including 34 desktop tests, 24 integration Rust tests, browser and
  service fixtures, both Bend proofs and the GitHub Actions routing check.
  The two Rust tests that require external programs passed separately.
  `bin/check-agents ~/.local/bin/boocode --desktop --history` used
  four installed Codex processes against a loopback fixture and four
  4,096-message histories. It checked focus, scrolling, resize, zoom,
  account routing, cancellation and draft retention.
  `bin/check-actionshell ~/.local/bin/boocode --desktop --analysis`
  selected Qwen4 Low through Artificial Analysis and exercised live
  ActionShell progress, tool reads, denial, cancellation and recovery.
- `bin/install` on strixy and the Apple Silicon package from
  `bin/mac-build` passed. The paired Mac verified checksums, performed
  two isolated upgrades, migration and rollback with `bin/check-mac`,
  installed the ad hoc signed application and passed deep strict signature
  verification. Both installed copies passed `--check-ui` and
  `--check-render NEW_DIRECTORY` (15 images each, Intel Vulkan and
  Apple M2 Metal). The Mac also passed terminal, GitHub, delegation,
  knowledge and incident fixtures. `bin/check-lan mac` passed QR pairing,
  remote control, conflict resolution, alert receipt deduplication,
  prompt reuse and revocation.
- Real desktop on strixy, 1580 by 980 in an isolated agent desk. Typed a
  draft, opened settings with Ctrl+Comma, filtered for font, enabled larger
  messages and switched from Pure black to Light. Pressed Escape, split
  with Ctrl+T, typed another draft, filtered the picker to Claude and
  opened workspace details on the local git checkout. After Ctrl+Q and
  relaunch, the first pane kept Codex, the second kept Claude, the
  inspector and text preference persisted and new text appended only to
  the second draft. Closed the test desk. The installed user's theme
  setting was left as found. See the [resource sample](startup.md#desktop-resource-sample).
- Desktop executable SHA-256 on strixy was
  `88280c45026b3d7d3f89b9c49331e9f65809be3178f777fe169f7653fb098dbe`
  and on the Mac was
  `b7f5651ae3bc8b2952d2f29aadc24e5d9942c3a33872e09734d81de30105f081`.
  These builds use the committed Omarchy logo. The separate branding
  and website work was outside the export.

A1, B1, B2 and C2 remain partial. The recent picker is scoped to one
profile's thread history. The paperclip inserts a path. Binary attachment
upload, full upstream workflow coverage, non-desktop parity, accessibility
checks and direct performance comparisons are still open. The new
window preferences stay local. Only theme and default provider use the
existing shared preferences path.

## Shared integration

The owner of BooCode handles all changes, compatibility, packaging,
installation, CI and master publication here. The coordinating project
owns actionshellengine, actionshell, the protocol and cross-app evaluation. The
repository was renamed in place from ParkerrDev/omarchycode to
ParkerrDev/BooCode. Its GitHub ID 1493441243, private visibility,
master branch and published head `6142e40` were unchanged at cutover.
The local checkout, state directories, current installations and all
existing history stay usable. Earlier evidence uses the original name.

- C1 and P3. Ownership agreed. Use installed executables only, keep account
  policy and context in the host and keep privileged operations behind
  the existing Elevate broker. No changes here to the two sibling repos.
- V1 and I3. Start with two independent verified counts by a non-shell
  provider. Require explicit consent for a structured observation. Replay
  on an unseen file in the opposite product with inference disabled,
  repeat after restart, then reverse the direction and check real output.
- I2. Negotiate JSONL v1 for bs behind an advertised help entry. The
  legacy CLI interprets an unknown subcommand as a task. Preserve that
  client's normal invocation without attempting a JSON probe. Never retry a
  dispatched task through a different transport.
- I1 and I4. Expose review, reuse, explanation and record undo with scope,
  permission and failure feedback. Check both terminal and Rune clients.
- V5. Check the installed protocol versions, recovery and local CI before
  publishing master. Verify the remote object ID after publication. The
  shared checks are additional gates, separate from the original 42 rows.

### Integration checks on strixy and the paired Mac

- Shared runtime report, December 12. The runtime owner reports that
  actionshellengine `177492b` passed 106 tests on each platform and was installed on
  Mac, with the strixy rollout following a benchmark. A replaced project
  directory now invalidates long-lived sessions. The reported Qwen run
  used 127 training tokens and nine network-disabled, zero-inference
  reuses in both directions. V1 operations and request shapes stayed
  unchanged. These are the owner's measurements, separate from the
  installed host checks below.

- I2, `c7e28a1`. `python3 tests/structured.py APP PREVIOUS_APP` used the
  installed pre-RPC `ed63f70` to write a legacy profile and history. The
  new CLI reopened both, refused false help prefixes and incompatible
  v1 replies, sent each raw prompt once, resumed after restart and abandoned
  an edited session. It rejected early EOF, changed session or request ID,
  extra events and nonzero exit after a result. The final reply wins over
  different streamed text. Denial, cancellation and stale or repeated
  approval left the test file absent. An exact approval created it.
- I2 live. `bin/check-actionshell ~/.local/bin/boocode --desktop --analysis`
  used the installed shell, a disposable home and loopback Qwen4. A denied
  edit produced a failed tool event and no file. Cancellation after a read,
  two new files, persisted usage, PTY and Rune all passed. The initial probe
  of the legacy executable was interpreted as a task and attempted a local
  command lookup. No files changed. The host now reads the two exact command
  names in help first and only then asks for the JSON capabilities.
- V1. `python3 tests/brain.py ~/.local/bin/boocode --live` passed with
  actionshellengine `42c587f`, then `031c9df`. Separate 3 and 2 line files yielded
  candidate and active revisions. The counter executable was removed.
  Revision 2 returned 4 on a third file with two total provider starts,
  zero inference and zero tokens. Undo disabled replay. The coordinating
  project reports both directions passing its own transfer test. Keep its
  network denial and restart evidence separate from this provider counter.
- I3. `bin/check-knowledge APP` tested private roots, scoped export, a
  file transport fixture, locally staged knowledge, explicit review,
  conflict preservation and forget. With native `031c9df` on both devices,
  use `bin/check-knowledge APP --emit` on one and pass its single synthetic
  object to `bin/check-knowledge APP --receive` on the other. Both directions
  passed through paired OpenAir command transport. The return payload was
  byte-identical. Wrong channel, corrupt digest, extra account field and
  unknown operation failed. Repeated import was idempotent. Neither a
  manual verify nor a single local observation activated the action. Two
  independent observations enabled replay. This exercise used no Downloads
  access. Direct delivery into the Mac Downloads folder remains unverified.
- D2. The new iPhone bundle passed `bin/check-phone` on iOS 27.2 in the
  simulator. The first boot was refused at high host load. Normal startup
  succeeded once load fell. Shutdown and automatic GPU selection restored.
  Xcode checked the unsigned executable and resources. Physical signing
  remains open.

### Installed release 3399fda

- C1 and V5. `bin/test` passed on strixy including locked workspace builds,
  strict Clippy, Rust, PTY, model cache and provider fixtures, launcher and bar
  validation, both Bend proof files and the integration suite. Release
  workspace and gateway tests passed. After `bin/install` all three commands
  in `~/.local/bin` matched their release binaries byte for byte. The original
  names and state directory remain usable. No hosted CI workflow was present.
- Migration. `bin/check-migration ~/.t3/userdata/statev2.sqlite ~/.local/bin/boocode`
  imported 17,661 messages, 127,477 events and 404 worktrees on a disposable
  snapshot. All 50 attachments matched by hash. Integrity, foreign keys and
  root mapping passed. The next import added zero messages or events.
- I1 and I3. With actionshellengine `6a882f7`, `bin/check-knowledge ~/.local/bin/boocode`
  rejected a symlink, an altered file and a revised answer even after undo.
  The four recording and learning switches blocked new facts when set to
  off, no, false or 0. Cancelled, failed and unknown feedback left verified
  reuse intact. Nine paired trials and ten edge cases kept revision 2
  active in this run. No optimization speedup was assumed.
- V1. `bin/check-cross ~/.local/bin/boocode` ran the installed shell,
  actionshellengine and host in an isolated Linux network namespace. A non-shell
  provider solved two line counts, then its executable was removed. Separate
  `bs do` invocations answered a new wording on two new paths and saw a
  changed file. In the opposite direction, the shell observed word counts
  computed from two files. The host reused them for two different files.
  All answers matched independently computed counts. Two total provider
  starts, zero tokens and inference reported by host replay. Literal
  `count lines in c.txt` collided with LLVM's `/usr/bin/count` on the
  initial shell build. The shell owner fixed precedence in `4fffbf0`.
  The final check passed both literal and held-out wording on all three
  reads with LLVM still on PATH.
- I4. `bin/check-knowledge ~/.local/bin/boocode --clients OUTPUT` used
  two real panes in Rune and foot on disposable agent desks with the
  provider executable removed. Reviewed the screenshots. The displayed
  counts were 4 and 11 with revision 2, zero model tokens and the history
  command. The other pane and the transcript were unchanged. Slash commands
  are local composer actions and never run on model output.
- I2 and I4. The installed CLI, PTY and Rune each rejected a real
  write request from the local Qwen4 provider with no file left behind.
  The first Rune follow-up timed out while waiting for a permission.
  The test now waits for the previous turn to settle and checks that the
  new send and the exact decision both dispatch. Repeated with profile
  default and live Artificial Analysis selection. Both passed.
- B1. Installed `bin/check-agent-terminal`, `bin/check-agents APP --history`
  and the latter with `--desktop` passed against four individual Codex
  profiles and 4,096 earlier messages per account. The original server
  could finish a stream before the stop assertion on a loaded machine.
  The fixture now keeps streams running until the explicit release signal
  with a bounded deadline. A timeout fails the test. After stopping pane
  two it still requires all three remaining providers to be running.
- P3. The installed Elevate MCP status and audit endpoints responded.
  `integrations/check` exercised the broker modes with a fixture, rejected
  direct commands and extra arguments. `tests/brain.py` confirmed that a
  mock account key and broker token do not reach actionshellengine. No real privileged
  action was issued. The broker authorization and cancellation row is open.
- Apple. `bin/apple-stage mac` verified both archives. `python3 check-mac`
  passed the new install, simulated legacy migration, settings, CLI pair,
  injected failure rollback, 10 browser host tests and protocol fixtures.
  `python3 apple-install mac-local` installed an ad hoc signed app with a
  backup. The legacy app link and registered Brave host resolved into
  `BooCode.app`. Metal on Apple M2 rendered both themes. The installed
  OpenAir plugin runner, live actionshellengine, native import and Xcode unsigned
  device check passed. See [Apple checks](apple.md) for the commands.
- D4. `bin/check-lan mac` passed a paired SSH tunnel run with offline
  changes, both conflict choices, stale and fresh stop IDs, edited prompt
  reuse, older message undo and key revocation. This does not prove WAN
  access or deliver actionshellengine records through settings sync.
- V5. Pushed `6142e40..4a7beff` on master and verified remote head
  `4a7beffb38404645618e446c9d93da87ef6e5bb0` using `git ls-remote`.
  The GitHub API still reported private repository 1493441243 with master
  as the default branch. The installed code is unchanged from `3399fda`.
- I3 and V1. Retested the installed clients with actionshellengine `af6205b` on both
  hosts. Verified the native Mac SHA-256
  `213a91d5a368ee93762266870a1e1142e4e44b3b4ad5f5a5157366b29934c65d`.
  Repeated `bin/check-knowledge APP`, `python3 tests/brain.py APP --live`
  and the two-way OpenAir export and receive checks above. The serialized
  bundles matched and both receivers required two fresh local observations.
  Both optimizers retained revision 2 after nine pairs and ten edge cases.
  Feedback, zero-token replay, opt-outs and undo passed. The isolated
  `bin/check-cross APP` passed again on strixy.
- I3 and V1, final shared runtime `c2df03b`. Repeated both native suites
  above, both directions of the paired OpenAir transfer and the isolated
  cross-app test. All passed with the installed clients. Both devices kept
  revision 2, with two provider starts and zero inference and tokens on
  the held-out replay. SHA-256 of the installed actionshellengine executables was
  `5f70febd77fa82b0fb1c7342276f14e7a4bb3f16b4e942ff78a16598a8372d13`
  on strixy and
  `3de159ada2205e600e5606c155917ab39aba01dc423a7094531f7bc6d6dd3bcd`
  on the Mac.
- V5, `d259369`. An inherited `BOOCODE_HOME` could redirect a check
  that specified only `OMARCHYCODE_HOME`. The new variable was unset
  in the original run. Reproduced with an inaccessible path in
  `tests/analysis.py`. After the fix, ran
  `BOOCODE_HOME=/dev/null/never-use OMARCHYCODE_HOME=/dev/null/never-use bin/test`.
  All local checks passed, including the two distinct theme databases in
  `tests/shell.sh`. Repeated the guard with the installed migration, LAN,
  folder terminal, OpenAir package and staged Mac installation checks.
  The last migration copied 17,706 messages, 127,785 events and 404
  worktrees, verified all 50 files and added zero events and messages on
  repeat. The Mac recovered after the injected installation failure.
  The simulator was off for this follow-up.
- F3, `b04e366`. The [loaded run](startup.md#published-boocode-under-host-load)
  recorded both warmup failures, all 14 measured misses and the IDs of
  successful trials. Recomputed medians, p95 and population deviations
  from each sample array. The default three-trial BooCode check passed.

- B1-loaded, `cd89d8b`. `bin/check-agents target/debug/omarchycode --history`
  passed with and without `--desktop`. Each of four installed Codex CLIs
  used a separate private loopback endpoint and 4,096 prior messages.
  The Rune test waited for the asynchronous reload before checking the
  reader's restored position. `bin/check-agent-terminal target/debug/omarchycode`
  exercised actual foot key events, page navigation, zoom, resize,
  cancellation of the second process, closing its pane and retained draft.
  No authenticated model endpoint was involved.

## GitHub Actions alerts, December 12

The [setup instructions](../README.md#github-actions-alerts) apply to
`bc2d2fe`. This is an additional A1 notification workflow. Full A1 remains
open. On strixy, project 1 matched the verified root and origin.
`boocode alerts enable 1 ParkerrDev/BooCode`, `alerts check` and
`alerts list 1` succeeded. This repository had zero workflow runs.
No GitHub settings, comments, jobs or workflow definitions changed.

- A1 routing. [The isolated check](../bin/check-actions) ran against debug,
  release and installed builds. An actual Git commit on master made by
  a launched provider reached only its owning thread. A linked PR reached
  its own thread. The exact SHA won over another thread's PR. Unmatched
  and ambiguous events appeared in Project changes and the project list.
  Late linking worked. Successes, cancellations and another repository's
  results were ignored. Retrying a failed read worked, the next attempt
  was distinct, and a page of successes did not obscure the next failure.
- A1 delivery. Installed Codex 0.177.3 ran against a loopback Responses
  fixture in a separate network namespace. With the first response held,
  `alerts watch` picked up the failure, the app server accepted a steer
  and the second model input contained the original task and run link.
  It excluded the supplied foreign URL. A failed provider launch kept a
  queued alert pending across restart. The following successful send
  consumed it once. The prompt catalog stayed clean. A count submitted
  with a pending alert still referenced its answer in the evidence table.
- Live reads. [The public check](../bin/check-actions-live) set a disposable
  subscription start time to a recent GitHub CLI failure and sent it to
  a local capture provider. [Run 48882722442](https://github.com/cli/cli/actions/runs/48882722442/attempts/1)
  had no jobs. [Run 48845001529](https://github.com/cli/cli/actions/runs/48845001529/attempts/1)
  included the failed govulncheck job in the provider input. These IDs
  will age out of the latest 100 runs. Use the default selection then.
- D1. The [gateway test](../remote/tests/sync.rs) exchanged 601 receipt
  hashes across restarts. On both installed machines, `bin/check-lan mac`
  queued the same synthetic failure. Linux consumed it, the Mac synced
  and its next offline turn omitted it. Reconnect, independent settings
  changes, conflict resolution, remote control and key revocation passed.
- V5. With both workspace paths pointed at `/dev/null/never-use`, `bin/test`
  passed strict Clippy, 109 Rust tests, both Bend files, terminal, provider,
  integration and plugin checks. Release builds passed for Linux and
  arm64 macOS. All three Linux programs matched the release binaries.
  The staged Mac passed signature, upgrade, failed-install rollback, PTY,
  Rune layout and legacy link checks. Both installed copies passed
  `bin/check-knowledge`. Installed `bin/check-cross` passed in an isolated
  network namespace with two total provider launches.
- Separate Rune gates. `bin/check-agents ~/.local/bin/boocode --desktop --history`
  passed four Codex processes with 4,096 prior messages each. In the live
  shell test, Qwen finished a terminal turn without a permission prompt,
  and a separate CLI run missed the requested tool call. With `2c26ecc`,
  all three checks ask explicitly for the edit tool. The terminal check
  also reports early completion immediately. The full installed
  `bin/check-actionshell ~/.local/bin/boocode --desktop` passed real
  denial in all three clients, cancellation, fresh file reads and usage.
- Background polling, `6baad00`. Verified the [user unit](../omarchy/boocode-alerts.service)
  with `systemd-analyze --user verify`. Enabled it on strixy for the
  existing subscription. The next poll moved forward with zero failed
  polls. Repeating `bin/install` restarted the running service on the
  installed executable. The Mac had no matching local project to enroll.
  No system service or account configuration changed.
- Limits. Live steering is specific to the standard Codex profile and its
  accounts. Other adapters receive queued alerts on the next turn.
  Programs outside BooCode need an explicit link. Remote receipts
  suppress repeats after sync. Disconnected simultaneous deliveries
  remain possible. Polling has a bounded history window and requires
  a running client or watcher. Extend live delivery only where a provider
  can acknowledge input for the exact active turn.

## GitHub and delegation, December 12

Application revision `5657553564f8df1040d68409f89c3fe516667825`.
The December 12 scope includes first-class GitHub parity across all T3
clients and a selection of Hermes workflows. The [GitHub inventory](github.md)
and [delegation inventory](delegation.md) split the acceptance work under
A1 and C3. Both rows remain partial.

- A1 audit. Rebuilt the [T3 inventory](t3-baseline.json) from the installed
  archive and pinned upstream source. The result matched byte for byte.
  Reviewed the source control guide and API contracts. Added GH1 through
  GH11 and H1 through H7, including issue workflows, saved views, watches,
  review guides, scheduling, messaging, skill curation and context controls.
- GH1, GH3 and GH4 live. On both installed desktops in an isolated
  `BOOCODE_HOME`, create a Git repository with an HTTPS origin for
  `cli/cli`. Use [these read commands](github.md#terminal) with the project
  ID, PR [15293](https://github.com/cli/cli/pull/15293) and issue
  [15316](https://github.com/cli/cli/issues/15316). Both returned 20 pulls,
  five issues on the first page, an issue and PR overview, 16 checks, one
  changed file, two reviews, one inline comment, no conversation comments
  and two commits. These counts are time dependent.
- GH5 and GH6. `python3 tests/github.py ~/.local/bin/boocode` passed on
  strixy and the Mac with an isolated Git repo, a recording GitHub CLI
  fixture and real jq filters. Verified the issue, PR, comment, inline
  review and squash requests. Rejected an unconfirmed action, unknown
  fields, invalid repository, stale head and invalid request for changes.
  A lost response produced one submission. No live GitHub write was used
  for these tests. Other merge modes and permission failures need live
  verification in a dedicated repository.
- GH7 and GH8. The Rune tests under `cargo test -p omarchycode-desktop
  github` exercised filtering, late result rejection, details, checks,
  back navigation, unsent link insertion and exact merge confirmation.
  The first live worktree attempt failed during fetch. Shallow checkouts
  now fetch one commit and network fetches have a separate timeout.
  On strixy fetch `cli/cli` HEAD into a fresh depth-one repository, add a
  marker file, check PR 15293 and use `github PROJECT worktree cli/cli
  15293 b0c7667e97d824e98b07c67592e9c5c385cb757d` while that is still
  the head. The previously absent object was fetched, the new project
  used that exact commit and the marker was unchanged. The fixture
  covers a modified tracked file, duplicate branch and stale head.
- C3 and H1. Before the change a child received a synthetic parent API
  key and could read a later revision of a parent message. The [new
  test](../tests/delegation.py) runs with a temporary home and synthetic
  providers on each machine. It covers an edit before delegation, private
  edits and messages afterward, separate worktree and task-only modes,
  simultaneous children, progress, denial, cancellation, errors,
  collection by the right parent and nested delegation with `here`.
  Rune checked provider selection, focus and return into the parent's
  unsent draft. Test real authenticated cross-provider accounts, host
  restart during a running child and isolated workspace selection in
  the TUI before closing C3.
- V5. Rebuilt from a Git archive of the application revision to exclude
  unrelated in-progress icon work. With both workspace variables set
  to `/dev/null/never-use`, `bin/test` passed 111 Rust tests, Clippy,
  PTY, GitHub, delegation, integrations, plugin and both Bend checks.
  `bin/check-actions` passed on the Linux release, including real Codex
  steering against the local model fixture. The installed release passed
  `bin/check-agents ~/.local/bin/boocode --desktop --history` with
  four 4,096-message histories, independent cancellation and resizing.
  The other opt-in test, `bin/check-actionshell ~/.local/bin/boocode
  --desktop`, passed the installed shell and loopback Qwen4 in CLI,
  terminal and Rune, including tool denial, cancellation and recovery.
- Installation. `bin/install` on strixy produced three programs matching
  the release files and the Actions service remained active. Cross-built
  arm64 macOS, verified the staged checksums, ran `python3 check-mac`
  through OpenAir and installed with `python3 apple-install mac-local`.
  Verification included signature, upgrade, legacy links, failed-install
  rollback, PTY, native host and Rune. Installed CLI SHA-256 values were
  `34aee6abff48971f41e1b2dde48b0c54f03d6e37d7de8618772cf40cfb2d7a8a`
  on strixy and
  `281360eb3ba249bb5e3a87f864fce761dbc7263ca6fef8e77c4fcb3aae56a72f`
  on the Mac.
- Paired checks. `bin/check-lan mac` suppressed a duplicate Actions
  alert on the receiving device and passed remote control, conflict
  resolution and revocation. Both installed CLIs passed `bin/check-knowledge`.
  `bin/check-cross ~/.local/bin/boocode` passed both directions with
  two provider processes and network access disabled.

### GH7 linked items, December 12

- Application `e9d1fe61e6fef4171369c7e2ecca7b46c09112fa`. The [linked
  items guide](github.md#linked-items) covers local links and automatic
  association after confirmed publication. The CLI and Rune client
  share the same table. The TUI lists links with `/github links`.
  A fresh read uses the current GitHub account. Links have no effect
  on the separate Actions subscription or delivery receipts.
- Rebuilt the application from its Git archive. `bin/test` passed 112
  Rust tests and all other default checks. Both release builds and the
  isolated Mac upgrade and rollback passed. On the installed copies,
  `python3 tests/github.py ~/.local/bin/boocode` verified duplicate,
  shared and removed links, cross-project refusal before a write, offline
  unlink and independent alert ownership. The test fixture recorded
  automatic association after issue and PR creation. Rune opened an
  issue with no PR-only controls and inserted the canonical link.
  Both copies passed the delegation fixture again. The installed
  `bin/check-lan mac` suppressed the previously delivered alert again.
- Installed CLI SHA-256 values were
  `39b33fbf221f3ad5b1c7fa447fdbb0a5ea754f4acd361c72b307e5537a81c665`
  on strixy and
  `4c696b9b5268570f22e0076eb243a946102aac0844902b8f30927b274a2718aa`
  on the Mac. The original commands remain installed.
- [Live check](../bin/check-github-links) on both machines linked,
  reopened and unlinked the same two public items. It left the
  transcript empty. Run `bin/check-github-links ~/.local/bin/boocode`
  with authenticated gh. [Samples](github-links-samples.json) cover
  30 local CLI launches reading two links including JSON parsing,
  after the network requests. Median and nearest-rank p95 were 2.38
  and 2.67 ms on strixy, 5.21 and 13.00 ms on Mac. This covers one
  local lookup with warm caches. The fork comparison remains open.
- GH7 status refresh, `3f3088c`. Opening a saved link refreshes its title,
  state and last check time for subsequent offline reads. A delayed
  response cannot relink a removed item. The GitHub fixture passed on
  both installs. On strixy at 10:22 UTC, `github link`, `github linked`
  and then `github links` with an empty PATH retained the merged state
  of pingdotgg/t3code PR 54184 and open state of issue 54223. A live
  status refresh on the Mac still needs a usable gh login. Local CI,
  port checks, the Actions fixture and paired LAN delivery passed.
  CLI SHA-256 on strixy was
  `20fc0855b6e1fbdb1aad220c021e8a669abd46fbd52ad32153e18d4a8f89f828`
  and on Mac was
  `d5667a91f1286a2df790529a1bf66a548ee6644795277308c285b8430b848cc7`.
- Continue with external PR creation detection, review watches,
  paired-device link sync and offline details.

### D2 simulator follow-up, December 12

The unsigned phone build from `7bec3a5` has SHA-256
`9f1fb3ec6469a9983b254ad80efcbd327030d7c1f81ecfbbfe955639745abf05`.
Two Nvidia runs stalled. With `simbox-iphone --gpu intel` on iOS 27.2,
`simbox dev test "$PWD/remote/phone" --device iphone18max` and
`bin/check-phone --qr` passed. The fixture now retries a failed typing
command once only when the field stayed unchanged. Coverage included QR
cancel, reopen and claim, three history pages, stale edits, draft retention,
redo, regeneration on a branch with the four original messages intact,
delegation, stop, desktop cancellation and disconnect. Restored automatic
graphics selection after stopping the simulator. Physical signing remains open.

## Installed builds and new workflows, December 12

The executable revision is `722dedb`. These checks used an export of master
without the separate website and logo edits in the working tree. The
[conversation guide](branches.md), [crash guide](crashes.md),
[upstream guide](upstream.md) and [pairing guide](../remote/README.md#pair-with-a-qr-code)
describe the entry points. These tests extend the original 42 rows. The
new workflows remain partial wherever a device or real action is outstanding.

### Installation and integration

- **A3-package, I2, V1.** Both installers include Action Shell Engine
  `7f7e2027b2916fa15fdc3aa10f433dbfba9fa474` as `boocode-engine`.
  A preexisting actionshellengine command is preserved. The app prefers its packaged
  copy. With ActionShell and standalone actionshellengine absent from the test PATH,
  `python3 tests/brain.py APP --live --bundled` passed on both platforms.
  Two observations produced a four-line result on an unseen file, two
  provider processes in total, zero inference on reuse and working undo.
  On strixy, `bin/check-cross APP` passed both directions with the optional
  shell, a removed provider and no network. Both machines passed
  `bin/check-knowledge APP`, including rejection of bad imports, local
  revalidation, human review and no promotion of a slower optimization.
- **D1-L.** Ran `bin/install` on strixy. Checked all three release binaries
  byte for byte and verified the old command aliases. Installed CLI SHA256
  `a5ec21be309f6828a12686f4d900b911fbba6dd85cdbfbb7dd31f9167bc29325`.
  The crash watcher, Actions monitor and upstream service are active.
  A clean Omarchy host and real display checks are outstanding.
- **D1-M.** Ran `bin/mac-build`, `bin/apple-stage mac`, manifest verification
  and `python3 check-mac` on the physical ARM64 Mac. In a disposable home,
  the first install, upgrade from old names, backup, failed upgrade rollback,
  settings and native browser host passed. Used paired OpenAir to run
  `python3 apple-install mac-local`. Verified the installed app with
  `codesign --verify --deep --strict`. The signature is local. The existing
  browser host was left in place. The CLI SHA256 is
  `af06ce4164112886cf95a3b483af27a790aab695fd10d86721f6f5cb7632a836`.
  Terminal, GitHub fixtures, delegation, incidents, remote gateway and Rune
  layout passed. Native window use, browser enrollment and a distribution
  signature remain separate.
- **V5.** `bin/test`, `bin/port-ci` in the offline sandbox, the locked
  Linux workspace release build excluding the phone, `bin/check-actions`
  on release and the ARM64 Mac build passed. The offline sandbox reads
  the public CA file with networking disabled. The real Codex CLI accepted
  a failure during a turn against a local model fixture. The next request
  contained it. No GitHub notification settings changed. Two opt-in Rune
  tests skipped by ordinary cargo test passed separately. Run
  `bin/check-agents APP --desktop --history` for four concurrent Codex
  profiles with 4,096 messages each and `bin/check-actionshell APP --desktop
  --analysis` for the live local Qwen4 model selected from Artificial
  Analysis. Both were offscreen. This leaves authenticated multi-provider
  display trials open.

### Workflow checks

- **A1-upstream**, `864207f`, `33bd412`, `722dedb`. Ctrl+I opens the local
  review list. Strixy watches both default branches. Twelve real reviews
  were ready at 02:13 PST, including T3 Code
  [eca46b2](https://github.com/pingdotgg/t3code/commit/eca46b27d3c30c25e766103e9d888b0007e2af7c)
  and Herdr [fc0f99a](https://github.com/herdrdev/herdr/commit/fc0f99a5c54e40e60270c4f91c20ebaef03bb924).
  The reviewer suggested adapting per-checkout retry pacing and skipping
  the Herdr documentation update. `python3 tests/upstream.py APP` exercised
  catch-up, restart, retries, stalled feeds and inert metadata. Rust tests
  checked the single write and push decision, replay rejection, protected
  renames and publication of only the checked tree in a disposable repo.
  No real port was approved, implemented or published. The first live port
  and provider failure recovery still need verification.
- **D1-inbox**, `6ebd677`. Ctrl+U opens local crash and tool reports.
  `python3 tests/incidents.py APP` passed on both machines. The installed
  Omarchy adapter routed 30 synthetic notifications to one report with
  count 30 in a temporary home. The final notification sink was a fixture.
  Median intake took 4.80 ms and p95 5.79 ms. Rune tests covered an unsent
  repair and publication of an exact reviewed issue through a fake GitHub
  client. No public issue was created. Verify a real diagnosis, repair and
  authorized publication. A crash alone cannot establish upstream ownership.
- **B3-tree**, `618989f`, `7bec3a5`. Store, Rune, PTY and gateway tests
  cover selecting either speaker, editing, redo, retry, a branch from a
  branch, reimport, stale writers and returning to a draft. See
  [history checks](history-review.md), [terminal checks](terminal-review.md)
  and [pairing checks](../remote/pairing-review.md). The copy includes
  stored attachments. Files remain shared. Tool side effects, safe file
  rollback and independent filesystem snapshots remain open.
- **B3-measure.** `bin/bench-branches ~/.local/bin/boocode` launched
  30 fresh CLI processes per run against a warm private store. Each forked
  a 1,000-message thread with 256 bytes per message. All 31 histories
  retained 1,000 rows and the catalog retained 500 prompts. On strixy
  median and nearest-rank p95 were 4.93 and 5.55 ms. An initial Mac run
  gave 7.99 and 8.26 ms. The [recorded repeat](branch-samples.json) gave
  7.78 and 8.04 ms. These include process startup and storage. They
  exclude rendering and inference. The machines were under different
  loads. This is no evidence for a competitive speed ranking.
- **C4-source**, `722dedb`. The connector omitted the index version. A
  response-only capture of the [public leaderboard](https://artificialanalysis.ai/leaderboards/models)
  was inspected with REA. The evaluation link named Intelligence Index
  v5.0.2. At 10:09 UTC a fresh `boocode models` displayed the missing
  connector version separately from that website label. Tests reject
  ambiguous, malformed and unrelated text. The fallback has a fixed URL,
  time and size bounds. It sends no model query to the page. The live Rune
  selection, price units, cached results and rate limit tests passed.
- **D4-N**, `9a3170c` through `722dedb`. The QR grant is scoped and
  single-use. The client tries LAN before an optional second route.
  `python3 tests/pairing.py APP` verified races, expiry, identity, revoked
  grants, local preference and fallback. `bin/check-lan mac` paired the Mac
  over an SSH tunnel, synced a failure receipt, suppressed duplicate
  delivery, exercised controls and cancellation, resolved conflicts both
  ways, reused edited prompts, restored an older reply and verified
  revocation. TLS and HTTP errors do not replay writes. See
  [T3 remote access at the audit cutoff](https://github.com/pingdotgg/t3code/blob/3cc5aa270d81899ec1b9820df9de7791886d0f6f/docs/user/remote-access.md).
  No compatible standalone sync endpoint was established. Direct pairing
  requires transport setup. Test WAN handoff and real certificate changes.
- **D2-sign.** The unsigned ARM64 build passed. The paired phone had
  Developer Mode on. Two identities were present. The matching profile
  covers the device and certificate through December 9, 2027. Xcode chose
  the other certificate. Direct signing with the matching identity in
  the Mac login session failed with `errSecInternalComponent`. Both
  temporary jobs were unloaded. No Keychain settings changed. The physical
  iPhone remains uninstalled. See [signing steps](apple.md).

## Current coverage

Of 42 product, port and comparison rows below, four have passed their acceptance
checks, 30 have partial evidence and eight
comparisons have no trials. The device signing step in D2 is blocked.
The eight owned project retirements are pending. The third-party source
stays in place. The separate baseline contains 354 contract, guide and CLI
entries. None has been certified for full parity in isolation. Individual
checks below describe the parts that do work.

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

- [Contract inventory](t3-baseline.json) includes 218 common server methods,
  56 upstream additions, 59 user guide sections and 21 installed CLI commands.
  Rebuild with `bin/audit-t3 UPSTREAM_CHECKOUT INSTALLED_APP_ASAR`. The stable
  identifiers are the RPC names, guide names and CLI commands, prefixed with
  A1-rpc, A1-guide and A1-cli respectively. A method count cannot establish
  workflow parity. UI-only actions, defaults, changelogs and integration
  tests still need to be reconciled.

## Release checks on strixy

### C2, installed account meters on December 12, 2026

- `b4f8225` runs on both desktops. Linux `bin/test` passed with both
  inherited workspace variables pointing into `/dev/null`. Release builds
  passed and `bin/install` produced three byte-identical Linux binaries.
  On the paired Mac, `bin/apple-stage mac`, `python3 check-mac` and
  `python3 apple-install mac-local` verified the archives, fresh install,
  migration, injected rollback, ad hoc signature and legacy link.
  SHA-256 of the CLI on strixy was
  `74dc84d7b1d027aa4a5b4a52cb7647d5f38d91f950297693938d3c4050200151`
  and on Apple Silicon it was
  `b10ab5d252b0d250ef7f83cbe5ea5b3754fde57610d6007ce03f4605d19edeb7`.
- `node omarchy/check-accounts.mjs ~/.local/bin/boocode` exercises the
  CLI and the exact parser used in the bar. The fixture has two IDs in
  one file. A third profile has no binding. It checked the badge after
  disable and re-enable, free reset expiry, offline, stale, missing and
  zero readings. The [storage test](../tests/workspace.rs) also rejects
  duplicate IDs. A prior binary failed at the new ID discovery command.
- `node omarchy/check-installed.mjs` verified that the installed plugin was
  enabled and matched the checkout, and compared all five enabled profiles
  to the parsed panel. With a disposable configuration it checked 23
  real collector files and six current windows including remaining
  percentages and reset timestamps. Counts vary as new reports arrive.
  No usage records or account identities were copied into the repository.
- The [Rune test](../desktop/src/tests.rs) set and reopened an account ID,
  then observed changed limits on disk. `python3 tests/terminal.py APP`
  passed on both installed clients. A 47-column PTY scrolled through eight
  windows, refreshed without a keystroke and recovered the original draft.
  `bin/check-limits OUTPUT` captured the installed Rune and foot views on
  separate private desks on strixy. Reviewed the fixtures with a 0% account,
  an Office account at 35% and 68% with two credits and a local provider
  without metering. Replacing the report removed the Office values and
  displayed Offline. Both desks closed after capture.
- The built-in `omarchy.agents` plugin uses its own visibility settings,
  collector identities and account grouping. The checks above cover
  BooCode's button and clients. Matching that separate panel and
  verifying all live account types, including issued reset credits, remain
  open. Older builds reject the new optional `usage_account` field if present.

### Earlier release checks

- D3-grants, `00ad99a`. Browser fixtures exercise the native handshake, stale
  document IDs, grant changes and revoked permissions. Check a real browser
  separately. See [integration checks](../integrations/check).
- D4-loop, `8af4674`. [Local gateway tests](../remote/tests/sync.rs) exercise
  competing writes, offline changes, denied writes and paging through more
  than 600 prompts. [Transport tests](../remote/src/tests.rs) drop a receipt.
  These checks use loopback and temporary stores.
- B1-G-layout, `58fb574`. Tested the Rune desktop on an isolated Wayland desk
  with four streaming fixture processes. Stopping the second left the others
  running. [Desktop session](../desktop/src/session.rs) covers persistence.
  Repeat with four authenticated agents and physical displays.
- B1-T-layout and B3-T-edit, `1a91ee8`. The
  [PTY test](../tests/terminal.py) checks split, mouse focus, resize, zoom,
  draft recovery, editing both roles, undo, prompt reuse and a failed save
  followed by retry at 80 by 10. Each run uses a private temporary home.
- F1-model, [six Bend laws](../proofs/README.md). Run `bin/test` to check the
  abstract laws and the concrete regressions. The models assume serialized
  successful updates. Account separation beyond preference sync stays open.

- B3-conflict, `fd83f05`. The Rust suite rejects stale edits on either side of
  a conversation, including after undo, and the PTY finds an old message
  behind 4,200 newer entries. `bin/test` passed. Ten repeats of
  `cargo test --locked -p omarchycode --test workspace` passed after fixing a
  lock that could outlive a turn during a concurrent process launch.
- D2-sim, `fd83f05`. [Simulator check](../bin/check-phone) passed on a virtual
  iPhone 18 Pro Max running iOS 27.2 using the debug Rune build. Checked
  stale edit retention, refresh, undo, catalog reuse, send, delegation,
  independent child stop and disconnect. The release ARM64 IPA passed ZIP
  integrity checks. It is unsigned.

- C1-route and B1-T-process, model selection changes after `f609329`.
  [Four-process check](../bin/check-agents) passed using Codex CLI 0.177.3
  on strixy inside Bubblewrap. The four profiles had separate homes, model
  IDs and fixture endpoints. With all four active the test resized, zoomed,
  stopped and closed pane two, then verified three final replies, layout
  and draft persistence. No external network or live credentials were used.
- C4-metrics and C4-select. Live public `omarchycode models` returned the
  [leaderboard](https://artificialanalysis.ai/leaderboards/models) source,
  retrieval time, speed, both latency measurements and token prices. Version
  was absent. [Rune tests](../desktop/src/tests.rs) verify setting the model
  before a first send without losing the draft. See C4-routing for the
  account mapping and live execution test.

- D1-M-install, D1-M-upgrade and D1-M-tty. Installed on Apple Silicon macOS
  27.0.1 using a local ad hoc signature. The first install at `8b2f275` passed
  the PTY suite but the symlink could not find its tools. The next build
  resolves the executable path. The [upgrade](apple.md) retained a backup and
  passed strict signature checks, the PTY suite, CLI symlink, gateway help
  and [Rune layout](../desktop/src/check.rs) on the Mac. No physical Mac
  window or Metal paint was observed. The same checks and four-agent
  scenario passed on the updated Linux release.
- D2-sign, blocked. Xcode 27.1 found one paired physical iPhone 14 Pro Max
  over Wi-Fi with Developer Mode enabled. The development certificate,
  profile, bundle and device match. The initial app inventory was empty.
  The temporary login-session signing job timed out in codesign after 300 s
  and was unloaded. The physical app is uninstalled. Resume at [signing](apple.md).
- D2-Xcode. The release IPA at `a5e4a58` passed the Mac's Xcode 27.1 unsigned
  device build. Xcode bundled the same ARM64 executable and four icons,
  checked byte for byte. The managed profile required automatic signing.
  The separate Xcode signing attempt ran in the login domain. The build
  reached codesign, with SecurityAgent running, then exceeded 180 seconds.
  Confirmed that Xcode and codesign exited and removed the temporary job.
  Retry when the Mac owner can respond to local signing authorization.
  No Apple credentials, developer portal updates or access changes were used.
- D3-L-grant. [Real Chromium checks](browser-check.md) passed in a disposable
  profile on strixy. Both physical desktops have a Brave native host
  registration. Extension activation in the normal profiles remains open.

- D4-lan, `a0428e3`. [Installed machine test](../bin/check-lan) passed between
  strixy and the physical Apple Silicon Mac with an encrypted private SSH
  forward. Both wrote offline. The Mac retained a new prompt through a
  failed sync, merged independent edits after gateway restart and retried
  without duplicates. It launched a synthetic child on strixy, cancelled
  that child, observed the result and lost access after key rotation.
  No real workspace, credential or external provider was used.

- D5-local and F1-stop, `d332df2`. The [OpenAir check](../bin/check-openair) passed
  ten production runner cases on strixy with a private HOME and plugin
  library. Run `bin/check-openair target/debug/omarchycode OPENAIR/scripts/check-plugin`.
  The [turn regression](../tests/workspace.rs) rejects an expired grant even
  after the next turn is authorized. Both additional [Bend laws](../proofs/README.md)
  and `bin/test` passed. See D5-host for package checks.

- B4-route, `f359f38`. [Two Git repositories](../tests/workspace.rs) have different
  branches and dirty files of the same name. Verified selected diff,
  checkout, provider directory, child inheritance, missing folders, a
  symlink replacement, and independent recovery. The [Rune panel test](../desktop/src/tests.rs)
  preserves an unsent draft while choosing the second folder. The
  [PTY](../tests/terminal.py) selects and resets the scope across restarts.
  `bin/test` passed. Exercise the external terminal's working directory
  and a physical disconnected volume separately.

- D5-host. The [OpenAir package checker](../bin/check-openair) passed
  ten cases on both installed releases, starting at `f359f38`. This runs
  OpenAir's real runner in a temporary library. The live paired host's
  plugin grant was unavailable. No approval was added.
- D1-render and B2-frame, `a5e4a58`. Ran [GPU readback](../desktop/src/check.rs) at
  1420 by 900 on Intel Vulkan on strixy and Apple M2 Metal on macOS.
  Both drew four local tasks and a draft, verified foreground and background,
  then zoomed and verified a changed frame in System and Pure black.
  Run `omarchycode-desktop --check-render NEW_DIRECTORY`. See the
  [Mac commands](apple.md). No native window was opened.
- C2-data, `a5e4a58`. [Usage tests](../tests/workspace.rs) cover expired windows and
  reset credits, a recently written stale payload, malformed and offline
  data, a zero usage report and enablement. [Bar tests](../omarchy/check.mjs)
  cover badge selection and the next expiry. Verify live account changes
  and all supported provider formats.
  Local CI, release builds, installed PTYs, OpenAir, four-agent loopback
  and LAN checks passed after these changes.

- D2-sim and C2-phone, `a5e4a58`. The virtual iPhone 18 Pro Max on iOS
  27.2 passed launch and [interaction tests](../bin/check-phone). Checked
  current and offline limits, reset credits, edit conflicts, undo, prompt
  reuse, delegation, stop and disconnect. The first attempt lost the
  simulator graphics service during input. Restarted the device with
  `simbox-iphone --gpu intel`, launched the same installed binary, ran
  the test successfully, stopped the simulator and restored automatic GPU
  selection. The test retries address entry only if the field stayed empty.

- C1-settings, `0e4af2b`. The [Rune settings test](../desktop/src/tests.rs) adds and
  tests a local command, edits arguments and toggles the account. The
  [storage tests](../tests/workspace.rs) reject a failed command and a
  stale definition. A [process check](../tests/shell.sh) verifies that an
  account-specific launch clears inherited API keys and fails with a missing
  account home. `bin/test` passed. Check sanctioned routing, real sign-in
  and provider-specific cache, session and credential isolation separately.
  Installed and checked the release on strixy and the M2 Mac, including
  native GPU rendering and the OpenAir plugin check on both machines.

- B1-G-process, `131df49`. On strixy run
  `bin/check-agents target/release/omarchycode --desktop`. The Rune test
  launched four installed Codex CLI 0.177.3 processes with four separate
  local Responses fixtures. Verified resize, zoom, stop, restore and close
  during overlapping turns, peer replies and draft recovery after restart.
  This exercises Rune input handlers without opening a Wayland window.
- C5-B-local, `131df49`. [ActionShell check](../bin/check-actionshell)
  passed against ActionShell 0.1.0 and local `qwen4-35b-a3b-geode-q4i` on
  port 8082. The test stopped a turn, ran two more on the same thread,
  checked the temporary tool trace for each fresh file token, then matched
  the answers against saved history. Test account setup and per-pane model
  selection used an isolated home. Check visible live tool progress separately.

- D2-stop and D4-control, `4b2c664`. [Gateway tests](../remote/src/tests.rs)
  verify missing, stale and unauthorized stop requests, including a different
  gateway on the same workspace. [Phone checks](../bin/check-phone) on iOS
  27.2 in the simulator stopped both a delegated gateway job and a turn started
  separately by the CLI. `--stop-local` requires `--control`. Both permissions
  were confined to the temporary test servers. `bin/test` passed.
- D4-conflicts. [LAN checks](../bin/check-lan) passed on the physical M2 Mac
  running `0e4af2b` with the updated strixy release. Conflicting theme edits
  stopped sync before a write. Each explicit choice converged on both hosts
  after retry, retaining the independent provider change. The Mac stopped
  a gateway job and a subsequent local turn on strixy. Replaying the first
  turn ID failed. The old key failed after rotation. No WAN traffic was used.

- B3-history and B3-reuse, `a21112b`. [Rune tests](../desktop/src/tests.rs)
  inspect two earlier replies and recover the unsaved draft. An edited user
  prompt is searchable after restart behind 150 newer prompts. [PTY checks](../tests/terminal.py)
  on both desktops open history with Ctrl+R and preserve the draft on Esc.
  [Store tests](../tests/workspace.rs) verify undo order, the next provider
  context, version mismatch rejection and the catalog after restart.
  [Simulator checks](../bin/check-phone) inspect an older reply, return to
  an unsaved edit, undo and reuse a prompt behind 105 newer entries on iOS
  27.2. [Hardware checks](../bin/check-lan) edit a strixy prompt from the Mac,
  retrieve its previous text and reuse the synced revision in a new Mac
  conversation. The original remains searchable and the old thread receives
  no extra turns. See B3-pages for longer histories.
- D1 and D2-release, same changes. `bin/test`, both four-process checks,
  live ActionShell and both desktop installs passed. Ran the [Apple procedure](apple.md)
  again, including ad hoc signature verification, PTY, CLI, gateway and
  Rune layout on the M2. Offscreen Metal and Vulkan and the private OpenAir
  package library passed on their respective hosts. The new ARM64 IPA passed
  ZIP checks and the unsigned Xcode build. The physical phone remains unsigned
  and uninstalled. No new signing request was made.

- C5-B, `ed49116`, verified on strixy. Run `bin/install` and
  `bin/check-actionshell ~/.local/bin/omarchycode --desktop`. The local
  ActionShell 0.1.0 binary (SHA-256 `639126f11d9d6926066e2db82f5cbd340172c6396daf46bd1a3bff10dfda79df`)
  used the Qwen model above. Stopped the live process after a read, checked
  retained activity, resumed the same thread and verified two fresh reads,
  then checked tool progress and result delivery in the PTY and Rune.
  [Decoder checks](../src/provider/actionshell.rs) cover both observed timing
  formats, failed tools and split chunks. Tool names and status are saved
  separately from the response to keep provider diagnostics out of future
  context. This result covers the local CLI and model on strixy.

- D1-M-recovery, D3-M-host and E5-turn, `298b0a2`.
  [Mac recovery rehearsal](../bin/check-mac) found an incompatible Python
  annotation on the Xcode 27.1 host running Python 3.9. Moved offline
  [turn extraction](../integrations/chat/src/turn.rs) into the signed Rust
  binary. `python3 check-mac` in the [verified build directory](apple.md)
  passed clean install, upgrade, backup, forced failed upgrade, rollback
  and ten host and chat checks. Verified the restored directory identity,
  CLI target, preserved settings, signatures and the original backup.
  Native messaging used a simulated extension port. A signed-in chat
  still depends on the existing helper. The subsequent real M2 installation
  passed PTY, Metal, gateway, layout, plugin and offline turn checks.
  The unsigned Xcode package check, Linux CI, installed four-agent tests,
  live ActionShell and updated Mac and strixy LAN checks passed.

- F1-proof, `1f18a7b`. Bend 2.0.40 checked all 13 [abstract laws](../proofs/README.md).
  `bin/test`, `cargo test --locked --release -p omarchycode --test workspace`,
  `cargo test --locked --release -p omarchycode-remote` and
  `tests/shell.sh ~/.local/bin/omarchycode` passed. The shell suite initially
  resolved an absolute path relative to the checkout. It now tests both
  installed and local builds. Reopening an abandoned lease preserved the
  transcript and cleared the stop permission. Reopening an active one kept
  its owner. Two account homes were selected against conflicting inherited
  directories. The proofs concern model states and assume working filesystem
  locks and identifier comparison.

- B4, `ec058e7`, verified on strixy with the B4-route suite above.
  `bin/check-mount ~/.local/bin/omarchycode` initially read the wrong file
  when a Linux bind mount was absent. Now the underlying directory is
  rejected, the original mount resumes automatically and an explicitly
  accepted replacement works. This test uses private mount namespaces.
  `bin/check-folder-terminal ~/.local/bin/omarchycode` opens the installed
  Rune client on a stock 1600 by 1000 agent desk and clicks Terminal.
  A real foot PTY verified the directory, branch and file from the second
  repository. All 23 release workspace tests passed, including separate
  project approvals and refusal during live work. Checks occur at use time.
  They cannot prevent a mount changing during an operation or detect reuse
  of the same device and inode numbers. Older roots are learned on first use.
  Repeated `bin/test`, `bin/install`, both four-process tests, live ActionShell,
  Mac recovery and installation, Vulkan and Metal checks, both private
  OpenAir package suites, the unsigned Xcode check and `bin/check-lan mac`.

- B3-pages, `75de3b4`. [Store checks](../tests/workspace.rs) paged through
  4,200 messages while a new turn arrived, rejected a cursor from another
  thread and preserved the route past a 2 MiB reply full of JSON escapes.
  The [Rune desktop check](../desktop/src/tests.rs) opened a 258-message
  thread, edited the second message, restarted, undid the edit and returned
  to the latest page with the unsent draft. Three separate runs and the
  full suite passed. The desktop reads up to 128 messages per pane.
  [Phone testing](../bin/check-phone) found the visible rows missing from
  the iOS accessibility tree after scrolling. The fixed viewport passed on
  the iOS 27.2 simulator. It read three pages, edited and undid message
  two of 82, refreshed, returned to the latest page, retained the composer
  and disconnected. The phone requests up to 40 messages and 2.5 MiB of
  text per page. The [LAN check](../bin/check-lan) exercised the new
  endpoint from the physical M2 and restored an older reply without adding
  a turn. The phone's physical installation still depends on D2-sign.
- D1 and D2 release checks, `75de3b4`. Passed `bin/test`, the release
  workspace and remote suites, `bin/install`, both installed B4 checks,
  the four-process checks, live ActionShell, LAN and both desktop OpenAir
  package suites. Rehearsed Mac recovery and installed the verified ad hoc
  build. Checked both GPU backends offscreen. The updated unsigned device
  archive passed ZIP checks and Xcode's byte-for-byte executable comparison.

- B3-search and B3-size, `42c801b`. [PTY checks](../tests/terminal.py)
  crossed 501 matching replies in both directions, changed the query,
  edited and undid the oldest match, kept the unsent draft and checked
  the exact turn count. A 2 MiB UTF-8 replacement through CLI stdin
  matched the database byte for byte. [Store checks](../tests/workspace.rs)
  covered sparse matches, stale versions, restart, undo and catalog isolation.
  [Gateway checks](../remote/src/tests.rs) sent a 128 KiB prompt and edited
  a 2 MiB reply with six-byte JSON escapes. A user edit of that size
  was rejected. The iOS 27.2 simulator passed `bin/check-phone` including
  its three-page edit, undo and unsent draft. No full-size touch test or
  physical phone result is implied.
- C4-routing, `3875aeb`. [Model scores](../desktop/src/models.rs) binds an
  exact variant to an explicit model ID on one configured account. Run
  `bin/check-actionshell ~/.local/bin/omarchycode --desktop --analysis` on
  strixy with the local Qwen4 35B A3B geode Q4I endpoint at port 8082
  and the uv installation of the public MCP. The [live Rune test](../desktop/src/tests.rs)
  retrieved Qwen4 35B A3B (Low) from the [public board](https://artificialanalysis.ai/leaderboards/models),
  checked ID `4151e667-9456-4c94-907f-2526f9dc88af`, applied `local/measured`
  with the default model unavailable, and got a new random file value via
  a ActionShell tool read. This verifies routing. It does not equate the
  local quantized model's performance with published scores. The public
  result provided performance v3, retrieval time, source and both prices.
  Index version was unavailable and displayed as `n/a`. Fixture coverage
  includes published versions, true zero prices, missing scores, profile
  changes, matching slugs and a stale mapping. Reopening the panel on a
  private agent desk showed the saved ID only on Low and no new turns.
- C4-offline, `3875aeb`. Run `python3 tests/analysis.py ~/.local/bin/omarchycode`.
  Both desktops passed transport, absent server, exact cache keys and
  HTTP 429 delay checks across CLI launches. Mac uv tool installation
  used the matching Artificial Analysis MCP 0.1.0 wheel and pinned
  dependencies. A fresh Mac lookup at 06:49:50 UTC on December 12 survived
  relaunch with the helper absent from PATH and kept the original timestamp.
  The local cache holds 32 successful queries. No paid API calls were used.
- Release `3875aeb`. Passed `bin/test`, 27 release workspace tests, 12
  gateway tests and four sync tests, `bin/install`, `bin/check-mount` and
  `bin/check-folder-terminal`. All three installed executables matched the
  release files. Both four-process runs, the live model test, Vulkan and
  Metal rendering, both OpenAir suites and `bin/check-lan mac` passed.
  Staged the signed-on-device upgrade through the private Mac build folder.
  Mac checks passed install, upgrade, rollback, PTY, signature, native host
  and gateway before installation. Xcode verified the unsigned iPhone
  executable byte for byte. The [history rerun](startup.md) records 30
  paired release reads. Physical phone signing remains open.

## Import rehearsal

Run `bin/check-migration "$HOME/.t3/userdata/statev2.sqlite" target/release/omarchycode`
after a release build. The tool takes a private disposable SQLite snapshot.
On strixy the rehearsal at `75de3b4` imported 17,474 messages, 403 worktree thread
assignments, 126,485 activity summaries and 50 attachments. The repeat added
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
| A1 | Partial | [GitHub GH1 to GH11](github.md) and [Hermes H1 to H7](delegation.md) extend the installed and upstream inventory. Verify each workflow with T3 unavailable. |
| A2 | Partial | [Import](../src/history.rs). Repeat import, rollback and archives exercised. Migrate outstanding work, settings and session state. |
| A3 | Partial | [Manifest](../Cargo.toml). Rust core and Rune clients. Replace remaining service scripts and audit each platform boundary. |
| B1-G | Partial | [Four Codex profiles](../bin/check-agents) streamed against local fixtures with long histories. Exercise authenticated models, focus and narrow windows on both displays. |
| B1-T | Partial | [Foot test](../bin/check-agent-terminal) passed four streaming CLI processes, resize and independent cancellation. Verify real provider streams and long-history scrolling on both desktops. |
| B2 | Partial | [Themes](../src/appearance.rs). Verify both themes, scaling, focus and accessibility on every client. |
| B3 | Partial | B3-pages, B3-search, B3-size and cross-device reuse passed. See [branches](branches.md). Verify file rollback and physical touch editing. |
| B4 | Verified | [Folder routing](../tests/workspace.rs), [disconnected mount](../bin/check-mount) and [external terminal](../bin/check-folder-terminal) passed on strixy. |
| C1 | Partial | [Profiles](../src/accounts.rs). Test custom edits, separate authenticated homes, usage, allowed routing and all audited providers. No impersonation or control evasion. |
| C2 | Partial | [Installed meter checks](../omarchy/check-installed.mjs) and [subscription tests](../omarchy/check-accounts.mjs) passed. Reconcile the native Agents panel and check real reset credits. |
| C3 | Partial | [Parallel children](../tests/delegation.py) and Rune draft return passed. Test authenticated accounts and host recovery. |
| C4 | Verified | [Comparison](../src/analysis.rs), C4-routing and C4-offline passed with explicit provider mappings. |
| C5-B | Verified | [Live ActionShell test](../bin/check-actionshell) passed through CLI, PTY and Rune. |
| C5-E | Partial | Verify allowed, denied and cancelled Elevate requests through the broker. |
| D1-L | Partial | [Activation](../bin/activate) and [shell tests](../tests/shell.sh). Recheck install, upgrade, undo and crash action on clean Omarchy. |
| D1-M | Partial | [Mac build](../bin/mac-build) installed and upgraded. Rollback and Metal offscreen paint passed. Check native window activation and the physical display. |
| D2 | Partial | [Phone](../remote/README.md). Virtual phone passed D2-sim. Resolve D2-sign and run the full physical matrix. |
| D3-L | Partial | Real Chromium lifecycle passed. Verify the normal Brave profile. |
| D3-M | Partial | Brave host registered. Verify extension activation and tab lifecycle on the physical Mac. |
| D4-C | Partial | Physical LAN merge, competing edits and retries passed. Check prompt reuse and simultaneous writers over a network transition. |
| D4-S | Partial | Verify skills and MCP on two enrolled devices and each provider. Check conflicts and local secrets. |
| D4-N | Partial | LAN tunnel, control and revoked key passed. QR pairing passed. Verify WAN handoff. |
| D5 | Partial | [OpenAir package](../openair/adapter/SKILL.md). Production runner passed on both desktops. Verify active paired discovery, launch and control through MCP. |
| F1 | Verified | [Thirteen Bend laws and mapped Rust regressions](../proofs/README.md) passed. Scope limited to the stated abstract invariants. |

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
| F2-3 | T1 Code | Partial, [command search](startup.md) with [first trials](terminal-samples.jsonl), [resource trials](terminal-resources.jsonl), [repeat](terminal-repeat.jsonl) and [incomplete searches under load](boocode-terminal-loaded.jsonl) |
| F2-4 | T3.5 Code | Untested |
| F2-5 | T3Libre | Untested |
| F2-6 | T3Kanban | Untested |
| F2-7 | Phoenix | Untested |
| F2-8 | T3 Code Copilot | Untested |
| F2-9 | Orca | Untested |

F3 repeat, `75de3b4` on strixy. Both warm command search groups met the
median and p95 criteria against T1 on this workload. The installed binary
matched the release benchmark input. See [commands and limits](startup.md).
The [history benchmark](../examples/bench-history.rs) verified identical
initial messages in each of four conversations before timing 30 paired
reads. [Samples](history-reads.json) measure storage work only. Run the
separate loaded and cold comparisons before making a general speed claim.

## Resume

Both desktops have the `cc75d99` executable revision and the old entry
points. Inspect `git status -sb` before working around the separate branding
changes. Check that `boocode upstream list` still advances. A port needs
the user's combined approval for its exact source revision. Continue A1
with saved views, review watches and the open
[GitHub checks](github.md#parity-checks). Continue B3 with recovery of
file changes without losing unrelated edits. Recheck D2 signing access
before attempting a device install. Continue D4 with a real LAN to WAN
transition. Repeat the F3 comparisons at controlled load with cold starts.
The earlier T1 run missed 14 deadlines. Keep all originals until the
per-project migration and recovery checks pass.
