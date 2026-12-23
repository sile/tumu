//! End-to-end tests for key handling: the prefix latch, key forwarding, and
//! the commands the first keymap binds.
//!
//! These drive the real binary through keys, the way a terminal would, and
//! read the resulting grid back. They prove the prefix works end to end, not
//! just in the core's unit tests. Only the focused sheet's border carries the
//! command label (`[C-q ...]`), so the assertions below double as a check on
//! where focus is.
//!
//! These run their sheets *horizontally* (`--orientation horizontal`), so each
//! sheet's border is a header row over its own columns: with two sheets the
//! top sheet's header is the left half of row 0 (columns 0..40) and the sheet
//! below it the right half (columns 40..80). The axis is a setting now, so the
//! vertical case is exercised on its own in `e2e_orientation.rs`; choosing it
//! here keeps the assertions below about *where* a sheet ends, not which way
//! the stack runs.
//!
//! Every test pins `$SHELL` to a silent script, so a sheet's border shows only
//! tumu's own text. A real login shell sets a window title of its own (fish
//! does, on every prompt), which would land in the border and make assertions
//! about *tumu's* text flaky.

mod e2e;

use std::fs;
use std::path::PathBuf;

/// Writes a silent shell script -- one that never sets a title -- and returns
/// its path. The script just sleeps, so the sheet stays alive and quiet.
fn silent_shell(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("tumu-keys-{}-{}.sh", std::process::id(), name));
    fs::write(&path, "#!/bin/sh\nexec sleep 30\n").expect("failed to write the test script");
    let mut perms = fs::metadata(&path).expect("stat the script").permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
    fs::set_permissions(&path, perms).expect("chmod the script");
    path
}

/// Opens a harness whose sheets run a silent shell, stacked horizontally.
fn harness(name: &str) -> e2e::TumuHarness {
    let shell = silent_shell(name);
    e2e::TumuHarness::with_shell_and_orientation(
        24,
        80,
        shell.to_str().expect("utf-8 path"),
        "horizontal",
    )
}

/// Reads one sheet's header off row 0: `cols` columns starting at `first_col`.
///
/// A horizontal stack draws every sheet's header on the same row, each over its
/// own columns, so one sheet's header is a slice of that row. Two equal sheets
/// split 80 columns 40/40: the top sheet (index 0) is `first_col = 0` and the
/// sheet below it `first_col = 40`. A `--ratio 2` split is `0..54` and `54..80`.
fn header(tumu: &e2e::TumuHarness, first_col: usize, cols: usize) -> String {
    let row = &tumu.screen_rows()[0];
    row.chars().skip(first_col).take(cols).collect()
}

#[test]
fn a_new_sheet_stacks_on_top() {
    // 24x80 is wider than tall, so the stack lays out horizontally and two
    // sheets split the columns 40/40. The new sheet goes on top, so it is at
    // index 0 and takes the focus; the old sheet 0 slides down to index 1.
    let mut tumu = harness("stacks-on-top");
    // One sheet, focused: exactly one header carries the label.
    tumu.wait_for_text("[C-q ...]");

    tumu.send_prefix();
    tumu.send_char('c');

    // Two sheets: the label moves to the new top sheet (columns 0..40) and the
    // sheet that was 0 loses it (columns 40..80). Both headers repaint in one
    // frame, so wait for both rather than read a frame that may still hold the
    // previous one.
    tumu.wait_until("two sheet headers", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌")
    });
    assert!(
        !header(&tumu, 40, 40).contains("[C-q ...]"),
        "only the focused sheet shows the label: {}",
        header(&tumu, 40, 40)
    );
}

#[test]
fn closing_the_focused_sheet_grows_the_rest() {
    let mut tumu = harness("closing-grows");
    tumu.wait_for_text("[C-q ...]");
    tumu.send_prefix();
    tumu.send_char('c');
    tumu.wait_until("two sheet headers", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌")
    });

    // Close the focused sheet: the one on top. `x` does not close it -- it
    // opens the extended menu -- so the close is `x` then `k`.
    tumu.send_prefix();
    tumu.send_char('x');
    tumu.send_char('k');

    // Back to one sheet filling the terminal: its header is the whole of row
    // 0, so the rule runs where the closed sheet's header starts (column 40) and
    // there is only one corner on the row.
    tumu.wait_until("one sheet header", |h| {
        header(h, 0, 80).starts_with("┌ [C-q ...]") && h.screen_rows()[0].matches('┌').count() == 1
    });
    assert_eq!(
        header(&tumu, 40, 1),
        "─",
        "the closed sheet's header is gone: {:?}",
        header(&tumu, 40, 1)
    );
}

#[test]
fn the_move_to_top_command_brings_the_sheet_under_the_keyboard_to_the_top() {
    let mut tumu = harness("move-to-top");
    tumu.wait_for_text("[C-q ...]");
    tumu.send_prefix();
    tumu.send_char('c');
    tumu.wait_until("two sheet headers", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌")
    });

    // Step down to the lower sheet, so the keyboard is on the one that is *not*
    // on top.
    tumu.send_prefix();
    tumu.send_char('n');
    tumu.wait_until("the label moves down", |h| {
        header(h, 40, 40).starts_with("┌ [C-q ...]") && header(h, 0, 40).starts_with("┌─")
    });

    // `t` lifts that sheet to the top. The sheet moves under the keyboard, so
    // the label moves to the top sheet's header -- which is now the sheet that
    // wears it -- while the layout stays two 40-column sheets.
    tumu.send_prefix();
    tumu.send_char('t');
    tumu.wait_until("the label is back on the top sheet", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌─")
    });
    assert!(!header(&tumu, 40, 40).contains("[C-q ...]"));
}

