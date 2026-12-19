# Bug: stray spaces after a program leaves the alternate screen

## Summary

After a full-screen program in a sheet -- an editor or pager that uses the
alternate screen -- exits and returns to the shell, the shell's input line
sometimes has several spaces inserted at the cursor: keystrokes that belong to
what was typed afterwards appear as blanks, or the line starts a few columns
in. It is intermittent; typing `echo hello` after quitting an editor is enough
to see it, and the spaces end up part of the command.

## Reproduction

In a sheet running a shell, open a program that switches to the alternate
screen (`ESC [ ? 1049 h`) and back (`ESC [ ? 1049 l`), let it exit, then type a
command. A script that only writes the two sequences and exits is enough, or
any editor opened and quit with `:q`.

## Observed behavior

The shell's line after the exit has extra spaces in it, several of them, before
what was typed. The keystrokes that produced the spaces are not lost -- they
land on the line as blanks rather than as the characters typed.

## Expected behavior

After `ESC [ ? 1049 l` the children's input and the grid are the shell's own
again: the shell receives the keystrokes as typed and the line shows them
unchanged, exactly as when no alternative-screen program ran in between.

## Notes

Not yet diagnosed. Investigation so far (no repro yet):

- `termnix` `?1049h`/`?1049l` calls `save_cursor`/`restore_cursor`, saving and
  restoring the cursor, the pen, `wrap_pending` and origin, and switching between
  the alternate and primary screens (the primary screen's contents stay). The pen
  is restored, so the guess above (editor style leaking into the shell) does not
  hold; the cursor reset to `(0, 0)` at `?1049h` applies to the alternate screen
  only.
- Tried the e2e harness with a script shell that writes `ESC[?1049h`, some
  content, `ESC[?1049l`, then reads input: the child receives the same bytes as
  with no alternate-screen round trip (the `echo` characters); no spaces.
- Compared a real fish (`fish 4.9.3`, `exec fish --no-config` so a temporary prompt
  setup) writing the same text in a sheet with and without a `?1049h`/`?1049l`
  round trip in between: the screen was identical, no stray spaces. (The prompt
  was not fully controlled by the probe, so this is not conclusive, but the round
  trip itself did not insert spaces.)
- A bare `?1049h`/`?1049l` round trip does not reproduce it in the current tumu.
  The real trigger is likely something else the full-screen program does
  (specific sequences from the actual editor, fish's bracketed-paste/mouse
  modes, switching back to the primary screen vs. the alternate screen, etc.).
  Next: get more conditions from the report (which editor, fish or sh, what the
  typed input turned into) or log the input bytes an actual editor session
  receives.
 The guess is that the alternate screen's state is not
fully restored on `1049 l`: the `termnix` `set_alternate` path restores the
cursor but leaves the pen (`self.pen`) as the alternate screen left it, so a
style change made in the editor is still active when the shell starts writing
again. That does not yet explain spaces, so the first step is a `termnix`-level
reproduction (`TerminalState::new(...).feed` with `\x1b[?1049h...\x1b[?1049l`
followed by typed text) to see whether the cells or the input bytes differ.
