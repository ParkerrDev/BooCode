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
