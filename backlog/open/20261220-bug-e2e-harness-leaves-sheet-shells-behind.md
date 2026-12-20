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
