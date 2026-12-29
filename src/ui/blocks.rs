use super::lines::Line;
use crate::state::AppState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Performance,
    Health,
    Battery,
    Fan,
    Firmware,
}

impl Block {
    /// In the order of their number keys.
    pub const ALL: [Self; 5] = [
        Self::Performance,
        Self::Health,
        Self::Battery,
        Self::Fan,
        Self::Firmware,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Health => "Health",
            Self::Battery => "Battery",
            Self::Fan => "Fan",
            Self::Firmware => "Firmware",
        }
    }
}

/// Where each block sits on the main screen.
pub const COLUMNS: [&[Block]; 2] = [
    &[Block::Performance, Block::Health],
    &[Block::Battery, Block::Fan, Block::Firmware],
];

/// The few lines each block shows on the main screen.
pub fn summary_of(_block: Block, _state: &AppState) -> Vec<Line> {
    todo!()
}
