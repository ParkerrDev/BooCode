import Base

# Nat values are opaque configuration or account identifiers.
type PairState is Data:
  Fields{theme: Nat, provider: Nat}

def set_theme(s: PairState, value: Nat) -> PairState:
  match s:
    case Fields{theme, provider}:
      Fields{value, provider}

def set_provider(s: PairState, value: Nat) -> PairState:
  match s:
    case Fields{theme, provider}:
      Fields{theme, value}

law independent_edits_converge:
  for +s: PairState
  for +theme: Nat
  for +provider: Nat
  {set_theme(set_provider(s, provider), theme) == set_provider(set_theme(s, theme), provider) : PairState}

def independent_edits_converge(s, theme, provider):
  match s:
    case Fields{a, b}:
      {==}

type DeviceConfig is Data:
  Device{settings: PairState, local_account: Nat}

def sync_to(device: DeviceConfig, next: PairState) -> DeviceConfig:
  match device:
    case Device{settings, local_account}:
      Device{next, local_account}

def account(device: DeviceConfig) -> Nat:
  match device:
    case Device{settings, local_account}:
      local_account

law applying_preferences_preserves_local_identity:
  for +device: DeviceConfig
  for next: PairState
  {account(sync_to(device, next)) == account(device) : Nat}

def applying_preferences_preserves_local_identity(device, next):
  match device:
    case Device{settings, local_account}:
      {==}

law replay_is_idempotent:
  for +device: DeviceConfig
  for +next: PairState
  {sync_to(sync_to(device, next), next) == sync_to(device, next) : DeviceConfig}

def replay_is_idempotent(device, next):
  match device:
    case Device{settings, local_account}:
      {==}

type Lease is Data:
  Free{}
  Owned{owner: Nat}

def reserve(slot: Lease, claimant: Nat) -> Lease:
  match slot:
    case Free{}:
      Owned{claimant}
    case Owned{owner}:
      Owned{owner}

law only_first_claim_wins:
  for +slot: Lease
  for +first: Nat
  for second: Nat
  {reserve(reserve(slot, first), second) == reserve(slot, first) : Lease}

def only_first_claim_wins(slot, first, second):
  match slot:
    case Free{}:
      {==}
    case Owned{owner}:
      {==}

type Permission is Data:
  Closed{}
  Allowed{}
  Stopping{}

type Target is Data:
  Same{}
  Different{}

def remote_stop(target: Target, state: Permission) -> Permission:
  match target:
    case Different{}:
      state
    case Same{}:
      match state:
        case Closed{}:
          Closed{}
        case Allowed{}:
          Stopping{}
        case Stopping{}:
          Stopping{}

law stale_stop_leaves_current_turn_intact:
  for +state: Permission
  {remote_stop(Different{}, state) == state : Permission}

def stale_stop_leaves_current_turn_intact(state):
  {==}

law ungranted_turn_cannot_be_stopped:
  for target: Target
  {remote_stop(target, Closed{}) == Closed{} : Permission}

def ungranted_turn_cannot_be_stopped(target):
  match target:
    case Same{}:
      {==}
    case Different{}:
      {==}

type LockState is Data:
  Busy{}
  Acquired{}

def recover(slot: Lease, lock: LockState) -> Lease:
  match lock:
    case Busy{}:
      slot
    case Acquired{}:
      Free{}

law live_owner_survives_reopen:
  for +owner: Nat
  for other: Nat
  {reserve(recover(Owned{owner}, Busy{}), other) == Owned{owner} : Lease}

def live_owner_survives_reopen(owner, other):
  {==}

law abandoned_slot_can_be_reclaimed:
  for slot: Lease
  for +next: Nat
  {reserve(recover(slot, Acquired{}), next) == Owned{next} : Lease}

def abandoned_slot_can_be_reclaimed(slot, next):
  {==}

type AccountChoice is Data:
  FirstAccount{}
  SecondAccount{}

type Accounts is Data:
  Homes{first: Nat, second: Nat, selected: AccountChoice}

def choose(accounts: Accounts, selected: AccountChoice) -> Accounts:
  match accounts:
    case Homes{first, second, prior}:
      Homes{first, second, selected}

def home(accounts: Accounts) -> Nat:
  match accounts:
    case Homes{first, second, selected}:
      match selected:
        case FirstAccount{}:
          first
        case SecondAccount{}:
          second

law previous_selection_cannot_redirect_a_launch:
  for +accounts: Accounts
  for previous: AccountChoice
  for +next: AccountChoice
  {home(choose(choose(accounts, previous), next)) == home(choose(accounts, next)) : Nat}

def previous_selection_cannot_redirect_a_launch(accounts, previous, next):
  match accounts:
    case Homes{first, second, prior}:
      {==}

type Presence is Data:
  Missing{}
  Present{}

def merge_prompt(local: Presence, remote: Presence) -> Presence:
  match local:
    case Missing{}:
      remote
    case Present{}:
      Present{}

