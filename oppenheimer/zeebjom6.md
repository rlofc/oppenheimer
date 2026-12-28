+++
tags = ["bug"]
done = false
created_at = "2026-12-26T13:53:23.902374109Z"
modified_at = "2026-12-26T13:53:23.902374109Z"
+++
# Keep an open sub-board on its parent task when another window adds a list #bug

`merge_external_list_changes` in `src/storage.rs` inserts a list that
another window added at its place on disk. Every list after it shifts by
one, but nothing repairs what still points at the old index:

- `board_path`'s `source_list`. With a sub-board open, a save merges the
  parent board too. After that, `active_board_dir` and `draw_header` in
  `src/main.rs` read the wrong parent task, or index past the end and
  panic.
- `current_list`. The cursor ends up in the list before the one it was in.

To see it: open a task's sub-board, add a list with a task ahead of the
parent's list from another window, then change anything in the sub-board.

Fix: shift both by one when the insert lands at or before them.
`apply_external_moves` already repairs `board_path` by task id after a
move, so the same lookup may cover this.

Traced in the code, not reproduced. Raised in the `multi-select` review.
