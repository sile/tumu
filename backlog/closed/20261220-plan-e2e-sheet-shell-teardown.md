# Plan: Find out why the e2e harness leaves sheet shells behind, and fix it

## Goal

The leak recorded in
[20261220-bug-e2e-harness-leaves-sheet-shells-behind](../closed/20261220-bug-e2e-harness-leaves-sheet-shells-behind.md)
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
- [x] Put the fix that worked into the tree, with the test from step one
      passing on it and the rest of the e2e suite unchanged, and close
      [20261220-bug-e2e-harness-leaves-sheet-shells-behind](../closed/20261220-bug-e2e-harness-leaves-sheet-shells-behind.md)
      with that change named in its Outcome. The fix is in PR #6
      (`35fbc67`, merged as `c9bda29`): `tests/e2e/mod.rs` and `tests/e2e_teardown.rs`.
      `cargo fmt --check`, `cargo clippy --all-targets`, `cargo doc --no-deps`
      and `cargo test --tests --no-fail-fast` all pass, and `ps` after the
      run shows no harness shell left.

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

All three steps ran. Step one's two tests came into the tree as
`tests/e2e_teardown.rs`, step two's answer is in `TumuHarness::drop` in
`tests/e2e/mod.rs`, and step three is PR #6 (`35fbc67`, merged as
`c9bda29`). The bug item is closed with the same change named in its
Outcome. Nothing on the `tumu` side was needed: `tumu` itself is unchanged,
and what it does for its children on exit is the separate question the bug
item names. Not part of this plan: the `e2e_external` tool-sheet exit flake
was seen again while checking the suite, with and without the fix; it is
`20261220-bug-e2e-tool-sheet-exit-wait-flake`.

