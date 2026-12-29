use crate::system::ports::{CommandRunner, Ports, Reading};

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub path: String,
    pub percent: f64,
    pub state: &'static str,
    pub watts: f64,
    pub full_watt_hours: f64,
    pub design_watt_hours: f64,
    pub cycles: Option<i64>,
    pub charge_mode: Option<&'static str>,
    pub charge_modes: Vec<&'static str>,
}

/// Share of the factory capacity that is left. A new battery may be a little above 100.
pub fn capacity_percent(_full_watt_hours: f64, _design_watt_hours: f64) -> f64 {
    todo!()
}

pub fn find_battery(_commands: &dyn CommandRunner) -> Reading<Option<String>> {
    todo!()
}

pub fn read_battery(_commands: &dyn CommandRunner, _path: &str) -> Reading<Battery> {
    todo!()
}

pub fn set_charge_mode(_ports: &Ports, _battery_path: &str, _mode: &str) -> Reading<String> {
    todo!()
}
