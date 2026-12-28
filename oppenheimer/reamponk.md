+++
tags = [
    "bug",
    "cli",
]
done = false
created_at = "2026-12-28T10:49:53.939613756Z"
modified_at = "2026-12-28T10:49:53.939613756Z"
+++
# Print the usage for --help instead of creating a board folder #bug #cli

`oppenheimer --help` and `oppenheimer help` open an empty board, and leave a
folder with that name behind. `main` in `src/main.rs` takes the first argument
as the board's name whatever it is, and `App::new` creates the folder when it
doesn't exist. This repo has empty `--help`, `help` and `sdf` folders from it.

To see it: run `oppenheimer --help` in an empty folder, quit with `q`, and list
the folder.

Fix: print `USAGE` and exit with success for `--help`, `-h` and `help`. Refuse
any other name that starts with `-`. A board really named `help` still opens as
`./help`.

A mistyped board name also creates a folder, which is how a new board is made.
Asking first would catch typos, but it changes how boards are created, so it's
a separate decision.

Reproduced with both words. `sdf` is only a guess at a typo.
