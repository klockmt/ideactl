use crate::system::ports::FileStore;
use std::collections::BTreeMap;

const HWMON: &str = "/sys/class/hwmon";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SensorPaths {
    pub cpu_temperature: Option<String>,
    pub gpu_temperature: Option<String>,
    pub cpu_clocks: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Temperatures {
    pub cpu_celsius: Option<f64>,
    pub gpu_celsius: Option<f64>,
    /// Clock of the fastest core.
    pub cpu_gigahertz: Option<f64>,
}

/// Maps each hwmon driver name to its directory. The numbers change between boots.
pub fn find_hwmon(files: &dyn FileStore) -> BTreeMap<String, String> {
    let named = |entry: String| {
        let name = files.read_text(&format!("{HWMON}/{entry}/name"))?;
        Some((name.trim().to_owned(), format!("{HWMON}/{entry}")))
    };
    files.list(HWMON).into_iter().filter_map(named).collect()
}

pub fn find_sensors(_files: &dyn FileStore) -> SensorPaths {
    todo!()
}

pub fn read_temperatures(_files: &dyn FileStore, _paths: &SensorPaths) -> Temperatures {
    todo!()
}

pub fn read_number(files: &dyn FileStore, path: &str) -> Option<i64> {
    files.read_text(path)?.trim().parse().ok()
}
