# RFC: Make full screen the stack's odds at their widest

## Summary

Replace the `full_screen` flag and its separate layout with the stack's
existing `Ratio`: a sheet is shown full screen by maximising the ratio, and
folded back by restoring the value it had before. Every sheet keeps a region
and its border, so the hidden-sheet exception disappears from the region
derivation, the renderer, and the click hit test. `prefix z` stays the
command, and `prefix +` reaches the same ceiling step by step, so the
shortcut and the odds are one knob.

## Motivation

Full screen is now the one place where every layer needs a special case, and
the cases keep needing answers nobody has agreed on. `State::regions` swaps
in the whole terminal for the focused sheet and an empty region for the
others; `content_region_of` and `sheet_is_bordered` each add a branch for the
one sheet that skips its border; `render::frame` checks `bordered` to choose
between a sheet frame and a bare frame and a different content origin; the
mouse hit test would test the wrong layout if it used the stack's own;
`handle_session_exited` and `handle_session_failed` clear the flag so the
screen is not left empty; `handle_new_sheet` happens to keep the flag, so a
new sheet pushed under full screen takes the whole terminal and the old one
vanishes -- a behaviour no rule chose, only a flag left as it was. Each of
those is a bug waiting to be reported.

There is also no way to see the other sheets at all: `prefix z` erases them,
and the title bar you would read to know what is underneath is gone with them.

Achieving the same shape with the odds has none of that. A sheet at the
ceiling takes the terminal minus the line every sheet below it keeps, the
others keep their border lines -- enough to read their titles -- and nothing
in the derivation knows what full screen is.

## Design

Only the `Ratio` the stack already carries decides the layout.

- A ratio that is at its ceiling claims every cell the sheets below it do not
  need for their one line: in `Stack::regions`, `share = extent - below`
  instead of `share_of(extent)`. That is not a `num` the arithmetic would
  ever produce, so the ceiling needs a state of its own rather than a larger
  `num`.

- `Ratio` gains a maximised state. `Ratio::widened()` at `MAX_NUM` enters it,
  `Ratio::narrowed()` leaves it and steps `num` down from `MAX_NUM`, and the
  maximised value reads as `MAX_NUM : 1` for the menu and comparisons while
  `share_of` is not asked to compute it. `Ratio::default()` and the startup
  `--ratio` never start maximised.

- `State` loses `full_screen` and gains one field, `ratio_before_maximised`
  (`Option<Ratio>`), so that maximising and restoring are one toggle and its
  inverse. `handle_toggle_full_screen` sets the maximum and remembers the
  old ratio, or puts the remembered ratio back. `handle_session_exited` and
  `handle_session_failed` stop touching it: the maximised ratio is a property
  of the stack, not of one sheet, so a dying sheet changes nothing.

- Which sheet is maximised: the one at the top. The ratio splits at each
  step, so the top sheet is the one the ceiling describes; no index is
  stored and nothing can go stale. `prefix z` on a sheet that is not at the
  top lifts it to the top first -- the same lift `prefix t` does -- and then
  maximises, which is what makes `prefix z` show the sheet in hand.

- `sheet_is_bordered` is removed and every sheet draws its border row, the
  maximised one included (its one line is the title the user asked to keep).
  The renderer's `bordered` branches and the content-origin exception go with
  it; a maximised sheet is just a sheet whose region is tall. The mouse hit
  test and `sheet_at` keep using `state.regions()`, so a click on a border
  line still lands on the sheet whose line it is.

## Alternatives

**Keep the flag and patch the cases.** Add the rules full screen is missing
(new-sheet focus, a fixed hit test) one by one. This is what the code does
today; it leaves the flag in every layer it touches and the next case will be
found the same way.

**A separate `maximised: Option<usize>` layout mode.** Keep `Ratio` as is and
store which sheet is full screen. Same shape as the flag with the index
attached; still needs the empty regions and the border exceptions.

**Make the odds the only knob and drop `prefix z`.** `prefix +` repeated to
`MAX_NUM` achieves it. Rejected as the whole answer: reaching the ceiling
would take four presses and the shortcut is what the user asked for; but the
ceiling stays reachable by `prefix +` so the two controls agree.

**A border-less maximised sheet.** Full screen as today: no border. Rejected
because the whole reason is to keep the other sheets readable; without the
border row there is nothing to read their titles from.

## Open questions

- Does `prefix z` on a sheet that is not at the top lift it to the top first,
  or only maximise it in place? Expected: lift, so the sheet in hand is the
  one shown; a toggle back does not move it back (the stack order is the
  user's to change).

- What is remembered across a toggle? Expected: the `num` the ratio had
  before maximising, so `prefix z` twice returns to exactly the previous
  odds.

- What do `prefix +` and `prefix -` do while maximised? Expected: `+` is a
  no-op (already at the ceiling); `-` leaves the ceiling and steps `num` down
  from `MAX_NUM`, which is `prefix z` back and then `prefix -`, so the user
  can narrow from full screen without first folding it back.

- Does the ratio survive a `RotateOrientation` while maximised? Expected:
  yes -- the ratio is about the axis, not the rows, so the maximised sheet
  takes the axis' extent minus the others' lines in either orientation.
