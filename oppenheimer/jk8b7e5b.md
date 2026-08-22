+++
tags = ["storage"]
done = true
closed_at = "2026-08-20T15:52:24.000000000Z"
created_at = "2026-08-17T23:14:17.000000000Z"
modified_at = "2026-08-20T15:52:24.000000000Z"
claimed = "claude"
+++
# Store each board as a folder of per-task markdown files #storage

Replace the single `.md` file that held a whole board with a board folder: one `<id>.md` per task, carrying TOML frontmatter (tags, done state, timestamps, claim) and freeform markdown content, plus a `board.toml` recording the lists and the order of tasks in each. Cascading sub-boards became folders named after the task that owns them.

`board.toml` is the single source of truth for list membership and order, so the redundant `list` field came out of task frontmatter. A task file left unreferenced by any list - a crash mid-write, say - is folded into a dedicated UNLISTED list on startup rather than silently swept away, reusing an existing UNLISTED list if the board already has one.

## Commits

- `6b23f26 file-base storage`
- `f7504b9 No list name in task files`
- `e4e2a2c Orphans to explicit list`
