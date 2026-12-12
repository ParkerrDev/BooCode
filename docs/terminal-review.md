# Terminal restore and input review

The six cases below cover the terminal side of B1. At review time the client
already retried failed saves, loaded transcripts before claiming drafts,
looked up saved IDs directly, respected local drafts, collapsed short grids
and anchored history by byte. This pass addressed the remaining failures at
the boundaries between those behaviors.

## 1. Keep parked drafts separate from the snapshot being written

Build a candidate layout for each save. Check the same draft and reading
limits on load and save. Refuse to send a recovered draft that exceeds the
provider prompt limit until it has been shortened.

- In `src/tui/grid.rs`, a failed save copied live drafts into the parked
  collection. Clearing and closing a pane before retrying could resurrect
  its discarded text on the next launch.
- A failed send can restore its prompt alongside text typed during the run.
  Another failed send could grow that combination beyond the loader's bound.

## 2. Preserve drafts when opening fails

Keep `restore_pane` in `src/tui/grid.rs` as the one place that takes a parked
draft after reading its transcript. Exercise the failure path from the
conversation picker. The earlier destructive read has already been removed.

## 3. Resolve open panes by their saved thread IDs

Use direct lookups on refresh as well as on attachment. During an implicit
restore, report unavailable panes and keep their drafts parked while opening
the remaining panes. Explicit IDs must still fail visibly when invalid.

- `Desk::reload` in `src/tui.rs` depended on the sidebar's recent thread
  limit. A different desktop order could hide an older active terminal
  thread from refresh even after a successful edit.
- One unavailable pane in `Desk::restore` prevented access to its siblings.

## 4. Publish a layout only from an active terminal

Enter terminal mode before restoring a workspace. Retain the existing rule
that loading local drafts leaves shared order alone.

- `run` in `src/tui.rs` could publish explicit IDs or create the first
  thread before discovering that terminal setup failed.

## 5. Use the same available space for drawing and input

Keep the grid and its compact fallback in one calculation for painting
and hit testing. If even the active pane or picker cannot fit, display a
resize hint and suspend editing until it can be seen.

- `Desk::geometry` and `Grid::geometry` independently decided the number
  of columns. The previous four-pane failure at 80 by 10 was fixed.
- The picker skipped drawing below its own minimum but continued accepting
  Enter and undo. An invisible composer still accepted text and clear.

## 6. Return to live output at the bottom

Clear the reading anchor when scrolling down at the end of the latest
page. Keep the anchor when looking at an older page.

- `Transcript::scroll` in `src/tui/transcript.rs` already clamps steps.
  When the viewport grew to include the entire page, Page Down left a
  hidden anchor behind and later output appeared to stop.

## Test and comment pass

Use temporary stores and real pseudoterminals. Check the saved or displayed
result of an action, including after a restart. A generic footer or a draft
that was already visible cannot establish which pane was selected. Keep
the note explaining legacy offsets because older session files still exist.

The four focused Rust tests and `tests/terminal.py` passed on Linux with
temporary stores. The terminal checks cover a blocked write followed by a
clear and close, an unreadable transcript, an unavailable pane, refresh past
4,096 newer threads, failed terminal setup, three-row and four-row screens,
and a recovered draft over 128 KiB. If every saved pane fails to open, the
terminal leaves the session file intact and reports how to open a specific
thread.
