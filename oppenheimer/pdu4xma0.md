+++
tags = []
done = true
closed_at = "2026-08-20T13:22:50.000000000Z"
created_at = "2026-08-18T11:10:15.000000000Z"
modified_at = "2026-08-20T13:22:50.000000000Z"
claimed = "claude"
+++
# Show a non-editable metadata header above each item

Every item carries a `[#N] [id] [CLAIMED] [created_at]` line above its title. The id is what `claim` and `close` want, so it needs to be visible on the board.

The claim used to be rendered into the item's text, where editing the title could mangle it - it lives in its own field now. The item number is zero-padded to the widest position currently scrolled into view, so the column stays aligned without over-padding a short list, and each fragment is dropped independently when it doesn't fit the column width.

## Commits

- `5c65e3c CLAIMED should be uneditable`
- `b22661d Fixed item header`
- `9977b7b id`
