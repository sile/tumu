//! The I/O edge: the poll loop, raw terminal, PTYs, and frame diffing.
//!
//! This module is compiled into the binary only (`mod app;` in `main.rs`); the
//! library stays Sans I/O. It owns the [`tuinix::TerminalDriver`] and the
//! [`termnix::Session`]s, and it is the one place that spawns children, reads
//! input from, and paints frames to the terminal. The [`tumu`] core it drives
//! takes plain values and returns plain values, and never calls back into here.
//!
//! Keys reach the core as [`Event::Key`](tumu::Event::Key): a key the prefix
//! latch does not claim is forwarded to the focused sheet's session, and a
//! latched key runs a command. Mouse reports reach it as
//! [`Event::Mouse`](tumu::Event::Mouse): a report that lands in the focused
//! sheet's child -- a child that asked for the mouse with a DECSET mode -- is
//! forwarded to it, and any other report only moves the focus. Paste and
//! undecodable input are drained but not yet acted on.
//!
//! Which of the two a report is *is* read off the focus: a child that asks for
//! the mouse with a DECSET mode is asking for reports that land in its own region.
//! The ask is read back from the session once per drain and after every event
//! ([`settle_focus`](App::settle_focus)) and kept on the state as
//! [`Event::MouseWanted`](tumu::Event::MouseWanted), so the state says which of
//! the two the focused sheet is in.
//!
//! The edge also owns the clipboard. A child's OSC 52 copy arrives as
//! [`termnix::Event::RequestReceived`] with a `SetClipboard`; the edge forwards
//! the text to the host terminal and remembers it, and `prefix y` sends the
//! remembered bytes back to a sheet as [`termnix::Input::Paste`].
//!
//! The edge also owns the scrollback bound. `termnix` bounds no session's
//! history on its own, so the edge trims each session to a
//! [`tumu::ScrollbackLimit`] (from the binary's arguments) whenever a history
//! line is appended. `prefix l` is what makes the bound matter: the scrollback
//! it hands to an editor is only as large as the limit allows.
//!
//! `prefix l` opens the focused sheet's scrollback in an editor, and it does so
//! by *adding a sheet*: the core assembles the text (it owns the model) and
//! returns an [`OpenEditor`](tumu::Action::OpenEditor) naming the sheet, and the
//! edge writes the text to a file and spawns the editor as that sheet's session.
//! Nothing is handed over, so the driver is never dropped and the editor is
//! painted like any other child. The one file the edge owns is unlinked when the
//! editor exits, which [`reap_sessions`](App::reap_sessions) does.
//!
//! The loop is edge-triggered, following `termnix`'s contract: every session's
//! pending work is drained with [`Session::needs_pump()`](termnix::Session::needs_pump)
//! *before* blocking in `poll`, and the poll set is rebuilt from
//! [`Session::interests()`](termnix::Session::interests) each round, because
//! those interests change as the write queue drains.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// How long to wait for the rest of an escape sequence before a lone `ESC` byte
/// is treated as the Escape key.
const ESCAPE_TIMEOUT_MS: libc::c_int = 50;

/// How long `poll` may block while a session may exit without an exit fd.
///
/// `interests()` is about the PTY only, so a session whose child has not been
/// reaped can drop out of the poll set while it is still running: one that is
/// closed, or one that has reached `Eof` without a `pidfd`. Where
/// [`Session::exit_source()`] offers a fd the poll wakes on the exit itself;
/// where it does not (no `pidfd`, or the session is `Closing`), this bound
/// brings the loop back to `reap_sessions`, which is what observes the exit
/// and closes the sheet.
const EXIT_POLL_TIMEOUT_MS: libc::c_int = 10;

/// Identifies one entry in the poll set, so a readiness result can be mapped
/// back to what became ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Interest {
    /// The terminal-input fd is readable.
    Input,
    /// The resize-signal fd is readable.
    Resize,
    /// The PTY of the session with this id is readable or writable.
    Session(tumu::TermnixSessionId),
    /// The child of the session with this id has exited.
    SessionExit(tumu::TermnixSessionId),
}

/// A program and its fixed arguments, rebuilt per spawn.
///
/// Every sheet's child comes from one of these: the shell, the editor, or a
/// tool. The recipe is *not* a live [`Command`] -- `termnix` registers child
/// setup on the command it is handed, and a command cannot be spawned twice --
/// so a fresh command is built from it for every spawn. What varies per sheet
/// on top of the recipe (the editor's file) is a parameter of the spawn, not a
/// field.
#[derive(Debug, Clone)]
pub struct Recipe {
    program: PathBuf,
    args: Vec<OsString>,
}

impl Recipe {
    /// Builds a recipe from a program and its arguments.
    pub fn new(program: PathBuf, args: Vec<OsString>) -> Self {
        Self { program, args }
    }

    /// Builds a recipe from a program and no arguments.
    pub fn plain(program: PathBuf) -> Self {
        Self::new(program, Vec::new())
    }

    /// Builds a fresh [`Command`] from the recipe.
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        command
    }

    /// Returns the program the recipe runs.
    ///
    /// It is read only to name the program in a failure message: a spawn that
    /// fails has to say *what* would not start, and the recipe is where the path
    /// lives.
    pub fn program(&self) -> &Path {
        &self.program
    }
}

/// The program an editor sheet runs.
///
/// This mirrors [`Recipe`]: the recipe is a program and its fixed flags, not a
/// live [`Command`], so a fresh one is built for each launch. The file to open
/// is not part of the recipe -- it is made fresh per sheet -- so it is a
/// parameter rather than a field, which is why this wraps a recipe instead of
/// being one.
#[derive(Debug, Clone)]
pub struct EditorCommand {
    program: PathBuf,
}

impl EditorCommand {
    /// Builds an editor recipe from a program.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// Builds a fresh [`Command`] that opens `path`.
    ///
    /// `--tail` asks the editor to open at the end of the file, so the newest
    /// scrollback is what it shows first: the text is a history, and its last
    /// line is where the reader left off. The path is passed positionally, after
    /// the flag, because a trailing argument would otherwise be read as the file
    /// the flag is about.
    pub fn command(&self, path: &Path) -> Command {
        let mut command = Command::new(&self.program);
        command.arg("--tail");
        command.arg(path);
        command
    }

    /// Returns the program the editor is launched as.
    ///
    /// Like [`Recipe::program`], it is read only to name the program in a
    /// failure message.
    pub fn program(&self) -> &Path {
        &self.program
    }
}

/// Converts a decoded `tuinix` key into the `termnix` event it stands for.
///
/// The two crates name the same keys in their own types, so this is the one
/// place the mapping lives. A key that `termnix` cannot name -- the keypad
/// codes `tuinix` does not produce, or a function key past `F(12)` -- is sent
/// as an escape-free fallback: `BackTab` becomes `Tab` with Shift, and anything
/// unmatched becomes the bare character when there is one, or nothing at all.
/// Alt and Ctrl ride along as modifiers, which `termnix` re-encodes.
fn termnix_key(key: tuinix::KeyInput) -> termnix::KeyEvent {
    use tuinix::KeyCode;

    let mut modifiers = termnix::Modifiers::new();
    if key.ctrl {
        modifiers = modifiers.ctrl();
    }
    if key.alt {
        modifiers = modifiers.alt();
    }

    let code = match key.code {
        KeyCode::Char(ch) => termnix::KeyCode::Char(ch),
        KeyCode::Enter => termnix::KeyCode::Enter,
        KeyCode::Tab => termnix::KeyCode::Tab,
        KeyCode::BackTab => {
            modifiers = modifiers.shift();
            termnix::KeyCode::Tab
        }
        KeyCode::Backspace => termnix::KeyCode::Backspace,
        KeyCode::Escape => termnix::KeyCode::Escape,
        KeyCode::Up => termnix::KeyCode::Up,
        KeyCode::Down => termnix::KeyCode::Down,
        KeyCode::Left => termnix::KeyCode::Left,
        KeyCode::Right => termnix::KeyCode::Right,
        KeyCode::Home => termnix::KeyCode::Home,
        KeyCode::End => termnix::KeyCode::End,
        KeyCode::PageUp => termnix::KeyCode::PageUp,
        KeyCode::PageDown => termnix::KeyCode::PageDown,
        KeyCode::Insert => termnix::KeyCode::Insert,
        KeyCode::Delete => termnix::KeyCode::Delete,
        KeyCode::F(n) => termnix::KeyCode::Function(n),
    };

    termnix::KeyEvent { code, modifiers }
}

