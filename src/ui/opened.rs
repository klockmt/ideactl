use opentui::prelude::*;

/// A blank row and two lines for the note of the highlighted choice, so the block keeps its
/// height when the highlight moves.
const NOTE_ROWS: u16 = 3;

/// The open block: its readings, its choice rows, the question, the note and what follows.
pub struct Opened {
    pub view: View,
    pub readings: Text,
    pub rows: View,
    pub question: Text,
    pub note: Text,
    pub note_box: View,
    pub after: Text,
}

impl Opened {
    pub fn new(app: &App) -> Self {
        let note = Text::new(app, "").fg(app.theme().muted);
        let opened = Self {
            view: shell(app),
            readings: Text::new(app, "").padding_edge(Edge::Bottom, 1),
            rows: View::new(app).column().align_items(Align::Stretch),
            question: Text::new(app, "").padding_edge(Edge::Top, 1).visible(false),
            note_box: note_area(app, &note),
            note,
            after: Text::new(app, "").padding_edge(Edge::Top, 1),
        };
        opened.arrange();
        opened
    }

    fn arrange(&self) {
        self.view
            .child(&self.readings)
            .child(&self.rows)
            .child(&self.question)
            .child(&self.note_box)
            .child(&self.after);
    }
}

/// The frame of the open block: hidden until a block is opened.
fn shell(app: &App) -> View {
    framed(app)
        .border_color(app.theme().accent)
        .align_items(Align::Stretch)
        .visible(false)
}

/// The note of the highlighted choice, below a blank row and above nothing: its height is kept.
fn note_area(app: &App, note: &Text) -> View {
    let area = View::new(app)
        .column()
        .padding_edge(Edge::Top, 1)
        .min_height(NOTE_ROWS);
    area.add(note);
    area
}

/// A box with a rounded border, for the blocks on the main screen and the open one.
pub fn framed(app: &App) -> View {
    View::new(app)
        .column()
        .border(BorderStyle::Rounded)
        .padding_x(1)
        .shrink(0.0)
}
