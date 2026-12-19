# RFC: Deliver the click that moved focus to the child it focused

## Summary

A left press that moves the focus to another sheet is, when the child it moves
to is asking for the mouse, also delivered to that child as a mouse report --
clipped into the new child's grid, as any report inside its region is today.
A click on a sheet that does not track the mouse stays tumu's alone, as does
a click on the sheet that already has the focus. The change turns a click
that today only brings a mouse-tracking program (a pager, an editor, an
`htop`) under the keyboard into a click that also acts on it, so the first
click works where the second used to be needed.

## Motivation

Look at the sheets on screen: one runs a pager or an editor with mouse
reporting on, the other runs a shell. The keyboard is in the shell, and the
pointer is over the pager. One click on the pager's sheet brings the focus
over, but the pager never hears the click -- the press was tumu's own, and
what `src/state.rs` `handle_mouse` does for it is move `focused` and return
nothing. The user has to click a second time, now that the sheet is focused,
for the pager to see the press it was aimed at.

This is paid every time the user moves between two sheets by clicking, which
is the only way to move the focus with the pointer. For programs where a
click is how you select or dismiss something -- a pager's line, an editor's
window, a menu item in `htop` -- the first click is silently lost, and the
lost click is the one that told the user whether the first click had worked
at all: it has, in that the focus moved, but a program that does not redraw
on focus alone leaves the screen unchanged, so the user's first click is
spent and they are not sure it did anything.

A terminal multiplexer's sheets are a grid of programs sharing the keyboard
and pointer, so a click on a program the user is asking the mouse to reach
should reach it; requiring a second click to "arm" the sheet is a cost paid
every time the pointer is used to pick a sheet.

## Design

The routing decision is in the core (`src/state.rs` `handle_mouse`), and the
change is there too. Today, with `mouse_wanted` set, a report that lands
outside the focused region falls through to the "left press moves focus"
branch, which sets `focused` and returns no action. The change: after that
branch has moved the focus, if the *newly focused* sheet's child is asking for
the mouse, the same press is forwarded to it.

The position is computed where the report landed and with the same clamp
that `send_mouse_to_focused` uses: `screen_position_to_grid(mouse.position,
region, sheet_content_origin(orientation), grid)`. The grid is the new
session's own, so a click on the sheet's border row (a horizontal sheet's
header, or a vertical sheet's bottom border) lands on the first row of the
child's grid rather than being dropped, which is what already happens to a
report that lands inside a focused child's region.

The button-tracking is the same as `forward_mouse`: a forwarded press sets
`held_button` to `LeftPress`, so a drag that follows before the release keeps
going to the new child (the existing `held_button.is_some()` condition already
makes a drag go to the focused child wherever it lands, and the focus has now
moved there).

The ask that counts is the new sheet's, not the one the focus is leaving: the
core cannot read a session, so the edge has to tell the state what the new
sheet's child asks before the report is routed. Today `handle_input` calls
`update_state` (which runs `settle_focus` after the event) and `dispatch`;
the order is wrong for this, because the press is routed before the focus's
ask is recorded. So the edge asks `focused_session_wants_mouse()` before
routing a mouse report -- the same `settle_focus` bit, read at the point of a
different focus: the sheet under the press, if the press moves the focus
there. The simplest place is for `handle_input` to settle the ask for that
sheet (the one `state.sheet_at(mouse.position)` names) before calling
`update_state`, and for `settle_focus` to run as it does now afterwards.

A press that lands on the sheet that already has the focus needs no such
lookahead: `mouse_wanted` is already that sheet's ask, recorded when the
focus arrived. Only a press that would move the focus to a *different* sheet
has to know the ask of the sheet it is about to focus, and that is the one
case this changes.

No change to the host terminal's reporting, to `termnix`, or to the child's
protocol: the child receives an ordinary `termnix::Input::Mouse` event,
encoded in whatever mode it asked for, exactly as a report inside its own
region already is.

Only a press the child actually asked for is forwarded. A click on a sheet
whose child has not asked for the mouse stays what it is today: it moves the
focus and reaches no child. A click on the sheet that already has the focus
is inside the region and is handled by the existing `mouse_wanted && lands_here`
path, untouched.

## Alternatives

Forward the click to every child, whether or not it asked for the mouse: a
child that has not asked for the mouse is by definition one that does not
want reports -- a shell reads a mouse report as garbage input, and the report
would land in its command line. The ask is what makes a click the child's, so
only an asking child gets one.

Always send the press to the new child, whether or not it has asked yet: a
child that has not asked for the mouse is by definition one that does not
want reports, and the report would land in its input (a shell would see it as
garbage on its command line). A child that starts asking only *because* of
the press would then never see the press that asked it -- the same
second-click problem one level down -- and reading the ask from the session
before the routing is what avoids that.

Move the whole decision to the edge (`src/app.rs`), reading the new session's
modes directly and enqueueing the input there: the core is where routing
lives, its tests (`tests/state.rs`) drive it without a session, and splitting
the rule across the edge would make the "which child gets a click" question
unanswerable from the core tests alone. The edge still supplies the one fact
the core cannot read -- the ask bit -- through the existing `MouseWanted`
event; what moves is only where the decision is made.

## Open questions

- What happens when the click lands on a sheet whose child has not asked for
the mouse yet but whose session is still starting (a pager launched but
not yet having sent its enable-mouse mode)? The expected answer: nothing is
forwarded for that click; the child will have the next click, which is what
happens today for the focused sheet as well.
- Does a right or middle press that moves the focus also get forwarded, or
only a left press? The expected answer: only the left press moves focus
today (`handle_mouse` returns early for any other kind before the focus
branch), so only it can arrive here, and the design does not widen that.
- Should the forwarded press carry the modifiers (Ctrl/Alt/Shift) the host
report had? The expected answer: yes, as `send_mouse_to_focused` already does
for a report inside the region.
- Does this change anything for a full-screen sheet? The expected answer: a
sheet hidden behind a full-screen view cannot be clicked (its region is
empty, `sheet_at` returns `None`), so there is no focus move to hang the
forwarding on; nothing changes.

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