law both_catalogs_agree_after_exchange:
  for +local: Presence
  for +remote: Presence
  {merge_prompt(local, remote) == merge_prompt(remote, local) : Presence}

def both_catalogs_agree_after_exchange(local, remote):
  match local:
    case Missing{}:
      match remote:
        case Missing{}:
          {==}
        case Present{}:
          {==}
    case Present{}:
      match remote:
        case Missing{}:
          {==}
        case Present{}:
          {==}

law repeated_delivery_keeps_the_same_catalog:
  for local: Presence
  for +remote: Presence
  {merge_prompt(merge_prompt(local, remote), remote) == merge_prompt(local, remote) : Presence}

def repeated_delivery_keeps_the_same_catalog(local, remote):
  match local:
    case Missing{}:
      match remote:
        case Missing{}:
          {==}
        case Present{}:
          {==}
    case Present{}:
      {==}

# One release opportunity. Sending the next message requires a fresh
# transcript, permission to proceed and another countdown.
type SendWindow is Data:
  Paused{}
  Armed{}

type Outbox is Data:
  Followups{window: SendWindow, pending: List<&2, Nat>, accepted: List<&2, Nat>, editor: Nat}

def hold_queue(q: Outbox) -> Outbox:
  match q:
    case Followups{window, pending, accepted, editor}:
      Followups{Paused{}, pending, accepted, editor}

def expire_send(target: Target, q: Outbox) -> Outbox:
  match target:
    case Different{}:
      hold_queue(q)
    case Same{}:
      match q:
        case Followups{window, pending, accepted, editor}:
          match window:
            case Paused{}:
              Followups{Paused{}, pending, accepted, editor}
            case Armed{}:
              match pending:
                case Nil{}:
                  Followups{Paused{}, Nil{}, accepted, editor}
                case body <> rest:
                  Followups{Paused{}, rest, body <> accepted, editor}

law restart_prevents_release:
  for target: Target
  for window: SendWindow
  for +pending: List<&2, Nat>
  for +accepted: List<&2, Nat>
  for +editor: Nat
  {expire_send(target, hold_queue(Followups{window, pending, accepted, editor})) ==
   Followups{Paused{}, pending, accepted, editor} : Outbox}

def restart_prevents_release(target, window, pending, accepted, editor):
  match target:
    case Different{}:
      {==}
    case Same{}:
      {==}

law stale_context_retains_pending_messages:
  for window: SendWindow
  for +pending: List<&2, Nat>
  for +accepted: List<&2, Nat>
  for +editor: Nat
  {expire_send(Different{}, Followups{window, pending, accepted, editor}) ==
   Followups{Paused{}, pending, accepted, editor} : Outbox}

def stale_context_retains_pending_messages(window, pending, accepted, editor):
  {==}

law ready_releases_only_the_front:
  for +body: Nat
  for +rest: List<&2, Nat>
  for +accepted: List<&2, Nat>
  for +editor: Nat
  {expire_send(Same{}, Followups{Armed{}, body <> rest, accepted, editor}) ==
   Followups{Paused{}, rest, body <> accepted, editor} : Outbox}

def ready_releases_only_the_front(body, rest, accepted, editor):
  {==}

law repeated_expiry_cannot_consume_another_message:
  for +q: Outbox
  {expire_send(Same{}, expire_send(Same{}, q)) == expire_send(Same{}, q) : Outbox}

def repeated_expiry_cannot_consume_another_message(q):
  match q:
    case Followups{window, pending, accepted, editor}:
      match window:
        case Paused{}:
          {==}
        case Armed{}:
          match pending:
            case Nil{}:
              {==}
            case body <> rest:
              {==}

# The last request separates the retained prefix from the omitted reply.
# A live turn may have no reply yet. The parked queue belongs to the source.
type LastTurn is Data:
  History{prior: List<&2, Nat>, prompt: Nat, tail: List<&2, Nat>}

type Phase is Data:
  Finished{}
  Running{access: Permission}

type ForkResult is Data:
  Refused{source: LastTurn, phase: Phase}
  Forked{source: LastTurn, phase: Phase, fresh: List<&2, Nat>, parked: Outbox}

def before_prompt(log: LastTurn, phase: Phase, queue: Outbox) -> ForkResult:
  match log:
    case History{+prior, prompt, tail}:
      Forked{History{prior, prompt, tail}, phase, prior, hold_queue(queue)}

def rewind(target: Target, log: LastTurn, phase: Phase, queue: Outbox) -> ForkResult:
  match target:
    case Different{}:
      Refused{log, phase}
    case Same{}:
      match phase:
        case Finished{}:
          before_prompt(log, Finished{}, queue)
        case Running{access}:
          match access:
            case Closed{}:
              Refused{log, Running{Closed{}}}
            case Stopping{}:
              Refused{log, Running{Stopping{}}}
            case Allowed{}:
              before_prompt(log, Running{Stopping{}}, queue)

law changed_turn_prevents_rewind:
  for +log: LastTurn
  for +phase: Phase
  for queue: Outbox
  {rewind(Different{}, log, phase, queue) == Refused{log, phase} : ForkResult}

