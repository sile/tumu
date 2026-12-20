# Bug: the e2e harness leaves sheet shells running behind it

## Summary

After a run of the e2e tests, `sh` processes whose command line is one of the
harness's `tumu-e2e-*-shell.sh` scripts are left behind, orphaned to PID 1.
They loop forever, so they never exit on their own: an `editor-sheet-shell.sh`
prints `SHELL-STILL-HERE` every tenth of a second and the `stack-shell.sh` waits
on its `sleep 0.1`. `ps` after a run shows a dozen of them, all started by
test processes that are long gone; the `sleep 30` scripts the other e2e tests
write are not among them.

## Reproduction

The leak shows on this machine after a run of the e2e tests; the scripts left
behind name the test process that wrote them, and their parent is 1:

```
$ ps -A -o pid,ppid,args | grep tumu-e2e-
  4100     1 /bin/sh /data/data/com.termux/files/usr/tmp/tumu-e2e-4082-stack-shell.sh -l
 11678     1 /bin/sh /data/data/com.termux/files/usr/tmp/tumu-e2e-11648-editor-sheet-shell.sh -l
 ...
```

The scripts are still in `$TMPDIR` because a killed test leaves them there
too, but the names are enough to find the tests that write them:
`editor-sheet-shell` is written by
`tests/e2e_scrollback.rs`'s `the_editor_opens_in_a_new_sheet_above_the_one_it_came_from`,
and `stack-shell` by the tool-stack test in `tests/e2e_external.rs`. The exact
condition that kills the test process while its sheets are running is not yet
found; what the probes so far did and did not show is in the Notes.

## Observed behavior

The orphaned shells are still running and still painting (the `stack-shell` is
parked in `do_wait` for its `sleep 0.1`), with their PTY gone and nothing on
the other end. The harness's `Drop` for `TumuHarness` is

```rust
impl Drop for TumuHarness {
    fn drop(&mut self) {
        self.session.close();
    }
}
```

and `termnix`'s `Session::close` documents that it does not signal the child:

> This does not wait for the child, does not send signals, and does not probe
> unreaped children with `try_wait` / `waitpid` / `waitid`.

An e2e test that ends while its sheets are running therefore asks for no more
than the PTY being closed, and the shell of a sheet keeps running until
something outside the test kills it.

## Expected behavior

A test's sheets end with the test. `termnix` gives a session the means to
force it: `Session::force_terminate` sends `SIGKILL` to the child's process
group, and the child is a process-group leader created with `setsid`, so the
signal reaches the whole group the sheet's shell started in.

```rust
/// Sends a force-termination signal (SIGKILL) to the session's process
/// group.
pub fn force_terminate(&mut self) -> io::Result<SignalOutcome> {
```

The harness should use that (or `shutdown`, which kills and reaps) when it
lets go of a session rather than only closing the PTY, and should not depend
on `Session`'s own `Drop` for it: that kill is skipped when the direct child
has already been reaped, and the harness is the thing that knows the test is
over.

## Notes

Probed with scratch tests that drive `termnix::Session` directly on the real
`tumu` binary (since deleted):

- The `editor-sheet-shell` pattern (a shell echoing `SHELL-STILL-HERE` every
  0.1s, an editor sheet opened with `ctrl-q l`, then the harness dropped) did
  not leak: `Session::close` was followed by `Session`'s `Drop`, which sent
  `SIGKILL` to the group and reaped the shell. The drop took microseconds and
  `ps` showed nothing left. A probe whose sheet shell had already died (the
  panel showed `Ctrl-o` instead of the prefix because the probe sent `ctrl-q`
  to a shell that wanted no prefix) showed the same clean result.
- The same probe with `TUMU_PREFIX=o` exported (the ambient prefix the
  harness's `remove_tumu_env` strips) behaved the same way.
- A simpler probe (a shell echoing in a `while true` loop, `session.close()`
  then `drop(session)`) also left nothing behind.

So the ordinary end of a test cleans up today. The leak was seen with the
shells that keep writing (`editor-sheet-shell`, `stack-shell`) rather than the
`exec sleep 30` ones, which suggests the test process dies while the sheet is
still writing -- a panic, or the test binary being killed mid-run -- rather
than an ordinary passing or failing test. That is not reproduced yet; the
first step is a failing or killed test run that shows the orphan while its
test process is still around to see it.

When fixing it, check whether `tumu` itself should also tell its child
sessions to stop when it exits; `src/` has no `terminate` or signal handling
for child sessions at all today, and that is a separate question from the
harness.

A second round of probes narrowed it to the harness's `Drop`:

- Dropping the harness with a chatty sheet shell (`while true; do echo
  SHELL-STILL-HERE; sleep 0.1; done`) and an editor sheet open left that shell
  orphaned to PID 1 every time. The `Drop` called `session.close()` and then
  returned; the kill only happened in `termnix::Session::drop`, after the test
  had already finished, and it reached `tumu`'s process group but not the sheet
  shell, which is a separate process group (`setsid` per session) that had
  already been re-parented when `tumu` was killed. Adding `force_terminate` and
  `try_wait` in the harness's `Drop` did not help: `tumu` is still alive at
  that point, so `try_wait` sees `Ok(None)` and the drop's own kill still runs
  after the harness is gone. What did stop the leak was `tumu` itself killing
  the sheets' process groups when it leaves (checked in the `close_session` and
  `run` exits), which also explains why the leak was shown by the tests whose
  shell keeps running after their `tumu` was stopped rather than by the
  `exec sleep 30` ones, which exit when the terminal goes away.

The leak's cause is the harness's `Drop` asking the wrong question: it closed
the PTY and left the rest to `Session`'s own `Drop`, which sends `SIGKILL` to
`tumu`'s process group. A sheet's child is a session leader of its own
(`termnix` starts it with `setsid`), so that signal never reaches it, and once
`tumu` is gone the child is re-parented to PID 1 and the harness has no handle
on it left. The fix is in PR #6 (`35fbc67`, merged as `c9bda29`): `TumuHarness::drop` reads `tumu`'s children
with `ps` while `tumu` is still alive, sends `SIGKILL` to each child's process
group, and only then closes the session. `tests/e2e_teardown.rs` holds it: a
dropped harness and a panicking test, each with a chatty sheet shell; both
fail without the `Drop` change and pass with it, and `ps` shows no shell left.

What was tried and reverted: `force_terminate()` + `try_wait()` in
`TumuHarness::drop` (no effect: `tumu` is still alive, `try_wait` sees
`Ok(None)`), `force_terminate()` in `src/app.rs`'s `close_session` and at the
end of `run` (no effect either: the harness's own `Drop` kills `tumu` before
the sheets are reaped), an e2e helper that listed the sheet shells, and a
probe test. Nothing of that is in the tree; the item is back to open with the
findings recorded.

## Outcome

Fixed in PR #6 (`35fbc67`, merged as `c9bda29`).
`TumuHarness::drop` in `tests/e2e/mod.rs` now kills the process group of every
child `tumu` still has (found with `children_of`, via `ps -A -o pid=,ppid=`)
before it closes the session, and `tests/e2e_teardown.rs` checks that a
dropped harness and a panicking test leave no sheet shell behind. `tumu`
itself was not changed: what it does for its children on exit stays a
separate question.
