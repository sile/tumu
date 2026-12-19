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

## Expected behavior

The underline should stop at the last cell of the underlined text.

## Notes

Investigated so far (probes were scratch files, not kept):

- `termnix` records underline faithfully. `\e[4mfoo\e[24m` and
  `\e[4mfoo\e[0m` leave the cells after `foo` with `underline: false`. Fish's
  own wire bytes for `set_color --underline; echo -n foo; set_color normal`
  are `\e[4m...\e[m`, i.e. SGR 0, and a fish prompt captured through a PTY
  showed no stray underline either.
- What `termnix` does mark as underlined is every cell *written or erased
  under an underlined pen*: `\e[4m\e[K`, `\e[4m\e[2J`, blank spaces written
  while underlined, and lines scrolled in while the pen is underlined. A
  real terminal draws those cells underlined too, so that part is not a bug:
  it is the pen state where fish left it (e.g. an erase after printing
  underlined text without resetting first).
- `src/render.rs` `convert_style` carries `underline` over as-is, and
  `tuinix::Style`'s `Display` emits `\x1b[0;4m` for such a cell; a probe
  showed tumu's `Frame::render` really does send `\x1b[0;4m  ` for outlined
  blank cells. So the underline on those cells reaches the host terminal.
- Fish driven through the real `tumu` binary (e2e harness, prompt using
  `set_color --underline`) never left underlined blanks after the prompt, in
  the cases tried: prompt install, a long wrapped command, Ctrl-U, backspace,
  Ctrl-W, Ctrl-H, resize, clear, and scrolling at the bottom of the screen.
  Fish's own wire bytes put the reset (\e[m) before every erase-to-end-of-line
  and cursor redraw it captures. So the common path does not reproduce the
  leak; the cells that do carry the underline are ones covered above.
- The `termnix` side was reported to the project; its feedback item was
  closed without a code change.

Open questions:

- Whether the trigger is fish leaving the pen underlined while it repaints
  (erase-to-end-of-line, clear) or a host terminal drawing an underlined
  blank cell in a way real terminals differ on (some draw the underline
  under the spaces; others treat a blank cell's attributes as background).
- `tuinix::Frame::render` skips unchanged cells against `prev` but tracks
  `last_style` only for the cells it *emitted*: a skipped cell between two
  emitted ones gets no reset of its own. Probed it: the skipped cell is
  already painted correctly on the host and the next emitted cell carries
  its full style, so this does not produce a visible run by itself.

Possible fixes, undecided: do not draw underline on blank cells in
`src/render.rs`, or fix `tuinix::Frame::render`'s style tracking, or leave
it to fish/termnix if the cells really are faithful.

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
