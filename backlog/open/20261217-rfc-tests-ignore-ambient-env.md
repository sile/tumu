# RFC: Tests must not read the ambient environment

## Summary

The `tumu` binary keeps taking its settings from the environment (`$TUMU_*`,
`$SHELL`, and the `--*` flags), and the end-to-end harness removes those
variables from the child's environment before a test's setup closure runs. A
test then decides the setting values of the process it runs, so what the shell
around the test has exported cannot reach it.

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

1. Every `TUMU_*` variable is removed from the child (`env_remove`), whatever
   its name. The prefix is the theme of `tumu`'s own settings, so a new
   `TUMU_FOO` is covered without editing a list; `TUMU_ORIENTATION` is caught
   by the same rule as `TUMU_PREFIX`.
2. `SHELL` is removed too. It is the one setting that does not carry the
   prefix (`--shell`'s `env` name), and the tests that want a shell set it in
   their setup closure (`with_shell` and friends); the developer's login shell
   is never what the tests run.
3. Nothing else is touched. `TMPDIR`, `HOME`, and `PATH` are where a child
   and its scripts live, not settings: removing `TMPDIR` in particular hides
   the shell scripts the harness writes for the sheets from the very child
   that must exec them (the child fails with `Permission denied`).

Everything a test wants the binary to see -- `SHELL`, `TUMU_*`, the args, and
anything else -- the test sets explicitly in its setup closure, as the tests
already do. A variable the test did not set is absent from the child, and
`tumu` takes its documented default for it.

A test that wants to launch the binary with an inherited variable on purpose
can still do so by setting it in its closure; the inherit path itself is what
goes away.

Unit tests do not take part: they call the library directly and never read the
environment (`src/` reads `env::var_os` only for the program names in
`main.rs`, which the library tests do not reach).

## Alternatives

Remove only the specific `TUMU_*` names the binary reads today, from a list
kept in the harness. It works until the binary gains a setting; the list has to
be remembered and kept in step. Removing every `TUMU_*` variable by prefix
covers a new setting by its name alone and is no harder to state.

Clear the whole environment with `Command::env_clear()` and add back only
`TERM`, `HOME`, and `PATH`. This was tried first and broke a test: `TMPDIR` had
to come back so the harness could find the scripts it wrote, and a child that
starts without the platform's environment (Termux's, for one) is a bigger
promise than the tests need to make. Removing just the settings keeps the child
runnable while pinning every value the tests assert on.

Do nothing and document `env -u TUMU_PREFIX cargo test` in the README. This is
what has been done so far: it works for the developer who reads the README
and fails silently for the one who does not, and it makes the test suite
depend on how the test was invoked rather than on what the test sets up.

## Open questions

None. The variables the harness has to cover are the `TUMU_*` prefix and
`SHELL`; a setting that reads neither would be a new case for the harness, not
for a test.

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
