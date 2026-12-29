use ideactl::ui::lines::{Tone, field, meter, metered, sentence};

#[test]
fn a_meter_fills_eight_cells_for_its_fraction_of_the_scale() {
    assert_eq!(meter(0.0).text(), "────────");
    assert_eq!(meter(0.5).text(), "━━━━────");
    assert_eq!(meter(0.97).text(), "━━━━━━━━");
}

#[test]
fn a_meter_stays_inside_its_scale() {
    assert_eq!(meter(-1.0).text(), "────────");
    assert_eq!(meter(2.0).text(), "━━━━━━━━");
}

#[test]
fn filled_cells_are_heavy_and_accent_and_empty_ones_thin_and_muted() {
    let pieces = meter(0.5).pieces;
    assert_eq!(pieces[0].text, "━━━━");
    assert_eq!(pieces[0].tone, Tone::Accent);
    assert_eq!(pieces[1].text, "────");
    assert_eq!(pieces[1].tone, Tone::Muted);
}

#[test]
fn a_metered_value_puts_its_meter_between_the_label_and_the_number() {
    let line = metered("CPU", 0.5, "47 °C", Tone::Normal);
    assert_eq!(line.text(), "CPU        ━━━━──── 47 °C");
    assert_eq!(line.pieces[0].tone, Tone::Muted);
    assert_eq!(line.pieces.last().unwrap().tone, Tone::Normal);
}

#[test]
fn a_label_is_padded_to_the_label_column_and_the_value_follows() {
    assert_eq!(
        field("Hold speed", "3000 rpm", Tone::Normal).text(),
        "Hold speed 3000 rpm"
    );
    assert_eq!(
        field("Speed", "1800 rpm", Tone::Normal).text(),
        "Speed      1800 rpm"
    );
}

#[test]
fn a_system_word_is_shown_with_its_first_letter_in_capitals() {
    assert_eq!(sentence("full"), "Full");
    assert_eq!(sentence("not charging"), "Not charging");
    assert_eq!(sentence(""), "");
}

#[test]
fn a_label_stays_muted_and_only_the_value_takes_the_tone() {
    let line = field("Battery", "OK, 101 %", Tone::Good);
    assert_eq!(line.pieces[0].tone, Tone::Muted);
    assert_eq!(line.pieces[1].tone, Tone::Good);
}
