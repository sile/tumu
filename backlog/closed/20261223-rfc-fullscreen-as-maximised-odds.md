# RFC: Drop full screen and give the odds a set of shortcuts

## Summary

Remove full screen (`prefix z`, `State::full_screen`) and the separate layout it
brings, and replace it with shortcuts that set the stack's `Ratio` to a fixed
value. A sheet shown alone is the odds widest, and that is reached the same way
as any other odds: through `Ratio`, not through a flag. The shortcuts are offered
as several patterns -- the longest odds, the halving, and so on -- and each one
is independent of the others and of the startup `--ratio`: no key has to
remember what it was before, because a shortcut always names the value it sets.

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
in the derivation knows what full screen is. And a shortcut that names a
ratio is the same kind of thing the `--ratio` flag and the `+`/`-` steps
already are: a way of setting one value, not a mode the layout is in.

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

- `State` loses `full_screen` and gains no replacement field: the ratio is the
  only thing that says how the stack is split. `handle_session_exited` and
  `handle_session_failed` stop touching it, and there is no
  `ratio_before_maximised` to keep -- a shortcut sets a value, it does not
  toggle one. A shortcut that wants to be undone is undone by pressing another
  shortcut or by `prefix -`, not by pressing the same key again.

- The shortcuts are not one toggle. Each sets the stack's ratio to a fixed
  value, the way `--ratio N` does at startup:

  - `prefix z` -- the widest: the maximised state. A sheet at the top takes the
    terminal minus the lines the sheets below it keep.
  - `prefix w` -- the halving, `1 : 1`, the default the README draws.
  - the other steps already bound -- `prefix +` / `prefix -` -- stay as the
    one-part steps, so a value between the shortcuts is still reachable.

  The keys are mnemonics for the value (`z` for the last, `w` for the wide
  default), not for a mode. They are independent of the startup `--ratio`: a
  shortcut sets the value outright, so there is nothing to remember and `--ratio
  3` then `prefix z` then `prefix w` lands on `1 : 1` whatever the startup was.

- A shortcut only sets the ratio; it does not move the stack. Putting the
  sheet in hand at the top stays `prefix t`'s job, so a shortcut pressed on a
  sheet that is not at the top changes the odds of the stack as it is and
  leaves the order to that key.

- `sheet_is_bordered` is removed and every sheet draws its border row, the
  maximised one included (its one line is the title the user asked to keep).
  The renderer's `bordered` branches and the content-origin exception go with
  it; a maximised sheet is just a sheet whose region is tall. The mouse hit
  test and `sheet_at` keep using `state.regions()`, so a click on a border
  line still lands on the sheet whose line it is.

- The maximised state is a property of the *stack*, not of a sheet, so a sheet
  dying does not clear it: the sheet below takes the place and the odds still
  say what they said. There is no flag to clear and no cleanup to forget.

## Alternatives

**Keep the flag and patch the cases.** Add the rules full screen is missing
(new-sheet focus, a fixed hit test) one by one. This is what the code does
today; it leaves the flag in every layer it touches and the next case will be
found the same way.

**A separate `maximised: Option<usize>` layout mode.** Keep `Ratio` as is and
store which sheet is full screen. Same shape as the flag with the index
attached; still needs the empty regions and the border exceptions.

**One toggle, remembered.** Leave `prefix z` as a toggle and remember the
ratio before it, so pressing it twice returns to where it started. Rejected
because it makes the odds depend on a hidden memory: the same key means
different things depending on what was pressed before, and the ratio is no
longer just the value it was set to. A shortcut that names its value is
simpler to explain and to test.

**Make the odds the only knob and drop every shortcut.** `prefix +` repeated to
`MAX_NUM` achieves the widest. Rejected as the whole answer: reaching the
ceiling would take four presses and the shortcut is what the user asked for;
but the ceiling stays reachable by `prefix +` so the two controls agree.

**A border-less maximised sheet.** Full screen as today: no border. Rejected
because the whole reason is to keep the other sheets readable; without the
border row there is nothing to read their titles from.

## Open questions

- Which shortcuts are worth binding? Expected: the widest (`prefix z`) and the
  halving (`prefix w`) to start. A third -- `2 : 1`, the one `prefix +` reaches
  from the default -- is the next candidate if two are not enough. The set is
  kept small because every shortcut is one more key to choose between.

- Does a shortcut on a sheet that is not at the top lift it to the top first,
  or only set the odds in place? Settled: only set the odds in place; lifting
  is `prefix t`'s job.

- What does `prefix +` / `prefix -` do while maximised? Expected: `+` is a
  no-op (already at the ceiling); `-` leaves the ceiling and steps `num` down
  from `MAX_NUM`, so the user can narrow from full screen without first
  picking another shortcut.

- Does the ratio survive a `RotateOrientation` while maximised? Expected:
  yes -- the ratio is about the axis, not the rows, so the maximised sheet
  takes the axis' extent minus the others' lines in either orientation.

## Outcome

Accepted. Implemented in PR #9 (`74c1120`, `08bd58d`, `ef5e5b3`, merged as
`4e9738d`), with two changes from the design above. `prefix z` sets plain
`100 : 1` odds (`Ratio::wide()`, `WIDE_NUM`) instead of a maximised state:
there is no `maximised` flag and `Stack::regions` splits by the ratio as it
does for any other, so the sheets below keep their one line and the sheet at
the top takes the rest. And the shortcuts are one `Command::SetRatio(Ratio)`
carrying the ratio (`prefix z` = `Ratio::wide()`, `prefix w` = `Ratio::DEFAULT`),
so a new pair of odds is a new binding and no new command. `State::full_screen`,
`sheet_is_bordered`, and the renderer's `bordered` branches are gone; every
sheet draws its border row. The menu labels spell the odds out (`wide odds
100 : 1`, `halve odds 1 : 1`), and the README says the same.
