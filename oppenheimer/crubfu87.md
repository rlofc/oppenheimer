+++
tags = ["feature"]
done = true
created_at = "2026-09-11T12:20:52.675590041Z"
closed_at = "2026-09-11T12:25:14.000000000Z"
modified_at = "2026-09-11T12:25:14.000000000Z"
claimed = "claude"
+++
# Sweep all done items into the last column #feature

## Story

Items get ticked off where they sit, so done work piles up in INBOX, NEXT and
IN-PROGRESS instead of in DONE. Dragging each one across with `Ctrl-l` is the
only way to tidy up, and it's one keypress per column per item. One shortcut
should collect every done item on the board into the last list.

Where they land matters. The last column reads newest-first, so the sweep has to
arrive in a defined order rather than whatever order the scan happened to find
them in.

## Specification

GIVEN a board with more than one list
WHEN the sweep shortcut is pressed
THEN every item marked done outside the last list moves into the last list
AND items already in the last list keep their order, below everything swept in

GIVEN done items spread across several lists
WHEN they are swept
THEN they are taken in priority order: lists nearest the last list first, and
within a list, higher items first
AND each one is pushed onto the top of the last list, so it displaces the
previously swept item downwards
AND the final top-to-bottom order in the last list is the reverse of that
priority order

GIVEN no done items outside the last list, or a board with one list or none
WHEN the sweep shortcut is pressed
THEN nothing changes and nothing is added to the undo history

GIVEN a completed sweep
WHEN undo is pressed
THEN every swept item returns to the list and position it came from

## Implementation

`Shift-d`, bound in normal mode. `Board::collect_done_items` builds the move list
- lists `last-1` down to `0`, ascending index within each - and returns `None`
when there is nothing to take, so a second press adds no undo entry.

`CollectDoneItemsCommand` clones the items at their original coordinates before
touching anything, then walks the move list backwards to remove them. That takes
each list's items out in descending index, so the coordinates still ahead stay
valid as the lists shrink. Reinserting each clone at index 0 of the last list in
move order is what produces the stack.

Revert drains the same count off the top and reverses it, which lines the items
back up with the move list; inserting at the stored indices then restores each
list ascending, which is the inverse of the descending removal.

Emptying a list can leave its remembered row past the end, and anything that
later reads that index panics, so `clamp_selections` pulls every list's
`selected_item_index` back in range. The visible highlight is only cleared where
it had gone stale, otherwise every column would light up at once.
