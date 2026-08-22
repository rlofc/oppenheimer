+++
tags = ["templates"]
done = true
closed_at = "2026-08-18T09:44:30.000000000Z"
created_at = "2026-08-18T08:18:01.000000000Z"
modified_at = "2026-08-18T09:44:30.000000000Z"
claimed = "claude"
+++
# Seed new tasks from a template #templates

A `.templates/default.md` in the current directory becomes the initial content of every new task, whether it came from `add` or from `o` in the TUI, with `--template=name` to pick another. A missing template file falls back to no content.

`install-templates` writes a default skeleton - a Story section for the reasoning behind the task and a Gherkin GIVEN/WHEN/THEN Specification - and leaves an existing `default.md` alone, so it's safe to re-run after customizing.

## Commits

- `ea537db Templates`
- `260c7aa Templates`
