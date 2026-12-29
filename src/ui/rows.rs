use super::lines::LABEL_WIDTH;
use super::model::{Choice, Group};

/// One line of the choice list. The group's name is in its own column, on the group's first row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The index of the choice this row shows, `None` for the empty row between groups.
    pub choice: Option<usize>,
    /// Padded to the label column, empty on the rows after a group's first.
    pub name: String,
    pub text: String,
    pub highlighted: bool,
}

/// The rows of the choice list, with the highlight on the choice at `cursor`.
pub fn rows_of(groups: &[Group], cursor: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut index = 0;
    for (position, group) in groups.iter().enumerate() {
        if position > 0 {
            rows.push(gap());
        }
        for (line, choice) in group.choices.iter().enumerate() {
            let name = if line == 0 { group.name } else { "" };
            rows.push(choice_row(name, choice, index, index == cursor));
            index += 1;
        }
    }
    rows
}

fn gap() -> Row {
    Row {
        choice: None,
        name: String::new(),
        text: " ".to_owned(),
        highlighted: false,
    }
}

fn choice_row(name: &str, choice: &Choice, index: usize, highlighted: bool) -> Row {
    let cursor = if highlighted { '›' } else { ' ' };
    let mark = match choice.active {
        Some(true) => '●',
        Some(false) => '○',
        None => ' ',
    };
    Row {
        choice: Some(index),
        name: format!("{name:<w$}", w = LABEL_WIDTH),
        text: format!("{cursor} {mark} {}", choice.label),
        highlighted,
    }
}
