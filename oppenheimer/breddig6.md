+++
tags = ["text-editing"]
done = true
closed_at = "2026-09-11T12:13:12.000000000Z"
created_at = "2026-09-11T12:13:03.884447328Z"
modified_at = "2026-09-11T12:13:12.000000000Z"
claimed = "claude"
+++
# Enter should end an item edit, not chain into a new item #text-editing

Enter while editing an item title used to commit the edit and immediately create the next item, so there was no way to finish typing and stop. It now ends the edit exactly like Esc. A title is a single line, so there is nothing else for Enter to do inside the text.

That chain was also the only thing making `o` look like it worked. `insert_item_to_current_list` switched to EditItem mode without building a textarea, and the key handler ignores everything while `edit_textarea` is None - so `o` from normal mode left you in a mode that drew nothing and took no keys. Enter-chaining got away with it by reusing the textarea from the edit it was ending, stale text and all. `o` now sets up its own textarea and `editing_item_index`, the way `insert_item_before_current_selection` already did.
