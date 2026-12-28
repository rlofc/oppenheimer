+++
tags = ["cleanup"]
done = false
created_at = "2026-12-26T13:53:23.910640456Z"
modified_at = "2026-12-26T13:53:23.910640456Z"
+++
# Rename prioritize_selected_item and its siblings #cleanup

`prioritize_selected_item`, `deprioritize_selected_item` and their
`_by_a_page` versions in `src/board.rs` move every marked task, not just
the selected one. So do the wrappers in `src/main.rs`. Someone reusing one
to move a single task would be surprised.

Fix: name them after what they move, like `prioritize_tasks`. Mechanical,
about 10 lines.

Raised as #4 in the `multi-select` review.
