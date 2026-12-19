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

Fixed in `frame()` in `src/render.rs`: a full-screen sheet (`!bordered`) puts
its content at `Position::ORIGIN` instead of `sheet_content_origin(orientation)`,
so the content lands on the row `content_region_of` gives the cursor. A
bordered sheet still sits at the orientation's origin, one row down for the
header horizontally.

The regression test is
`a_full_screen_sheet_puts_its_contents_at_the_top_whatever_the_orientation` in
`tests/render.rs`: a horizontal full-screen sheet's grid row 0 lands on screen
row 0, the same row the cursor is derived from, with row 1 left blank. It
failed before the fix and passes after it.

Landed as commit `348e540` (followed by `dc2ce11`, which moved the test to the
import rule) in pull request https://github.com/sile/tumu/pull/1, merged as
`dfdfb52`.
