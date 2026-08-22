+++
tags = [
    "agents",
    "cli",
]
done = true
closed_at = "2026-08-19T08:48:24.000000000Z"
created_at = "2026-08-18T08:13:14.000000000Z"
modified_at = "2026-08-19T08:48:24.000000000Z"
claimed = "claude"
+++
# Drive the board from the command line so agents can use it #cli #agents

A non-interactive command set that never opens the TUI, each command printing the path it acted on so the output pipes into whatever comes next.

`add` creates a task at the top of the board's first list. `print` emits one labeled line per task - id, title, list, status, claim, tags, path - with `--list=` and `--open` filters, and stays strictly read-only. `claim` records who picked a task up, `close` marks it done idempotently, and `next` prints just the path of the first open, unclaimed task in the "next"/"todo" list, exiting non-zero when there's nothing eligible.

## Commits

- `16586a7 Add command`
- `63a1dc0 Print`
- `4fa7aa2 More print options`
- `af728d0 Claim command`
- `e0927c2 next command`
- `f46d01a Close command`
- `31a56e2 add to top of inbox`
