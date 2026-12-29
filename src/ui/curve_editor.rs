use super::lines::{Line, Tone, line};
use crate::hardware::fan::FanControl;
use crate::hardware::fan_curve::FanLevel;

/// The same limits as fan_curve.h, which refuses anything else.
const CPU_LIMITS: (u32, u32) = (40, 85);
const BOARD_LIMITS: (u32, u32) = (30, 70);

pub const EDITOR_HELP: &str =
    "↑↓ level   Tab column   ←→ change   Enter saves and uses it   Esc cancels";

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

    pub fn lines(&self) -> Vec<Line> {
        let mut lines = header_lines();
        lines.extend(
            self.levels.iter().enumerate().map(|(index, level)| {
                level_line(level, (index == self.row).then_some(self.column))
            }),
        );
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

fn header_lines() -> Vec<Line> {
    vec![
        line("    Speed        CPU from   or board from", Tone::Muted),
        line("    stopped      below that", Tone::Muted),
    ]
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

fn level_line(level: &FanLevel, chosen: Option<Column>) -> Line {
    let cell = |column: Column, text: String| {
        if chosen == Some(column) {
            format!("[{text}]")
        } else {
            format!(" {text} ")
        }
    };
    let cells = [
        cell(Column::Rpm, format!("{} rpm", level.rpm)),
        cell(Column::Cpu, format!("{} °C", level.cpu)),
        cell(Column::Board, format!("{} °C", level.board)),
    ];
    let (mark, tone) = match chosen {
        None => (" ", Tone::Normal),
        Some(_) => ("›", Tone::Good),
    };
    line(format!("{mark}  {}", cells.join("   ")), tone)
}