/// Converts a decoded `tuinix` mouse kind into the `termnix` event for it.
///
/// `held` is the button tumu believes is down, which a drag has to be told:
/// the host's [`tuinix::MouseInputKind::Drag`] does not name it. `None` there
/// means the move cannot be a drag -- no press was forwarded -- so it is sent as
/// a bare move. The wheel is spelled in the child as a *press* of a wheel button,
/// because that is what the mouse protocols carry it as and what the child's
/// parser expects; a release for it is never sent, which is why the core does not
/// track one.
///
/// Returns `None` for a kind the child can have no report for. Nothing in
/// `tuinix`'s enumeration is like that today -- every kind maps -- but the
/// signature says so rather than pretending otherwise, so a kind added later is
/// a compile error here instead of a silently dropped report.
fn termnix_mouse_kind(
    kind: tuinix::MouseInputKind,
    held: Option<tuinix::MouseInputKind>,
) -> Option<termnix::MouseEventKind> {
    use termnix::{MouseButton, MouseEventKind};
    Some(match kind {
        tuinix::MouseInputKind::LeftPress => MouseEventKind::Press(MouseButton::Left),
        tuinix::MouseInputKind::LeftRelease => MouseEventKind::Release(MouseButton::Left),
        tuinix::MouseInputKind::MiddlePress => MouseEventKind::Press(MouseButton::Middle),
        tuinix::MouseInputKind::MiddleRelease => MouseEventKind::Release(MouseButton::Middle),
        tuinix::MouseInputKind::RightPress => MouseEventKind::Press(MouseButton::Right),
        tuinix::MouseInputKind::RightRelease => MouseEventKind::Release(MouseButton::Right),
        tuinix::MouseInputKind::ScrollUp => MouseEventKind::Press(MouseButton::WheelUp),
        tuinix::MouseInputKind::ScrollDown => MouseEventKind::Press(MouseButton::WheelDown),
        tuinix::MouseInputKind::Drag => MouseEventKind::Motion {
            button: held.and_then(held_mouse_button),
        },
    })
}

/// Returns the button a held press names, for a drag to carry.
///
/// Only the three real buttons can be held; the wheel cannot (it has no release),
/// and a drag is not a button at all. Anything else answers `None`, which sends
/// the move as a bare move.
fn held_mouse_button(kind: tuinix::MouseInputKind) -> Option<termnix::MouseButton> {
    Some(match kind {
        tuinix::MouseInputKind::LeftPress => termnix::MouseButton::Left,
        tuinix::MouseInputKind::MiddlePress => termnix::MouseButton::Middle,
        tuinix::MouseInputKind::RightPress => termnix::MouseButton::Right,
        _ => return None,
    })
}

/// Owns the terminal edge and drives the core until every session is gone.
pub struct App {
    /// The terminal driver.
    ///
    /// Nothing hands the terminal over any more: an editor is a sheet's child
    /// like any other, so the driver lives as long as the app does and raw mode
    /// is entered once, at startup.
    driver: tuinix::TerminalDriver,
    decoder: tuinix::InputDecoder,
    previous: Option<tuinix::Frame>,
    shell: Recipe,
    editor: EditorCommand,
    /// The recipe `prefix d` runs in its sheet: the diff browser.
    diff: Recipe,
    /// The recipe `prefix s` runs in its sheet: the grep browser.
    grep: Recipe,
    /// Where the files an editor sheet opens are written.
    ///
    /// The core names a bare file name (see
    /// [`SCROLLBACK_FILE_PREFIX`](tumu::SCROLLBACK_FILE_PREFIX)); this is the
    /// directory the edge puts it in. Only the edge touches the file system, so
    /// only the edge knows where the directory is.
    editor_dir: PathBuf,
    /// The file each editor session was opened on, so it can be removed when the
    /// editor exits.
    ///
    /// The key is the *session*, not the sheet: by the time the child is reaped
    /// the sheet that hosted it is being closed, so the sheet is no longer a
    /// handle on the file. The map is the edge's half of the editor's lifetime.
    editor_files: HashMap<tumu::TermnixSessionId, PathBuf>,
    state: tumu::State,
    sessions: HashMap<tumu::TermnixSessionId, termnix::Session>,
    next_session_id: std::num::NonZeroU64,
    /// The last text a sheet copied with OSC 52, kept so `prefix y` has
    /// something to paste back.
    ///
    /// The host terminal owns the real clipboard, and OSC 52 has no read that
    /// reliably answers, so the edge mirrors what it forwarded to the host here.
    /// It is the last copy, not a merged history: a paste puts back what was
    /// most recently copied. It is empty until a child asks to copy, which is
    /// when a paste has nothing to do.
    clipboard: Option<Vec<u8>>,
    /// How much scrollback each session may retain.
    ///
    /// `termnix` bounds nothing on its own, so this is where the bound is
    /// applied: a session that appended a history line is trimmed to it. It
    /// comes from the binary's arguments and never changes while tumu runs.
    scrollback: tumu::ScrollbackLimit,
    dirty: bool,
    exit: bool,
}

impl App {
    /// Takes over the terminal and prepares to run `shell` in every sheet.
    ///
    /// `scrollback` is how much history each session is allowed to keep; it is
    /// the bound the edge applies as sessions run, since `termnix` applies
    /// none itself.
    ///
    /// `editor_dir` is where an editor sheet's file is written. It is made up
    /// front, before any sheet can ask for an editor, so the write cannot fail
    /// on a missing directory.
    pub fn new(
        state: tumu::State,
        shell: Recipe,
        editor: EditorCommand,
        diff: Recipe,
        grep: Recipe,
        scrollback: tumu::ScrollbackLimit,
        editor_dir: PathBuf,
    ) -> std::io::Result<Self> {
        std::fs::create_dir_all(&editor_dir)?;
        let driver = take_terminal()?;
        let mut app = Self {
            driver,
            decoder: tuinix::InputDecoder::new(),
            previous: None,
            shell,
            editor,
            diff,
            grep,
            editor_dir,
            editor_files: HashMap::new(),
            state,
            sessions: HashMap::new(),
            next_session_id: std::num::NonZeroU64::MIN,
            clipboard: None,
            scrollback,
            dirty: true,
            exit: false,
        };
        app.driver_mut().enable_mouse_reporting()?;
        // The startup size arrives as a resize, so the first sheet is spawned
        // by the same path a later rotation takes.
        let size = app.driver().size();
        app.report_resize(size)?;
        Ok(app)
    }

    /// The terminal driver.
    fn driver(&self) -> &tuinix::TerminalDriver {
        &self.driver
    }

    /// The terminal driver, mutably.
    fn driver_mut(&mut self) -> &mut tuinix::TerminalDriver {
        &mut self.driver
    }

    /// Runs the poll loop until the core asks to leave, no session is left, and
    /// no error window is up.
    ///
    /// A `quit` command sets [`App::exit`]; the loop also stops on its own when
    /// the last session goes, so a stack the user emptied still returns.
    ///
    /// It does *not* stop while an error window is up, even with no session
    /// left: a program that fails to launch before any sheet is up -- a missing
    /// shell -- would otherwise take tumu down without ever showing the reason.
    /// The window asks for one key, and the loop stays for it.
    pub fn run(&mut self) -> std::io::Result<()> {
        while !self.exit && !(self.sessions.is_empty() && self.state.error.is_none()) {
            self.drain_sessions()?;
            if self.dirty {
                self.render()?;
            }
            self.poll_once()?;
        }
        Ok(())
    }

