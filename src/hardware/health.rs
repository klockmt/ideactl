use super::battery::{Battery, capacity_percent};
use super::disk::Disk;

const MINIMUM_CAPACITY_PERCENT: f64 = 80.0;
const MAXIMUM_WEAR_PERCENT: f64 = 80.0;

/// What needs attention. Empty means healthy.
pub type Problems = Vec<String>;

pub fn battery_problems(battery: &Battery) -> Problems {
    let capacity = capacity_percent(battery.full_watt_hours, battery.design_watt_hours);
    if capacity >= MINIMUM_CAPACITY_PERCENT {
        return Vec::new();
    }
    vec![format!(
        "holds {} % of its factory capacity",
        capacity.floor()
    )]
}

pub fn disk_problems(disk: &Disk) -> Problems {
    let mut problems: Problems = disk
        .warnings
        .iter()
        .map(|warning| format!("warns about {warning}"))
        .collect();
    if disk.percent_used >= MAXIMUM_WEAR_PERCENT {
        problems.push(format!("{} % worn", disk.percent_used));
    }
    if disk.media_errors > 0.0 {
        problems.push(format!("{} read or write errors", disk.media_errors));
    }
    problems
}
