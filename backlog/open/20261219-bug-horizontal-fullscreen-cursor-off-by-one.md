# Bug: horizontal full screen draws the content one row low, so the cursor shows one row above it

## Summary

With the sheets stacked horizontally and the focused sheet in full screen,
the sheet's content is painted one row below the top of the terminal while
the cursor is placed at the terminal's top row: a program's cursor sits one
row above the character it belongs to. The smallest input is a horizontal
tumu with a full-screen sheet running any cursor-showing program.

## Reproduction

```
$ tumu --orientation horizontal --shell /bin/sh
```

Open the menu (`C-q m`), toggle full screen (`f`), and run something that
shows a cursor, e.g. `printf 'abc\n'` in the sheet. The cursor is on the
first row, the text is on the second.

The same with `--orientation vertical` shows the cursor on the same row as
the character.

## Observed behavior

`frame()` in `src/render.rs` paints every sheet's content at
`sheet_content_origin(orientation)`, which is `(1, 0)` for horizontal and
`(0, 0)` for vertical:

```rust
// The content frame sits where `sheet_content_origin` puts it: ...
sheet_frame.put_frame(sheet_content_origin(orientation), &content);
```

For a bordered sheet that is right: horizontally the header takes row 0
and the content starts below it. But a full-screen sheet is not bordered
(`sheet_is_bordered` is false, and `content_region_of` returns the whole
region), so there is no header, and the content is still put at row 1 of
the sheet. `focused_cursor()` computes its position from
`content_region_of`, which for full screen is the region's own origin, so
the cursor is placed one row *above* the painted content.

The invariant broken is between the two: the cursor is supposed to be
"the session's own position moved into the sheet's content frame, which
sits one row below the sheet's origin for the title" only *for the title* --
a full-screen sheet has no title row.

## Expected behavior

`sheet_is_bordered`'s doc says a full-screen sheet "is shown as if it were
the whole terminal, so it has no neighbour to be closed off from and no line
to spend on one", and `content_region_of` returns the region itself for it.
So its content frame starts at the region's origin, `(0, 0)` regardless of
orientation, and the cursor computed from that origin lands on the cell
it was placed on.

## Notes

The gap is in one place: `frame()` uses `sheet_content_origin(orientation)`
for the content's position without asking whether the sheet is bordered.
For a full-screen sheet the content origin is `Position::ORIGIN` (the same
as the region), so the fix belongs in `frame()` (use origin `(0, 0)` when
`!bordered`) rather than in `focused_cursor()`, which already derives its
position from `content_region_of` and is consistent for full screen.

This came in with the horizontal header work (the RFC and implementation
of that border): before that, `sheet_content_origin` was the same for both
orientations and the full-screen path never saw a non-zero origin.

## Outcome

<!-- NOKORI_TODO: the one section written later, when `nokori close` moves
this file. It stays empty while the bug is open, this comment and all, and
the comment is deleted in the same edit that writes the section -- which is
the close, since `close` refuses a file whose outcome is still empty.

The sections above are written before the item moves: by the time `nokori
close` moves this file, they are written and their comments are gone.

Those sections may be rewritten as long as the item is open, as often as the
understanding changes. What they may not become is a description of work
already done.

Say what actually happened, and name the change that fixed it; link the
commit or pull request when there is one.

To refer to another item, link it:
[20261114-bug-empty-input](../closed/20261114-bug-empty-input.md). Link only an item
that is already closed: never link one that is still open, not even as
background. The rule is about this section and not the file: a closed item
may not cite an open one, while an open item may cite either, so a section
above this one may link an open item. Run `nokori explain references` for the
paths and the rule.

When the fix differs from what the sections above expected, say so here rather
than editing them: those sections record what was thought while the bug was
open, and rewriting them erases the very difference that is worth knowing.

Once this section is written, treat the file as closed: do not
edit any part of it again, and append nothing later. If something turns up
later -- most of all, if this turns out not to have been a bug -- leave the
file as it is and open a new item (an RFC or another bug) that cites this one
and acts on it.

Delete this comment in the same edit that writes the section, and commit both
together with the move. -->