#[test]
fn the_ratio_flag_sets_the_starting_split() {
    // `$SHELL` is pinned to the silent script and `--ratio 2` asks for the
    // `2 : 1` split at startup, so the first sheet takes two thirds of the
    // columns and the one made after it takes the rest -- a layout a test can
    // read off the headers without ever pressing `+`.
    let shell = silent_shell("ratio-flag");
    let mut tumu = e2e::TumuHarness::with_args(24, 80, |command| {
        command.env("SHELL", &shell);
        command.arg("--orientation").arg("horizontal");
        command.arg("--ratio").arg("2");
    });
    tumu.wait_for_text("[C-q ...]");

    tumu.send_prefix();
    tumu.send_char('c');
    // Two thirds of 80 rounds up to 54, so the top sheet's header is the first
    // 54 columns and the sheet below it the remaining 26.
    tumu.wait_until("the starting split is two thirds", |h| {
        header(h, 0, 54).starts_with("┌ [C-q ...]") && header(h, 54, 26).starts_with("┌")
    });
}

#[test]
fn the_split_steps_redraw_the_border_where_the_share_lands() {
    let mut tumu = harness("split-steps");
    tumu.wait_for_text("[C-q ...]");
    tumu.send_prefix();
    tumu.send_char('c');
    // Two sheets at the default `1 : 1` split the 80 columns 40/40, so the top
    // sheet's header is the first 40 columns.
    tumu.wait_until("two sheet headers", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌")
    });

    // `+` widens the top sheet's share to `2 : 1`: two thirds of 80 rounds up
    // to 54 columns, so its header now covers 0..54 and the sheet below keeps
    // the remaining 26.
    tumu.send_prefix();
    tumu.send_char('+');
    tumu.wait_until("the top sheet grows to two thirds", |h| {
        header(h, 0, 54).starts_with("┌ [C-q ...]") && header(h, 54, 26).starts_with("┌")
    });

    // `-` steps back to the halving, so the header returns to the first 40.
    tumu.send_prefix();
    tumu.send_char('-');
    tumu.wait_until("the split returns to half", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]")
    });
}

#[test]
fn the_maximise_shortcut_gives_the_top_sheet_all_but_the_line_below() {
    let mut tumu = harness("maximise");
    tumu.wait_for_text("[C-q ...]");
    tumu.send_prefix();
    tumu.send_char('c');
    tumu.wait_until("two sheet headers", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌")
    });

    // `z` sets the odds to the maximised state: horizontally the top sheet
    // takes the 80 columns minus the one column the sheet below keeps for its
    // header, so the top sheet's header now covers 0..79 and the lower sheet's
    // corner sits at column 79.
    tumu.send_prefix();
    tumu.send_char('z');
    tumu.wait_until("the top sheet takes all but one column", |h| {
        header(h, 0, 79).starts_with("┌ [C-q ...]") && header(h, 79, 1).starts_with("┌")
    });

    // `w` sets the odds back to the halving: both sheets return to 40 columns.
    tumu.send_prefix();
    tumu.send_char('w');
    tumu.wait_until("the sheets are halved again", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌")
    });
}

#[test]
fn the_focus_step_moves_the_keyboard_between_the_sheets() {
    let mut tumu = harness("focus-step");
    tumu.wait_for_text("[C-q ...]");
    tumu.send_prefix();
    tumu.send_char('c');
    // Two sheets split the columns 40/40 and the new one is on top, so the
    // label sits on the top sheet's header over columns 0..40.
    tumu.wait_until("two sheet headers", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌")
    });

    // `n` steps *down* the stack: focus lands on the sheet below, so the label
    // moves to its header over columns 40..80.
    tumu.send_prefix();
    tumu.send_char('n');
    tumu.wait_until("the label moves down", |h| {
        header(h, 40, 40).starts_with("┌ [C-q ...]") && header(h, 0, 40).starts_with("┌─")
    });

    // `p` steps back up, so the label returns to the top sheet. The layout
    // never moved: only which sheet wears the label did.
    tumu.send_prefix();
    tumu.send_char('p');
    tumu.wait_until("the label moves back up", |h| {
        header(h, 0, 40).starts_with("┌ [C-q ...]") && header(h, 40, 40).starts_with("┌─")
    });
}

#[test]
fn the_quit_command_exits() {
    let mut tumu = harness("quit");
    tumu.wait_for_text("[C-q ...]");

    // Quitting is behind the extended menu too, so `x` opens it and `q` quits.
    tumu.send_prefix();
    tumu.send_char('x');
    tumu.send_char('q');

    tumu.wait_for_exit();
}

#[test]
fn the_extended_menu_opens_and_a_stray_key_dismisses_it() {
    let mut tumu = harness("ext-menu");
    tumu.wait_for_text("[C-q ...]");

    // `x` does not close the sheet: it opens the extended menu, whose two rows
    // name the commands the prefix no longer carries.
    tumu.send_prefix();
    tumu.send_char('x');
    tumu.wait_for_text("close sheet");
    assert!(tumu.screen_contains("quit"), "the menu lists quit");

    // Any key the menu does not name dismisses it and does nothing else, so a
    // stray press cannot run the command the menu was guarding.
    tumu.send_char('y');
    tumu.wait_until("the menu is gone", |h| !h.screen_contains("close sheet"));
    // The sheet is still there: the frame still carries its border label.
    tumu.wait_for_text("[C-q ...]");
}
