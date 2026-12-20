# Plan: Find out why the e2e harness leaves sheet shells behind, and fix it

## Goal

The leak recorded in
[20261220-bug-e2e-harness-leaves-sheet-shells-behind](20261220-bug-e2e-harness-leaves-sheet-shells-behind.md)
is shipped: after a run of the e2e tests, including a run where a test panics
in the middle of a sheet, no process whose command line is one of the
harness's `tumu-e2e-*-shell.sh` scripts is left running, and the e2e suite has
a test that holds that. If the investigation ends without a fix, the plan is
finished the other way: the answer is written into the item's Notes and this
plan is closed saying why nothing was changed.

## Steps

- [x] Reproduce the leak as a failing test: a test that drops (and one that
      panics through) a harness whose sheet runs a chatty shell, then sees the
      shell still alive. Both failed on the original tree and passed with the
      fix. The tests were written in a scratch copy during the investigation
      and are not in the tree yet; step three would add them as
      `tests/e2e_teardown.rs`.
- [x] Find which of the two ends the kill has to come from. The harness's
      `Drop` does it: it reads `tumu`'s children with `ps` while `tumu` is
      still alive and sends `SIGKILL` to each one's process group before it
      closes the session. `/proc/<pid>/task/*/children` is not on this
      platform, and `tumu` itself was not needed.
- [ ] Put the fix that worked into the tree, with the test from step one
      passing on it and the rest of the e2e suite unchanged, and close
      [20261220-bug-e2e-harness-leaves-sheet-shells-behind](20261220-bug-e2e-harness-leaves-sheet-shells-behind.md)
      with that change named in its Outcome. Nothing of the fix is committed
      yet: it was tried on `tests/e2e/mod.rs` and then taken back out, so the
      tree is still the original one.

## Notes

Why the leak needs a condition where the direct child is already reaped, or
the harness dies before it can look: a sheet's shell is its own session
leader (`termnix`'s `PtyProcess::spawn` does `setsid` in the child), so
`kill(-pgid, ...)` from `termnix` only ever reaches that one session's direct
child and its group. Once `tumu` dies, each sheet's shell is re-parented to
PID 1 and no longer shares a group with anything the harness holds. The
earlier rounds (in the bug item's Notes) showed the kill `Session::drop` does
reaches `tumu`, and that killing `tumu` first is too late; the order matters:
the sheet shells have to be signalled while their parent, `tumu`, still
exists and can still be asked who its children are.

This is likely to get stuck on `tumu` noticing it should exit (SIGTERM from
the harness, or its input closing) and running its own cleanup before the
harness has looked at its children. If that is where it stalls, the step
to cut is the `tumu` side of step two: the harness alone is enough to stop
the leak, and what `tumu` does on exit is a separate question the bug item
already names.

## Outcome

<!-- NOKORI_TODO: the one section written later, when `nokori close` moves
this file. It stays empty while the plan is open, this comment and all, and
the comment is deleted in the same edit that writes the section -- which is
the close, since `close` refuses a file whose outcome is still empty.

The sections above are written before the item moves: by the time `nokori
close` moves this file, they are written and their comments are gone.

Those sections may be rewritten as long as the item is open, as often as the
understanding changes. What they may not become is a description of work
already done.

Say which steps ran, which did not, and why the ones that did not were left
out. Name the change that carried the plan out, or the item that did, when
the work happened somewhere else.

To refer to another item, link it:
[20261114-bug-empty-input](../closed/20261114-bug-empty-input.md). Link only an item
that is already closed: never link one that is still open, not even as
background. The rule is about this section and not the file: a closed item
may not cite an open one, while an open item may cite either, so a section
above this one may link an open item. Run `nokori explain references` for the
paths and the rule.

An unchecked box in a closed plan means the step was decided against, not
forgotten: `close` does not refuse a plan with steps left, so this section is
where the decision is recorded. A plan that stops partway through and should
be picked up again is not closed -- it stays in `backlog/open/` with the
unchecked boxes showing where it stopped.

Once this section is written, treat the file as closed: do not
edit any part of it again, and append nothing later. If something turns up
later, leave the file as it is and open a new item that cites this one and
acts on it.

Delete this comment in the same edit that writes the section, and commit both
together with the move. -->
