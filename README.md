<p align="center">
  <img src="https://raw.githubusercontent.com/rlofc/oppenheimer/master/oppenheimer.png" alt="Oppenheimer logo" width="256"/>
</p>

<p align="center">
  <a href="https://github.com/rlofc/oppenheimer/actions/workflows/ci.yml">
      <img src="https://github.com/rlofc/oppenheimer/actions/workflows/ci.yml/badge.svg?branch=master" alt="Github Actions CI Build Status"/>
  </a>
  <a href="https://crates.io/crates/oppenheimer">
      <img src="https://img.shields.io/crates/v/oppenheimer.svg?style=flat-square" alt="crates.io">
  </a>
</p>

# OPPENHEIMER

## Earn your reputation, one task at a time

![OPPENHEIMER](screenshot.png)

**OPPENHEIMER** is a Taskell-inspired hierarchical listboard app, perfect for terminal lovers who hope to make the world a better place.

Whether you're plotting world domination or just trying to get through Monday, this listboard app will help you stay on track - or not.

A board is a folder. Each task in it is a plain markdown file, and a `board.toml` next to them records which list each task is in and in what order. There's no database and no export step, so anything else on your machine can read a task, write to a task or pick one up - a `grep`, an editor, a git commit, or a coding agent. That last one is what most of this README is about.

## Features

- 📋 **Hierarchical Listboards**: Because sometimes simple listboards just don't cut it.
- 📄 **Plain files**: One markdown file per task, one `board.toml` per board. Grep it, edit it, commit it.
- 🤖 **Agent-friendly**: A command line to add, list, claim and close tasks, plus a Claude Code skill and slash commands to go with it.
- 🌈 **Lean & Simple**: Less bells, less whistles.
- ⚡ **Fast & Efficient**: Built for the keyboard-oriented mad scientist.
- 🛠️ **Customizable?**: Yes! just tweak the code to suit your style or theme of the day.
- 🚀 **Terminal-based**: For those who live and breathe the terminal.

## Get Started

1. **Clone the Repo**: `git clone https://github.com/rlofc/oppenheimer.git`
2. **Dive In**: Navigate to the directory and run `cargo build --release`
3. **Create Your First List**: Start organizing like a pro! using `cargo run --release my_project` - this creates a `my_project/` folder in the current directory to hold your board.

## Moving from 0.4.x to 0.5

Up to 0.4.x a whole board lived in one markdown file - `## To Do` headings for the lists, `- [ ]` bullets for the tasks, and an indented bare bullet under a task for its sub-board. 0.5 keeps a board in a folder instead, one file per task. Point `migrate` at the old file and name the folder you want:

    oppenheimer my_project migrate old_board.md

That reads `old_board.md`, creates `my_project/`, writes every task as its own `<id>.md`, records the lists and their order in `board.toml`, and turns each sub-board into a folder named after the task that owns it, recursively. It prints a summary of what it converted and then the full path of the new board folder.

The old file is only ever read. Nothing is written back to it and nothing is deleted, so keep it around until you've opened the new board and confirmed it looks right.

`migrate` creates the board folder itself and refuses to run if `my_project/` already exists, rather than merging into it or overwriting anything. The same goes for a source file it can't make sense of - the parse happens before the folder is created, so a file with no `##` headings in it fails with a message and leaves nothing behind.

Two things don't survive the trip, because the old format had nowhere to keep them. There are no timestamps, so every migrated task gets `created_at` and `modified_at` set to the moment you ran `migrate`, and a task that was already checked off gets the same value for `closed_at`. There's also no freeform content, so every migrated task is just a title with an empty body - which is what `.templates/default.md` and `/specify` are for, once you're on the new format. Tags do survive, since they've always lived in the title text as `#hashtags`.

## Working with Claude

Keep a board inside the project you work on and use it as the shared memory between you and Claude Code. Claude notices something worth doing while working on the code and writes it to the board instead of burying it in a response you'll scroll past. You open the board in the TUI, decide what actually matters, and hand a task back to be implemented. Neither side has to hold the list in its head.

Three commands set this up. Run them from your project directory, with the name of the board folder you want to use:

    oppenheimer my_project install-skill
    oppenheimer my_project install-templates
    oppenheimer my_project install-commands

