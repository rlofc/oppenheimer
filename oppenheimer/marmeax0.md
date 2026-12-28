+++
tags = ["search"]
done = true
closed_at = "2026-09-11T12:07:09.000000000Z"
created_at = "2026-09-11T12:06:28.590228480Z"
modified_at = "2026-09-11T12:07:09.000000000Z"
claimed = "claude"
+++
# Navigate between search matches with n / Shift-n #search

Committing a search with Enter keeps every match bold, but reaching them still meant arrowing around the board hunting for highlighted rows. `n` jumps to the next match, `Shift-n` to the previous one.

Both start from wherever the selection is and walk column-then-row, so `n` from a non-matching row lands on the next match below it instead of restarting at the top of the board. Both wrap at the ends. They match on `searchable_text()`, the same thing the renderer bolds, so the keys visit exactly the rows you can see are highlighted, and they do nothing when no search is committed.

The help popup gained two rows it didn't have room for - its height was hardcoded at 32 and was already truncating the last few bindings - so it now sizes itself from the binding count.
