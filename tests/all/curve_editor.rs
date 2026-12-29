use ideactl::hardware::fan::{FanControl, FanMode, HeatResponse, HeatState};
use ideactl::hardware::fan_curve::{format_curve, parse_curve};
use ideactl::ui::curve_editor::CurveEdit;
use ideactl::ui::lines::Line;

const TABLE: &str = "1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56";

fn control() -> FanControl {
    FanControl {
        mode: FanMode::Automatic,
        target: 0,
        minimum: 1000,
        maximum: 4700,
        curve: parse_curve(TABLE).unwrap_or_default(),
        board_celsius: Some(40.0),
        heat_response: HeatResponse::Fan,
        heat_state: HeatState::Normal,
    }
}

/// Presses up or down `99` times on one column of one level, starting from the CPU column.
fn press(row: usize, columns: usize, up: bool) -> String {
    let control = control();
    let mut edit = CurveEdit::new(&control);
    edit.move_row(row as isize);
    for _ in 0..columns {
        edit.next_column();
    }
    for _ in 0..99 {
        edit.change_value(up, &control);
    }
    format_curve(&[edit.levels[row]])
}

#[test]
fn table_comes_back_the_same_after_reading_and_writing() {
    let levels = parse_curve(&format!("{TABLE}\n")).unwrap_or_default();
    assert_eq!(format_curve(&levels), TABLE);
}

#[test]
fn table_is_none_when_it_is_not_one() {
    for text in ["", "1000:65", "1000:65:46 x", "1000:65:46:1"] {
        assert!(parse_curve(text).is_none());
    }
}

#[test]
fn editor_starts_on_the_temperature_that_starts_the_fan() {
    let lines = CurveEdit::new(&control()).lines(None);
    let chosen = lines
        .iter()
        .map(Line::text)
        .find(|text| text.starts_with('›'))
        .unwrap_or_default();
    assert!(chosen.contains("1000 rpm"), "{chosen}");
    assert!(chosen.contains("[65 °C"), "{chosen}");
}

#[test]
fn editor_changes_the_chosen_value_of_the_chosen_level() {
    let control = control();
    let mut edit = CurveEdit::new(&control);
    edit.change_value(true, &control);
    assert!(format_curve(&edit.levels).starts_with("1000:66:46 1800"));
    edit.next_column();
    edit.change_value(false, &control);
    assert!(format_curve(&edit.levels).starts_with("1000:66:45 1800"));
    edit.next_column();
    edit.move_row(1);
    edit.change_value(true, &control);
    assert!(format_curve(&edit.levels).contains("1900:70:48"));
}

#[test]
fn editor_stays_between_the_levels_around_it_and_inside_the_limits() {
    assert_eq!(press(0, 0, true), "1000:70:46");
    assert_eq!(press(0, 0, false), "1000:40:46");
    assert_eq!(press(5, 0, true), "4700:85:56");
    assert_eq!(press(5, 1, true), "4700:84:70");
    assert_eq!(press(0, 1, false), "1000:65:30");
    assert_eq!(press(0, 2, false), "1000:65:46");
    assert_eq!(press(5, 2, true), "4700:84:56");
    assert_eq!(press(3, 2, true), "4000:78:52");
}

#[test]
fn editor_stops_at_the_first_and_the_last_level() {
    let mut first = CurveEdit::new(&control());
    first.move_row(-1);
    assert_eq!(first.row, 0);

    let mut last = CurveEdit::new(&control());
    last.move_row(99);
    assert_eq!(last.row, 5);
}

fn text_of(lines: &[Line]) -> Vec<String> {
    lines.iter().map(Line::text).collect()
}

#[test]
fn marks_the_level_the_fan_is_on_now() {
    let lines = CurveEdit::new(&control()).lines(Some(2100));
    let marked: Vec<String> = text_of(&lines)
        .into_iter()
        .filter(|text| text.ends_with("in use"))
        .collect();
    assert_eq!(marked.len(), 1);
    assert!(marked[0].contains("1800 rpm"), "{}", marked[0]);
}

#[test]
fn marks_no_level_when_the_fan_is_stopped_or_not_measured() {
    for speed in [Some(0), None] {
        let lines = CurveEdit::new(&control()).lines(speed);
        assert!(!text_of(&lines).iter().any(|text| text.contains("in use")));
    }
}

/// The column of a text, counted in characters: the table has `›` and `°`, which are not one byte.
fn column_of(text: &str, needle: &str) -> Option<usize> {
    text.find(needle).map(|byte| text[..byte].chars().count())
}

#[test]
fn brackets_only_the_chosen_cell_and_lines_the_cells_under_their_headers() {
    let lines = CurveEdit::new(&control()).lines(None);
    let header = lines[0].text();
    let chosen = lines[1].text();
    assert_eq!(
        column_of(&chosen, "[65 °C"),
        column_of(&header, "CPU from").map(|at| at - 1)
    );
    assert_eq!(column_of(&chosen, "1000 rpm"), column_of(&header, "Speed"));
    assert_eq!(
        column_of(&chosen, "46 °C"),
        column_of(&header, "Board from")
    );
    assert_eq!(chosen.matches('[').count(), 1);
}
