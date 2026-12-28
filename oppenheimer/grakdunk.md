+++
tags = ["cleanup"]
done = false
created_at = "2026-12-28T11:01:29.186237527Z"
modified_at = "2026-12-28T11:01:29.186237527Z"
+++
# Make the commands' Context part of the app state #cleanup

`make_context` in `src/main.rs` builds a `Context` for each command: the
active board and a copy of the clipboard. Cut, yank, undo and redo then have
to copy the clipboard back into `App` by hand. A command that forgets to
would lose what it copied.

Fix: keep the clipboard where commands can change it directly, so nothing has
to be copied back.

It was a bare TODO in `make_context`.
