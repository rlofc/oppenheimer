+++
tags = ["agents"]
done = false
created_at = "2026-12-06T21:43:23.394808203Z"
modified_at = "2026-12-06T21:43:23.394808203Z"
+++
# Lock board.toml around CLI and TUI saves #agents

`board.toml` is read, merged and written back with no lock
(`merge_external_list_changes` reads it, `save_board_dir` writes it, both in
`src/storage.rs`). If two writers both read before either writes, the last
one wins:

- `move` against `move`: one move is reverted.
- `add --list` against `add --list`: the loser's id drops out of
  `board.toml`. Its file survives and reloads into UNLISTED.
- `move` against a TUI save: same as `move` against `move`.

No task file is lost, since the sweep only deletes ids the session knows it
removed. Tasks just end up in the wrong list. The window is about 1ms, so
it takes agents writing in parallel to hit it.

Fix: take an advisory lock over the CLI's whole load-modify-save
(`claim`, `close`, `move`, `add --list`) and around the TUI's
`save_board_dir`. A shared lock in the TUI's idle sync would also close the
gap between writing a task file and writing `board.toml`. That costs
microseconds every 2s, nothing per frame.

- MSRV is 1.88 and `std::fs::File::lock` needs 1.89. Either bump it or add
  `fs4` or `fd-lock`.
- Exempt the lock file from the stray sweep. It's safe today because its
  stem isn't a known id, but name it so that stays true.

Raised as #3 in the `cli-list-filing` review.
