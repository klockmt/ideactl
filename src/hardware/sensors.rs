use crate::system::ports::FileStore;
use std::collections::BTreeMap;

const HWMON: &str = "/sys/class/hwmon";
const CPUS: &str = "/sys/devices/system/cpu";
const CPU_SENSORS: [&str; 2] = ["k10temp", "coretemp"];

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

pub fn find_sensors(files: &dyn FileStore) -> SensorPaths {
    let hwmon = find_hwmon(files);
    let cpu_sensor = CPU_SENSORS.iter().find_map(|name| hwmon.get(*name));
    SensorPaths {
        cpu_temperature: temperature_file(cpu_sensor),
        gpu_temperature: temperature_file(hwmon.get("amdgpu")),
        cpu_clocks: cpu_clock_paths(files),
    }
}

fn temperature_file(directory: Option<&String>) -> Option<String> {
    directory.map(|found| format!("{found}/temp1_input"))
}

fn cpu_clock_paths(files: &dyn FileStore) -> Vec<String> {
    files
        .list(CPUS)
        .into_iter()
        .filter(|name| is_cpu_directory(name))
        .map(|name| format!("{CPUS}/{name}/cpufreq/scaling_cur_freq"))
        .collect()
}

/// Only `cpu` and its number name a core: `cpufreq` and `cpuidle` sit next to them.
fn is_cpu_directory(name: &str) -> bool {
    name.strip_prefix("cpu").is_some_and(|number| {
        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
    })
}

pub fn read_temperatures(files: &dyn FileStore, paths: &SensorPaths) -> Temperatures {
    Temperatures {
        cpu_celsius: celsius(files, paths.cpu_temperature.as_deref()),
        gpu_celsius: celsius(files, paths.gpu_temperature.as_deref()),
        cpu_gigahertz: fastest_gigahertz(files, &paths.cpu_clocks),
    }
}

/// The kernel gives thousandths of a degree.
fn celsius(files: &dyn FileStore, path: Option<&str>) -> Option<f64> {
    let thousandths = read_number(files, path?)?;
    Some(thousandths as f64 / 1_000.0)
}

/// The clocks are in kHz. Zero, or no readable clock at all, shows no clock.
fn fastest_gigahertz(files: &dyn FileStore, paths: &[String]) -> Option<f64> {
    let khz = paths
        .iter()
        .filter_map(|path| read_number(files, path))
        .fold(0, i64::max);
    (khz > 0).then(|| khz as f64 / 1_000_000.0)
}

pub fn read_number(files: &dyn FileStore, path: &str) -> Option<i64> {
    files.read_text(path)?.trim().parse().ok()
}
