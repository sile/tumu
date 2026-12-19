# RFC: Reflow sheets on resize

## Summary

When a sheet's width changes -- the terminal is rotated, the split ratio is
nudged, a neighbour is added or removed, or a horizontal stack turns the
height into the width -- the sheet's rows are laid out again at the new width,
taking the lines from history (the bounded scrollback) as well as from the
visible grid. No row is padded out to the old width and no line above a
narrower stretch is left blank when the sheet widens again. The child still
sees only a new size; what changes is that tumu keeps the cells' text and
reflows it rather than freezing each row at the width it was written at.

## Motivation

Today a row is shown as it was written: a `termnix` grid row is exactly the
then-current width, and a scrollback line keeps `ScrollbackLine`'s width at the
time it scrolled off (`app.rs` `scrollback_text` says as much: "a retained
`ScrollbackLine` keeps the width it had when it was scrolled off, while the
visible rows are reflowed to the current size" -- the visible rows are reflowed
only in the sense that they are whatever the child painted).

In practice:

- Shrinking the sheet, e.g. from 80 to 40 columns: the child receives
  `sigwinch` and redraws its prompt, but whatever scrolled off before the shrink
  is still stored as 80-column rows. The `ContentWindow` in `app.rs` takes rows
  from the tail of that history and the child's visible grid, so a 40-column
  region shows the first 40 columns of a 80-column history row and the rest is
  gone; widen it again to 80 and the 40-column rows show with 40 columns of
  blank to their right, and the line is not where the reader left it.
- Rotation (`prefix r`) turns each sheet's height into its width: a row that
  was 100 columns becomes a 10-column row. The child is resized and repaints
  what it can, but the history is still 100-column rows, and `ContentWindow`
  then can show only 10 columns of each.

A terminal multiplexer whose sheets are the unit of the layout will get these
resizes all the time, so the cost -- a line that is cut off when narrow and
padded with blanks when wide -- is paid on every rotation and every ratio change.
An example: in a 40-column sheet, `ls -l` prints lines longer than the sheet
and the tail ends up in the scrollback at 40 columns; widen the sheet to 80 and
the end of every line is still missing, and the prompt has been redrawn under
half-empty history rows.

## Design

The reflow happens in the core, not in `termnix`, because a session's grid is
what the child is writing into: the emulator holds the bytes' result at the
size the PTY has and `resize` already defines what a width change does to the
cell buffer (a wide glyph at the new edge is cleared, content below the last
row is dropped). Rewriting the emulator's own grid would make `termnix` stop
being what an emulator must be and would leave `Session::resize` lying about
what it did.

What the core owns instead is the sheet's *text*:

- On each resize of the host terminal (`Event::Resize` / `State::handle_resize`)
  and on each session resize (`Action::ResizeSession`), the edge reflows every
  sheet whose content width changed (height-only changes do not reflow): the
  old visible grid's rows, in order, followed by nothing -- the child will
  repaint the visible grid at the new size anyway -- while the rows the child
  has *not* yet repainted are wrapped at the new width.
- The unit of reflow is a line: its cells, trailing blanks trimmed, joined
  left to right and wrapped so that a wide glyph is never split. A row wider
  than the new width becomes as many rows as it needs, and the last one need
  not be full; the next line starts a new row. A row narrower than the new
  width is not padded: the following line goes on the next row, so widening
  does not restore blanks between rows that were written at different widths.
- History is reflowed from the same input, not just the screen: a
  `ScrollbackLine` carries the cells it was scrolled off with, so it joins the
  same step, and its width no longer decides where its content ends.
- The cursor and the rows the child is still repainting are re-derived from
  the `ContentWindow` after the reflow: the window already anchors to the
  bottom of history-then-grid, so the cursor's painted row is where it was
  once the grid and history have new heights. The child repaints its own
  visible grid at the new size; the reflow is what is shown until it does.
- The reflow is derived state: it is stored in the edge next to the session
  it belongs to and is dropped when the session repaints at the new size (the
  `ScreenUpdated` that `app.rs` already sees), so the emulator's grid is the
  authority again as soon as the child has redrawn it.

No public contract changes for the child: it still gets `sigwinch` and the new
`ws_col`/`ws_row`, and the core's `SheetGrid` keeps the shape it has.

## Alternatives

Wrap at the terminal's old width and keep it: that is what happens today,
and it is the case the Motivation says is the problem -- a row's wrapping
belongs to the width it is shown at, not the width it was written at.

Reflow inside `termnix` (`TerminalState::resize` wrapping the grid instead of
just clearing the edge): this makes the emulator disagree with the PTY size
the child is writing at, and any child that repaints its own lines after
`sigwinch` would have its output corrupted by lines it did not draw. It also
changes an emulator contract (a resize is a resize) to serve one caller.

Keep the full width in the scrollback and only wrap on display (a reflowed
view built per frame): this is the simplest to make correct retrospectively,
but the scrollback is bounded by `ScrollbackLimit` in cells/lines, so a stored
80-column line is twice the budget of a 40-column one, and what a wide sheet
scrolls off stays wide even after it has been narrowed for good.

## Open questions

- When the child repaints at the new size, how much of the pre-reflow grid
  can the reflow drop without losing a row the child will not redraw? The
  expected answer: the emulator's `resize` keeps the overlapping rows and the
  child repaints only its own prompt line, so the reflow has to keep the rest
  until the next `ScreenUpdated` that clears it -- settle by testing a shell
  that prints a long line, resizes, and prints a new prompt.
- Does the reflow apply to copy-mode (`prefix l`, `scrollback_text`), which
  reads history as text? The expected answer: yes, it uses the same line
  wrap, so the file an editor opens matches what the sheet shows.