def changed_turn_prevents_rewind(log, phase, queue):
  {==}

law unowned_live_turn_prevents_rewind:
  for target: Target
  for +log: LastTurn
  for queue: Outbox
  {rewind(target, log, Running{Closed{}}, queue) == Refused{log, Running{Closed{}}} : ForkResult}

def unowned_live_turn_prevents_rewind(target, log, queue):
  match target:
    case Same{}:
      {==}
    case Different{}:
      {==}

law finished_rewind_keeps_exact_prefix:
  for +prior: List<&2, Nat>
  for +prompt: Nat
  for +tail: List<&2, Nat>
  for +queue: Outbox
  {rewind(Same{}, History{prior, prompt, tail}, Finished{}, queue) ==
   Forked{History{prior, prompt, tail}, Finished{}, prior, hold_queue(queue)} : ForkResult}

def finished_rewind_keeps_exact_prefix(prior, prompt, tail, queue):
  {==}

law live_rewind_stops_and_parks_original_queue:
  for +prior: List<&2, Nat>
  for +prompt: Nat
  for +tail: List<&2, Nat>
  for window: SendWindow
  for +pending: List<&2, Nat>
  for +accepted: List<&2, Nat>
  for +editor: Nat
  {rewind(Same{}, History{prior, prompt, tail}, Running{Allowed{}},
          Followups{window, pending, accepted, editor}) ==
   Forked{History{prior, prompt, tail}, Running{Stopping{}}, prior,
          Followups{Paused{}, pending, accepted, editor}} : ForkResult}

def live_rewind_stops_and_parks_original_queue(prior, prompt, tail, window, pending, accepted, editor):
  {==}

# Model one request for one pair. A successful transaction changes both
# the receipt and the value. Later edits change only the current value.
type PreferenceReceipt is Data:
  Awaiting{current: Nat}
  Retired{current: Nat}
  Committed{current: Nat}

def deliver_preference(state: PreferenceReceipt, proposal: Nat) -> PreferenceReceipt:
  match state:
    case Awaiting{initial}:
      Committed{proposal}
    case Retired{retired_value}:
      Retired{retired_value}
    case Committed{saved_value}:
      Committed{saved_value}

def settle_preference(state: PreferenceReceipt) -> PreferenceReceipt:
  match state:
    case Awaiting{unconfirmed}:
      Retired{unconfirmed}
    case Retired{unchanged}:
      Retired{unchanged}
    case Committed{accepted}:
      Committed{accepted}

def edit_preference(state: PreferenceReceipt, next: Nat) -> PreferenceReceipt:
  match state:
    case Awaiting{initial}:
      Awaiting{next}
    case Retired{cancelled}:
      Retired{next}
    case Committed{previous}:
      Committed{next}

law cancellation_fences_late_delivery:
  for +value: Nat
  for late: Nat
  {deliver_preference(settle_preference(Awaiting{value}), late) == Retired{value} : PreferenceReceipt}

def cancellation_fences_late_delivery(value, late):
  {==}

law recovery_acknowledges_the_committed_value:
  for prior: Nat
  for +proposal: Nat
  {settle_preference(deliver_preference(Awaiting{prior}, proposal)) == Committed{proposal} : PreferenceReceipt}

def recovery_acknowledges_the_committed_value(prior, proposal):
  {==}

law replay_preserves_intervening_edits:
  for initial: Nat
  for +proposal: Nat
  for +newer: Nat
  {deliver_preference(edit_preference(deliver_preference(Awaiting{initial}, proposal), newer), proposal) == Committed{newer} : PreferenceReceipt}

def replay_preserves_intervening_edits(initial, proposal, newer):
  {==}

# Membership of one favorite. A missing old member is a deletion.
# A missing new member on one side allows the other side to add it.
def merge_favorite(base: Presence, local: Presence, peer: Presence) -> Presence:
  match base:
    case Missing{}:
      merge_prompt(local, peer)
    case Present{}:
      match local:
        case Missing{}:
          Missing{}
        case Present{}:
          peer

def resume_favorite(earlier: Presence, +agreed: Presence, local: Presence, peer: Presence) -> Presence:
  merge_favorite(agreed, merge_favorite(earlier, local, agreed), peer)

law recovery_respects_a_later_deletion:
  for earlier: Presence
  for local: Presence
  {resume_favorite(earlier, Present{}, local, Missing{}) == Missing{} : Presence}

def recovery_respects_a_later_deletion(earlier, local):
  match earlier:
    case Missing{}:
      match local:
        case Missing{}:
          {==}
        case Present{}:
          {==}
    case Present{}:
      match local:
        case Missing{}:
          {==}
        case Present{}:
          {==}

law recovery_keeps_a_new_local_favorite:
  for peer: Presence
  {resume_favorite(Missing{}, Missing{}, Present{}, peer) == Present{} : Presence}

def recovery_keeps_a_new_local_favorite(peer):
  {==}
