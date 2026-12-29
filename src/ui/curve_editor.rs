use super::lines::{Line, Tone, line};
use crate::hardware::fan::FanControl;
use crate::hardware::fan_curve::FanLevel;

/// The same limits as fan_curve.h, which refuses anything else.
const CPU_LIMITS: (u32, u32) = (40, 85);
const BOARD_LIMITS: (u32, u32) = (30, 70);
/// The widest value in a cell is "1000 rpm", so the text of a cell is ten wide.
const CELL_TEXT_WIDTH: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Rpm,
    Cpu,
    Board,
}

impl Column {
    fn following(self) -> Self {
        match self {
            Self::Rpm => Self::Cpu,
            Self::Cpu => Self::Board,
            Self::Board => Self::Rpm,
        }
    }

    fn step_size(self) -> u32 {
        match self {
            Self::Rpm => 100,
            Self::Cpu | Self::Board => 1,
        }
    }

    fn column_limits(self, control: &FanControl) -> (u32, u32) {
        match self {
            Self::Rpm => (control.minimum, control.maximum),
            Self::Cpu => CPU_LIMITS,
            Self::Board => BOARD_LIMITS,
        }
    }

    fn value_of(self, level: &FanLevel) -> u32 {
        match self {
            Self::Rpm => level.rpm,
            Self::Cpu => level.cpu,
            Self::Board => level.board,
        }
    }

    fn value_of_mut(self, level: &mut FanLevel) -> &mut u32 {
        match self {
            Self::Rpm => &mut level.rpm,
            Self::Cpu => &mut level.cpu,
            Self::Board => &mut level.board,
        }
    }
}

/// The table while the user changes it. Nothing reaches the fan before it is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurveEdit {
    pub levels: Vec<FanLevel>,
    pub row: usize,
    pub column: Column,
}

impl CurveEdit {
    pub fn new(control: &FanControl) -> Self {
        Self {
            levels: control.curve.clone(),
            row: 0,
            column: Column::Cpu,
        }
    }

    /// Stops at the first and the last level.
    pub fn move_row(&mut self, step: isize) {
        let last = self.levels.len().saturating_sub(1);
        self.row = self.row.saturating_add_signed(step).min(last);
    }

    pub fn next_column(&mut self) {
        self.column = self.column.following();
    }

    /// `up` raises the value by one step. It stays between the levels around it, so the table is
    /// always one the module accepts.
    pub fn change_value(&mut self, up: bool, control: &FanControl) {
        let (minimum, maximum) = self.bounds(control);
        let column = self.column;
        let Some(level) = self.levels.get_mut(self.row) else {
            return;
        };
        let current = column.value_of(level);
        let step = column.step_size();
        let moved = if up {
            current.saturating_add(step)
        } else {
            current.saturating_sub(step)
        };
        *column.value_of_mut(level) = moved.max(minimum).min(maximum);
    }

    /// The table as the screen shows it. `target` is the speed the table asks for, if the fan follows
    /// the table; the level at or below it is `in use`.
    pub fn lines(&self, target: Option<u32>) -> Vec<Line> {
        let in_use = target.and_then(|rpm| self.levels.iter().rposition(|level| level.rpm <= rpm));
        let mut lines = vec![header_line()];
        lines.extend(self.levels.iter().enumerate().map(|(index, level)| {
            let chosen = (index == self.row).then_some(self.column);
            level_line(level, chosen, in_use == Some(index))
        }));
        lines.extend(footer_lines());
        lines
    }

    /// The range the chosen value may move in: the neighbouring levels, or the column's own limits
    /// where there is no neighbour.
    fn bounds(&self, control: &FanControl) -> (u32, u32) {
        let (lowest, highest) = self.column.column_limits(control);
        let minimum = self.neighbour_value(self.row.checked_sub(1), lowest);
        let maximum = self.neighbour_value(self.row.checked_add(1), highest);
        (minimum, maximum)
    }

    fn neighbour_value(&self, index: Option<usize>, fallback: u32) -> u32 {
        index
            .and_then(|at| self.levels.get(at))
            .map_or(fallback, |level| self.column.value_of(level))
    }
}

fn header_line() -> Line {
    let cells = [
        cell("Speed", false),
        cell("CPU from", false),
        cell("Board from", false),
    ];
    line(format!("  {}", cells.concat()), Tone::Muted)
}

fn footer_lines() -> Vec<Line> {
    vec![
        line("", Tone::Normal),
        line(
            "Whichever is reached first starts a level. It ends 5 °C (CPU) and 4 °C",
            Tone::Muted,
        ),
        line(
            "(board) lower. The fan stops 10 °C below its first level on the CPU.",
            Tone::Muted,
        ),
    ]
}

/// A cell of the table: the text left-aligned, the chosen one in brackets. All cells are as wide.
fn cell(text: &str, chosen: bool) -> String {
    let body = format!("{text:<w$}", w = CELL_TEXT_WIDTH);
    if chosen {
        format!("[{body}]")
    } else {
        format!(" {body} ")
    }
}

/// One level: the chosen one has `›`, the level in use says so in words.
fn level_line(level: &FanLevel, chosen: Option<Column>, in_use: bool) -> Line {
    let cells = [
        cell(&format!("{} rpm", level.rpm), chosen == Some(Column::Rpm)),
        cell(&format!("{} °C", level.cpu), chosen == Some(Column::Cpu)),
        cell(
            &format!("{} °C", level.board),
            chosen == Some(Column::Board),
        ),
    ];
    let mark = if chosen.is_some() { '›' } else { ' ' };
    let now = if in_use { "  in use" } else { "" };
    line(format!("{mark} {}{now}", cells.concat()), Tone::Normal)
}
