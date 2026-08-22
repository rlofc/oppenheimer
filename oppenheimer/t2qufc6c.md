+++
tags = ["storage"]
done = true
closed_at = "2026-08-18T12:05:48.000000000Z"
created_at = "2026-08-18T09:23:53.000000000Z"
modified_at = "2026-08-18T12:05:48.000000000Z"
claimed = "claude"
+++
# Let the TUI and external processes write to a board at the same time #storage

Once tasks are plain files, an agent, a hand edit and an open TUI can all touch the same folder. Four rules make that safe.

Disk is authoritative for task files: a save only rewrites a file that is brand new or was explicitly edited, and even then it re-reads the current file first and applies just that change. Committing an edited title refreshes content, done state and timestamps from disk beforehand, so a concurrent body edit isn't lost to a title change. Before writing `board.toml`, any ids on disk this session has never seen are adopted rather than overwritten - while a task deliberately removed this session is never resurrected. And after about 2 seconds idle the TUI re-syncs the board being viewed from disk, skipped outside normal navigation mode so it can't disturb an edit, a search or a popup.

## Commits

- `c887bcb Dont overwrite!`
- `23ee415 Dont overwrite `add` changes`
- `5aa2729 Refresh before committing title`
- `7f29f03 Auto-idle-refresh`
