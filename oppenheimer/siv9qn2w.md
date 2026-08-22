+++
tags = ["selection"]
done = true
closed_at = "2026-08-18T20:59:46.000000000Z"
created_at = "2026-08-18T11:54:43.000000000Z"
modified_at = "2026-08-18T20:59:46.000000000Z"
claimed = "claude"
+++
# Fix item insertion and selection behavior #selection

`o` only ever inserted after the current selection, which made putting something at the top of a list awkward - `Shift+o` inserts before it.

Two selection bugs went with it. Moving an item to another list reset the source list's selection to its first item instead of leaving it near where the item had been. And every list drew its selection highlight whether or not it was focused, so several lists looked selected at once; a list still tracks its index while unfocused, but only the focused one renders it.

## Commits

- `b399f37 shift-o to insert`
- `3e3eed6 Dont lost list position after item move`
- `739b408 Fix selection bug`
