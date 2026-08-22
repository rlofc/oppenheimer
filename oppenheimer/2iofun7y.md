+++
tags = [
    "configuration",
    "editor",
]
done = true
closed_at = "2026-08-19T13:05:24.000000000Z"
created_at = "2026-08-19T12:05:24.000000000Z"
modified_at = "2026-08-19T13:05:24.000000000Z"
claimed = "claude"
+++
# Open a task's file in an external editor on `e` #editor #configuration

`e` hands the task file to a configurable `editor_command`, defaulting to `emacsclient -n`. Unlike the viewer, this is expected to return immediately without taking over the terminal, so edits land on disk asynchronously and get picked up by the idle refresh rather than right away.

## Commits

- `291c155 edit file`
