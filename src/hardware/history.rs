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
pub fn record_capacity(_ports: &Ports, _battery: &Battery) -> Reading<Vec<CapacityRecord>> {
    todo!()
}
