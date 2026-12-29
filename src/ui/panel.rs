use super::blocks::{Block, COLUMNS};
use super::curve_editor::{CurveEdit, EDITOR_HELP};
use super::details::{Action, Choice, Detail, detail_of};
use super::lines::{Line, Tone, line};
use crate::hardware::fan::{Cleaning, follow_curve};
use crate::monitor::Monitor;
use crate::state::{AppState, Change};
use crate::system::ports::{Ports, Reading};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::thread;

const CLEANING_QUESTION: &str =
    "The fan gets loud and slows down in turns. Enter starts, Esc cancels.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Tab,
    Enter,
    Escape,
    Char(char),
}

/// What the threads that read and change the machine tell the panel.
pub enum News {
    Changed(Change),
    Reported(Reading<String>),
    CleaningEnded(Reading<String>),
}

/// Hands news over to the thread that draws.
pub type Outbox = Arc<dyn Fn(News) + Send + Sync>;

/// Holds the selection and turns keys into actions. It knows nothing about drawing.
pub struct Panel {
    pub state: AppState,
    pub selected: Block,
    pub opened: bool,
    /// `None` until the user moves it: it stays on the current choice, also when that one is only
    /// read after the block was opened.
    cursor: Option<usize>,
    pub message: Option<Line>,
    asking: bool,
    edit: Option<CurveEdit>,
    cleaning: Option<Arc<Cleaning>>,
    ports: Ports,
    outbox: Outbox,
    monitor: Arc<Monitor>,
}

impl Panel {
    /// Starts reading the machine at once; dropping the panel stops it.
    pub fn start(ports: Ports, outbox: Outbox) -> Self {
        let publish = Arc::clone(&outbox);
        let monitor = Monitor::new(
            ports.clone(),
            Arc::new(move |change| publish(News::Changed(change))),
        );
        monitor.start();
        Self {
            state: AppState::default(),
            selected: Block::Performance,
            opened: false,
            cursor: None,
            message: None,
            asking: false,
            edit: None,
            cleaning: None,
            ports,
            outbox,
            monitor,
        }
    }

    pub fn dry_run(&self) -> bool {
        self.ports.dry_run
    }

    pub fn detail(&self) -> Detail {
        match &self.edit {
            Some(table) => Detail {
                lines: table.lines(),
                choices: Vec::new(),
            },
            None => detail_of(self.selected, &self.state),
        }
    }

    pub fn receive(&mut self, news: News) {
        match news {
            News::Changed(change) => change(&mut self.state),
            News::Reported(result) => self.report(result),
            News::CleaningEnded(result) => {
                self.cleaning = None;
                self.state.cleaning_left = None;
                self.report(result);
            }
        }
    }

    /// Breaks when the user asked to quit.
    pub fn press(&mut self, key: Key) -> ControlFlow<()> {
        match key {
            Key::Char('q') => return ControlFlow::Break(()),
            _ if self.edit.is_some() => self.press_in_editor(key),
            _ if self.opened => self.press_in_detail(key),
            _ => self.press_in_overview(key),
        }
        ControlFlow::Continue(())
    }

    pub fn open(&mut self, block: Block) {
        self.selected = block;
        self.opened = true;
        self.message = None;
        self.cursor = None;
    }

    /// The highlighted one of these choices.
    pub fn cursor_in(&self, choices: &[Choice]) -> usize {
        let active = || {
            choices
                .iter()
                .position(|choice| choice.active == Some(true))
        };
        self.cursor.or_else(active).unwrap_or(0)
    }

    pub fn choose(&mut self, index: usize) {
        let Some(choice) = self.detail().choices.into_iter().nth(index) else {
            return;
        };
        self.cursor = Some(index);
        match choice.action {
            Action::Clean => self.clean(),
            Action::EditCurve => self.start_edit(),
            Action::Run(run) => self.perform(move |ports| run(ports)),
        }
    }

    fn press_in_overview(&mut self, key: Key) {
        let block = self.selected;
        let position = Block::ALL
            .iter()
            .position(|&known| known == block)
            .unwrap_or(0);
        match key {
            Key::Up => self.selected = move_in_column(block, -1),
            Key::Down => self.selected = move_in_column(block, 1),
            Key::Left => self.selected = move_to_column(block, 0),
            Key::Right => self.selected = move_to_column(block, 1),
            Key::Tab => self.selected = Block::ALL[(position + 1) % Block::ALL.len()],
            Key::Enter => self.open(block),
            Key::Char(digit @ '1'..='5') => self.open(Block::ALL[digit as usize - '1' as usize]),
            _ => {}
        }
    }

