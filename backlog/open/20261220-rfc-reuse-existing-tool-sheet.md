# RFC: Reuse an existing tool sheet instead of opening another

## Summary

`prefix d` and `prefix s` open a tool sheet only when the stack has none of
that tool; when one is already open, the chord moves the focus to it -- to the
one nearest the top, if there are several -- instead of pushing a copy on top.
Every other kind of sheet is still added every time: a second shell, a second
editor, or a diff kept beside a grep is what `prefix c`, `prefix l`, and the
other tool's chord are for.

## Motivation

The diff browser is where a change is read, and reading several repositories
in one tumu run means switching between them. Today each `prefix d` pushes a
fresh `mamediff` on top of the last, and when the stack holds two of them there
is no way to tell which is which until the tool is opened on top: the sheets
carry no title of their own, so they look alike in the border rows, and each
turn costs a new sheet plus the rows the sheets below give up.

Working in two repositories in one run goes like this: `prefix d` in the first
one, change repository in the shell, `prefix d` again, and from then on the
older sheet is dead weight on the stack. What is wanted is a single diff sheet
that serves each repository in turn, reached by the chord rather than opened
again. The same goes for the grep sheet across a change of directory.

A tool sheet is almost never wanted twice at the same time: a diff is read one
repository at a time, and if two are genuinely wanted side by side, a shell
sheet and `mamediff` run from it -- an ordinary sheet -- holds the second one
without the chord having to ask.

## Design

The rule lives in the core, in the handler the three chords that open a sheet
share (`src/state.rs` `handle_new_sheet`). Before the push, a `Program` that is
a tool -- [`Program::Diff`](crate::Program::Diff) or
[`Program::Grep`](crate::Program::Grep) -- asks the stack for an existing sheet
hosting that tool:

- `Sheet` keeps the [`Program`](crate::Program) it was opened with, in a new
  field set when the sheet is pushed (`Stack::push_top_program`, a sibling of
  `push_top_role`). It is the same fact the role records -- what the core
  opened the sheet for -- and it is fixed for the life of the sheet, as the
  role is. A session that happens to run `mamediff` from a shell is a `Shell`
  sheet and is not a candidate.
- When a match exists, the handler sets `focused` to its sheet id and returns
  no actions: no sheet is pushed, no session is spawned, nothing is resized.
  The focus now names a sheet that is not the top, which the stack already
  allows -- a click and `prefix n` step the focus the same way -- and the edge
  repaints because the frame changed, the label following the focus.
- When several match (a stack that already held two from before, since the
  rule is what stops new ones being added), the one nearest the top is
  focused: the newest is the one most likely to still be on screen. The rule
  does not close or merge the extra sheets; they are closed by hand.
- The chord does not change the reused tool's state. It is not restarted and
  not told anything: it keeps its buffer, its scroll position, and whatever
  prompt it has. Looking at the repository the focus is now in is the tool's
  own business (a refresh key in `mamediff`, if it needs one), which is the
  same as for a tool sheet that is merely scrolled back to.
- A tool sheet that exits closes through the ordinary session-exit path, and
  from then on the chord opens a new one again; there is no "closed" state to
  remember because the sheet is simply no longer in the stack.

`Program::Grep` follows the same rule, since it is the same kind of sheet and
the code path is already one handler; the rule could be dropped for it by
matching on `Program::Grep` alone, but there is no reason for the two chords
to disagree about what they are for.

## Alternatives

Always push a new tool sheet, as today, and make the tool sheets easier to
tell apart instead -- a title set from the directory the tool was started in,
so the border row names the repository: that fixes the lookalikes but not the
rest -- every turn still adds a sheet and shrinks the ones below, and closing
the old sheet is still the user's chore after switching repository. Nor does
it give the chord anything to do when the sheet that is wanted is already
there.

Replace the focused tool sheet with a new one in the same place -- close it
and open the other repository's diff in its region, keeping its order in the
stack: that loses the first tool's state on every switch, which is what makes
switching back cheap, and a chord that silently kills a child is not one a user
presses without thinking. Moving the focus to the existing sheet keeps both.

Put the rule in the edge, which owns `$TUMU_MAMEDIFF` and so could look at the
process list to see whether a `mamediff` is already running: the process name
is the edge's view of a role, which is what the core tracks for it, and a
renamed override (`$TUMU_MAMEDIFF=my-diff`) would defeat a name match. The core
already knows every sheet's program, so the question is asked there, where a
state test can pin the answer.

Offer the choice -- reuse or add -- through the extended menu: a second chord
for something used every time a repository changes is a step paid on every
switch, and the case for a second diff sheet at once is rare enough that the
ordinary sheet covers it.

## Open questions

- Should the reused sheet move to the top? The expected answer: no -- the
  focus moves to wherever the sheet is, and `prefix t` is there for a user who
  wants it under the keyboard at the top. Moving it would re-lay-out every
  sheet for a chord that is supposed to change only the focus.
- Should the chord start the reused tool in the focused sheet's directory? The
  expected answer: no. A running tool is not restarted; where it looks is
  changed inside it or by starting a fresh one from an ordinary shell.
- What if the focused sheet is already the tool sheet of the chord? The
  expected answer: nothing happens, other than the menu closing. Re-focusing
  the sheet that already has the focus is a no-op the state can return no
  actions for.
- What if the reused tool sheet has no session yet (its spawn is still in
  flight)? The expected answer: it is still focused, by index, the same way a
  click can focus a sheet whose session is still being attached.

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

