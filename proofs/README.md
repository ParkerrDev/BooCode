# Scope of the Bend checks

Run `bend proofs/revisions.bend --verdict` and `bend proofs/workspace.bend --verdict`
from the repository root, or run `bin/test` for both proofs and Rust regressions.
Bend checks equalities over abstract states. Identifiers stand for whole values.
The tests exercise the actual storage and process boundaries.

| Law | Assumption and result | Regression |
| --- | --- | --- |
| latest_visible, restores_history | An edit pushes the previous text onto an unbounded stack. The latest value is visible and one undo restores the full previous stack. | [edit_undo_and_catalog_survive_restart](../tests/workspace.rs) |
| independent_edits_converge | Two successful updates touch different fields. Both orders produce identical settings. Same-field conflicts require a choice. | [offline_edits_to_different_fields_merge_after_gateway_restart](../remote/tests/sync.rs) |
| applying_preferences_preserves_local_identity | Applying a settings payload leaves the receiving device's local account configuration unchanged. The preferred provider can change. | [paging_exchanges_more_than_the_search_limit_without_leaking_profiles](../remote/tests/sync.rs) |
| replay_is_idempotent | Reapplying the same agreed preferences gives the same device state. | [a_lost_receipt_replays_safely_then_only_changes_cross_the_wire](../remote/src/tests.rs) |
| only_first_claim_wins | A held thread cannot be claimed again before release. | [cancellation_releases_a_live_turn_without_blocking_peers](../tests/workspace.rs) |
| live_owner_survives_reopen, abandoned_slot_can_be_reclaimed | A failed lock attempt preserves the live owner. A successful exclusive lock after interruption lets the next task take ownership. | [Cancellation and abandoned turn tests](../tests/workspace.rs) |
| previous_selection_cannot_redirect_a_launch | With two fixed local homes, the selected account determines the launch after any preceding selection. | [CLI tests with two conflicting inherited account homes](../tests/shell.sh) |
| both_catalogs_agree_after_exchange, repeated_delivery_keeps_the_same_catalog | For each eligible prompt, successful transfer in either order gives the same membership, even on replay. Assumes additions only and exact text equality. | [Offline edits](../remote/tests/sync.rs) and [lost receipts](../remote/src/tests.rs) |
| stale_stop_leaves_current_turn_intact, ungranted_turn_cannot_be_stopped | Assuming correct comparison of both identifiers, a stale request preserves all permission states and no remote request changes a closed turn. | [stop_permission_expires_before_the_next_turn_in_the_same_thread](../tests/workspace.rs) |

[Revisions](revisions.bend) assumes a successful write and no concurrent edit.
[Workspace](workspace.bend) assumes a serial order of successful operations.
It does not model network delivery, authentication, process isolation,
filesystem lock implementation, prompt ordering or
the time until peers reconnect.
The Rust implementation and its environment remain outside the theorem checker.
