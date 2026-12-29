/// Meaning of a piece of text. The screen turns it into one of the terminal's own colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Muted,
    Good,
    Attention,
}

/// A run of text in one tone. A line is made of pieces, so a label and its value can differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub pieces: Vec<Piece>,
}

impl Line {
    /// The text without its tones, for the tests and for the places that need one string.
    pub fn text(&self) -> String {
        self.pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect()
    }
}

/// Wide enough for "Hold speed", the longest group name, and a space after it.
pub const LABEL_WIDTH: usize = 11;
/// Each cell is an eighth of the scale, so a meter stays one width everywhere.
const METER_CELLS: usize = 8;

pub fn piece(text: impl Into<String>, tone: Tone) -> Piece {
    Piece {
        text: text.into(),
        tone,
    }
}

pub fn line(text: impl Into<String>, tone: Tone) -> Line {
    Line {
        pieces: vec![piece(text, tone)],
    }
}

pub fn loading() -> Line {
    line("reading…", Tone::Muted)
}

/// A label and its value in two columns.
pub fn field(label: &str, value: impl AsRef<str>, tone: Tone) -> Line {
    line(
        format!("{label:<w$}{}", value.as_ref(), w = LABEL_WIDTH),
        tone,
    )
}

/// A value with a natural scale: the meter shows where it is, the number says what it is.
pub fn metered(label: &str, fraction: f64, value: impl AsRef<str>, tone: Tone) -> Line {
    field(
        label,
        format!("{} {}", meter(fraction), value.as_ref()),
        tone,
    )
}

/// Full cells up to `fraction` of the scale, empty ones after it. Out-of-range values are clamped.
pub fn meter(fraction: f64) -> String {
    let filled = (fraction.clamp(0.0, 1.0) * METER_CELLS as f64).round() as usize;
    format!("{}{}", "█".repeat(filled), "░".repeat(METER_CELLS - filled))
}

/// The text with its first letter in capitals, for the words the system gives in lower case.
pub fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
