# RFC: Replace an existing tool sheet instead of opening another

## Summary

`prefix d` and `prefix s`, pressed when a sheet of that tool is already in
the stack, close that sheet and open a new one of the same tool in its place:
the old sheet is removed and the new one is pushed on top, spawned in the
directory the focused sheet is in, and focused. The removal and the add are
one change to the stack, so the frame goes from the old sheet to the new one
in a single repaint -- the rows the other sheets had before come back and the
new sheet takes its rows on top in the same frame. Every other kind of sheet
is still added every time: a second shell, a second editor, or a diff kept
beside a grep is what `prefix c`, `prefix l`, and the other tool's chord are
for.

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
that serves each repository in turn: the chord in the second repository shows
the second repository's diff, on top of the stack, instead of leaving a copy
of the first one behind.

Just moving the focus to the old sheet is not enough: the tool was started in
the first repository and read it at its start, so it still shows the first
repository's diff, and `mamediff` has no prompt to be pointed at another
directory -- it reads the repository it is started in. A tool sheet reused by
focusing it would therefore have to be killed and restarted anyway, and the
chord can do that directly: close the old sheet and start a new one.

A tool sheet is almost never wanted twice at the same time: a diff is read one
repository at a time, and if two are genuinely wanted side by side, a shell
sheet and `mamediff` run from it -- an ordinary sheet -- holds the second one
without the chord having to ask.

## Design

The rule lives in the core, in the handler the three chords that open a sheet
share (`src/state.rs` `handle_new_sheet`). Before the push, a `Program` that is
a tool -- [`Program::Diff`](crate::Program::Diff) or
[`Program::Grep`](crate::Program::Grep) -- asks the stack for an existing sheet
hosting that tool. The directory the focused sheet is in is the one a new
sheet starts in: `cwd_from` in the handler, the focused sheet's session, which
the edge reads out of the running child (`sheet_cwd`).

- `Sheet` keeps the [`Program`](crate::Program) it was opened with, in a new
  field set when the sheet is pushed (`Stack::push_top_program`, a sibling of
  `push_top_role`). It is the same fact the role records -- what the core
  opened the sheet for -- and it is fixed for the life of the sheet, as the
  role is. A session that happens to run `mamediff` from a shell is a `Shell`
  sheet and is not a candidate.
- When a match exists, the handler removes it and pushes a new sheet in one
  step -- there is never a moment where the stack holds neither or both, which
  is what keeps the user from seeing the stack re-lay-out twice. The new sheet
  is pushed on top, as any new sheet is, and focused; the matched sheet's
  place in the stack is not kept. The removed sheet's session is named before
  the removal, as in `handle_close_sheet`, and the actions are returned in
  this order:
  1. `CloseSession` for the removed sheet's session, when it has one -- the old
     child is ended and its sheet is already gone from the stack, so the edge
     closes the session before the new child is spawned and the two never
     paint into the same frame;
  2. `SpawnSession` for the new sheet -- the same action as for a sheet with
     no match, with `cwd_from` naming the directory the focused sheet is in;
  3. the resize actions for the new layout, exactly as the other two paths
     return.
  The actions are carried out in this order in the edge's dispatch, and the
  frame is painted after the whole batch, so one press of the chord is one
  repaint: the old sheet and its session are gone, the new sheet is on top and
  focused, and the other sheets are back to their old rows.
- When several match (a stack that already held two from before, since the
  rule is what stops new ones being added), the one nearest the top is the one
  removed: the newest is the one most likely to still be on screen. The rule
  does not close or merge the extra sheets; they are closed by hand.
- A tool sheet that exits closes through the ordinary session-exit path, and
  from then on the chord opens a new one again; there is no "closed" state to
  remember because the sheet is simply no longer in the stack.
- `Program::Grep` follows the same rule, since it is the same kind of sheet and
  the code path is already one handler; the rule could be dropped for it by
  matching on `Program::Grep` alone, but there is no reason for the two chords
  to disagree about what they are for.

## Alternatives

Focus the existing tool sheet and tell it nothing -- what the first shape of
this RFC said: the chord then does less than the user asked, because the sheet
still shows the repository the tool was started in. A diff browser that re-read
its repository whenever it is focused would close the gap, but the tool would
have to poll for that and the chord would depend on the tool doing it.

Point a running tool at another directory through its own prompt, and restart
it in place only when it has none: `mamediff` at the version read here has no
directory prompt -- its `Action` enum has none, and it reads the diff of the
directory it was started in -- and `mamegrep` is assumed to be the same kind
of tool. Against a tool with no prompt this is a restart after all, and
sending keys to a tool whose prompt keys tumu does not know would type the
path into whatever the tool does have; the close-and-spawn does what the
restart does without either risk. If a tool gains a prompt later, it can be
weighed again in an RFC of its own.

Close the focused sheet and open the other repository's diff in its place,
keeping its order in the stack: that is the same close-and-spawn, but it
re-lays-out the sheets above and below differently from the new sheet on top
-- the new tool sheet is a new sheet and goes where every new sheet goes.

Always push a new tool sheet, as today, and make the tool sheets easier to
 tell apart instead -- a title set from the directory the tool was started in,
so the border row names the repository: that fixes the lookalikes but not the
rest -- every turn still adds a sheet and shrinks the ones below, and closing
the old sheet is still the user's chore after switching repository. Nor does
it give the chord anything to do when the sheet that is wanted is already
there.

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

- Should the new sheet go on top? The expected answer: yes -- it is a new
  sheet and goes where every new sheet goes, which is also where the user was
  already pressing a chord that opens a sheet on top. The old sheet is removed
  wherever it was, so the stack loses a sheet and gains one on top rather than
  keeping the old place.
- Should the removal and the spawn be one step? The expected answer: yes --
  the core removes and pushes in one handler, the edge gets `CloseSession`
  before `SpawnSession` in one action list, and the repaint happens after the
  batch. A frame showing the old sheet closed and nothing in its place, with
  the other sheets grown and then shrunk again, is the flicker this avoids.
  What the frame can still show is the new sheet empty for the first paint
  before its child draws, as any newly spawned sheet does; the old sheet is
  gone by then, not sitting beside it.
- What if the focused sheet is already the tool sheet of the chord? The
  expected answer: the same thing happens -- it is closed and a new one of the
  same tool is pushed on top and spawned in the focused sheet's directory,
  which is the old sheet's own directory if it was started there. No special
  case: the chord is "a tool sheet here", and the focused one may have been
  started in another repository.
- What if the tool sheet has no session yet (its spawn is still in flight)?
  The expected answer: it is removed like any other match and has no
  `CloseSession` to name; there is no session to close, and the sheet that was
  pushed for it goes with the new one taking its place.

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