    fn press_in_detail(&mut self, key: Key) {
        let choices = self.detail().choices;
        let cursor = self.cursor_in(&choices);
        match key {
            Key::Up => self.cursor = Some(cursor.saturating_sub(1)),
            Key::Down if cursor + 1 < choices.len() => self.cursor = Some(cursor + 1),
            Key::Enter => self.choose(cursor),
            Key::Escape => self.go_back(),
            _ => {}
        }
    }

    fn press_in_editor(&mut self, key: Key) {
        let (Some(table), Some(control)) = (&mut self.edit, &self.state.fan_control) else {
            return self.end_edit();
        };
        match key {
            Key::Up => table.move_row(-1),
            Key::Down => table.move_row(1),
            Key::Tab => table.next_column(),
            Key::Left => table.change_value(false, control),
            Key::Right => table.change_value(true, control),
            Key::Escape => self.end_edit(),
            Key::Enter => {
                let levels = std::mem::take(&mut table.levels);
                self.end_edit();
                self.perform(move |ports| follow_curve(ports, &levels));
            }
            Key::Char(_) => {}
        }
    }

    /// Esc undoes one thing at a time: the question, the cleaning, then the open block.
    fn go_back(&mut self) {
        if let (false, Some(cleaning)) = (self.asking, &self.cleaning) {
            return cleaning.cancel();
        }
        self.opened = self.asking;
        self.asking = false;
        self.message = None;
    }

    fn start_edit(&mut self) {
        let Some(control) = &self.state.fan_control else {
            return;
        };
        self.edit = Some(CurveEdit::new(control));
        self.message = Some(line(EDITOR_HELP, Tone::Muted));
    }

    fn end_edit(&mut self) {
        self.edit = None;
        self.message = None;
    }

    fn perform(&mut self, run: impl FnOnce(&Ports) -> Reading<String> + Send + 'static) {
        self.message = Some(line("working…", Tone::Muted));
        let (ports, outbox) = (self.ports.clone(), Arc::clone(&self.outbox));
        let monitor = Arc::clone(&self.monitor);
        thread::spawn(move || {
            outbox(News::Reported(run(&ports)));
            monitor.refresh_battery();
        });
    }

    fn clean(&mut self) {
        if self.cleaning.is_some() {
            return;
        }
        self.asking = !self.asking;
        if self.asking {
            self.message = Some(line(CLEANING_QUESTION, Tone::Attention));
            return;
        }
        self.message = Some(line("Cleaning. Esc stops it.", Tone::Muted));
        let cleaning = Arc::new(Cleaning::start(&self.ports));
        self.cleaning = Some(Arc::clone(&cleaning));
        let outbox = Arc::clone(&self.outbox);
        thread::spawn(move || {
            let result = cleaning.wait(|seconds| {
                outbox(News::Changed(Box::new(move |state| {
                    state.cleaning_left = Some(seconds)
                })));
            });
            outbox(News::CleaningEnded(result));
        });
    }

    fn report(&mut self, result: Reading<String>) {
        self.message = Some(match result {
            Ok(message) => line(message, Tone::Good),
            Err(reason) => line(reason, Tone::Attention),
        });
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.monitor.stop();
    }
}

/// The column and the row of a block.
fn place_of(block: Block) -> (usize, usize) {
    let rows = COLUMNS
        .iter()
        .map(|column| column.iter().position(|&known| known == block));
    let found = rows
        .enumerate()
        .find_map(|(column, row)| Some((column, row?)));
    found.unwrap_or((0, 0))
}

fn move_in_column(block: Block, step: isize) -> Block {
    let (column, row) = place_of(block);
    let target = row
        .checked_add_signed(step)
        .and_then(|row| COLUMNS[column].get(row));
    target.copied().unwrap_or(block)
}

/// Keeps the row when the other column has one there, otherwise takes its last block.
fn move_to_column(block: Block, target: usize) -> Block {
    let (column, row) = place_of(block);
    if column == target {
        return block;
    }
    COLUMNS[target]
        .get(row)
        .or(COLUMNS[target].last())
        .copied()
        .unwrap_or(block)
}
