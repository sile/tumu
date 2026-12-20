//! The renderer paints the stack, and never paints outside the frame.
//!
//! A sheet is drawn as its own frame and composed onto the screen, so the
//! cases that matter are the two edges of that composition: a border clipped at
//! its own sheet's edge (it stops there and does not reach the neighbour) and a
//! grid clipped at the sheet's edge. The whole-screen frame is still the public
//! thing, so these assert on `tumu::frame`.
//!
//! The border runs along the stack's axis -- the last row when the stack is
//! vertical, the first row when it is horizontal -- and the axis is a setting,
//! so a test names the one it means rather than picking a size that used to
//! imply it.

mod helpers_tuinix;

use helpers_tuinix::size;

/// Vertical, for the tests whose border is a row.
const VERTICAL: tumu::Orientation = tumu::Orientation::Vertical;

/// Horizontal, for the tests whose border is a header row.
const HORIZONTAL: tumu::Orientation = tumu::Orientation::Horizontal;

/// Builds a state of `rows`x`cols` stacked along `orientation`, whose first
/// sheet is focused, as startup leaves it.
fn started(rows: usize, cols: usize, orientation: tumu::Orientation) -> tumu::State {
    let mut state = tumu::State::new(size(rows, cols)).with_orientation(orientation);
    state.update(tumu::Event::Resize(size(rows, cols)));
    state
}

/// Returns a [`tumu::SheetGrids`] holding no grids: the chrome and nothing
/// under it.
///
/// This is what a test that asserts on the layout -- borders, titles, the menu
/// -- passes: the grids under the borders are not what it is looking at.
fn no_grids() -> tumu::SheetGrids<'static> {
    tumu::SheetGrids::new()
}