    /// Drains every session's pending work without blocking.
    ///
    /// This must run before `poll` blocks: a session with internal work that
    /// produces no readiness edge would otherwise leave the loop waiting while
    /// there is something to do. A session that became ready is pumped here
    /// too, and it has to be pumped *unconditionally*: `needs_pump` is false
    /// right after a read hit `WouldBlock`, so gating the first pump on it
    /// would skip the read entirely and leave the fd readable, spinning `poll`
    /// at full speed. The unconditional pump clears that flag and reads what
    /// arrived; the `while needs_pump` drain then finishes any internal work
    /// left over.
    fn drain_sessions(&mut self) -> std::io::Result<()> {
        let ids: Vec<tumu::TermnixSessionId> = self.sessions.keys().copied().collect();
        // Copied out before any session is borrowed: the bound is applied while
        // a session is borrowed mutably out of `self.sessions`, and reading it
        // from `self` there would be a second borrow of the same value.
        let limit = self.scrollback;
        for id in ids {
            let Some(session) = self.sessions.get_mut(&id) else {
                continue;
            };
            loop {
                match session.pump_io(termnix::PumpBudget::default()) {
                    Ok(()) => {}
                    // The child is gone; stop draining this session and let
                    // `reap_sessions` observe the exit and close the sheet.
                    Err(err) if is_child_gone(&err) => break,
                    Err(err) => return Err(err),
                }
                if !session.needs_pump() {
                    break;
                }
            }
            // The pump queues what the child did; draining the queue is how
            // the frame learns whether it has to repaint. This is the event
            // side of the edge: `ScreenUpdated` and `TerminalReset` both mean
            // the visible grid may have moved, which is what dirties a sheet.
            // `TitleUpdated` is the one other event the frame reacts to: the
            // title is shown in the sheet's title row, so it is read off the
            // session and handed to the core. A clipboard write
            // (`RequestReceived` with `SetClipboard`) is acted on here too:
            // the text is forwarded to the host clipboard and remembered for
            // `prefix y`. The remaining events (a retained line, a hyperlink,
            // the other requests) do not change what this frame shows, so they
            // are dropped for now.
            //
            // The title is copied out while the session is borrowed and the
            // borrow is released before `state.update` runs: the core has no
            // access to `self.sessions`, and the borrow of `session` would
            // otherwise cover the call.
            //
            // A clipboard write is handled the same way for a different reason:
            // carrying it out touches `self.driver` and `self.clipboard`, both
            // of which would clash with the borrow of `session`. The last write
            // in this drain wins, since each one replaces the clipboard rather
            // than appending to it.
            let mut title: Option<String> = None;
            let mut clipboard: Option<Vec<u8>> = None;
            // A history line was appended, so the session now holds more
            // scrollback than the bound allows and has to be trimmed. The
            // trim is a no-op while under the bound, so it is only worth a
            // call when an append actually happened; every other event leaves
            // the retained history untouched.
            let mut trim = false;
            while let Some(event) = session.dequeue_event() {
                match event {
                    termnix::Event::ScreenUpdated | termnix::Event::TerminalReset => {
                        self.dirty = true;
                    }
                    // `termnix` bounds no session's scrollback on its own: the
                    // history grows until the caller trims it. An append is the
                    // one event that moves the session over the bound, so it is
                    // the one that asks for the trim. Whether the line is still
                    // over the bound decides nothing here -- the trim checks
                    // both limits and removes nothing when they hold.
                    termnix::Event::ScrollbackLineAppended => {
                        trim = true;
                    }
                    // Several title changes since the last drain merge into
                    // one event, so the current title is read rather than a
                    // payload carried on the event.
                    termnix::Event::TitleUpdated => {
                        title = Some(session.terminal_state().title().to_owned());
                    }
                    // OSC 52: the child asked the terminal to change a
                    // selection. termnix owns no clipboard, so it is the edge
                    // that forwards the text to the host terminal and keeps a
                    // copy for `prefix y`. `append` and `selection` are not
                    // acted on -- this PoC mirrors the last write into the one
                    // host clipboard -- so only the payload is taken.
                    termnix::Event::RequestReceived(termnix::ChildRequest::SetClipboard {
                        text,
                        ..
                    }) => {
                        clipboard = Some(text);
                    }
                    _ => {}
                }
            }
            // The bound is applied once the queue is drained, so a single trim
            // covers every line that arrived in the drain, however many events
            // merged into the run. It runs here, before the borrows of `self`
            // below, because it is the last use of `session`: the title and
            // clipboard handling that follows read from `self`, which the
            // mutable borrow of `self.sessions` would otherwise reject.
            if trim {
                session.trim_scrollback(limit.lines(), limit.cells());
            }
            if let Some(text) = clipboard {
                self.set_clipboard(&text);
            }
            if let Some(title) = title
                && let Some(index) = self.index_for_session(id)
            {
                let actions = self.update_state(tumu::Event::TitleChanged { index, title });
                self.dispatch(actions)?;
                self.dirty = true;
            }
        }
        // A child can start or stop asking for the mouse at any moment -- a
        // sheet runs a pager, the pager exits -- and the mode change arrives as
        // ordinary screen output, not as an event of its own. The ask is read
        // back from the session once per drain, the same way the title is: the
        // state holds the last answer and the compare is what makes this cheap
        // when nothing moved.
        self.settle_focus();
        self.reap_sessions()
    }

    /// Drops sessions whose child has exited and closes their sheets.
    ///
    /// The child's exit is observed with [`Session::try_wait()`], which reaps
    /// it without blocking. A session is dropped as soon as the child is reaped,
    /// so closing the shell closes the sheet and, when it was the last one, ends
    /// the loop. The session's last output is not chased before the drop: the
    /// sheet is going away, so whatever was still in the PTY would be painted
    /// and immediately thrown away by the next frame.
    fn reap_sessions(&mut self) -> std::io::Result<()> {
        let ids: Vec<tumu::TermnixSessionId> = self.sessions.keys().copied().collect();
        for id in ids {
            let exited = match self.sessions.get_mut(&id) {
                Some(session) => session.try_wait()?.is_some(),
                None => continue,
            };
            if !exited {
                continue;
            }
            self.sessions.remove(&id);
            // The editor's temp file, if this session was one, goes with the
            // session: nothing else knows the path, and the file is only ever
            // read by the child that just exited. A failed removal is reported
            // and swallowed, since the sheet still has to close.
            if let Some(path) = self.editor_files.remove(&id)
                && let Err(err) = std::fs::remove_file(&path)
            {
                eprintln!("tumu: editor file {}: {err}", path.display());
            }
            if let Some(sheet_id) = self.sheet_for_session(id) {
                let actions = self.update_state(tumu::Event::SessionExited(sheet_id));
                self.dispatch(actions)?;
            }
            self.dirty = true;
        }
        Ok(())
    }

    /// Returns the id of the sheet hosting `session`, if any.
    fn sheet_for_session(&self, session: tumu::TermnixSessionId) -> Option<tumu::SheetId> {
        self.state
            .stack
            .sheets()
            .iter()
            .find(|(_, sheet)| sheet.session == Some(session))
            .map(|(id, _)| *id)
    }

    /// Returns the stack index of the sheet hosting `session`, if any.
    ///
    /// A title is delivered by index, like every other core event, and the
    /// index is derived from the live sessions here: the core holds the sheet
    /// that names the session, not the session itself.
    fn index_for_session(&self, session: tumu::TermnixSessionId) -> Option<usize> {
        self.state
            .stack
            .sheets()
            .iter()
            .position(|(_, sheet)| sheet.session == Some(session))
    }

    /// Blocks once for readiness, then handles what became ready.
    ///
    /// The poll set is rebuilt from live interests each round: a session that
    /// has queued output asks for `POLLOUT`, and one that is spent asks for
    /// nothing at all. A session whose child has not been reaped also offers
    /// its exit fd ([`Session::exit_source`]), and the wait wakes on the exit
    /// itself rather than on a clock. A lone `ESC` shortens the wait to
    /// [`ESCAPE_TIMEOUT_MS`] so Escape is not held until the next key.
    fn poll_once(&mut self) -> std::io::Result<()> {
        let mut fds = vec![self.input_poll_fd(), self.resize_poll_fd()];
        let mut interests = vec![Interest::Input, Interest::Resize];
        let mut awaiting_exit = false;
        let ids: Vec<tumu::TermnixSessionId> = self.sessions.keys().copied().collect();
        for id in ids {
            let Some(session) = self.sessions.get(&id) else {
                continue;
            };
            let exit = session.exit_source();
            // The child is gone and nothing has reaped it yet. Where a `pidfd`
            // exists the wait wakes on the exit; without one the timeout has to
            // bring the loop back to `reap_sessions`.
            if exit.is_none() && session.status() != termnix::SessionStatus::Reaped {
                awaiting_exit = true;
            }
            if let Some(fd) = session.fd() {
                let wanted = session.interests();
                let mut events = 0;
                if wanted.readable {
                    events |= libc::POLLIN;
                }
                if wanted.writable {
                    events |= libc::POLLOUT;
                }
                if events != 0 {
                    fds.push(libc::pollfd {
                        fd,
                        events,
                        revents: 0,
                    });
                    interests.push(Interest::Session(id));
                }
            }
            if let Some(exit) = exit {
                fds.push(libc::pollfd {
                    fd: exit,
                    events: libc::POLLIN,
                    revents: 0,
                });
                interests.push(Interest::SessionExit(id));
            }
        }

        let timeout = if self.decoder.has_uncommitted_escape() {
            ESCAPE_TIMEOUT_MS
        } else if awaiting_exit {
            EXIT_POLL_TIMEOUT_MS
        } else {
            -1
        };
        let ready = poll_fds(&mut fds, timeout);
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            // `poll` is never restarted by `SA_RESTART`, so a SIGWINCH makes it
            // return `EINTR`. The handler already wrote to the signal pipe, so
            // retrying reports the resize as readable.
            if err.kind() == std::io::ErrorKind::Interrupted {
                return Ok(());
            }
            return Err(err);
        }

