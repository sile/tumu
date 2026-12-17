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
  horizontal rule -- is an open question: try it with and without and keep it
  only if a sheet whose content runs to the edge, or two sheets whose last and
  first columns meet, reads wrong without it.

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

- Does the right edge need a line of its own? The expected answer is found by
trying it: if a sheet's grid running to the last column, beside the next
sheet's first column, is not confusing, the line is not needed and the grid
keeps the full width. If it is, add it back as a column of its own.
- Does the header row need a matching bottom row as well, so a sheet is framed
  top and bottom horizontally too? Expected: no -- one header row is the
  horizontal counterpart of the one bottom row the vertical border already
  uses.

## Outcome

<!-- NOKORI_TODO: the one section written later, when `nokori close` moves
this file. It stays empty while the RFC is open, this comment and all, and
the comment is deleted in the same edit that writes the section -- which is
the close, since `close` refuses a file whose outcome is still empty.

The sections above are written before the item moves: by the time `nokori
close` moves this file, they are written and their comments are gone.

Those sections may be rewritten as long as the item is open, as often as the
understanding changes. What they may not become is a description of work
already done.

Say whether the RFC was accepted or rejected, and why. When it is accepted,
name the change that implements it, or the item that does, if the work happens
somewhere else.

To refer to another item, link it:
[20261114-bug-empty-input](../closed/20261114-bug-empty-input.md). Link only an item
that is already closed: never link one that is still open, not even as
background. The rule is about this section and not the file: a closed item
may not cite an open one, while an open item may cite either, so a section
above this one may link an open item. Run `nokori explain references` for the
paths and the rule.

An accepted RFC can still be overturned later. Say so in the later item and
cite this one; do not edit this file afterwards to follow it.

Once this section is written, treat the file as closed: do not
edit any part of it again, and append nothing later. If something turns up
later, leave the file as it is and open a new item that cites this one and
acts on it.

Delete this comment in the same edit that writes the section, and commit both
together with the move. -->
