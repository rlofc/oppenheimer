+++
tags = ["search"]
done = true
closed_at = "2026-08-18T12:49:47.000000000Z"
created_at = "2025-08-18T12:15:51.000000000Z"
modified_at = "2026-08-18T12:49:47.000000000Z"
claimed = "claude"
+++
# Highlight search matches in items when searching #search

Done as part of the search highlighting work: committing a search with Enter now
clears the filter but keeps every match bold on a highlighted background until the
next Esc, and the highlight is layered behind each item's normal foreground colors
rather than replacing them. The color is configurable via `highlight_bg`.

Implemented in `56648a6` and `6f2a7e1`.
