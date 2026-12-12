import Base

# Messages and revision identifiers have no ordering assumptions.
type Revision is Data:
  Saved{current: Nat, older: List<&2, Nat>}

def edit(r: Revision, next: Nat) -> Revision:
  match r:
    case Saved{current, older}:
      Saved{next, current <> older}

def undo(r: Revision) -> Revision:
  match r:
    case Saved{current, older}:
      match older:
        case Nil{}:
          Saved{current, Nil{}}
        case previous <> rest:
          Saved{previous, rest}

law restores_history:
  for +r: Revision
  for next: Nat
  {undo(edit(r, next)) == r : Revision}

def restores_history(r, next):
  match r:
    case Saved{current, older}:
      {==}

def visible(r: Revision) -> Nat:
  match r:
    case Saved{current, older}:
      current

law latest_visible:
  for r: Revision
  for +next: Nat
  {visible(edit(r, next)) == next : Nat}

def latest_visible(r, next):
  match r:
    case Saved{current, older}:
      {==}