        // `ready == 0` means the wait elapsed with no data: the lone `ESC` is
        // the Escape key, not the start of a sequence. Committing it here and
        // re-reading is the only place a clock affects the core, and it reaches
        // the core only as an ordinary key event.
        if ready == 0 && self.decoder.has_uncommitted_escape() {
            self.decoder.commit_escape();
            self.drain_decoder()?;
            return Ok(());
        }

        for (index, pfd) in fds.iter().enumerate() {
            if pfd.revents == 0 {
                continue;
            }
            // A hangup with nothing to read is the child going away. Mark the
            // frame dirty and let `reap_sessions` on the next round close the
            // sheet; there is no byte left to consume.
            if pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0
                && pfd.revents & libc::POLLIN == 0
            {
                self.dirty = true;
                continue;
            }
            match interests.get(index) {
                Some(Interest::Input) => self.read_input()?,
                Some(Interest::Resize) => self.handle_resize()?,
                // A ready session is pumped at the top of the next round by
                // `drain_sessions`, which dirties the frame when the pump
                // changes what a sheet shows. Nothing is read here, so the
                // readiness edge is left for that pump to consume.
                Some(Interest::Session(_)) => {}
                // The exit fd is readable once the child has exited; like a
                // ready session, the readiness edge is left for the next
                // round, where `reap_sessions` observes the exit with
                // `try_wait` and drops the session.
                Some(Interest::SessionExit(_)) => {}
                None => {}
            }
        }
        Ok(())
    }

    /// Reads whatever terminal input is available and feeds the decoder.
    fn read_input(&mut self) -> std::io::Result<()> {
        let mut raw = [0u8; 1024];
        loop {
            match self.driver_mut().read(&mut raw) {
                Ok(0) => break,
                Ok(n) => {
                    self.decoder.feed(&raw[..n]);
                    self.drain_decoder()?;
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => break,
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    /// Pulls every complete input out of the decoder and feeds the core.
    fn drain_decoder(&mut self) -> std::io::Result<()> {
        while let Some(input) = self.decoder.next() {
            self.handle_input(input)?;
        }
        Ok(())
    }

    /// Applies a terminal resize: refreshes the cached size and tells the core.
    fn handle_resize(&mut self) -> std::io::Result<()> {
        self.driver_mut().handle_resize_signal()?;
        let size = self.driver().size();
        self.report_resize(size)
    }

    /// The poll fd for terminal input, tagged as [`Interest::Input`].
    fn input_poll_fd(&self) -> libc::pollfd {
        libc::pollfd {
            fd: self.driver().input_fd(),
            events: libc::POLLIN,
            revents: 0,
        }
    }

    /// The poll fd for resize signals, tagged as [`Interest::Resize`].
    fn resize_poll_fd(&self) -> libc::pollfd {
        libc::pollfd {
            fd: self.driver().resize_signal_fd(),
            events: libc::POLLIN,
            revents: 0,
        }
    }

    /// Turns one decoded input into core actions and carries them out.
    ///
    /// Keys and mouse reports reach the core; a paste and an undecodable
    /// sequence are dropped where they arrive. Forwarding a paste is a later
    /// change; until then the decoder must still be drained, or a lone escape
    /// would never commit.
    fn handle_input(&mut self, input: tuinix::Input) -> std::io::Result<()> {
        match input {
            tuinix::Input::Key(key) => {
                let actions = self.update_state(tumu::Event::Key(key));
                self.dispatch(actions)?;
            }
            tuinix::Input::Mouse(mouse) => {
                self.settle_ask_under_press(mouse);
                let actions = self.update_state(tumu::Event::Mouse(mouse));
                self.dispatch(actions)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Reports a display size to the core and carries out what it returns.
    fn report_resize(&mut self, size: tuinix::Size) -> std::io::Result<()> {
        let actions = self.update_state(tumu::Event::Resize(size));
        self.dispatch(actions)
    }

    /// Feeds one event to the core and returns the actions it answered with.
    ///
    /// The core takes nothing but the event: everything an action needs beyond
    /// the model -- a session's scrollback, its grid -- is read by the edge,
    /// which is the side that holds the sessions. So there is no second
    /// argument to thread through, and no borrow of the app to split.
    ///
    /// The focus the event may have moved is settled here, once, rather than at
    /// every caller: a key, a click, a sheet closing and a child exiting all move
    /// the focus, and all of them go through this one door.
    fn update_state(&mut self, event: tumu::Event) -> Vec<tumu::Action> {
        let actions = self.state.update(event);
        self.settle_focus();
        actions
    }

    /// Tells the core what the focus now means for the session it is on.
    ///
    /// One thing follows the focus and is not in the model: whether the focused
    /// sheet's child wants the mouse. The core cannot read a session, so the edge
    /// compares what the session actually asks for against what the state already
    /// says and reports a change as [`Event::MouseWanted`](tumu::Event::MouseWanted).
    ///
    /// A child's ask is read from `termnix`'s modes, so nothing has to be
    /// tracked by hand: a sheet runs `less`, the modes change, and the next pass
    /// carries it. `termnix` keeps the mode itself and sends no event for it, so
    /// the pass runs after every drain as well as after every event -- a pager
    /// starting is screen output, not an event of its own.
    ///
    /// Reporting itself stays tumu's for now, so what this changes is what the
    /// state *records*; the handover that would act on it is the next step.
    fn settle_focus(&mut self) {
        let wanted = self.focused_session_wants_mouse();
        if wanted != self.state.mouse_wanted() {
            self.state.update(tumu::Event::MouseWanted(wanted));
        }
    }

    /// Returns whether the focused sheet's child is asking for the mouse.
    ///
    /// The ask is the session's own mouse-reporting mode, which `termnix` keeps
    /// as the child set it. A focused sheet with no session -- one whose child has
    /// not started or has gone -- has nothing to ask, so it answers `false`.
    fn focused_session_wants_mouse(&self) -> bool {
        let Some(index) = self.state.focused_index() else {
            return false;
        };
        self.session_wants_mouse(index)
    }

    /// Returns whether the child of the sheet at `index` is asking for the mouse.
    ///
    /// The same ask as [`focused_session_wants_mouse`](App::focused_session_wants_mouse)
    /// for the sheet the focus is not on: a sheet with no session, or one whose
    /// child has not started or has gone, has nothing to ask and answers
    /// `false`.
    fn session_wants_mouse(&self, index: usize) -> bool {
        let Some(id) = self.session_at(index) else {
            return false;
        };
        self.sessions
            .get(&id)
            .is_some_and(|session| session.terminal_state().modes().mouse.is_active())
    }

    /// Tells the core the ask of the sheet a left press is about to focus.
    ///
    /// The core decides whether the click that moves the focus is also a
    /// report for the child it moved to, and it can only read that ask from
    /// `mouse_wanted` -- which, after the focus has moved, is the new sheet's
    /// ask. The state's bit is settled for the *focused* sheet after every
    /// event, so a press that would focus a different sheet needs that sheet's
    /// ask settled into the bit first, and the edge is the side that can read
    /// it. A press that lands on the focused sheet, or outside every sheet,
    /// needs nothing: the bit is already the focused sheet's ask, and nothing
    /// is there to move to.
    ///
    /// Only a left press can move the focus, so only it looks ahead; settling
    /// the bit for a wheel or a drag would mis-route the report, since the
    /// routing above the focus branch reads the bit as the focused sheet's
    /// ask.
    fn settle_ask_under_press(&mut self, mouse: tuinix::MouseInput) {
        if mouse.kind != tuinix::MouseInputKind::LeftPress {
            return;
        }
        let Some(index) = self.state.sheet_at(mouse.position) else {
            return;
        };
        if Some(index) == self.state.focused_index() {
            return;
        }
        let wanted = self.session_wants_mouse(index);
        if wanted != self.state.mouse_wanted() {
            self.state.update(tumu::Event::MouseWanted(wanted));
        }
    }

    /// Carries out a batch of core actions.
    ///
    /// Every action that changes what a sheet shows marks the frame dirty, so
    /// one pass over a batch repaints once rather than per action.
    fn dispatch(&mut self, actions: Vec<tumu::Action>) -> std::io::Result<()> {
        for action in actions {
            match action {
                tumu::Action::SpawnSession {
                    index,
                    program,
                    cwd_from,
                } => {
                    // A spawn that fails must not end the run: a missing editor
                    // or an uninstalled tool is the user's to fix, not a reason
                    // to lose the sheets already up. The failure is reported to
                    // the core instead, which closes the sheet that could not
                    // start and shows the message in the error window. A spawn
                    // that the region could not host is not a failure and is a
                    // silent no-op (see `spawn_session`).
                    if let Err(err) = self.spawn_session(index, program, cwd_from) {
                        let actions = self.update_state(tumu::Event::SessionFailed {
                            index,
                            message: err,
                        });
                        self.dispatch(actions)?;
                    }
                }
                tumu::Action::ResizeSession { index, size } => {
                    self.resize_session(index, size);
                }
                tumu::Action::CloseSession { session } => self.close_session(session),
                tumu::Action::SendToFocused { index, key } => self.send_to_focused(index, key),
                tumu::Action::SendMouseToFocused { index, mouse, held } => {
                    self.send_mouse_to_focused(index, mouse, held)
                }
                tumu::Action::OpenEditor { index, session } => self.open_editor(index, session),
                tumu::Action::PasteClipboard { index } => self.paste_clipboard(index),
                tumu::Action::PrefixPending => {}
                tumu::Action::Exit => self.exit = true,
            }
        }
        self.dirty = true;
        Ok(())
    }

    /// Spawns a session for the sheet at `index` and attaches it.
    ///
    /// The PTY is sized to the sheet's *content* region, the rows before the
    /// border, so the border line never costs the child a row it cannot use.
    ///
    /// What runs is the action's [`Program`](tumu::Program): the shell, or the
    /// editor on a file the core named (and which
    /// [`open_editor`](App::open_editor) has just written). The two share the
    /// whole of this: a session is a session, and which child it is makes no
    /// difference to how it is sized, attached, or painted.
    ///
    /// `cwd_from` is the session whose current directory the new child should
    /// start in, as the core resolved it (see
    /// [`SpawnSession::cwd_from`](tumu::Action::SpawnSession)). The directory is
    /// read here, from the running child, and kept only for the spawn: the child
    /// owns its own location from then on and tumu never reads it again.
    ///
    /// A spawn that fails is reported rather than raised, as a message naming
    /// the program that would not start and the cause. It is a `String` and not
    /// the `io::Error` because that is what the error window shows: the error has
    /// been resolved into something a reader can act on -- *which* program, and
    /// *why* -- and the core only has to draw it.
    fn spawn_session(
        &mut self,
        index: usize,
        program: tumu::Program,
        cwd_from: Option<tumu::TermnixSessionId>,
    ) -> Result<(), String> {
        // A sheet whose region cannot host a child is not a failure: the region
        // is a consequence of the layout, which fixes itself on the next resize,
        // so there is nothing to report and nothing to close. The sheet simply
        // stays empty, exactly as a sheet too small to spawn into has always
        // been.
        let Some(region) = self.state.content_region_of(index) else {
            return Ok(());
        };
        let Some(size) = tumu::terminal_size_to_cell_size(region.size) else {
            return Ok(());
        };
        let cwd = self.sheet_cwd(cwd_from);
        // The editor's file is named by the core and placed by this edge: the
        // one join that turns the name into the path the child is handed, and
        // the path the file is removed by later.
        let mut editor_path = None;
        // The program the sheet would run, resolved to the path behind it, so a
        // failure can name it. `Program` is a *role* -- see `tumu::Program` -- so
        // the path is only known here, where the recipe is chosen.
        let name;
        let mut command = match &program {
            tumu::Program::Shell => {
                name = self.shell.program().display().to_string();
                self.shell.command()
            }
            tumu::Program::Editor { name: file } => {
                let path = self.editor_dir.join(file);
                editor_path = Some(path.clone());
                name = self.editor.program().display().to_string();
                self.editor.command(&path)
            }
            // The tool sheets are plain recipes, like the shell: nothing about
            // the sheet is derived from the tool, so the command is the recipe
            // as it stands.
            tumu::Program::Diff => {
                name = self.diff.program().display().to_string();
                self.diff.command()
            }
            tumu::Program::Grep => {
                name = self.grep.program().display().to_string();
                self.grep.command()
            }
        };
        if let Some(dir) = &cwd {
            command.current_dir(dir);
        }
        let session = match termnix::Session::new(&mut command, size) {
            Ok(session) => session,
            Err(err) => {
                let message = format!("failed to start {name:?}: {err}");
                // A failure to remove the editor's file is not this sheet's
                // problem, so it is only noted. The file was written by the core
                // naming it, before the spawn that failed, so it is left behind
                // unless it is removed here.
                if let Some(path) = editor_path
                    && let Err(err) = std::fs::remove_file(&path)
                {
                    eprintln!("tumu: editor file {}: {err}", path.display());
                }
                return Err(message);
            }
        };
        let id = tumu::TermnixSessionId::new(self.next_session_id);
        self.next_session_id = std::num::NonZeroU64::new(self.next_session_id.get() + 1)
            .expect("an id past the last used is non-zero");
        if let Some(path) = editor_path {
            // Remembered by session, because the sheet that names it is gone by
            // the time the editor exits and the file has to be removed.
            self.editor_files.insert(id, path);
        }
        self.sessions.insert(id, session);
        self.state.stack.attach_session(index, id);
        self.dirty = true;
        Ok(())
    }

    /// Returns the current directory of the session `from`, to start a child
    /// in.
    ///
    /// A new sheet should open where the user already is, and a shell that has
    /// `cd`-ed knows that place, not tumu. The directory is read out of the
    /// running child through its `/proc` entry: the child is a session leader,
    /// so its pid is its process group id, and `/proc/<pid>/cwd` is a symlink to
    /// where it stands. That read is how a multiplexer inherits a shell's
    /// directory without asking the shell to report it, which it cannot do
    /// without cooperation from whatever runs inside it.
    ///
    /// The session is named, not a sheet index: the index a sheet has when the
    /// new sheet is asked for is not the index it has once the push that adds
    /// the new sheet has moved it. A session outlives every reordering, so the
    /// core hands out the one stable handle there is.
    ///
    /// Every failure is a silent `None`, which means "start the child where
    /// tumu itself is": no session to inherit from (the first sheet of the
    /// run), a session already gone, no `/proc`, or a child that changed
    /// directory between the read and the spawn. A child that starts one
    /// directory off is a smaller surprise than a sheet that refuses to open,
    /// so none of these is an error.
    fn sheet_cwd(&self, from: Option<tumu::TermnixSessionId>) -> Option<PathBuf> {
        let session = self.sessions.get(&from?)?;
        let pid = session.child_pid()?;
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }

    /// Writes the scrollback of `session` to the file an editor sheet opens.
    ///
    /// The core named a bare file name (see [`tumu::SCROLLBACK_FILE_PREFIX`])
    /// and the edge puts it in [`editor_dir`](App::editor_dir); the two halves
    /// are joined here, which is why the path is not carried on the action. The
    /// write is what makes the file exist before the spawn that reads it, and
    /// the file is removed when the editor exits (see
    /// [`reap_sessions`](App::reap_sessions)).
    ///
    /// Reading the text out of the session is the edge's because only the edge
    /// holds it (see [`scrollback_text`](App::scrollback_text)); the core named
    /// the session and nothing more. A session that is gone writes an empty
    /// file, which reads as "no history" rather than as a refusal.
    ///
    /// A failure to write is reported and swallowed: the editor is still
    /// spawned, on a file that does not exist, which an editor reports in its
    /// own way. That is better than dropping the sheet, which would leave the
    /// layout one sheet out of step with what the user asked for.
    fn open_editor(&mut self, index: usize, session: tumu::TermnixSessionId) {
        let Some(name) = self.editor_file_name(index) else {
            return;
        };
        let text = self.scrollback_text(session).unwrap_or_default();
        if let Err(err) = std::fs::write(self.editor_dir.join(&name), text) {
            eprintln!("tumu: editor file {name}: {err}");
        }
    }

    /// Returns the file name the editor of the sheet at `index` is opened on.
    ///
    /// The name is derived from the sheet's id, which is what makes it unique
    /// for the life of the run: two editor sheets cannot collide, and the name
    /// survives the sheet being reordered. The bare name is the core's half; the
    /// directory is this edge's, added by the caller that touches the disk.
    fn editor_file_name(&self, index: usize) -> Option<String> {
        let (id, _) = self.state.stack.sheets().get(index)?;
        Some(format!("{}-{id}.txt", tumu::SCROLLBACK_FILE_PREFIX))
    }

    /// Sends `key` to the session of the sheet at `index`.
    ///
    /// The core resolved focus to this index before the action was returned, so
    /// the edge just looks the sheet up. `termnix` turns the logical key into
    /// PTY bytes using the child's own terminal modes, which is why the key is
    /// converted here rather than as raw bytes.
    fn send_to_focused(&mut self, index: usize, key: tuinix::KeyInput) {
        let Some(id) = self.session_at(index) else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&id) else {
            return;
        };
        if session
            .enqueue_input(termnix::Input::Key(termnix_key(key)))
            .is_ok()
        {
            self.dirty = true;
        }
        // Push the byte out now rather than leaving it queued. The keys in this
        // batch were already pulled out of the input buffer, so there is no
        // later read whose readiness would flush them; without this the child
        // would sit on the byte until something else woke the loop.
        let _ = session.pump_io(termnix::PumpBudget::default());
    }

    /// Hands a mouse report on to the session of the sheet at `index`.
    ///
    /// The core decided the report is the focused sheet's child's; this is where
    /// the coordinates are moved into that child's own grid. The two facts the
    /// move needs are the sheet's region and the size the session's grid actually
    /// is: the region says where the sheet sits on the screen and where inside it
    /// the content starts, and the grid -- read from the session, not derived
    /// again -- says how far the child's coordinates go. Reading the grid from
    /// the session is what keeps the clamp honest when the spawn was skipped for
    /// a region too small to host one.
    ///
    /// The report is re-encoded by `termnix` from the child's own modes, exactly
    /// as a key is: the child may have asked for SGR or for the older byte form,
    /// and only the session knows which. The bytes are pushed out immediately for
    /// the same reason a forwarded key's are: the report was already pulled out
    /// of the input buffer, so no later read's readiness would flush it.
    fn send_mouse_to_focused(
        &mut self,
        index: usize,
        mouse: tuinix::MouseInput,
        held: Option<tuinix::MouseInputKind>,
    ) {
        let Some(id) = self.session_at(index) else {
            return;
        };
        let Some(region) = self.state.region_of(index) else {
            return;
        };
        let orientation = self.state.orientation();
        let origin = tumu::sheet_content_origin(orientation);
        let Some(session) = self.sessions.get_mut(&id) else {
            return;
        };
        let grid = session.terminal_state().size();
        let position = tumu::screen_position_to_grid(mouse.position, region, origin, grid);
        let Some(kind) = termnix_mouse_kind(mouse.kind, held) else {
            return;
        };
        let mut modifiers = termnix::Modifiers::new();
        if mouse.ctrl {
            modifiers = modifiers.ctrl();
        }
        if mouse.alt {
            modifiers = modifiers.alt();
        }
        if mouse.shift {
            modifiers = modifiers.shift();
        }
        let event = termnix::MouseEvent {
            kind,
            position,
            modifiers,
        };
        if session.enqueue_input(termnix::Input::Mouse(event)).is_ok() {
            self.dirty = true;
        }
        let _ = session.pump_io(termnix::PumpBudget::default());
    }

    /// Forwards a copied text to the host terminal's clipboard and remembers it.
    ///
    /// The bytes came from the child's OSC 52 and are not required to be valid
    /// UTF-8, but the host write takes a `&str`; a copy is expected to be text,
    /// so a non-UTF-8 payload is lossily decoded rather than dropped. The host
    /// write is best-effort -- OSC 52 has no reply -- so a terminal that ignores
    /// it, or has none behind it, is indistinguishable from one that accepts it;
    /// the failure is swallowed. The remembered copy is the raw bytes, so
    /// `prefix y` pastes back exactly what the child asked to copy, whatever the
    /// host made of it.
    fn set_clipboard(&mut self, text: &[u8]) {
        let lossy = String::from_utf8_lossy(text);
        // The driver is present except while an editor owns the terminal, and an
        // editor is only launched from a key the loop is not in the middle of
        // draining, so the driver is here to take the write.
        let _ = self.driver_mut().set_clipboard(&lossy);
        self.clipboard = Some(text.to_vec());
    }

    /// Pastes the remembered clipboard into the session of the sheet at `index`.
    ///
    /// The bytes are enqueued as [`termnix::Input::Paste`], so `termnix` wraps
    /// them in the bracketed-paste markers exactly when the child asked for
    /// them. Nothing is pasted when no child has copied yet: there is no
    /// clipboard to put back. A sheet with no session has nowhere to receive the
    /// paste, so it is left alone.
    fn paste_clipboard(&mut self, index: usize) {
        let Some(text) = self.clipboard.clone() else {
            return;
        };
        let Some(id) = self.session_at(index) else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&id) else {
            return;
        };
        if session.enqueue_input(termnix::Input::Paste(&text)).is_ok() {
            self.dirty = true;
        }
        // Flush the paste now, for the same reason a forwarded key is: the
        // bytes were pulled out of the input buffer by the key that named this
        // action, and no later read's readiness would push them out.
        let _ = session.pump_io(termnix::PumpBudget::default());
    }

    /// Resizes the session hosted by the sheet at `index`.
    fn resize_session(&mut self, index: usize, size: termnix::Size) {
        let Some(id) = self.session_at(index) else {
            return;
        };
        if let Some(session) = self.sessions.get_mut(&id)
            && session.resize(size).is_ok()
        {
            self.dirty = true;
        }
    }

    /// Closes the session with this id.
    ///
    /// The session is named by id, not by the index of a sheet: the core has
    /// already removed the sheet from the stack, so an index would name whatever
    /// sheet shifted into the gap.
    fn close_session(&mut self, session: tumu::TermnixSessionId) {
        self.sessions.remove(&session);
        self.dirty = true;
    }

    /// Returns the session id attached to the sheet at `index`.
    fn session_at(&self, index: usize) -> Option<tumu::TermnixSessionId> {
        self.state
            .stack
            .sheets()
            .get(index)
            .and_then(|(_, sheet)| sheet.session)
    }

    /// Renders the state and writes only what changed to the terminal.
    ///
    /// The core draws the whole screen -- each visible sheet is a frame of its
    /// own, composed into the screen -- and the grids it draws under each border
    /// come from the sessions, which the core does not hold. So the edge walks
    /// the stack once and collects one grid per sheet (see
    /// [`sheet_grids`](App::sheet_grids)), in the order the core will ask for
    /// them, and hands the collection over.
    fn render(&mut self) -> std::io::Result<()> {
        let grids = self.sheet_grids();
        let frame = tumu::frame(&self.state, &grids);
        let cursor = self.focused_cursor();
        let out = frame.render(self.previous.as_ref(), cursor);
        self.driver_mut().write_all(&out)?;
        self.driver_mut().flush()?;
        self.previous = Some(frame);
        self.dirty = false;
        Ok(())
    }

    /// Returns the terminal cursor for the focused sheet, if its session
    /// reports one and it is inside the sheet's content region.
    ///
    /// The cursor is the session's own position moved into the sheet's content
    /// frame, which sits one row below the sheet's origin for the title, and
    /// then into the screen at the sheet's region. A hidden cursor (`?25l`), or
    /// one outside the content region, is not shown: the content region is what
    /// the session owns, and drawing a cursor outside it would land on the title
    /// or another sheet. The `+ 1` is that title row.
    fn focused_cursor(&self) -> Option<tuinix::Position> {
        let index = self.state.focused_index()?;
        let region = self.state.region_of(index)?;
        let content = self.state.content_region_of(index)?;
        let content_size = content.size;
        let content_origin = tuinix::Position {
            row: content.position.row - region.position.row,
            col: content.position.col - region.position.col,
        };
        let session_id = self.session_at(index)?;
        let session = self.sessions.get(&session_id)?;
        let terminal = session.terminal_state();
        if !terminal.modes().cursor_visible {
            return None;
        }
        let cursor = terminal.cursor();
        // The cursor is in visible-grid coordinates, but the region shows a
        // bottom-aligned window onto history-then-grid (see `grid_of`). The same
        // window `grid_of` builds decides where the cursor lands: it moves down
        // by the history rows shown in front of the grid, and up by any visible
        // rows cut off the top. A row is only shown when it survives that
        // window, so a cursor on a row that scrolled off is not drawn.
        let window = ContentWindow::of(content_size.rows, terminal.rows().count());
        let row = i64::from(cursor.row) + window.painted_offset();
        let row = usize::try_from(row).ok()?;
        if row >= content_size.rows || usize::from(cursor.col) >= content_size.cols {
            return None;
        }
        Some(tuinix::Position {
            row: region.position.row + content_origin.row + row,
            col: region.position.col + content_origin.col + usize::from(cursor.col),
        })
    }

    /// Returns the grid the session shows, ready to be painted.
    ///
    /// A session that is not in the table has no grid: it was just closed, and
    /// the sheet that hosted it is being reaped.
    ///
    /// The rows are collected into a `Vec`, because
    /// [`Session`](termnix::Session) exposes its rows as an *iterator* of
    /// borrowed slices rather than a slice. The cells are still borrowed, so the
    /// grid is cheap and the session's memory is never copied; the `Vec` is
    /// rebuilt per frame, which is fine at this size.
    ///
    /// `content_rows` is how many lines the sheet's content region has. The
    /// session's visible grid rarely matches that exactly: a shrink changes the
    /// region without shrinking the grid in step, because a session that received
    /// bytes keeps its height until its child repaints at the new size. So the
    /// region is a bottom-aligned window onto history-then-grid (see
    /// [`ContentWindow`]): when the grid is taller than the region the newest
    /// `content_rows` grid rows are shown, and when the grid is shorter the tail
    /// of the scrollback fills the space above it. Anchoring to the bottom this
    /// way is what keeps a row that scrolled out of the grid -- rather than
    /// leaving the region blank -- while never showing an older row over a newer
    /// one.
    fn grid_of(
        &self,
        id: tumu::TermnixSessionId,
        content_rows: usize,
    ) -> Option<tumu::SheetGrid<'_>> {
        let session = self.sessions.get(&id)?;
        let terminal = session.terminal_state();

        let visible: Vec<&[termnix::Cell]> = terminal.rows().collect();
        let window = ContentWindow::of(content_rows, visible.len());

        // A bottom-aligned window onto history-then-grid: as much of the tail of
        // the scrollback as fits in front, then the visible rows the window
        // keeps. Either `history_rows` or `visible_from` is zero, never both.
        // The window asks for `history_rows` scrollback rows, but the session may
        // not hold that many: a region taller than the grid *and* the whole
        // history together still has empty lines at the top, which is drawn as
        // blank rather than filled. So the tail taken is the smaller of what the
        // window wants and what the history has -- taking `history_rows` from a
        // shorter history would be the subtraction that overflows.
        let history = terminal.scrollback_lines();
        let taken = window.history_rows.min(history.len());
        let mut rows: Vec<&[termnix::Cell]> =
            Vec::with_capacity(taken + visible.len() - window.visible_from);
        if taken > 0 {
            for line in history.iter().skip(history.len() - taken) {
                rows.push(line.cells());
            }
        }
        rows.extend_from_slice(&visible[window.visible_from..]);

        Some(tumu::SheetGrid {
            rows,
            history_rows: window.history_rows,
            cursor: terminal.cursor(),
            cursor_visible: terminal.modes().cursor_visible,
        })
    }

    /// Collects what every sheet shows, in stack order.
    ///
    /// One entry per sheet, so the position in the collection is the sheet and
    /// the core never has to look a sheet's session up to know which grid is
    /// its. A sheet with no session -- one whose child has not been spawned yet,
    /// or has exited -- contributes `None`, which draws its border alone.
    ///
    /// Each grid is trimmed to its sheet's content region (see `grid_of`), so
    /// the region is read here once and handed in rather than recomputed for
    /// every session.
    fn sheet_grids(&self) -> tumu::SheetGrids<'_> {
        let mut grids = tumu::SheetGrids::new();
        for (index, (_, sheet)) in self.state.stack.sheets().iter().enumerate() {
            let content_rows = self
                .state
                .content_region_of(index)
                .map_or(0, |region| region.size.rows);
            grids.push(sheet.session.and_then(|id| self.grid_of(id, content_rows)));
        }
        grids
    }

    /// Returns the text of the sheet's scrollback: history first, then the rows
    /// still on screen that hold something.
    ///
    /// The two halves come from the same emulator but are laid out
    /// differently: a retained [`termnix::ScrollbackLine`] keeps the width it
    /// had when it was scrolled off, while the visible rows are reflowed to the
    /// current size. Both are rows of cells, so both join the same way -- cells
    /// left to right, trailing blanks trimmed, rows joined by newlines -- and a
    /// width-0 cell (the trailing half of a wide glyph) contributes nothing of
    /// its own.
    ///
    /// The two halves are cut differently, because no two rows of them mean the
    /// same thing by being blank. Every row of the history is content that was
    /// scrolled off, so a blank one is a blank line the child really wrote and
    /// is kept. The visible grid is instead a fixed-size buffer: everything
    /// below the last row the child wrote is padding, and emitting it would
    /// append a screenful of blank lines to every history. So the grid is cut
    /// after its last row that holds anything.
    ///
    /// The cut is the last non-blank row and not the cursor row: a reader of
    /// the history is after the output, and where the cursor ended up -- one
    /// blank line below the last output, as often as not -- says nothing about
    /// it.
    ///
    /// This is what `prefix l` writes out. It lives on the *edge* rather than in
    /// the core because reading it needs the session, which only the edge holds;
    /// the core names the session and never sees a `termnix` type for it.
    ///
    /// Returns `None` when the session is not one this app holds, so there is
    /// nothing to open.
    fn scrollback_text(&self, id: tumu::TermnixSessionId) -> Option<String> {
        let session = self.sessions.get(&id)?;
        let terminal = session.terminal_state();

        let mut rows: Vec<String> = Vec::new();
        for line in terminal.scrollback_lines() {
            rows.push(row_text(line.cells()));
        }

        let visible: Vec<&[termnix::Cell]> = terminal.rows().collect();
        for row in &visible[..written_rows(&visible)] {
            rows.push(row_text(row));
        }

        Some(rows.join("\n"))
    }
}

/// How a sheet's content region maps onto a session's history-then-grid.
///
/// A region shows the newest `content_rows` rows of the session, anchored to
/// the bottom: the vertical scrollback, newest first, then the visible grid.
/// The region's height and the grid's height rarely agree -- a shrink changes
/// the region without shrinking the grid, and the child later repaints at the
/// new size -- so either the grid is taller than the region and its oldest rows
/// are cut off the top, or the region is taller than the grid and the tail of
/// the scrollback fills the space above it. This holds which of those two
/// happens and by how much; `grid_of` builds the rows from it and
/// `focused_cursor` uses it to place the cursor.
struct ContentWindow {
    /// Rows of the region filled from the tail of the scrollback, in front of
    /// the grid. Zero when the grid fills the region or overflows it.
    history_rows: usize,
    /// The first index of the visible grid that the region shows. Zero when the
    /// grid fits and the history fills the gap.
    visible_from: usize,
}

impl ContentWindow {
    /// Computes the window showing `content_rows` lines of a grid `grid_rows`
    /// tall, bottom-aligned.
    fn of(content_rows: usize, grid_rows: usize) -> Self {
        if grid_rows >= content_rows {
            Self {
                history_rows: 0,
                visible_from: grid_rows - content_rows,
            }
        } else {
            Self {
                history_rows: content_rows - grid_rows,
                visible_from: 0,
            }
        }
    }

    /// How far a visible-grid row moves in the painted region: down by the
    /// history rows shown above the grid, up by the grid rows cut off the top.
    fn painted_offset(&self) -> i64 {
        self.history_rows as i64 - self.visible_from as i64
    }
}

/// Returns how many of a grid's rows hold the child's output.
///
/// The grid is `Size::rows` tall whether or not the child filled it, so the
/// rows below the last one the child wrote are the buffer's padding rather
/// than its output, and emitting them would append a screenful of blank lines
/// to every history. This is the index just past the last row that holds
/// something, so `rows[..written]` is the content and `rows[written..]` is the
/// padding; a grid whose rows are all blank gives `0`.
///
/// The cut follows the last row that holds something, not the cursor: a reader
/// of the history is after the output, and where the cursor ended up -- one
/// blank line below the last output, as often as not -- says nothing about it.
fn written_rows(rows: &[&[termnix::Cell]]) -> usize {
    rows.iter()
        .rposition(|row| !is_blank_row(row))
        .map_or(0, |row| row + 1)
}

/// Returns whether a row holds nothing: every cell blank, or a width-0 cell
/// (the trailing half of a wide glyph, which stands for no character itself).
///
/// This is the test [`row_text`] would make anyway -- a row of blanks renders
/// as the empty string -- but asking it of the cells keeps the question
/// separate from the rendering, which [`scrollback_text`] needs when it cuts
/// the grid's padding away.
fn is_blank_row(cells: &[termnix::Cell]) -> bool {
    cells
        .iter()
        .all(|cell| cell.width == 0 || cell.ch.is_whitespace())
}

/// Renders one row of cells as text, trailing blanks trimmed.
///
/// A width-0 cell is the trailing half of a wide glyph and stands for no
/// character of its own, so it is skipped; every other cell contributes its
/// glyph. The result is trimmed of trailing spaces, so a row padded to the
/// terminal's width reads as the line it holds.
fn row_text(cells: &[termnix::Cell]) -> String {
    let mut line = String::new();
    for cell in cells {
        if cell.width == 0 {
            continue;
        }
        line.push(cell.ch);
    }
    line.trim_end().to_string()
}

/// Takes over the terminal with a fresh [`tuinix::TerminalDriver`].
///
/// Only one driver may exist at a time, so this is also the assertion that the
/// previous one was dropped: a driver still alive here is a bug in the handover
/// order, not a condition to recover from.
fn take_terminal() -> std::io::Result<tuinix::TerminalDriver> {
    tuinix::TerminalDriver::new()
}

/// Waits for readiness on any of `fds`, up to `timeout` milliseconds.
///
/// A negative timeout blocks until an fd is ready. The return value is
/// `poll(2)`'s own: the number of ready fds, `0` on timeout, or `-1` on error.
/// Each fd's `revents` is filled in for the caller to inspect.
#[expect(
    unsafe_code,
    reason = "libc::poll is the one call the poll loop cannot avoid"
)]
fn poll_fds(fds: &mut [libc::pollfd], timeout: libc::c_int) -> libc::c_int {
    unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) }
}

