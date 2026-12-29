/// Meaning of a piece of text. The screen turns it into one of the terminal's own colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Muted,
    Good,
    Attention,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub tone: Tone,
}

pub fn line(text: impl Into<String>, tone: Tone) -> Line {
    Line {
        text: text.into(),
        tone,
    }
}

pub fn loading() -> Line {
    line("reading…", Tone::Muted)
}

/// A label and its value in two columns.
pub fn field(label: &str, value: impl AsRef<str>, tone: Tone) -> Line {
    line(format!("{label:<10}{}", value.as_ref()), tone)
}
