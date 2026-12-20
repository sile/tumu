# RFC: A recording mode that writes a sheet's screen and input to files

## Summary

A mode that records: while it is on, one sheet -- the sheet that had the focus
when the mode was switched on -- has its screen and its input written to files
in the temporary directory. The screen is the content region the sheet shows,
with the size it was drawn at and the cursor, written after each frame that
changes; the input is the bytes the sheet's child receives, each write stamped
with the time it was made. The mode is a toggle, `prefix R`, and it stays on
across a change of focus until it is toggled off or the recorded sheet closes.

## Motivation

A bug in a terminal UI is a function of three things: the size of the window,
the input, and the screen as it was at each step. A report usually has none of
them -- "the highlight runs past the text", "a space appears in the line" -- so
whoever reads it cannot reproduce the screen and can only agree or disagree with
the description. With the three in a file, a report can carry the case itself:
the frames show what was on screen and at what size, and the input file shows
what reached the child and when, so a change can be replayed against the same
frames. This is the harness the repository does not have for bugs in the tools
it is used to run (a pager, an editor, the family's `mamediff`) -- a report can
now arrive with its reproduction attached.

The sheet is the unit that has all three at once. tumu is the terminal the child
talks to, so it holds the child's input and the screen the child drew, at the
size the child was given, and it holds them for one sheet rather than for the
whole session. Recording from there asks nothing of the child: a TUI tool that
repaints after a resize writes into this screen like any other, so a tool that
is closed source or that flushes its output instead of redrawing still records.

## Design

The mode lives in the core (`src/state.rs`), as a `recording: Option<SheetId>`
field: the sheet being recorded, or none. It is set and cleared by a chord,
`prefix R` (`Command::ToggleRecording`), which is listed in the extended menu
with the commands whose effect cannot be taken back -- the mode outlives the
key that started it, so it is a step, not a chord, in the sense the extended
menu already gives the word. The toggle is symmetric: while a recording is
running, `prefix R` stops it; with none, it records the focused sheet (or does
nothing when no sheet has the focus). It does not switch to the newly focused
sheet -- a recording names the sheet that had the bug, and moving the focus
elsewhere to look at a neighbour is not a reason to leave the sheet that was
being recorded.

A sheet that closes while being recorded ends the mode: the pane that held the
bug is gone, so the handlers that remove a sheet (`handle_close_sheet`,
`handle_session_exited`, `handle_session_failed`) also clear `recording` when
it names the sheet they remove, so the state never holds the id of a sheet that
is no longer in the stack. The recorded sheet keeps recording while the focus
is elsewhere and while it is shown full screen or hidden by another sheet shown
full screen; the frames written are its content region as tumu shows it.

Nothing about the recording is in the core beyond the named sheet: the core is
purely the model, it names the sheet and the edge does the work, through an
`Action` variant the state returns for the toggle (and, if the edge is the one
that has the files, for the stop). The edge holds the open files, keyed by
[`TermnixSessionId`] the way the editor sheet's temporary files already are,
and writes them from two places it already has:

- **The screen.** The edge builds a [`SheetGrid`](crate::SheetGrid) for each
  sheet every pass, for the renderer. When the recorded sheet's grid is built
  and the grid differs from the last one written -- rows, cursor, or the size
  the sheet's content region took on this pass -- the edge appends one frame to
  the screen file. The frame is text, one record per change: a header line
  `<cols>x<rows> <cursor-col> <cursor-row>` naming the size the cells were
  wrapped at and where the cursor was, then the rows as text, top to bottom,
  with trailing blanks trimmed. A reader sees the screen that was on display at
  that step, at the size it was displayed at; a resize changes the header, so
  frames before and after a rotation or a split change are each readable at
  their own width.
- **The input.** The input file gets a line per write the edge makes to the
  recorded session's PTY: a timestamp and the bytes in hex, `<seconds.millis>
  <hex>`. The edge already enqueues input in a handful of places -- a key
  (`SendToFocused`), a mouse report (`SendMouseToFocused`), a paste
  (`PasteClipboard`) -- and `termnix` itself replies to the child's queries
  (color reports, status) when the terminal state is fed; those replies are in
  the session's write buffer before being written to the PTY, so the edge
  records what it drains to the PTY for the recorded session rather than
  reconstructing it from actions. That one point (the write to the PTY) is the
  single place every byte the child receives passes through, whether it came
  from a key, from a reply, or from the next change to `termnix`.

The files are a directory under `$TMPDIR` (the same base the editor's files use,
`/tmp` when the variable is unset, as `editor_dir()` in `src/main.rs` already
does), named by the program and its process id so two runs cannot collide, with
one pair per recording named after the session: `tumu-record-<pid>/screen-<id>.txt`
and `tumu-record-<pid>/input-<id>.raw`. The directory is created when the first
recording in a run starts, lazily, so a run that never records leaves nothing
behind. The files are kept when the recording stops -- a recording is made to be
handed on, and removing it at the moment the user finishes would be removing
what they wanted -- and the path is shown to the user (see Open questions).

The edge's I/O is tested -- a shell that echoes a key, a resize, and the
toggle, with the files read back -- while the core tests the toggle alone: the
recording is set on the focused sheet, refused while one is running, and
cleared when the recorded sheet leaves.

## Alternatives

Record the child's raw output instead of the screen frames, and replay it
through a terminal emulator (the asciinema / `ttyrec` shape): this is the
smallest and most faithful file, and a terminal recorder on the host is already
this. It needs the same terminal emulator (or the same version of it) to read a
report, and the reader of a bug report is a person looking at the screen, not a
replay tool; frames are text that can be diffed between two runs and read
without one. The child's output also carries the alternate screen, scroll
regions, and the styles the frames have already resolved, so the frames are
what the reader saw, not what an emulator would show.

Record the whole tumu screen -- every sheet, the borders, the menus -- as one
file: that is what a host terminal recorder such as `script` already records,
so there is nothing for tumu to add, and the recording mixes a bug in one sheet
with other sheets' output and with the layout that happened to be on screen.
A recording of one sheet keeps the report about that sheet.

Record the input alone and replay it against a fresh session: a replay from a
fresh shell does not start with the same prompt, the same directory, or the
same terminal state, so it usually reproduces a different screen; and the
reporter usually cannot tell which input caused the bug, which is the part they
are asking about. The input is only useful with the screen beside it.

Put the recording on a command-line flag (`--record`) that starts it from the
beginning: the bug is usually found after it happened, and nobody knows before
a run that it will end in the sheet they will want to report. The mode has to
be switched on in the middle of what is already running, which is what the
chord is for.

## Open questions

- How does the user learn the path of the files? The expected answer: when the
  recording starts, the box the error window already draws shows the path of
  the two files (the only message box tumu has), so the path is on screen at
  the moment it is needed; whether it shows again when the recording stops, and
  whether the box is worth a dismissal, is the part still open.
- Which frames does the recorded sheet get while it is not focused? The
  expected answer: the same frames as when it is focused, because the edge
  builds every sheet's grid on every pass and the grid comes from the session's
  history and visible rows; the sheet's region does not depend on where the
  focus is, so a sheet that is not focused records exactly what it shows.
- Must the input be recorded at the PTY write rather than at the action? The
  expected answer: yes. The replies `termnix` generates for the child's
  queries never pass through an action, and the PTY write is the one point all
  input to the child goes through; recording at the action would lose them. The
  hex form is settled by this: the input file records bytes, not keys, so what
  a replay needs is there whatever produced it.
- Are the bytes recorded before or after the child's modes are applied? The
  expected answer: after -- the PTY gets the encoded bytes (e.g. a mouse report
  encoded for the mode in force), and a replay has to feed the same bytes to the
  child's terminal, so the recorded input is the PTY's bytes, not the key
  events.
- Is the recording mode visible in the frame? The expected answer: yes, a
  recording left on should be recognisable; the focused sheet's border row
  already carries the label and the title, so a marker in the title row (or in
  the label) is where it belongs. The marker's text and whether it is shown
  for the recorded sheet when it is not focused are left to the implementation.
- Should `prefix R` ask before starting, the way the extended menu keeps the
  things that cannot be taken back behind a menu? The expected answer: no --
  starting a recording changes nothing for the user beyond writing files in
  the temporary directory, and stopping it is the same key, so a confirmation
  would be a step paid every time for nothing.

## Outcome

