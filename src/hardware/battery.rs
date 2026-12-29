use crate::system::busctl::{
    BusProperties, BusTarget, bus_command, call_bus, read_bus_properties, texts_from,
};
use crate::system::change::apply_change;
use crate::system::ports::{CommandRunner, Ports, Reading};
use serde_json::Value;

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

const UPOWER: BusTarget<'static> = BusTarget {
    service: "org.freedesktop.UPower",
    path: "/org/freedesktop/UPower",
    interface: "org.freedesktop.UPower",
};

/// UPower's numbers for the State property.
const STATES: [(u32, &str); 6] = [
    (1, "charging"),
    (2, "discharging"),
    (3, "empty"),
    (4, "full"),
    (5, "not charging"),
    (6, "not charging"),
];

/// UPower's numbers for ChargeStrategy: bit N of the kernel's power_supply charge types.
const STRATEGIES: [(u32, &str); 3] = [(8, "Fast"), (16, "Standard"), (128, "Long Life")];

/// Share of the factory capacity that is left. A new battery may be a little above 100.
pub fn capacity_percent(full_watt_hours: f64, design_watt_hours: f64) -> f64 {
    full_watt_hours / design_watt_hours * 100.0
}

pub fn find_battery(commands: &dyn CommandRunner) -> Reading<Option<String>> {
    let reply = call_bus(commands, UPOWER, "EnumerateDevices", &[])?;
    let devices = texts_from(&reply)?;
    Ok(devices
        .into_iter()
        .find(|path| path.contains("/battery_BAT")))
}

pub fn read_battery(commands: &dyn CommandRunner, path: &str) -> Reading<Battery> {
    let properties = read_bus_properties(commands, device_at(path))?;
    let cycles = properties.number("ChargeCycles")?;
    let percent = properties.number("Percentage")?;
    let state = lookup(&STATES, properties.number("State")?);
    let watts = properties.number("EnergyRate")?;
    let full_watt_hours = properties.number("EnergyFull")?;
    let design_watt_hours = properties.number("EnergyFullDesign")?;
    let (charge_mode, charge_modes) = charge_modes_in(&properties)?;
    Ok(Battery {
        path: path.to_owned(),
        percent,
        state: state.unwrap_or("unknown"),
        watts,
        full_watt_hours,
        design_watt_hours,
        cycles: (cycles >= 0.0).then_some(cycles as i64),
        charge_mode,
        charge_modes,
    })
}

/// UPower before 1.91 has no charge strategy: the battery then shows without modes.
fn charge_modes_in(
    properties: &BusProperties,
) -> Reading<(Option<&'static str>, Vec<&'static str>)> {
    let Some(supported) = properties
        .get("ChargeStrategiesSupported")
        .and_then(Value::as_f64)
    else {
        return Ok((None, Vec::new()));
    };
    let charge_mode = lookup(&STRATEGIES, properties.number("ChargeStrategy")?);
    let charge_modes = STRATEGIES
        .iter()
        .filter(|(bit, _)| ((supported as i64) & i64::from(*bit)) != 0)
        .map(|(_, name)| *name)
        .collect();
    Ok((charge_mode, charge_modes))
}

/// The name for a UPower number, or `None` when the table does not know it.
fn lookup(table: &[(u32, &'static str)], number: f64) -> Option<&'static str> {
    table
        .iter()
        .find(|(known, _)| f64::from(*known) == number)
        .map(|(_, name)| *name)
}

pub fn set_charge_mode(ports: &Ports, battery_path: &str, mode: &str) -> Reading<String> {
    let command = bus_command(device_at(battery_path), "SetChargeStrategy", &["s", mode]);
    apply_change(ports, &command, &format!("Charge mode set to {mode}"))
}

fn device_at(path: &str) -> BusTarget<'_> {
    BusTarget {
        service: UPOWER.service,
        path,
        interface: "org.freedesktop.UPower.Device",
    }
}
