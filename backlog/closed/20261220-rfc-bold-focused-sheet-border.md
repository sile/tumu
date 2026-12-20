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

Accepted. Implemented in PR #5 (`12b7433`, merged as `823f8ae`): `src/render.rs` `sheet_frame` draws the whole border row in `tuinix::Style::RESET.bold()` when the sheet is focused and `Style::RESET` otherwise, with no color; `push_str` takes the style as a parameter. A full-screen sheet draws no border and so is unchanged.
