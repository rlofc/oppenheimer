+++
tags = ["agents"]
done = true
closed_at = "2026-09-11T12:14:22.000000000Z"
created_at = "2026-09-11T12:14:13.348858198Z"
modified_at = "2026-09-11T12:14:22.000000000Z"
claimed = "claude"
+++
# Have the agent commit its own claim on master #agents

The skill told the agent to check that the task was committed on `master` and, if it wasn't, to stop and ask the user to commit it rather than doing it itself. Every freshly added task hits that, which is most of them, so the workflow stalled at the point it was meant to get moving.

It now commits the claim itself, right after `claim` and before branching: the task file and its `board.toml` entry in one commit, and the task file itself if it was only just added. Board paths only, so an unrelated working tree doesn't get swept in. The `## Implementing a task` section stops re-explaining the check and just points back at that commit.

Committing onto a branch other than `master` is still a stop-and-ask. That's the case where guessing wrong is expensive.
