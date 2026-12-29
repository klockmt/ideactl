/// Meaning of a piece of text. The screen turns it into one of the terminal's own colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Muted,
    /// The terminal's accent: the filled part of a meter.
    Accent,
    Good,
    Attention,
    /// The chosen row or cell: black on the accent, in bold.
    Selected,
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

/// A label, muted, and its value in the tone of the value: the label never takes a verdict's color.
pub fn field(label: &str, value: impl AsRef<str>, tone: Tone) -> Line {
    Line {
        pieces: vec![
            piece(format!("{label:<w$}", w = LABEL_WIDTH), Tone::Muted),
            piece(value.as_ref(), tone),
        ],
    }
}

/// A value with a natural scale: the meter shows where it is, the number says what it is.
pub fn metered(label: &str, fraction: f64, value: impl AsRef<str>, tone: Tone) -> Line {
    let mut pieces = vec![piece(format!("{label:<w$}", w = LABEL_WIDTH), Tone::Muted)];
    pieces.extend(meter(fraction).pieces);
    pieces.push(piece(format!(" {}", value.as_ref()), tone));
    Line { pieces }
}

/// Filled cells up to `fraction` of the scale, then empty ones. The filled ones are heavy and in the
/// accent; the empty ones are thin and muted, so the two read apart without their color.
/// Out-of-range values are clamped.
pub fn meter(fraction: f64) -> Line {
    let filled = (fraction.clamp(0.0, 1.0) * METER_CELLS as f64).round() as usize;
    Line {
        pieces: vec![
            piece("━".repeat(filled), Tone::Accent),
            piece("─".repeat(METER_CELLS - filled), Tone::Muted),
        ],
    }
}

/// The text with its first letter in capitals, for the words the system gives in lower case.
pub fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