/// Returns whether an I/O error is the PTY telling us the child is gone.
///
/// `EIO` is what the kernel reports on the master fd once the last slave fd
/// closes; it is the normal way to learn a child has exited, not a failure.
fn is_child_gone(err: &std::io::Error) -> bool {
    err.raw_os_error() == Some(libc::EIO)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a cell with a glyph, its display width, and default style.
    fn cell(ch: char, width: u8) -> termnix::Cell {
        termnix::Cell {
            ch,
            width,
            ..termnix::Cell::EMPTY
        }
    }

    #[test]
    fn row_text_skips_the_trailing_half_of_a_wide_glyph() {
        // A wide glyph occupies two cells: the glyph cell and a width-0 cell
        // that stands for its right half. Only the glyph cell contributes, so
        // the row reads as one character, not two.
        let cells = [cell('世', 2), cell('\0', 0)];
        assert_eq!(row_text(&cells), "世");
    }

    #[test]
    fn row_text_trims_trailing_blanks() {
        // A row padded to the terminal's width reads as the line it holds: the
        // trailing spaces a full-width row carries are not part of the text.
        let cells = [cell('h', 1), cell('i', 1), cell(' ', 1), cell(' ', 1)];
        assert_eq!(row_text(&cells), "hi");
    }

    #[test]
    fn row_text_keeps_interior_blanks() {
        // Only *trailing* blanks are trimmed: a gap between words is content,
        // and turning it into no gap at all would join the words.
        let cells = [cell('a', 1), cell(' ', 1), cell('b', 1)];
        assert_eq!(row_text(&cells), "a b");
    }

    #[test]
    fn row_text_of_all_blanks_is_empty() {
        let cells = [cell(' ', 1), cell(' ', 1)];
        assert_eq!(row_text(&cells), "");
    }

    #[test]
    fn written_rows_stops_after_the_last_row_holding_something() {
        // A grid with a screenful of padding after its output: only the rows
        // down to the last one the child wrote are the child's.
        let rows: [&[termnix::Cell]; 4] = [
            &[cell('h', 1)],
            &[cell('i', 1)],
            &[cell(' ', 1)],
            &[cell(' ', 1)],
        ];
        assert_eq!(written_rows(&rows), 2);
    }

    #[test]
    fn written_rows_counts_a_trailing_blank_the_child_wrote_as_content() {
        // The blank row *between* two rows of output is content -- the child
        // moved the cursor past it -- so it is inside the cut, not padding.
        let rows: [&[termnix::Cell]; 3] = [&[cell('a', 1)], &[cell(' ', 1)], &[cell('b', 1)]];
        assert_eq!(written_rows(&rows), 3);
    }

    #[test]
    fn written_rows_ignores_the_trailing_half_of_a_wide_glyph() {
        // A width-0 cell stands for the right half of the glyph before it and
        // for no character of its own, so a row made of nothing else is blank:
        // it does not count as content, and so does not extend the cut.
        let rows: [&[termnix::Cell]; 3] = [
            &[cell('\0', 0), cell('\0', 0)],
            &[cell('世', 2), cell('\0', 0)],
            &[cell('\0', 0)],
        ];
        assert_eq!(written_rows(&rows), 2);
    }

    #[test]
    fn written_rows_of_an_untouched_grid_is_zero() {
        // A sheet whose child has written nothing must not contribute a blank
        // screenful to the history.
        let rows: [&[termnix::Cell]; 3] = [&[cell(' ', 1)], &[cell(' ', 1)], &[cell(' ', 1)]];
        assert_eq!(written_rows(&rows), 0);
    }

    #[test]
    fn a_grid_taller_than_the_region_is_cut_at_the_top() {
        // The region keeps the newest rows: the oldest visible rows fall off the
        // top, and no history is shown because the grid already fills the space.
        let window = ContentWindow::of(3, 10);
        assert_eq!(window.history_rows, 0);
        assert_eq!(window.visible_from, 7);
        assert_eq!(window.painted_offset(), -7);
    }

    #[test]
    fn a_region_taller_than_the_grid_is_filled_from_history() {
        // The grid is shorter than the region, so the tail of the scrollback
        // fills the space above it and none of the grid is cut.
        let window = ContentWindow::of(10, 3);
        assert_eq!(window.history_rows, 7);
        assert_eq!(window.visible_from, 0);
        assert_eq!(window.painted_offset(), 7);
    }

    #[test]
    fn a_grid_exactly_the_region_height_shows_the_grid_whole() {
        // The common case: the region and the grid agree, so the window is the
        // grid itself and a visible row does not move.
        let window = ContentWindow::of(5, 5);
        assert_eq!(window.history_rows, 0);
        assert_eq!(window.visible_from, 0);
        assert_eq!(window.painted_offset(), 0);
    }
}
