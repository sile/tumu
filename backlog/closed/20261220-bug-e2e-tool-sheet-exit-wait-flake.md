# Bug: The e2e tool-sheet exit test times out about one run in five

## Summary

`tests/e2e_external.rs`'s `a_tool_sheet_that_exits_closes_and_leaves_the_shell`
fails at its last wait with `timed out waiting for: the shell is the only sheet
again`: the tool sheet that had printed `DIFF-TOOL-RUNNING` is still on the
screen with no label after ten seconds, its child long gone. It fails about
one full run of the test binary in five or six, and passes when the test is
run on its own. The tree before the e2e teardown plan's change showed the same
failure, so it is not that change.

## Reproduction

```
$ cargo test --test e2e_external
# repeat; about one run in five fails
```

The failing test, in `tests/e2e_external.rs`:

```rust
let shell = script("exit-shell", "echo SHELL-RUNNING; exec sleep 30");
let tool = script("exit-tool", "echo DIFF-TOOL-RUNNING; sleep 1");
...
tumu.send_prefix();
tumu.send_char('d');
tumu.wait_for_text("DIFF-TOOL-RUNNING");
tumu.wait_until("the shell is the only sheet again", |h| {
    h.screen_rows()[39].starts_with("└ [C-q ...]")
});
```

## Observed behavior

On the failure the screen is the two-sheet layout with the tool sheet still on
top and unlabeled, and the shell below with the label:

```
DIFF-TOOL-RUNNING


...
└ [C-q ...] ──────────────────
SHELL-RUNNING


...
└─────────────────────────────
```

The tool sheet stays up until the wait gives up ten seconds later, so its
session's exit never reached `reap_sessions` in the test's `tumu`.

## Expected behavior

The README's Tool sheets section says: "the tool is a child of tumu and its
exit closes the sheet through the ordinary session-exit path." `tumu` does
that through `App::reap_sessions` (`src/app.rs`), which reaps a session with
`Session::try_wait` and turns its exit into `SessionExited`, which
`State::handle_session_exited` turns into removing the sheet.

## Notes

- Whether this is a bug in `tumu` or in the test is not settled. The
  evidence for the test: run alone the test passed ten of ten times, and
  when it fails the whole ten-second `WAIT_TIMEOUT` is used, though the poll
  loop runs `drain_sessions` (and so `reap_sessions`) on every round and is
  woken by the other tests running in parallel. That points at the exit not
  being seen in the failing run, not at a late frame.
- Where to look first: whether the tool session's child has been reaped by
  the time of the failure (`Session::try_wait`, `status`, `exit_status`) and
  whether the poll loop wakes after the `sleep 1` tool exits. A probe that
  prints that state every round of a failing run would say which side it is
  on.
- The test's wait is also the part most exposed: it matches a row that can
  still show the shell's old label before the tool exits, while the sheet is
  still up. Counting the sheet borders, the way the scrollback editor test was
  fixed (`837bceb`), would be a cleaner wait but would not by itself explain
  the sheet staying up for ten seconds.
- Probe on a failing run (a temporary dump of each session from `src/app.rs`,
  reverted afterwards): the tool session sits in termnix's `Eof` phase with
  `try_wait()` returning `None` while its child is a zombie (`Z`, `pid` still
  `Some`, `interests` empty, `pump_io` a no-op, write queue empty, read buffer
  empty). So `reap_sessions` never sees the exit and the sheet is never closed.
  The zombie is the tool's own shell (the child of the PTY); `Child::try_wait`
  ought to report it, so the question is why termnix does not reach it; the
  next step is to read how termnix's `Pty::Live` `try_wait` is called from the
  `Eof` phase and to probe whether `try_wait` is called at all in the failing
  run.
- Read while following up: `App::reap_sessions` calls `try_wait()` on every
  session, every round (from `drain_sessions` before `poll_once`), and for a
  `Pty::Live` session termnix hands that to `PtyProcess::try_wait()` and then
  `std::process::Child::try_wait()`. The `Eof` phase does not skip any of it
  (`try_wait` only branches on `Live` vs `Closing`). `interests()` is empty in
  `Eof` because decoding has stopped, not because the child is unreaped, so a
  session whose child is a zombie yet `Child::try_wait()` answers `None` is
  the one thing that fits the probe; check whether the child pid termnix sees
  is the zombie's pid and whether `Child::try_wait` is in fact being called
  for that id (the `reap_sessions` side of `App` only runs for sessions in
  `self.sessions`).
- The local `../termnix` checkout has the same `try_wait` path. Next probe:
  log from `App::reap_sessions` for the tool session id (called count and
  `try_wait()` result) and the child's `/proc/<pid>/stat` state on each round,
  so we see whether `Child::try_wait` is called but answers `None` for a
  zombie, or is not called for that session at all.
