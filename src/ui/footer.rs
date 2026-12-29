use super::hints::{Hint, wrap_hints};
use super::lines::{Line, Tone, line};
use super::styled::{hint_spans, spans};
use opentui::prelude::*;
use std::cell::RefCell;

/// The footer's padding on both sides, which the keys do not use.
const PADDING: usize = 2;

/// The bottom of the screen: the message of the last change on its own row, then the keys that
/// work now, in as many rows as the width needs.
pub struct Footer {
    pub view: View,
    app: App,
    message: Text,
    hints: View,
    /// One text per line of keys, as many as the width needs.
    hint_lines: RefCell<Vec<Text>>,
}

impl Footer {
    pub fn new(app: &App) -> Self {
        let message = Text::new(app, " ");
        let message_row = View::new(app).column().min_height(1).child(&message);
        let hints = View::new(app).column();
        let view = View::new(app)
            .column()
            .shrink(0.0)
            .padding_x(1)
            .child(&message_row)
            .child(&hints);
        Self {
            view,
            app: app.clone(),
            message,
            hints,
            hint_lines: RefCell::default(),
        }
    }

    /// An empty message keeps its row, so the keys do not move when a message comes and goes.
    pub fn draw(&self, message: Option<&Line>, hints: &[Hint]) {
        let blank = line(" ", Tone::Normal);
        self.message
            .set_text(spans(std::slice::from_ref(message.unwrap_or(&blank))));
        self.draw_hint_lines(hints);
    }

    /// Breaks the keys into lines the footer can show. Each line is a text that never wraps.
    fn draw_hint_lines(&self, hints: &[Hint]) {
        let width = usize::from(self.app.size().0).saturating_sub(PADDING);
        let lines = wrap_hints(hints, width);
        let mut texts = self.hint_lines.borrow_mut();
        while texts.len() > lines.len() {
            texts.pop().inspect(|text| text.detach());
        }
        while texts.len() < lines.len() {
            let text = Text::new(&self.app, "").wrap(WrapMode::None);
            self.hints.add(&text);
            texts.push(text);
        }
        for (text, line) in texts.iter().zip(&lines) {
            text.set_text(hint_spans(line));
        }
    }
}
