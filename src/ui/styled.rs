use super::hints::Hint;
use super::lines::{Line, Tone};
use super::rows::Row;
use opentui::prelude::*;

/// The style of a tone, in the terminal's own colors so that it follows the user's palette.
fn style_of(tone: Tone, theme: Theme) -> Style {
    match tone {
        Tone::Normal => Style::new().fg(theme.foreground),
        Tone::Muted => Style::new().fg(theme.muted),
        Tone::Accent => Style::new().fg(theme.accent),
        Tone::Good => Style::new().fg(theme.success),
        Tone::Attention => Style::new().fg(theme.warning),
        Tone::Selected => Style::new().fg(Color::BLACK).bg(theme.accent).bold(),
    }
}

/// The pieces of the lines, one per line of the screen, each in the style of its tone.
pub fn spans(lines: &[Line]) -> Vec<Span<'static>> {
    let theme = Theme::terminal();
    let rows = lines.iter().enumerate().flat_map(|(index, line)| {
        let separator = if index == 0 { "" } else { "\n" };
        line.pieces.iter().enumerate().map(move |(at, piece)| {
            let lead = if at == 0 { separator } else { "" };
            let text = format!("{lead}{}", piece.text);
            Span::styled(text, style_of(piece.tone, theme))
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

/// The name of a group in bold, then the choice. The highlighted row is in the selected tone.
pub fn row_spans(row: &Row, theme: Theme) -> Vec<Span<'static>> {
    let tone = if row.highlighted {
        Tone::Selected
    } else {
        Tone::Normal
    };
    let style = style_of(tone, theme);
    let name = if row.highlighted { style } else { style.bold() };
    vec![
        Span::styled(row.name.clone(), name),
        Span::styled(row.text.clone(), style),
    ]
}
