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
| cancellation_fences_late_delivery, recovery_acknowledges_the_committed_value | A late delivery cannot change a retired request. Settling an accepted request preserves both its value and its acceptance. | [a_missing_request_can_be_retired_and_cannot_arrive_late](../remote/src/tests/preference_recovery.rs) |
| replay_preserves_intervening_edits | A repeated request after a local edit leaves the newer value intact. | [a_recovered_checkpoint_keeps_new_local_values_after_a_second_interruption](../remote/src/tests/preference_recovery.rs) |
| recovery_respects_a_later_deletion | The agreed favorite was present. If the peer removed it after the interrupted commit, the retry leaves it absent. | [retry_after_remote_commit_never_resurrects_a_deleted_favorite](../remote/src/tests/preference_recovery.rs) |
| recovery_keeps_a_new_local_favorite | A favorite absent at the start and at the interrupted agreement survives a later local addition. | [a_recovered_checkpoint_keeps_new_local_values_after_a_second_interruption](../remote/src/tests/preference_recovery.rs) |
| only_first_claim_wins | A held thread cannot be claimed again before release. | [cancellation_releases_a_live_turn_without_blocking_peers](../tests/workspace.rs) |
| live_owner_survives_reopen, abandoned_slot_can_be_reclaimed | A failed lock attempt preserves the live owner. A successful exclusive lock after interruption lets the next task take ownership. | [Cancellation and abandoned turn tests](../tests/workspace.rs) |
| previous_selection_cannot_redirect_a_launch | With two fixed local homes, the selected account determines the launch after any preceding selection. | [CLI tests with two conflicting inherited account homes](../tests/shell.sh) |
| both_catalogs_agree_after_exchange, repeated_delivery_keeps_the_same_catalog | For each eligible prompt, successful transfer in either order gives the same membership, even on replay. Assumes additions only and exact text equality. | [Offline edits](../remote/tests/sync.rs) and [lost receipts](../remote/src/tests.rs) |
| stale_stop_leaves_current_turn_intact, ungranted_turn_cannot_be_stopped | Assuming correct comparison of both identifiers, a stale request preserves all permission states and no remote request changes a closed turn. | [stop_permission_expires_before_the_next_turn_in_the_same_thread](../tests/workspace.rs) |
| restart_prevents_release | Restoring a paused queue preserves its order, accepted messages and independent draft across a timer event. | [archive_restores_paused_in_its_own_workspace_and_clears_on_disconnect](../remote/phone/src/queue_file.rs) |
| stale_context_retains_pending_messages | When the target comparison fails, expiration pauses delivery and keeps pending messages intact. | [failed_foreign_or_interrupted_turns_cannot_auto_send](../remote/phone/src/tests.rs) and [queued_context_rejects_edits_and_undo_but_ignores_unseen_messages](../tests/workspace.rs) |
| ready_releases_only_the_front | One accepted release of a nonempty queue consumes the front message and preserves the separate editor. | [received_turn_advances_only_its_own_queue_and_never_erases_a_draft](../remote/phone/src/tests.rs) |
| repeated_expiry_cannot_consume_another_message | A second timer event before the next release opportunity has no effect. | [mobile_followup_receipts_cannot_repeat_or_skip_a_competing_turn](../remote/src/tests.rs) and [undo_preserves_whitespace_and_ignores_a_stale_release](../remote/phone/src/tests.rs) |
| changed_turn_prevents_rewind | A mismatch preserves the original turn and creates no branch. | [rewind_preview_expires_after_new_turn_or_edit_even_when_text_is_restored](../tests/workspace.rs) |
| unowned_live_turn_prevents_rewind | A live turn without stop permission stays active even with a matching request. | [rewind_can_only_interrupt_an_owned_matching_turn](../remote/src/tests.rs) |
| finished_rewind_keeps_exact_prefix | The branch contains precisely the earlier messages. The original includes the request and reply. | [rewind_keeps_the_original_but_sends_only_the_earlier_context](../tests/workspace.rs) and [rewind_preserves_only_earlier_attachments_without_sending_them_again](../tests/attachments.rs) |
| live_rewind_stops_and_parks_original_queue | A permitted live rewind marks the source as stopping and keeps the original queue paused with its draft. | [rewind_of_a_running_first_turn_does_not_leak_the_title_or_wait_for_a_reply](../tests/workspace.rs), [terminal](../tests/terminal.py) and [phone](../bin/check-phone) |

The receipt model considers one request in one direction between two
workspaces. It assumes unique identifiers, a checked predecessor and a
transaction that commits the value and receipt together. The favorite
model follows one set member across the two merges on recovery. The
database tests cover failures and ordering. The proofs do not cover
transport, disk durability, unrelated requests or eventual delivery.
Run `python3 tests/receipt_proof.py` to check five faults, including a
merge that forgets the last accepted favorite.

The rewind model assumes a correct split at the last user request, a valid
permission check and an atomic comparison of the conversation revision
and turn. It models the source transcript at the instant of the fork.
Acknowledgment, later cancellation output, provider retention and
external side effects are outside the proof. Run
`python3 tests/rewind_proof.py` to check that five faulty versions fail
at their intended laws.

The queue model covers one countdown. Its accepted list holds the most
recent message first. Paused means a timer alone cannot trigger another
send. The next countdown requires a new opportunity. The model assumes
an accurate destination comparison and treats a successful gateway write
and acknowledgment as one step. The independent editor represents the
draft at the time of a timer event. Ordinary unsaved drafts are lost on
process exit. The [simulator test](../bin/check-phone) types a new draft
after reconnecting and checks it again after both deliveries.

[Revisions](revisions.bend) assumes a successful write and no concurrent edit.
[Workspace](workspace.bend) assumes a serial order of successful operations.
It does not model network delivery, authentication, process isolation,
filesystem lock implementation, prompt ordering or
the time until peers reconnect.
The Rust implementation and its environment remain outside the theorem checker.
