+++
tags = [
    "cli",
    "migration",
]
done = true
closed_at = "2026-08-22T11:08:30.000000000Z"
created_at = "2026-08-22T10:08:30.000000000Z"
modified_at = "2026-08-22T11:08:30.000000000Z"
claimed = "claude"
+++
# Migrate a pre-0.6 single-file board to the folder format #migration #cli

`migrate <old_board.md>` reads the legacy format - `##` headings for lists, `- [ ]`/`- [x]` bullets for tasks, indented bare bullets naming a task's sub-board lists, recursively - and writes it back out as a board folder.

The source file is only ever read. The target folder must not exist, and the whole parse happens before it's created, so a malformed file fails with a message and leaves nothing behind. Timestamps and freeform content can't survive the trip, since the old format had nowhere to keep them; tags do, having always lived in the title as `#hashtags`.

## Commits

- `61f6e81 Migration`
