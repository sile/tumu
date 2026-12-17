# RFC: Tests must not read the ambient environment

## Summary

The `tumu` binary keeps taking its settings from the environment (`$TUMU_*`,
`$SHELL`, and the `--*` flags), and the end-to-end harness will spawn it with
`Command::env_clear()` before applying what the test itself sets. A test then
decides the whole environment of the process it runs, so what the shell around
the test has exported cannot reach it.

## Motivation

Developing the tests from inside `tumu` itself means the developer's shell
has the very variables the binary reads exported -- conveniently set for the
user's own use of `tumu`, and so a trap for the tests. A developer with
`TUMU_PREFIX=o` exported for their own keyboard runs `cargo test`, and the
prefix tests fail: the binary starts with prefix `o`, not the default `q` the
tests assume; the same goes for `TUMU_ORIENTATION`, `TUMU_RATIO`,
`TUMU_SCROLLBACK`, and `SHELL`. The test that should be pinned down by its
own setup is silently decided by the terminal it was started from; the fix is
to run the tests with `env -u TUMU_PREFIX cargo test`, which every developer
has to know and every new shell has to remember.

The failure is quiet in the worst place: a test that passes in one shell and
fails in another, saying nothing about the code it tests. The harness already
goes to lengths to pin `$SHELL` and the flags for each test; the one thing it
leaves to the caller is the environment the test was started in.

## Design

The e2e harness (`tests/e2e/mod.rs`) builds every child as
`Command::new(tumu_binary())` and then lets the test's setup closure add
flags and variables. The change is in one place, `TumuHarness::spawn`:

1. `command.env_clear()` before the setup closure runs, so the child starts
   with no inherited variables.
2. The variables the child needs to run at all are then applied by the
   harness itself, not taken from the test's shell: `TERM` (so `tumu` and the
   programs it spawns see a terminal), `HOME` (so a login shell has a home),
   and `PATH` (so `/bin/sh -l` and the scripts it runs find `sleep`, `od`,
   and the rest). The harness owns those three; a test may override them
   through its setup closure like any other variable.
3. Everything a test wants the binary to see -- `SHELL`, `TUMU_*`, the args,
   and anything else -- the test sets explicitly in its setup closure, as the
   tests already do. Nothing is inherited, so a variable the test did not set
   is absent, and `tumu` takes its documented default for it.

A test that wants to launch the binary with an inherited variable on purpose
can still do so by setting it in its closure; the inherit path itself is what
goes away.

Unit tests do not take part: they call the library directly and never read the
environment (`src/` reads `env::var_os` only for the three `$TUMU_*` program
names, in `main.rs`, which the library tests do not reach).

## Alternatives

Remove only the `TUMU_*` variables from the child's environment, keeping
`SHELL` and the rest inherited. This fixes the `tumu` knobs but leaves the
same class of failure for `SHELL` and anything else the binary or its child
reads; the tests would still pass or fail depending on the developer's login
shell. Clearing everything and adding back the few variables a process needs
to start is the stronger rule, and no harder to state.

Do nothing and document `env -u TUMU_PREFIX cargo test` in the README. This is
what has been done so far: it works for the developer who reads the README
and fails silently for the one who does not, and it makes the test suite
depend on how the test was invoked rather than on what the test sets up.

Set the variables to their defaults in the harness instead of clearing them.
The harness would have to know every variable `tumu` reads and every variable
its child reads, and keep that list in step with the binary. With an empty
environment the child only sees what a test deliberately put there, and a new
setting is absent by default rather than needing a new entry in the harness.

## Open questions

None. The list of variables the harness must carry into the child is small
(`TERM`, `HOME`, `PATH`) and can be found by running the suite once with an
empty environment; any gap that turns up is a variable a failing test needs
set, added to the harness rather than inherited.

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
