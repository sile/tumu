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

Not yet diagnosed. The guess is that the alternate screen's state is not
fully restored on `1049 l`: the `termnix` `set_alternate` path restores the
cursor but leaves the pen (`self.pen`) as the alternate screen left it, so a
style change made in the editor is still active when the shell starts writing
again. That does not yet explain spaces, so the first step is a `termnix`-level
reproduction (`TerminalState::new(...).feed` with `\x1b[?1049h...\x1b[?1049l`
followed by typed text) to see whether the cells or the input bytes differ.
