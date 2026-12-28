+++
tags = ["agents"]
done = true
created_at = "2026-08-27T15:36:53.953528530Z"
modified_at = "2026-12-11T13:11:37.573335382Z"
closed_at = "2026-12-11T13:11:37.573334412Z"
+++
# Do not modify boards.toml when `add` command is used #agents

We need to ensure board.toml stays untouched when agents use the `add` command to
add new tasks. New tasks will still be picked up correctly by the tool so
it should work fine.
