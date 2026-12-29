use super::blocks::Block;
use super::lines::Line;
use crate::state::AppState;
use crate::system::ports::{Ports, Reading};
use std::sync::Arc;

/// A change to the machine. It runs on its own thread and returns the message to show.
pub type Run = Arc<dyn Fn(&Ports) -> Reading<String> + Send + Sync>;

#[derive(Clone)]
pub enum Action {
    Run(Run),
    /// Asks first: it is loud and disturbs the cooling.
    Clean,
    /// Opens the table of the user's automatic mode.
    EditCurve,
}

#[derive(Clone)]
pub struct Choice {
    pub label: String,
    /// `None` for a plain action, which is never "the current one".
    pub active: Option<bool>,
    pub action: Action,
}

#[derive(Clone, Default)]
pub struct Detail {
    pub lines: Vec<Line>,
    pub choices: Vec<Choice>,
}

/// What a block shows once opened: more lines, and what can be changed there.
pub fn detail_of(_block: Block, _state: &AppState) -> Detail {
    todo!()
}
