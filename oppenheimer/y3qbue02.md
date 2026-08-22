+++
tags = ["docs"]
done = true
closed_at = "2026-08-22T10:51:29.000000000Z"
created_at = "2026-08-22T09:51:29.000000000Z"
modified_at = "2026-08-22T10:51:29.000000000Z"
claimed = "claude"
+++
# Rewrite the README around file storage and the agent workflow #docs

Re-document the app to match what it actually does now: the board-as-a-folder layout and the concurrency guarantees that matter once something other than the TUI writes to it, the agent command line, and the capture/specify/pick-up workflow with Claude. Adds an upgrade section for moving from 0.4.x to 0.5, and credits taskell and kanban-md.

## Commits

- `6967ffb Readme updates`
