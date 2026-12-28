+++
tags = ["feature"]
done = true
closed_at = "2026-09-11T13:50:17.000000000Z"
created_at = "2025-08-26T09:35:45.000000000Z"
modified_at = "2026-09-11T13:50:17.000000000Z"
claimed = "claude"
+++
# Show a progress counter in each list title #feature

## Story

Nothing on the board says how much of a list is left. You count the items, or you
don't bother. Each list title should carry its own `(undone/total)`, colored so
the state reads without being counted, and a finished list should stop competing
for attention.

This task was originally worded as a progress indicator on items with sub-boards.
That is a different surface and is still not built - see the note at the end.

## Specification

GIVEN a list with some items done
WHEN the board is drawn
THEN its title reads "NAME (undone/total)"

GIVEN a list where at least half the items are done
THEN the counter uses `progress_high`
GIVEN a list where fewer than half are done
THEN the counter uses `progress_low`

GIVEN a list where every item is done
THEN the counter uses `progress_complete` and the list name is greyed with it

GIVEN an empty list
THEN the counter reads "(0/0)" in `progress_complete` but the name stays legible

GIVEN the focused list
THEN the counter keeps its progress color, and focus still shows through the
underline and the active header background

## Implementation

`BoardList::progress` returns `(undone, total)`; `board::progress_color` picks
between the three configurable colors. Half counts as ahead, so 2 of 4 done is
`progress_high`.

The title is two spans instead of one string. Span styles patch over the line's,
so the counter's color survives the header and active-header colors applied to
the whole line - which is also why the greyed-out name is set on its span rather
than by recoloring the line.

Empty lists are complete by the counter's reckoning but keep their name's normal
color: greying on `undone == 0` alone would render a brand new board entirely
grey.

## Still open

The sub-board progress indicator this task was originally written for - showing a
child board's completion on the parent item - is not part of this. It needs a
different spot (the item header line) and has to walk into the sub-board folder
to count.
