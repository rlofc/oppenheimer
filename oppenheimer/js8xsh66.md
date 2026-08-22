+++
tags = ["agents"]
done = true
closed_at = "2026-08-22T10:17:03.000000000Z"
created_at = "2026-08-18T08:41:55.000000000Z"
modified_at = "2026-08-22T10:17:03.000000000Z"
claimed = "claude"
+++
# Install a Claude Code skill and slash commands for the board #agents

`install-skill` writes `.claude/skills/oppenheimer/SKILL.md` wired to the board's name, teaching Claude to capture TODOs, gaps and caveats as tasks - de-duplicating against `print` first - and then to pick one up with `next`, claim it, verify it isn't already done, implement it, capture any leftover work as new tasks, and close it with an implementation summary appended to the task file.

The implementation half is deliberately strict: always work in a dedicated worktree branched off `master`, never directly on `master` because the change looks small, and check the task file is committed on `master` before branching - stopping to ask the user rather than committing on their behalf. `install-commands` adds `/next` and `/specify` on top of that.

## Commits

- `2aa52b4 Skill`
- `bef891c Skill updates`
- `18fcb42 master guideline`
- `2dd5a52 task committed check`
- `0d52c7c Install-commands`
