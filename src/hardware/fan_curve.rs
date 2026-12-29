/// One step of the user's automatic mode: it starts at either temperature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FanLevel {
    pub rpm: u32,
    pub cpu: u32,
    pub board: u32,
}

/// Reads the kernel module's table, or `None` when it is not one.
///
/// ```
/// # use ideactl::hardware::fan_curve::parse_curve;
/// assert_eq!(parse_curve("1000:65:46 1800:70:48").unwrap()[0].cpu, 65);
/// ```
pub fn parse_curve(text: &str) -> Option<Vec<FanLevel>> {
    let levels: Option<Vec<FanLevel>> = text.split_whitespace().map(parse_level).collect();
    levels.filter(|levels| !levels.is_empty())
}

fn parse_level(text: &str) -> Option<FanLevel> {
    let numbers: Option<Vec<u32>> = text.split(':').map(|number| number.parse().ok()).collect();
    match numbers?[..] {
        [rpm, cpu, board] => Some(FanLevel { rpm, cpu, board }),
        _ => None,
    }
}

pub fn format_curve(levels: &[FanLevel]) -> String {
    let words = levels
        .iter()
        .map(|FanLevel { rpm, cpu, board }| format!("{rpm}:{cpu}:{board}"));
    words.collect::<Vec<_>>().join(" ")
}