/// Returns a [`tumu::SheetGrids`] holding one grid, for sheet 0.
///
/// There is no trait to implement and nothing to clone: the collection is
/// filled in by hand, exactly as the edge fills it in from its sessions.
fn grids_of(grid: tumu::SheetGrid<'_>) -> tumu::SheetGrids<'_> {
    let mut grids = tumu::SheetGrids::new();
    grids.push(Some(grid));
    grids
}

/// Returns the text of one row of a frame, left to right.
///
/// Blanks are kept: a border is written with spaces in it (`└ [C-q ...]`), and
/// a test that reads the line back must see those spaces as part of it.
fn row_text(frame: &tuinix::Frame, row: usize) -> String {
    frame
        .chars()
        .filter(|(position, _)| position.row == row)
        .map(|(_, ch)| ch.value())
        .collect()
}

#[test]
fn the_renderer_never_paints_outside_the_frame() {
    let seed = noprop::seed_from_env_or_time("TUMU_SEED").expect("seed");
    let mut runner = noprop::Runner::new(seed);

    runner
        .run(256, |ctx| {
            let rows = noprop::sample_usize_in(ctx, 1..=40);
            let cols = noprop::sample_usize_in(ctx, 1..=120);
            let count = noprop::sample_usize_in(ctx, 0..=5);
            let mut state = tumu::State::new(size(rows, cols));
            for _ in 0..count {
                state.stack.push_top();
            }

            let frame = tumu::frame(&state, &no_grids());

            for (position, _) in frame.chars() {
                assert!(position.row < rows, "row {position:?} within {rows}");
                assert!(position.col < cols, "col {position:?} within {cols}");
            }
            Ok(())
        })
        .expect("no property failed");
}

#[test]
fn a_vertical_border_names_the_focused_sheet_with_the_label() {
    // A tall, narrow terminal stacks vertically, so the border is the last row.
    let state = started(24, 40, VERTICAL);

    let frame = tumu::frame(&state, &no_grids());
    let bottom = row_text(&frame, 23);

    // The one sheet is focused, so its border carries the command label and
    // reads from the corner outwards, the rest of the row being rule.
    assert!(
        bottom.starts_with("└ [C-q ...]"),
        "focused border was {bottom:?}"
    );
    assert!(
        bottom.contains('─'),
        "the rest of the border is rule: {bottom:?}"
    );
}

#[test]
fn an_unfocused_border_has_no_label() {
    // Two sheets stacked vertically: the focused one (on top) carries the
    // label, the other (below) does not.
    let mut state = started(24, 40, VERTICAL);
    state.stack.push_top();
    // Move focus off the top sheet, so the one below it is the unfocused case.
    let second = state.stack.sheets()[1].0;
    state.focused = Some(second);

    let frame = tumu::frame(&state, &no_grids());

    // Every border starts with the corner, and the label appears exactly once.
    let screen: String = frame.chars().map(|(_, ch)| ch.value()).collect();
    assert_eq!(screen.matches("[C-q ...]").count(), 1);
    assert!(screen.matches('└').count() >= 2, "one corner per sheet");
}

#[test]
fn a_horizontal_border_is_a_header_row_written_left_to_right() {
    // A wide, short terminal stacks horizontally: the border is the sheet's
    // first row, a header read left to right the way the vertical bottom border
    // is, not a column written downwards.
    let state = started(24, 80, HORIZONTAL);

    let frame = tumu::frame(&state, &no_grids());
    let top = row_text(&frame, 0);

    assert!(
        top.starts_with("┌ [C-q ...]"),
        "the first row holds the border written left to right, starting at an upper corner: {top:?}"
    );
    // The header is the sheet's top edge, so its corner is the upper one: a
    // lower corner here would read as a bottom border lifted to the top.
    assert!(
        !top.contains('└'),
        "the header's corner is an upper corner, not the vertical bottom one: {top:?}"
    );
    assert!(top.contains('─'), "the rest of the border is rule: {top:?}");
    assert!(
        row_text(&frame, 23).trim().is_empty(),
        "the sheet's last row is content, not border: {:?}",
        row_text(&frame, 23)
    );
}

#[test]
fn a_narrow_sheet_does_not_leak_its_border_onto_its_neighbour() {
    // Two sheets side by side (`24x80` stacks horizontally), each 40 columns,
    // so the sheet at index 1 owns columns 40..80. The border is the sheet's
    // first row, so index 1's is row 0 and index 0's is row 0 over columns
    // 0..40. The focused sheet (index 1) sets a title longer than 40 columns:
    // the border must be clipped at its own right edge and leave sheet 0 alone.
    let mut state = started(24, 80, HORIZONTAL);
    state.stack.push_top();
    state.update(tumu::Event::TitleChanged {
        index: 1,
        title: "T".repeat(200),
    });

    let frame = tumu::frame(&state, &no_grids());

    // Sheet 0 (columns 0..40) is unfocused: its own first row is a bare corner
    // and rule, with no label and no leaked `T`.
    let neighbour: String = row_text(&frame, 0).chars().take(40).collect();
    assert_eq!(
        neighbour,
        format!("┌{}", "─".repeat(39)),
        "sheet 0 is unfocused: a bare upper corner and rule, no label and no leak"
    );
    let focused_row: String = row_text(&frame, 0).chars().skip(40).collect();
    assert!(
        focused_row.starts_with("┌ [C-q ...] T"),
        "the focused border and its title survive in its own row: {focused_row:?}"
    );
    // The title is clipped at the focused sheet's own right edge, so no `T`
    // appears anywhere in the other sheet's columns.
    let leaked = frame
        .chars()
        .filter(|(position, ch)| ch.value() == 'T' && position.col < 40)
        .count();
    assert_eq!(
        leaked, 0,
        "the long title leaked into its neighbour's columns"
    );
}

/// Returns the styles of the non-blank cells of one row of a frame.
fn row_styles(frame: &tuinix::Frame, row: usize) -> Vec<tuinix::Style> {
    frame
        .chars()
        .filter(|(position, ch)| position.row == row && !ch.is_blank())
        .map(|(_, ch)| ch.style())
        .collect()
}

#[test]
fn the_focused_sheets_whole_border_row_is_bold() {
    // Two sheets stacked vertically, each with a title: the focused one's
    // bottom border is a row of its own, the one below it is the other's.
    let mut state = started(24, 40, VERTICAL);
    state.stack.push_top();
    for index in 0..2 {
        state.update(tumu::Event::TitleChanged {
            index,
            title: format!("title-{index}"),
        });
    }

    let frame = tumu::frame(&state, &no_grids());

    // Sheet 0 is focused: its border is the bottom row. The label, title and
    // rule all come out bold -- the corner included, and every cell read back.
    let bold = row_styles(&frame, 23);
    assert!(!bold.is_empty(), "the focused border has cells");
    assert!(
        bold.iter().all(|style| style.bold),
        "every cell of the focused border is bold: {bold:?}"
    );
    // The weight is only the weight: no color is chosen by the border.
    assert!(
        bold.iter()
            .all(|style| style.fg_color.is_none() && style.bg_color.is_none()),
        "the focused border keeps the terminal's colors: {bold:?}"
    );
    // The content above the border is not restyled with it.
    for (position, ch) in frame.chars() {
        if position.row < 23 && !ch.is_blank() {
            assert!(
                !ch.style().bold,
                "content at {position:?} is not bold: {:?}",
                ch.style()
            );
        }
    }
}

#[test]
fn an_unfocused_borders_cells_stay_in_the_plain_style() {
    // The lower sheet's border is row 0; focus is on the top sheet.
    let mut state = started(24, 40, VERTICAL);
    state.stack.push_top();
    let second = state.stack.sheets()[1].0;
    state.focused = Some(second);

    let frame = tumu::frame(&state, &no_grids());

    // Unfocused, the lower sheet's border is the plain `Style::RESET`, corner
    // and rule alike.
    for style in row_styles(&frame, 0) {
        assert_eq!(
            style,
            tuinix::Style::RESET,
            "an unfocused border stays plain"
        );
    }
    // The focused sheet is the lower half (index 1), so its border is row 23
    // and it is bold even though it is not the top sheet.
    assert!(
        row_styles(&frame, 23).iter().all(|style| style.bold),
        "the focused border is bold even when it is not the top sheet"
    );
}

#[test]
fn a_horizontal_focused_header_is_bold_and_its_neighbour_is_not() {
    // Side by side: sheet 0 owns columns 0..40, sheet 1 (focused) 40..80. Each
    // border is row 0 over its own columns.
    let mut state = started(24, 80, HORIZONTAL);
    state.stack.push_top();

    let frame = tumu::frame(&state, &no_grids());

    let focused: Vec<_> = frame
        .chars()
        .filter(|(position, ch)| position.row == 0 && position.col >= 40 && !ch.is_blank())
        .map(|(_, ch)| ch.style())
        .collect();
    assert!(!focused.is_empty(), "the focused header has cells");
    assert!(
        focused.iter().all(|style| style.bold),
        "the focused header row is bold: {focused:?}"
    );
    let neighbour: Vec<_> = frame
        .chars()
        .filter(|(position, ch)| position.row == 0 && position.col < 40 && !ch.is_blank())
        .map(|(_, ch)| ch.style())
        .collect();
    assert!(!neighbour.is_empty(), "the unfocused header has cells");
    assert!(
        neighbour.iter().all(|style| !style.bold),
        "the unfocused header row is not bold: {neighbour:?}"
    );
}

#[test]
fn a_full_screen_sheet_has_no_bold_border() {
    // `prefix z` takes the focused sheet full screen: it draws no border, so
    // there is no bold row for it to show.
    let mut state = started(24, 40, VERTICAL);
    state.update(tumu::Event::Key(tumu::prefix_key(
        tumu::DEFAULT_PREFIX_CHAR,
    )));
    state.update(tumu::Event::Key(tuinix::KeyInput {
        code: tuinix::KeyCode::Char('z'),
        ctrl: false,
        alt: false,
    }));
    assert!(state.full_screen, "the sheet is full screen");

    let frame = tumu::frame(&state, &no_grids());
    assert!(
        frame.chars().all(|(_, ch)| !ch.style().bold),
        "a full-screen sheet has no border row to bold"
    );
}

#[test]
fn a_horizontal_sheets_contents_start_below_the_header() {
    use termnix::{Cell, Style};

    fn cell(ch: char) -> Cell {
        Cell {
            ch,
            width: 1,
            style: Style::default(),
        }
    }

    // One sheet stacked horizontally: the first row is the header border, so
    // the grid starts at row 1 and runs the sheet's full width.
    const COLS: usize = 20;
    let state = started(24, COLS, HORIZONTAL);
    let long: Vec<Cell> = "abcdefghijklmnopqrstuvwxyz".chars().map(cell).collect();
    let rows = vec![long.as_slice()];
    let grid = tumu::SheetGrid {
        rows,
        history_rows: 0,
        cursor: termnix::Position { row: 0, col: 0 },
        cursor_visible: false,
    };
    let contents = grids_of(grid);

    let frame = tumu::frame(&state, &contents);

    assert!(
        row_text(&frame, 0).starts_with("┌ [C-q ...]"),
        "the border owns the first row"
    );
    assert_eq!(
        row_text(&frame, 1),
        "abcdefghijklmnopqrst",
        "the grid starts below the header and is clipped to {COLS} columns"
    );
    assert!(
        row_text(&frame, 23).trim().is_empty(),
        "the last row is content, not border"
    );
}

#[test]
fn a_sheet_with_no_contents_shows_only_its_border() {
    // Tall enough to stack vertically and wide enough that the border's text
    // fits on its row (a narrower sheet clips the label itself, which is its
    // own case elsewhere).
    let state = started(24, 40, VERTICAL);

    let frame = tumu::frame(&state, &no_grids());

    assert!(
        row_text(&frame, 23).starts_with("└ [C-q ...]"),
        "the border is the only thing drawn"
    );
    // Composing a sheet frame paints its whole rectangle, so the rows above the
    // border are blank cells rather than absent ones.
    assert!(
        row_text(&frame, 0).trim().is_empty(),
        "the content rows carry no text"
    );
}

#[test]
fn a_full_screen_sheet_draws_no_border_and_contents_fill_the_terminal() {
    use termnix::{Cell, Style};

    /// Builds a single-width cell holding `ch`.
    fn cell(ch: char) -> Cell {
        Cell {
            ch,
            width: 1,
            style: Style::default(),
        }
    }

    // Two sheets stacked vertically, the top one taken full screen. Without a
    // border the top sheet fills the whole 24 rows, so a grid row that would
    // have been clipped at the border is shown all the way down.
    let mut state = started(24, 40, VERTICAL);
    state.stack.push_top();
    state.focused = Some(state.stack.sheets()[0].0);
    // `prefix z` takes the focused sheet full screen, the same chord the user
    // presses; the state's own handler is what flips the flag.
    state.update(tumu::Event::Key(tumu::prefix_key(
        tumu::DEFAULT_PREFIX_CHAR,
    )));
    state.update(tumu::Event::Key(tuinix::KeyInput {
        code: tuinix::KeyCode::Char('z'),
        ctrl: false,
        alt: false,
    }));
    assert!(state.full_screen, "the top sheet is full screen");

    // A grid deep enough to reach the last row the border used to own.
    let deep: Vec<Vec<Cell>> = (0..24).map(|_| vec![cell('x'), cell('y')]).collect();
    let rows: Vec<&[Cell]> = deep.iter().map(|row| row.as_slice()).collect();
    let grid = tumu::SheetGrid {
        rows,
        history_rows: 0,
        cursor: termnix::Position { row: 0, col: 0 },
        cursor_visible: false,
    };
    let contents = grids_of(grid);

    let frame = tumu::frame(&state, &contents);
    let text: String = frame.chars().map(|(_, ch)| ch.value()).collect();

    // No border character anywhere: the full-screen sheet has no line to spend.
    assert!(!text.contains('└'), "no border corner is drawn: {text:?}");
    assert!(!text.contains('─'), "no border rule is drawn: {text:?}");
    // The last row is the grid's, not a border's. The rest of the row is blank
    // padding to the sheet's full width, which is what the border used to make
    // room for.
    assert_eq!(
        row_text(&frame, 23).trim_end(),
        "xy",
        "the last row carries content, not a border"
    );
}

#[test]
fn a_full_screen_sheet_puts_its_contents_at_the_top_whatever_the_orientation() {
    // Horizontally a *bordered* sheet's content starts one row down: the first
    // row is the header. A full-screen sheet has no header -- it draws no
    // border -- so its content starts at the sheet's own corner, row 0, which
    // is where the cursor is derived from (see `focused_cursor`). Painting it
    // one row down here would show the cursor one row above its cell.
    let mut state = started(24, 40, HORIZONTAL);
    state.stack.push_top();
    state.focused = Some(state.stack.sheets()[0].0);
    state.update(tumu::Event::Key(tumu::prefix_key(
        tumu::DEFAULT_PREFIX_CHAR,
    )));
    state.update(tumu::Event::Key(tuinix::KeyInput {
        code: tuinix::KeyCode::Char('z'),
        ctrl: false,
        alt: false,
    }));
    assert!(state.full_screen, "the top sheet is full screen");

    let top: Vec<termnix::Cell> = "TOP"
        .chars()
        .map(|ch| termnix::Cell {
            ch,
            width: 1,
            style: termnix::Style::default(),
        })
        .collect();
    let rows = vec![top.as_slice()];
    let grid = tumu::SheetGrid {
        rows,
        history_rows: 0,
        cursor: termnix::Position { row: 0, col: 0 },
        cursor_visible: false,
    };
    let contents = grids_of(grid);

    let frame = tumu::frame(&state, &contents);

    assert_eq!(
        row_text(&frame, 0).trim_end(),
        "TOP",
        "a full-screen sheet's content starts at the sheet's own corner"
    );
    assert!(
        row_text(&frame, 1).trim().is_empty(),
        "no row is reserved for a header the sheet does not draw"
    );
}

#[test]
fn a_blank_cell_carries_no_underline_however_its_pen_was_set() {
    // A cell that holds no glyph draws no underline: an underline belongs to
    // the text above it. `termnix` gives a blank the pen that was current when
    // it was written or erased, so an erase under an underlined pen marks a
    // run of blank cells underlined; drawn as they stand, the underline would
    // read as running on past the text that set it.
    //
    // The frame gets a row that says exactly that: `foo` underlined, then two
    // underlined blanks (the erase), then a plain blank, then `bar`.
    let underlined = termnix::Style {
        underline: true,
        ..termnix::Style::default()
    };
    let plain = termnix::Style::default();
    let cell = |ch: char, style: termnix::Style| termnix::Cell {
        ch,
        width: 1,
        style,
    };
    let row = vec![
        cell('f', underlined),
        cell('o', underlined),
        cell('o', underlined),
        cell(' ', underlined),
        cell(' ', underlined),
        cell(' ', plain),
        cell('b', plain),
        cell('a', plain),
        cell('r', plain),
    ];
    let state = started(24, 40, VERTICAL);
    let rows = vec![row.as_slice()];
    let grid = tumu::SheetGrid {
        rows,
        history_rows: 0,
        cursor: termnix::Position { row: 0, col: 0 },
        cursor_visible: false,
    };
    let contents = grids_of(grid);

    let frame = tumu::frame(&state, &contents);

    assert_eq!(
        row_text(&frame, 0).trim_end(),
        "foo   bar",
        "the blanks are still blanks"
    );
    // The frame visits every position of row 0 left to right; the first nine
    // are the cells the grid gave it.
    let cells: Vec<(char, bool)> = frame
        .chars()
        .filter(|(position, _)| position.row == 0)
        .take(9)
        .map(|(_, ch)| (ch.value(), ch.style().underline))
        .collect();
    assert_eq!(
        cells,
        [
            ('f', true),
            ('o', true),
            ('o', true),
            (' ', false),
            (' ', false),
            (' ', false),
            ('b', false),
            ('a', false),
            ('r', false),
        ],
        "the underlined text keeps its underline, a blank draws none, and the plain text stays plain"
    );
}

#[test]
fn the_border_label_follows_the_configured_prefix_character() {
    // The label names the key that is actually in force, so a state built with
    // another prefix character must show that character and not the default.
    let mut state = tumu::State::new(size(24, 40)).with_prefix_char('o');
    state.update(tumu::Event::Resize(size(24, 40)));

    let frame = tumu::frame(&state, &no_grids());

    assert!(
        row_text(&frame, 23).starts_with("└ [C-o ...]"),
        "the label names the configured prefix"
    );
    assert!(
        !row_text(&frame, 23).contains("C-q"),
        "the default does not appear once the prefix is set"
    );
}

#[test]
fn contents_are_painted_to_the_left_of_the_border_and_clipped_at_the_sheet_edge() {
    use termnix::{Cell, Style};

    /// Builds a single-width cell holding `ch`.
    fn cell(ch: char) -> Cell {
        Cell {
            ch,
            width: 1,
            style: Style::default(),
        }
    }

    // One sheet, stacked vertically so the border owns the last *row* while the
    // sheet is still wide enough for the border's text, with a grid whose first
    // row is longer than the sheet is wide. The grid starts at row 0 and must
    // stop at the sheet's right edge.
    const COLS: usize = 20;
    let state = started(24, COLS, VERTICAL);
    let long: Vec<Cell> = "abcdefghijklmnopqrstuvwxyz".chars().map(cell).collect();
    let rows = vec![long.as_slice()];
    let grid = tumu::SheetGrid {
        rows,
        history_rows: 0,
        cursor: termnix::Position { row: 0, col: 0 },
        cursor_visible: false,
    };
    let contents = grids_of(grid);

    let frame = tumu::frame(&state, &contents);

    assert!(
        row_text(&frame, 23).starts_with("└ [C-q ...]"),
        "the border owns the last row"
    );
    assert_eq!(
        row_text(&frame, 0),
        "abcdefghijklmnopqrst",
        "the grid is clipped to {COLS} columns"
    );

    for (position, _) in frame.chars() {
        assert!(position.col < COLS, "col {position:?} within {COLS}");
    }
}

#[test]
fn the_menu_is_painted_over_the_sheets_when_it_is_open() {
    let mut state = started(24, 40, VERTICAL);
    assert!(!state.menu, "the menu is closed at startup");

    state.menu = true;
    let frame = tumu::frame(&state, &no_grids());
    let text: String = frame.chars().map(|(_, ch)| ch.value()).collect();

    // The box's corner and the header are on screen.
    assert!(text.contains('┌'), "a menu box is drawn");
    assert!(
        text.contains("command"),
        "the header names the label column"
    );

    // Every binding has a row naming its key and its label.
    for binding in tumu::BINDINGS {
        let key = tumu::chord_text(binding);
        assert!(text.contains(&key), "the menu lists the key {key}");
        assert!(
            text.contains(binding.label),
            "the menu lists {}",
            binding.label
        );
    }
}

#[test]
fn a_closed_menu_paints_nothing_over_the_sheets() {
    let mut state = started(24, 40, VERTICAL);
    state.menu = false;

    let frame = tumu::frame(&state, &no_grids());
    let text: String = frame.chars().map(|(_, ch)| ch.value()).collect();

    assert!(!text.contains('┌'), "no box when the menu is closed");
    assert!(!text.contains("command"), "no header either");
}

#[test]
fn the_menu_paints_the_rows_the_layout_names() {
    let mut state = started(24, 40, VERTICAL);
    state.menu = true;
    let layout = state.menu_layout().expect("the menu fits 24x40");
    let frame = tumu::frame(&state, &no_grids());

    // Every command row's own screen row shows its key and its label, so the
    // renderer and the hit-test use the same rectangles.
    for row in &layout.rows {
        let line = row_text(&frame, row.region.position.row);
        assert!(line.contains(&row.key), "row {:?} shows its key", row.key);
        assert!(
            line.contains(&row.label),
            "row {:?} shows its label",
            row.label
        );
    }
}

#[test]
fn an_open_menu_is_closed_by_a_border_on_all_four_sides() {
    // The box is a rectangle: a top border, a bottom border, and a vertical line
    // down each side. A box that is a row short loses its bottom border while its
    // top and sides stay, so the bottom is checked as well as the top.
    for name in ["prefix", "ext"] {
        let mut state = started(24, 40, VERTICAL);
        let layout = if name == "prefix" {
            state.menu = true;
            state.menu_layout()
        } else {
            state.ext_menu = true;
            state.ext_menu_layout()
        }
        .expect("the open menu fits 24x40");
        let frame = tumu::frame(&state, &no_grids());

        // The box's interior row, as it lands on screen: the box is composed
        // over the sheets, so a row is sliced to the box's columns before it is
        // read -- the sheet border underneath is not the menu's.
        let box_row = |row: usize| -> String {
            let col = layout.region.position.col;
            (col..col + layout.region.size.cols)
                .map(|col| {
                    frame
                        .chars()
                        .find(|(p, _)| p.row == row && p.col == col)
                        .map(|(_, ch)| ch.value())
                        .unwrap_or(' ')
                })
                .collect()
        };

        let top = box_row(layout.region.position.row);
        assert!(top.starts_with('┌'), "{name}: a top border: {top:?}");
        assert!(top.ends_with('┐'), "{name}: the top border closes: {top:?}");

        // The box's last row is the bottom border; it is the row the box ends
        // on, so a content row never reaches past it.
        let last = layout.region.position.row + layout.region.size.rows - 1;
        let bottom = box_row(last);
        assert!(
            bottom.starts_with('└'),
            "{name}: a bottom border: {bottom:?}"
        );
        assert!(
            bottom.ends_with('┘'),
            "{name}: the bottom border closes: {bottom:?}"
        );
    }
}

#[test]
fn the_error_window_is_closed_by_a_border_on_all_four_sides() {
    // The window is a box like a menu: a top border, a bottom border, and a
    // vertical line down each side. The bottom is checked as well as the top so a
    // box a row short -- the bug the height arithmetic can have -- is caught.
    let mut state = started(24, 40, VERTICAL);
    state.error = Some("failed to start \"mamediff\": No such file or directory".to_string());
    let layout = state.error_layout().expect("the window fits 24x40");
    let frame = tumu::frame(&state, &no_grids());

    // The box's interior row, as it lands on screen: the box is composed over
    // the sheets, so a row is sliced to the box's columns before it is read.
    let box_row = |row: usize| -> String {
        let col = layout.region.position.col;
        (col..col + layout.region.size.cols)
            .map(|col| {
                frame
                    .chars()
                    .find(|(p, _)| p.row == row && p.col == col)
                    .map(|(_, ch)| ch.value())
                    .unwrap_or(' ')
            })
            .collect()
    };

    let top = box_row(layout.region.position.row);
    assert!(top.starts_with('┌'), "a top border: {top:?}");
    assert!(top.ends_with('┐'), "the top border closes: {top:?}");

    let last = layout.region.position.row + layout.region.size.rows - 1;
    let bottom = box_row(last);
    assert!(bottom.starts_with('└'), "a bottom border: {bottom:?}");
    assert!(
        bottom.ends_with('┘'),
        "the bottom border closes: {bottom:?}"
    );
}

#[test]
fn the_error_window_paints_the_message_it_holds() {
    // The message is split across the interior rows the layout names, so what
    // the window shows and what the layout measured are the same text.
    let mut state = started(24, 40, VERTICAL);
    state.error = Some("failed to start\nnot found".to_string());
    let layout = state.error_layout().expect("the window fits 24x40");
    let frame = tumu::frame(&state, &no_grids());

    for (offset, line) in layout.lines.iter().enumerate() {
        let row = layout.region.position.row + 1 + offset;
        // The message row is sliced to the box's columns, like a border row.
        let col = layout.region.position.col;
        let text: String = (col..col + layout.region.size.cols)
            .map(|col| {
                frame
                    .chars()
                    .find(|(p, _)| p.row == row && p.col == col)
                    .map(|(_, ch)| ch.value())
                    .unwrap_or(' ')
            })
            .collect();
        assert!(
            text.contains(line),
            "interior row {offset} shows {line:?}: {text:?}"
        );
    }
}