- Probe result (temporary logging in `src/app.rs`, reverted afterwards; a
  `TUMU_FLK_PROBE` env marker was no help because the harness removes every
  `TUMU_*` variable, so the probe wrote to a scratchpad file under a flag
  file): the failure is rare enough (2 of 20 runs) that logging every
  `reap_sessions` call was too noisy to line up, but the `Eof` lines were
  the ones that stood out. On a failing run the tool session is seen once
  with `status=Eof`, `interests` empty both ways, `result=Ok(None)`, and the
  child's `/proc/<pid>/stat` state is `R` (not `Z`, and the pid is the tool's
  own shell child); on every other run the tool session goes `Live` ->
  `Ok(Some(ExitStatus(0)))` with no `Eof` line at all. So the session reaches
  `Phase::Eof` (read side saw EOF, which means the PTY's last slave fd
  closed) *while the child is still alive*; the child is then killed later
  (the harness's teardown or `Session::drop` and `wait_and_reap`), and the
  sheet was never closed because no `try_wait` after that ever came back.
  Why the slave is closed before the child is gone (the tool's shell
  `sleep 1` still running, supposedly holding the slave) is the remaining
  question; the child state `R` and the pid being the shell make this look
  like the PTY slave being closed by something other than the child exiting
  -- check how `termnix` spawns the shell and what the tool's shell does
  with its stdio (`sleep 1` in the recipe).
- Termnix-only probe (a small binary linked against `../termnix`'s rlib,
  `sh -c "echo EXIT-TOOL-RUNNING; sleep 1"`, `pump_io` + `try_wait` every
  1-5 ms for 4 s, a spin between polls to make the loop slow like a loaded
  e2e run): reproduces the same state with no tumu involved -- about one
  run in 50-200. On a hit: `Live/Ok(None)` while the child is `R`, then
  `Eof/Ok(None)` for about 5 ms, then `Reaped/Ok(Some(0))`. So the window
  is short (5 ms) and `tumu`'s `reap_sessions` simply did not poll inside
  it; nothing in `tumu` misses the exit, it is the poll cadence that
  matters. With the spin removed (5 ms sleep only) 120 runs were clean.
- What happens at the trigger: an immediate `read` on the session's master
  fd right after `status()==Eof` returns `EIO` (`raw=Some(5)`); the child's
  `/proc/<pid>/stat` at that moment shows the reaped-to-be child as `Z`
  (its own pid in field 4, parent = the probe's pid). So `read_phase`'s
  `is_pty_gone` (EIO => `note_eof`) fires when the child is already a
  zombie and the kernel reports the slave as gone; there is no slave held
  by anything else. That is ordinary Unix PTY behaviour (slave closes when
  the process group exits), not a termnix bug; what differs on the slow
  run is only that the pump happens to run between the child's exit and
  `try_wait` reaping it.
- Open question this raises: in the failing e2e run the sheet stayed up
  for the whole 10 s `WAIT_TIMEOUT` with the tool session in `Eof` and
  `try_wait` `None` -- if the `Eof` window is only a few ms, how did that
  run stay there? Either the tool child was not actually a zombie there
  (a different failure mode from this one), or the pump/reap loop was not
  running at all for that session. The next probe has to log every
  `reap_sessions` call for the tool session on a failing run, not just the
  state transitions, to tell the two apart.
- How the session gets stuck for the full ten seconds, read from the poll
  loop: `Session::interests()` is empty once the session is in `Eof` (no
  readable interest, nothing queued to write), so `App::poll_once` leaves the
  session's fd out of the `poll` set and waits with an infinite timeout. The
  session then has nothing to wake the loop, and `reap_sessions` is only
  called from `drain_sessions`, which runs before `poll_once` in every round.
  A round that sees `Eof` with `try_wait` `None` reaps nothing (it does not
  run `try_wait` again in the same round), and `poll_once` blocks with no fd
  for the session; the next `try_wait` only happens when something else wakes
  the loop. In an e2e test the other sessions and the harness's own output
  usually wake it, which is why the failure is rare, and when nothing does
  the sheet stays until the test's `WAIT_TIMEOUT`.
- So the fix candidates are on the `tumu` side, not `termnix`: either call
  `reap_sessions` (a `try_wait` round) after `poll_once` returns as well as
  before it, or cap the `poll` timeout while any session is in `Eof` so the
  loop comes back to `reap_sessions` on its own. `termnix`'s `interests()`
  dropping the fd at `Eof` is its stated contract; the library has no
  child-exit notification, and the EIO-then-`try_wait` window is ordinary
  PTY behaviour, so there is no termnix bug to report. The e2e wait itself
  (matching the shell's label on row 39) can be tightened separately.

## Outcome

Fixed on the `tumu` side: `App::poll_once` (`src/app.rs`) caps the poll timeout
at `EOF_REAP_TIMEOUT_MS` (10 ms) while any session is in
`SessionStatus::Eof`, so the loop comes back to `reap_sessions` on its own and
reaps the child instead of blocking forever with no fd for that session.
Fixed in https://github.com/sile/tumu/pull/7 (commit `54796d8`, merge
`9931fd3`). `termnix` is unchanged. The e2e wait (matching the shell's label on
row 39) was left as it was.
