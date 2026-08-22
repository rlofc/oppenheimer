+++
tags = [
    "configuration",
    "viewer",
]
done = true
closed_at = "2026-08-22T11:46:23.000000000Z"
created_at = "2026-08-17T23:16:45.000000000Z"
modified_at = "2026-08-22T11:46:23.000000000Z"
claimed = "claude"
+++
# Read a task's file in a scrolling popup on `v` #viewer #configuration

`v` hands the selected task's file to a configurable `viewer_command` and renders its captured output in a bordered popup covering 90% of the window, with its own scrolling - the terminal is never handed over to the command.

The output's ANSI escapes are parsed into ratatui styles, so colors and attributes survive instead of leaking as trailing spaces. `viewer_omit_metadata` feeds the viewer a temporary file with only the title and content, leaving the frontmatter out; `viewer_omit_header` drops the title bar on the popup border. Both default to true. The default command is `mdcat --ansi --theme catppuccin-mocha`, where `--ansi` is needed because stdout is a pipe and mdcat's terminal detection would otherwise fall back to plain text.

## Commits

- `9e52930 View md file`
- `8b250ef Viewer`
- `9019e1b Fix trailing spaces bug`
- `1adb67e Metadata and header viewing options`
- `00197f2 Viewer default`
