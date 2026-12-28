+++
tags = [
    "bug",
    "sync",
]
done = false
created_at = "2026-12-28T10:49:53.952413597Z"
modified_at = "2026-12-28T10:49:53.952413597Z"
+++
# Keep the order of tasks in a list in step between two windows #bug #sync

Two windows on one board share which list a task is in, but not the order of
tasks within a list:

- A task added in one window goes to the end of the list in the other, wherever
  it was put.
- A reorder in one window never shows in the other. The other window's next
  save writes its own order to `board.toml`, so the reorder is lost.
- The divider suffers too. When one window adds more tasks above the line than
  there are tasks under it, the other one moves the line to the end of the
  list. `place_divider_between` in `src/list.rs` only looks for the spot with
  the fewest tasks on the wrong side.

To see it: open the same board in two windows, move a task up with Ctrl+k in
the first, then change anything in the second.

`merge_external_list_changes` in `src/storage.rs` appends unknown tasks on
purpose. Undo commands hold indices, and so does `board_path` while a sub-board
is open.

Fix: remember each list's order as last synced, the way
`synced_list_membership` does for lists. When the disk's order differs from it
and this window's doesn't, take over the disk's. `apply_external_moves` shows
what else that needs: drop the board's undo history, repair `board_path` by
task id, and keep the cursor on its task. When both changed, keep this window's
order and slot new tasks in after the task they follow on disk.

The merge should then place the divider exactly, so `place_divider_between`
can become a lookup of the task above it.

Traced in the code. The divider case showed up in a test. Raised in the
`list-divider` review. Related: zeebjom6.
