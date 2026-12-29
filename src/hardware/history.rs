use super::battery::Battery;
use crate::system::ports::{Ports, Reading};
use serde::{Deserialize, Serialize};

/// The battery's real capacity on one day. The names in the file are the ones version 0.1 wrote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapacityRecord {
    pub day: String,
    pub full_watt_hours: f64,
    pub design_watt_hours: f64,
    pub cycles: Option<i64>,
}

/// Adds today's capacity, at most once a day, and returns every record, oldest first.
pub fn record_capacity(ports: &Ports, battery: &Battery) -> Reading<Vec<CapacityRecord>> {
    let path = format!("{}/battery.jsonl", ports.state_directory);
    let text = ports.files.read_text(&path).unwrap_or_default();
    let mut records = parse_records(&text);
    if records.iter().any(|record| record.day == ports.today) {
        return Ok(records);
    }
    let added = CapacityRecord {
        day: ports.today.clone(),
        full_watt_hours: battery.full_watt_hours,
        design_watt_hours: battery.design_watt_hours,
        cycles: battery.cycles,
    };
    if !ports.dry_run {
        let line =
            serde_json::to_string(&added).map_err(|error| format!("battery history: {error}"))?;
        ports.files.write_text(&path, &append_line(&text, &line))?;
    }
    records.push(added);
    Ok(records)
}

fn parse_records(text: &str) -> Vec<CapacityRecord> {
    text.split('\n')
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Keeps the lines this version cannot read: they may come from a newer one.
fn append_line(text: &str, line: &str) -> String {
    let separator = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    format!("{text}{separator}{line}\n")
}
