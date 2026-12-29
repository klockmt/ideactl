use super::hints::Hint;
use super::lines::{Line, Tone};
use super::rows::Row;
use opentui::prelude::*;

/// The lines of a text, each in the color of its tone.
pub fn spans(lines: &[Line]) -> Vec<Span<'static>> {
    let theme = Theme::terminal();
    let color = |tone| match tone {
        Tone::Normal => theme.foreground,
        Tone::Muted => theme.muted,
        Tone::Accent => theme.accent,
        Tone::Good => theme.success,
        Tone::Attention => theme.warning,
    };
    let rows = lines.iter().enumerate().flat_map(|(index, line)| {
        let separator = if index == 0 { "" } else { "\n" };
        line.pieces.iter().enumerate().map(move |(at, piece)| {
            let lead = if at == 0 { separator } else { "" };
            let text = format!("{lead}{}", piece.text);
            Span::styled(text, Style::new().fg(color(piece.tone)))
        })
    });
    rows.collect()
}

/// Each key in bold, what it does in muted text, joined by ` · `.
pub fn hint_spans(hints: &[Hint]) -> Vec<Span<'static>> {
    let theme = Theme::terminal();
    let muted = Style::new().fg(theme.muted);
    let key = Style::new().fg(theme.foreground).bold();
    let mut spans = Vec::new();
    for (index, hint) in hints.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(" · ", muted));
        }
        spans.push(Span::styled(hint.key, key));
        spans.push(Span::styled(format!(" {}", hint.meaning), muted));
    }
    spans
}

/// The name of a group in bold, then the choice. The highlighted row has the theme's highlight.
pub fn row_spans(row: &Row, theme: Theme) -> Vec<Span<'static>> {
    let base = if row.highlighted {
        Style::new().fg(theme.highlight_fg).bold()
    } else {
        Style::new()
    };
    vec![
        Span::styled(row.name.clone(), base.bold()),
        Span::styled(row.text.clone(), base),
    ]
}
