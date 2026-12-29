/// A key and what it does right now. The footer shows only the keys that work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hint {
    pub key: &'static str,
    pub meaning: &'static str,
}

/// Where the user is, which decides the keys that do something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Overview,
    Block { choices: bool, speed_row: bool },
    Question,
    Cleaning,
    Editor,
}

impl Hint {
    /// The columns the hint takes, with the space between its key and its meaning.
    pub fn width(self) -> usize {
        self.key.chars().count() + 1 + self.meaning.chars().count()
    }
}

/// The columns of the separator between two hints: ` · `.
const SEPARATOR_WIDTH: usize = 3;

const fn hint(key: &'static str, meaning: &'static str) -> Hint {
    Hint { key, meaning }
}

const QUIT: Hint = hint("q", "quits");

/// The keys that work in this context, in the order the footer shows them.
pub fn hints_for(context: Context) -> Vec<Hint> {
    let mut hints = match context {
        Context::Overview => overview_hints(),
        Context::Block {
            choices: true,
            speed_row,
        } => block_hints(speed_row),
        Context::Block { choices: false, .. } => vec![hint("Esc", "goes back")],
        Context::Question => vec![hint("Enter", "starts"), hint("Esc", "cancels")],
        Context::Cleaning => vec![hint("arrows", "move"), hint("Esc", "stops cleaning")],
        Context::Editor => editor_hints(),
    };
    hints.push(QUIT);
    hints
}

fn overview_hints() -> Vec<Hint> {
    vec![
        hint("arrows", "move"),
        hint("Enter", "opens"),
        hint("1-5", "open directly"),
    ]
}

fn block_hints(speed_row: bool) -> Vec<Hint> {
    let mut hints = Vec::new();
    if speed_row {
        hints.push(hint("Left/Right", "pick speed"));
    }
    hints.extend([
        hint("arrows", "move"),
        hint("Enter", "chooses"),
        hint("Esc", "goes back"),
    ]);
    hints
}

fn editor_hints() -> Vec<Hint> {
    vec![
        hint("Up/Down", "level"),
        hint("Tab", "column"),
        hint("Left/Right", "change"),
        hint("Enter", "saves and uses it"),
        hint("Esc", "cancels"),
    ]
}

/// Packs the hints into lines no wider than `width`. A hint is never split: a narrow footer
/// breaks between hints only.
pub fn wrap_hints(hints: &[Hint], width: usize) -> Vec<Vec<Hint>> {
    let mut lines: Vec<Vec<Hint>> = Vec::new();
    let mut used = 0;
    for &hint in hints {
        let fits = used + SEPARATOR_WIDTH + hint.width() <= width;
        match lines.last_mut() {
            Some(line) if fits => {
                line.push(hint);
                used += SEPARATOR_WIDTH + hint.width();
            }
            _ => {
                lines.push(vec![hint]);
                used = hint.width();
            }
        }
    }
    lines
}