`install-skill` writes a [Claude Code skill](https://docs.claude.com/en/docs/claude-code/skills) to `.claude/skills/oppenheimer/SKILL.md`, wired to your board's name. The skill is the whole protocol: the command reference, when to capture a task, how to pick one up and how to close it out. `install-templates` writes `.templates/default.md`, the shape every new task starts from. `install-commands` writes two [slash commands](https://docs.claude.com/en/docs/claude-code/slash-commands) to `.claude/commands/` - `/next` and `/specify`. Re-run `install-skill` and `install-commands` after upgrading oppenheimer to regenerate them. `install-templates` won't overwrite an existing `default.md`, so it's safe to re-run once you've customized it.

### Capturing

The skill tells Claude to capture a TODO, a gap, a caveat or any deferred work as a task on the board, proactively, without being asked - and explicitly not for the thing it's working on right now, only for the follow-up it isn't doing.

Before adding anything, it runs `print --open` and checks whether a task with the same intent already exists, regardless of wording. Only then does it `add`, and then it fills in the task file at the path `add` prints back. If a template was applied, it's told to adhere to that template's headings rather than write freeform notes.

### Specifying

A one-line task title is a reminder, not a specification. `install-templates` seeds `.templates/default.md` with two sections: **Story**, one or two short paragraphs on why the task matters, and **Specification**, a Gherkin-style `GIVEN`/`WHEN`/`THEN` skeleton. Every new task starts life holding those headings and their placeholder comments.

Tag a task `#spec-needed` and run `/specify`. It finds the open tasks carrying that tag, and if more than one turns up it lists them and asks which to detail first rather than batching through all of them. For the one you pick, it reads the file, then goes looking for context - the other tags, `designs/*.md`, whatever source the title names - before writing a word. If the task is still ambiguous after that, it's told to ask you instead of inventing an answer. It writes the Story and the Specification over the placeholder comments and removes `spec-needed` from both the frontmatter `tags` array and the trailing hashtag list in the title line.

`/specify` only writes the spec. It doesn't claim, implement or close anything.

### Picking up

`/next` is the other half. It runs `oppenheimer my_project next`, which prints the path of the first OPEN, unclaimed task in a list named "next" or "todo" and nothing else - just the path, so it's easy to script around. Claude claims it with `claim --id=claude`, which stamps the agent's id into the task's frontmatter and lights up a red `CLAIMED` fragment on the board, so you can see from the TUI what's being worked on. The claim is informational only. It doesn't lock the task or restrict anything.

Before implementing, the skill tells Claude to check whether the task is already done - by an earlier session, or as a side effect of something else - by reading the actual code rather than trusting the task text. If it is, it says so and closes it out instead of redoing the work.

Implementation happens in a dedicated git worktree branched off `master`:

    git worktree add ../<task_id>_<short_name> -b <task_id>_<short_name> master

That's a deliberate constraint, and the skill states it twice: always use a worktree, even for a change that looks small enough to make directly on `master`, and if you think working on `master` is warranted, stop and ask first. Because the worktree branches off `master` as it currently stands, the task file itself has to be committed there first. If it isn't, Claude is told to stop and ask you to commit it - not to commit it on your behalf.

Closing a task means three things, in order. First, capture whatever leftover gaps or new bugs turned up while implementing, as their own tasks, so they end up tracked rather than mentioned in prose. Then `close --id=<task_id>`, which marks the task done and prints its path. Then append a short implementation summary to the end of that file - what was actually done, the trade-offs, the file references. The commit includes the updated task file alongside the code, so the board carries the record of the outcome and not just the original ask. The branch is left for review. Nothing is merged, rebased or pushed unless you ask.

## Command line

- `oppenheimer <board_name>` opens the board in the TUI, creating the folder if it doesn't exist yet.
- `oppenheimer <board_name> add "title #tag1 #tag2"` adds a new task to the top of the board's first list without opening the TUI, and prints the full path of the new task file. If the board has no lists yet, a default "Inbox" list is created for it. Add `--template=custom` to seed the task's content from `.templates/custom.md` instead of `.templates/default.md`.
- `oppenheimer <board_name> print` prints one line per task, for quick scanning. Each line carries labeled fields: `id=<id> title="<title>" list="<list name>" status=<OPEN|CLOSED> claimed=<agent-id> tags=<tag1,tag2> path="<full task file path>"`. `claimed` is `-` when nobody has claimed it. `--list=name` restricts the output to a single list (case-insensitive), `--open` drops the CLOSED ones, and the two combine. When nothing matches, it prints an explanatory message instead of an empty line. It's read-only - it won't create the board or touch a file, and the board has to exist already. Cascading sub-boards aren't included.
- `oppenheimer <board_name> claim <task_id_or_path> --id=<agent_id>` marks a task as claimed by `<agent_id>` and prints its file path. `<task_id_or_path>` takes either the bare 8-character id or a full path - anything ending in `<id>.md`, which is exactly what `add`, `print` and `next` hand back. A later claim overwrites an earlier one.
- `oppenheimer <board_name> close --id=<task_id_or_path>` marks a task done and prints its file path. It's idempotent, so closing an already-closed task succeeds and returns the path without touching anything.
- `oppenheimer <board_name> next [--list=name]` prints the full path of the first OPEN, unclaimed task and nothing else - no labeled fields. Without `--list` it looks for a list named "next" or "todo" (case-insensitive, whichever comes first in the board) and errors if neither exists. With `--list=name` it looks there instead. If there's no eligible task, it prints nothing and exits non-zero. Read-only.
- `oppenheimer <board_name> migrate <old_board.md>` converts a pre-0.5 single-file board into a `<board_name>/` board folder, and prints the folder's full path. The source file is only read, and the target folder has to not exist yet. See [Moving from 0.4.x to 0.5](#moving-from-04x-to-05).
- `oppenheimer <board_name> install-skill` installs the Claude Code skill at `.claude/skills/oppenheimer/SKILL.md`, wired to this board.
- `oppenheimer <board_name> install-templates` installs `.templates/default.md` with the Story and Specification skeleton. It leaves an existing `default.md` alone.
- `oppenheimer <board_name> install-commands` installs the `/next` and `/specify` slash commands at `.claude/commands/`, wired to this board.

Every one of these prints the path (or paths) it wrote, so you can pipe it straight into whatever comes next.

### Task templates

If a `.templates` folder exists in the current directory, its `default.md` is used as the initial content - the freeform section below the title - for every new task, both the ones added with `add` and the ones you create in the TUI with `o`. `--template=name` on `add` picks `.templates/name.md` instead. If the file isn't there, whether it's the folder, the `default.md` or a named template that's missing, the task falls back to no initial content, exactly as if no template existed.

## The board in the TUI

| Key Combination                | Action                        |
| ------------------------------ | ----------------------------- |
| `Ctrl + o`                     | Insert list to board          |
| `o`                            | Insert item after selection   |
| `Shift + o`                    | Insert item before selection  |
| `Ctrl + d`                     | Delete a list                 |
| `d`                            | Delete an item                |
| `Down` or `j`                  | Move down                     |
| `Up` or `k`                    | Move up                       |
| `Right` or `l`                 | Move right                    |
| `Left` or `h`                  | Move left                     |
| `Ctrl + Left` or `Ctrl + h`    | Move item to previous list    |
| `Ctrl + Right` or `Ctrl + l`   | Move item to next list        |
| `Ctrl + Down` or `Ctrl + j`    | Deprioritize selected item    |
| `Ctrl + Up` or `Ctrl + k`      | Prioritize selected item      |
| `Shift + Left` or `Shift + h`  | Shuffle list forward          |
| `Shift + Right` or `Shift + l` | Shuffle list back             |
| `Enter`                        | Edit current item             |
| `Space`                        | Toggle current item selection |
| `Tab`                          | Open item sub-board           |
| `Esc`                          | Go back to the previous board; clears a lingering search highlight |
| `/`                            | Search                        |
| `y`                            | Yank selected item            |
| `x`                            | Cut selected item             |
| `p`                            | Paste item                    |
| `v`                            | View current item's file in a popup, via the configured viewer |
| `e`                            | Open current item's file in an external editor, via the configured editor |
| `c`                            | Copy current item's id to the system clipboard |
| `Shift + c` or `C`             | Copy current item's title with its id in parentheses, e.g. `Fix login bug #urgent (a1b2c3d4)` |
| `j`/`k`, `Down`/`Up` (in popup) | Scroll the viewer popup      |
| `Esc`/`q`/`Enter` (in popup)   | Close the viewer popup        |
| `u`                            | Undo action                   |
| `r`                            | Redo action                   |
| `?`                            | Help                          |
| `q`                            | Quit application              |

### The item header

Every item on the board shows a header line above its title, in the format `[#N] [id] [CLAIMED] [created_at]`. It isn't editable - pressing `Enter` edits the title only.

`N` is the item's 1-based position in its list, zero-padded to stay aligned with the other items currently scrolled into view, so you'll see `[#08]` through `[#12]` if that's the visible range but plain `[#1]` through `[#3]` if only single-digit positions are in view. `id` is the task's 8-character id, which is what `claim` and `close` want. The `CLAIMED` fragment is bold red and only shows up once someone has claimed the task. Each fragment is dropped independently when it doesn't fit the column's width, in that priority order.

### Search that sticks around

Pressing `Enter` to commit a search, rather than `Esc` to cancel it, clears the filter back to showing every item but keeps the matched ones bold with a highlighted background until the next `Esc`. So you can search for something, see where all the matches sit across the board, and keep navigating normally without losing track of them. Starting a new search with `/` clears whatever was left highlighted from the previous one. The selected item keeps its usual selection color regardless, even when it's also a match. The highlight color is configurable, see `highlight_bg` below.

## Board storage

Each board lives in its own folder, named after the board:

```
my_project/
  board.toml        # lists (columns) and the order of tasks in each
  a1b2c3d4.md       # a task
  e5f6g7h8.md       # another task
  e5f6g7h8/         # a cascading sub-board living "inside" that task
    board.toml
    i9j0k1l2.md
```

`board.toml` defines the lists for that folder and, for each list, the ordered ids of the tasks in it. It is the only place list membership and order are recorded. A task file has no notion of which list it's in, which makes `board.toml` the single source of truth for that, and it's written fresh from memory on every save.

Each task is its own markdown file named `<id>.md`, where `<id>` is an 8-character id generated the first time the task is saved. The file is a TOML frontmatter block delimited by `+++`, holding tags, done state, `created_at`/`modified_at`/`closed_at` timestamps and an optional `claimed` field, followed by a `#` title line and any freeform markdown you want to keep with the task. That content is preserved as-is across saves. `created_at` is set once, `modified_at` updates whenever the task's text or done state changes, and `closed_at` is set when the task is marked done and cleared when it's reopened.

A task can have a cascading sub-board: a folder next to it, named with the same id, holding its own `board.toml` and task files, recursively.

Saving is automatic. Every action rewrites the affected files in the board folder. Which brings up the part that matters once something other than the TUI is writing to the same folder.

**Disk is authoritative for task files.** A task file's title and content are never rewritten just because some unrelated save happened. Only an explicit edit of that specific task - its title or its done state - touches it, and even then the app re-reads the task's current file from disk first and applies just that change on top, rather than overwriting it wholesale from a possibly-stale in-memory copy. A task file can be edited by hand, or by an agent filling in a template's sections, at any point without the TUI clobbering it later.

**New tasks on disk are adopted, not overwritten.** Before writing `board.toml`, the app re-reads the copy currently on disk and folds in any task ids it finds there that it hasn't seen this session - an `add` that ran concurrently, for instance - so that addition survives. A task this session deliberately removed is never resurrected by this, even though it's also "on disk but not in memory". Only genuinely new ids are adopted.

**Orphans are surfaced, not lost.** On startup, any `<id>.md` file that isn't referenced by any list in `board.toml` - left behind by a crash mid-write, say - is folded into a dedicated "UNLISTED" list. If a list named "UNLISTED" already exists (case-insensitive, anywhere in the board) the orphans are appended to it, otherwise one is created and inserted first in the board so you can't miss it. When orphans are found, the fix is saved immediately.

**The TUI refreshes from disk while idle.** After about 2 seconds with no keypress, the board you're currently looking at is re-synced from disk the same way, adopting new tasks and refreshing known ones' content, done and claimed state. An `add`, a `claim` or a hand edit made while the TUI is sitting open shows up without you having to press a key. The refresh is skipped entirely unless you're in normal navigation mode, so it can't interfere with an edit, a search or an open popup, and it never writes anything itself.

## Configuring using `config.toml`

Oppenheimer can be customized using a `config.toml` file. Here are the different entities you can configure:

### `BoardConfig`

#### Options

- **`dim_tailing_items`**: This boolean option determines whether to dim trailing items in the board. The default is `false`.

- **`path_separator`**: This setting specifies the separator string used when rendering board paths. By default, it is set to ` 〉 `.

- **`viewer_command`**: The command run by the `v` key to render the selected item's markdown file, with a file path appended as the last argument. Its output - stdout, or stderr on failure - is captured and shown in a bordered popup covering 90% of the window, with ANSI colors and styles preserved and its own scrolling. The terminal is never handed over to the command. Defaults to `mdcat --ansi --theme catppuccin-mocha`. `--ansi` is there because the command's stdout is a pipe rather than a real terminal, and mdcat's terminal detection would otherwise drop back to plain text and take the popup's colors with it. Paging is handled by the popup itself, so no pager flag is needed either. Set it to any command that takes a file path and prints to stdout, e.g. `glow -w 100 -n -s dark`, `bat --color=always` or `cat`.

- **`viewer_omit_metadata`**: Boolean, defaults to `true`. The `v` viewer feeds `viewer_command` a temporary file holding only the task's title and content, with the TOML frontmatter left out entirely, so it never reaches the viewer or shows up in the popup. Set it to `false` to view the raw task file, frontmatter included.

- **`viewer_omit_header`**: Boolean, defaults to `true`. The viewer popup's border has no title bar. Set it to `false` to show the task's title in the border.

- **`editor_command`**: The command run by the `e` key to open the selected item's file for editing, with the file path appended as the last argument. Defaults to `emacsclient -n`, which opens the file in an already-running Emacs server's existing frame - start one with `emacs --daemon` or `M-x server-start` - and returns immediately rather than blocking. Unlike `viewer_command`, this is expected to return right away without taking over the terminal. Edits land on disk asynchronously and are picked up by the idle refresh, not immediately. Set it to any non-blocking, window-reusing command your editor provides.

- **`Styles`**: This section allows customization of the visual styles.

### `Styles`

You can specify the styles for various elements in your configuration file. Each style can have a foreground (`fg`) and a background (`bg`) color.

#### Color Specification

- **Named Colors**: You can use predefined color names like `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, `darkgray`, `lightred`, `lightgreen`, `lightyellow`, `lightblue`, `lightmagenta`, `lightcyan`, `lightgray`.

- **Hex Colors**: You can define colors using hex codes, e.g., `#FF00FF` for magenta.

- **Indexed Colors**: Oppenheimer supports indexed colors. Use an integer to specify an indexed color.

#### Style Options

- **`header`**: Style for list headers.

- **`active_header`**: Style for the active list header.

- **`item`**: Style for list items.

- **`tag`**: Style for `#tags`.

- **`tag_hashsign`**: Style for the hash sign in tags, and for the `[#N]`, `[id]` and `[created_at]` fragments of an item's header line.

- **`fringe_on`**: Style when an item fringe is set to `on` (when it has a sub-board).

- **`fringe_off`**: Style when the fringe is set to `off`.

- **`selected`**: Style for selected items (usually used just to set the background).

- **`highlight_bg`**: Background color for items matching a committed search. Unlike the other entries this is a single color, not an `fg`/`bg` pair, since it's layered in behind each item's normal foreground colors rather than replacing them. Defaults to a dark teal (`24`).

### Defaults

When not using an existing `config.toml` file, Oppenheimer will generate a default one.

## Credits

Two projects got this one where it is.

[Taskell](https://github.com/smallhadroncollider/taskell), by Mark Wales ([@smallhadroncollider](https://github.com/smallhadroncollider)), is what OPPENHEIMER started out imitating - a command-line kanban board that keeps its tasks in markdown with clean diffs. The layout, the modal keys and the general idea that a board belongs in the terminal all come from there. Thank you!

[kanban-md](https://github.com/antopolskiy/kanban-md), by Sergey Antopolskiy ([@antopolskiy](https://github.com/antopolskiy)), is where the agents-first half of this README comes from - one markdown file per task, no database and no server, and a command line built so agents can claim work without clashing. Thank you!

## Contribution

Feeling adventurous? Fork the repo and add your magic touch. PRs are always welcome!

## License

OPPENHEIMER is licensed under the BSD License, so feel free to use, modify, and distribute it to your heart's content.
