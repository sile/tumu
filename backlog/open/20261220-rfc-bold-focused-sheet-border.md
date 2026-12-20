# RFC: Bold the focused sheet's border

## Summary

A sheet's border is drawn bold when the sheet is focused and in the ordinary
weight when it is not. The bold covers the whole border row -- corner, command
label, title, and rule -- and only that row; a full-screen sheet draws no
border and so is unchanged. It is one more mark on the sheet the keyboard is
aimed at, alongside the `[C-q ...]` label it already carries.

## Motivation

The `[C-q ...]` label is the only thing the frame says about which sheet is
focused, and it is one token at the left end of a row that can be long: on a
wide terminal the rule runs off to the right of it, and a reader looking at a
title or the content near the right end of a sheet's border does not see the
label at all. The border rows of the other sheets look the same weight, so
which of them the label is on has to be read rather than seen.

A bold border is seen without reading. It is also the sign many full-screen
tools give the pane under the keyboard, so nothing new has to be learned: the
sheet that is bold is the sheet that has the keyboard.

## Design

The weight is decided in `src/render.rs` `sheet_frame`, which already takes
the sheet, whether it is focused, and the prefix character and returns the
sheet's own frame. It is drawn into the border row after it has been composed
as text:

- The style of every cell of the border row is bold when `focused` is true
  and `tuinix::Style::RESET` when it is not: the corner, the label, the title
  (with its trailing space), and the rule that fills the rest of the row. One
  rule for the whole row, rather than one weight for the text and another for
  the rule, so the border reads as one line.
- Bold comes from `tuinix::Style::bold` (`Style::RESET.bold()`), the same
  `Style` the rest of the renderer already puts on cells. The weight is that
  style and nothing else: the foreground and background colors stay the
  terminal's default, so the border does not pick a color scheme of its own.
- The row is painted at the last row vertically and the first row
  horizontally, so the bold lands on the sheet's bottom edge or its header,
  whichever way the stack runs; the other rows of the sheet frame are never
  touched, and the content frame is composed after them so nothing the child
  draws changes the border's weight.
- Nothing else about the border changes: the label is still drawn only on the
  focused sheet, the corner is still the one for the orientation, the title
  and its clipping are as they were, and an unfocused sheet's border is the
  same `Style::RESET` it is painted with today.
- A sheet whose region is the whole screen draws no border (`sheet_is_bordered`
  is false and `sheet_frame` is not called), so a full-screen focused sheet has
  no bold row. The full-screen sheet is the only one on screen, and the
  label it used to show is gone with its border.

## Alternatives

Bold only the corner and the label, leaving the title and the rule in the
ordinary weight: that puts the emphasis on the piece that was already distinct
-- the label is already a bracketed token that no other sheet's border has --
and leaves the long rule, the part that is hard to find, as it is. Bold the
whole row instead so the border itself is what stands out.

Bold the title as well only when the child set one: a sheet with no title
then has no bold border to find, which is the case where the sheet is the
plainest and the mark is needed most. Every bordered focused sheet gets the
bold, titled or not.

Use the reverse video or a color for the focused border: reverse paints the
row as a solid block, which swallows the title into a bar and makes the border
heavier than the content it divides; a color is a choice of palette the rest
of the chrome does not make (the menu and the error box are plain too), and
the README's drawings of the border stay plain text either way. Bold is the
one attribute that needs no color and is drawn by every terminal.

Bold the focused sheet's whole frame, border included, by composing the
sheet frame into a styled one: the content is the child's and carries the
child's own attributes, so re-styling it would fight with the colors and
weights the program in the sheet chose. The border is tumu's own and is the
part that marks the sheet.

## Open questions

- Should the bold cover the whole border row or only the label? The expected
  answer: the whole row -- the rule is what makes the border a line, and a
  bold corner and label over a thin rule reads as a piece of the row
  highlighted rather than the row being the focused one.
- Should the label stay? The expected answer: yes -- the label says what can
  be done from the sheet (`prefix` then a command), which the weight does not,
  and the two marks say different things at different strengths.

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
