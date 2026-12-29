use super::lines::Line;
use crate::hardware::fan::FanControl;
use crate::hardware::fan_curve::FanLevel;

pub const EDITOR_HELP: &str =
    "↑↓ level   Tab column   ←→ change   Enter saves and uses it   Esc cancels";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Rpm,
    Cpu,
    Board,
}

/// The table while the user changes it. Nothing reaches the fan before it is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurveEdit {
    pub levels: Vec<FanLevel>,
    pub row: usize,
    pub column: Column,
}

impl CurveEdit {
    pub fn new(_control: &FanControl) -> Self {
        todo!()
    }

    pub fn move_row(&mut self, _step: isize) {
        todo!()
    }

    pub fn next_column(&mut self) {
        todo!()
    }

    /// `up` raises the value by one step. It stays between the levels around it, so the table is
    /// always one the module accepts.
    pub fn change_value(&mut self, _up: bool, _control: &FanControl) {
        todo!()
    }

    pub fn lines(&self) -> Vec<Line> {
        todo!()
    }
}
