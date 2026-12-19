# Bug: underline style runs past the text that set it

## Summary

With fish running in a sheet, an underlined run of text comes out underlined
for far longer than the text: to the end of the line, sometimes to the bottom
of the screen, and possibly further. The smallest input is a fish prompt or
command whose output contains an underlined word, e.g. a pager search hit or
a fish `set_color --underline` prompt.

## Reproduction

Run `tumu` with fish as the sheet's shell, and have it write underlined text
and then plain text, e.g. a fish script that prints `\e[4mfoo\e[24m` followed
by plain text. A prompt using `set_color --underline` / `set_color normal` is
the everyday case.

## Observed behavior

The underline stays on past the text that set it: across the rest of the
line, to the end of the screen, and reportedly beyond. Other attributes
(bold, reverse, colours) do not seem to leak in the same way, or at least
not as visibly.

`src/render.rs` `draw_sheet_grid()` writes each cell with
`convert_style(cell.style)`, which carries `underline` over as-is. The
terminal is painted cell by cell and `tuinix::Style`'s `Display` (used by
`Frame::render()`) resets with `\x1b[0` on every style change, so a leaked
underline means the *cell* styles themselves carry `underline: true` for the
blank cells past the text -- i.e. `termnix`'s emulator, not the renderer,
is filling the rest of the grid with the pen's underline.

## Expected behavior

`termnix::Terminal`'s documented contract is that SGR `4` sets underline and
`24` clears it; the grid should carry the style each cell had when written,
and blank cells that were never written should not be underlined. The
underline should stop at the last cell of the underlined text.

## Notes

The most likely cause is in `termnix`: a blank cell written after the
underline is switched off (or never switched on) inherits the pen's
underline, or the blank fill of a cleared line/row takes the current pen
state instead of the default style. A short reproduction against
`termnix::Terminal::new(...).feed(b"\x1b[4mfoo\x1b[24m")` showing what
`cell(row, col).style.underline` is for the cells after `foo` would pin it
down.

If the bug turns out to be in the renderer (`draw_sheet_grid` not resetting
something), the fix belongs there instead; the first step is to check
whether the cell styles from `termnix` already carry the stray underline.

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
