use super::lines::Line;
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
    /// Holds `speeds[index]`. Left and Right move the index along the speeds.
    Hold {
        speeds: Vec<u32>,
        index: usize,
    },
}

#[derive(Clone)]
pub struct Choice {
    pub label: String,
    /// `None` for a plain action, which is never "the current one".
    pub active: Option<bool>,
    pub action: Action,
    /// What the choice does. Shown while the choice is highlighted.
    pub note: &'static str,
}

/// Choices under one name, such as `Mode`.
#[derive(Clone)]
pub struct Group {
    pub name: &'static str,
    pub choices: Vec<Choice>,
}

/// What an open block shows: the values first, then the choices, then what comes after.
#[derive(Clone, Default)]
pub struct Detail {
    pub readings: Vec<Line>,
    pub groups: Vec<Group>,
    /// Shown below the choices, such as the battery history.
    pub after: Vec<Line>,
    /// Replaces the choices while a cleaning waits for an answer.
    pub question: Vec<Line>,
}

impl Detail {
    /// Every choice in the order the groups show them.
    pub fn choices(&self) -> Vec<&Choice> {
        self.groups
            .iter()
            .flat_map(|group| &group.choices)
            .collect()
    }
}

/// A group with its choices, or none when there is nothing to choose.
pub fn one_group(name: &'static str, choices: Vec<Choice>) -> Vec<Group> {
    if choices.is_empty() {
        return Vec::new();
    }
    vec![Group { name, choices }]
}

pub fn runs(
    label: impl Into<String>,
    active: Option<bool>,
    note: &'static str,
    run: impl Fn(&Ports) -> Reading<String> + Send + Sync + 'static,
) -> Choice {
    Choice {
        label: label.into(),
        active,
        action: Action::Run(Arc::new(run)),
        note,
    }
}

pub fn plain(label: &str, note: &'static str, action: Action) -> Choice {
    Choice {
        label: label.to_owned(),
        active: None,
        action,
        note,
    }
}
