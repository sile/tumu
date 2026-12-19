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

A blank cell is no longer drawn with underline: `convert_style` in
`src/render.rs` drops the underline when the cell's glyph is a space, so an
underline stays on the text above it rather than on an erase that happened
under an underlined pen. Fixed in https://github.com/sile/tumu/pull/2
(commits `c37f81d` and `47e60a0`).
