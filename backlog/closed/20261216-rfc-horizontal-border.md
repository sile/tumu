# RFC: A legible border when the stack is horizontal

## Summary

When the stack is horizontal, the border and title stay, but the sheet is given
a header line so the title can be written left to right -- the same way a
vertically stacked sheet reads it. The border is one header row: an upper
corner, the command label (focused sheet only), the title the child set, and
rule to edge. Whether the right edge needs a line of its own at all is left to
an experiment rather than decided here.

## Motivation

The terminal is a grid that shows text one line at a time: a line of text is a
row, read left to right. Painting a border with a title along a sheet's right
edge turns that line a quarter turn and writes it down a column, one character
per row, so the title the child set is no longer a line of text -- it is a
staircase of single characters beside the sheet's content:

```
sheet 1      |   | sheet 2 |
             |└  |   └     |
$            |[C |   s2    |
             | - |         |
             | q |         |
```

Removing the border is not an answer either: a sheet with no frame to close it
off has no title and no label, and the stack has no visible division. The
border has to exist, and its title has to be readable.

The vertical border already pays for a line of the sheet: the bottom row is a
border, and the title sits on it left to right. Horizontally the equivalent is
a top row: one row of the sheet holds the border's text, and that row is what
the border is.

## Design

When the orientation is `Horizontal`, a bordered sheet reserves its **first
row** as a header line instead of its last column as a text column.

- That header reads left to right, from the sheet's left edge: the corner, the
  command label (focused sheet only), the title the child set, then rule to the
  right edge -- the same text a vertical bottom border carries, on one row.
- The corner is an **upper** corner, `┌`, not the `└` the vertical bottom border
  uses. The vertical border ends on the sheet's bottom edge, where a lower
  corner is the one that belongs; the header sits on the top edge, so its
  corner has to be the one that joins a line coming down to the rule going
  right. A `└` at the left end of a top row is a lower corner in an upper
  corner's place: it reads as a piece of a bottom border lifted to the top,
  not as the corner of the header.
- The grid gets the region below the header, the full width. `sheet_content_size`
  for `Horizontal` becomes rows - 1, cols unchanged; the content origin for
  `Horizontal` becomes `(1, 0)` while `Vertical` stays at `(0, 0)` with its
  bottom border.
- `sheet_frame` for `Horizontal` draws the header row the same way the vertical
  branch draws the bottom row; the character-down-a-column branch goes away.
- The focused sheet's `[C-q ...]` label is on the header row, so focus stays
  visible in the frame alone.
- A line at the right edge of every sheet -- the vertical counterpart of the
  horizontal rule -- was left to an experiment: try it with and without and keep
  it only if a sheet whose content runs to the edge, or two sheets whose last
  and first columns meet, reads wrong without it. Tried: without the line nothing
  reads wrong, so the grid keeps the full width and no right edge is drawn.

## Alternatives

Keep the turned border, with the title written down its column. This is what
tumu does today. It is rejected because a title read one character per row is
not text on a terminal -- the thing this RFC is about.

Drop the border and title in a horizontal stack (full-bleed grid). It loses
the title and the frame the sheet is closed off by; rejected on that ground.

Put the title on the first line of the sheet's content, as a header the child
sees. It is readable and costs no border column, but it costs the child a row
of its grid and the title would scroll away with the child's output instead of
staying on the frame.

## Open questions

- Does the right edge need a line of its own? Tried without one: a sheet's grid
running to the last column beside the next sheet's first column is not
confusing, so the line is not needed and the grid keeps the full width.
- Does the header row need a matching bottom row as well, so a sheet is framed
top and bottom horizontally too? No -- one header row is the horizontal
counterpart of the one bottom row the vertical border already uses.

## Outcome

Accepted and implemented: `d15000d` ("Horizontal stack border: header row
with an upper corner"). A horizontal sheet reserves its first row as a header,
read left to right, starting at an upper corner `┌`; the grid takes the rows
below at the full width. Tried without a right-edge line and nothing read
wrong, so none is drawn.
