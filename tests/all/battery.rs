use crate::fakes::FakeMachine;
use ideactl::hardware::battery::{
    Battery, capacity_percent, find_battery, read_battery, set_charge_mode,
};
use ideactl::hardware::history::{CapacityRecord, record_capacity};
use ideactl::system::ports::FileStore;
use serde_json::{Value, json};

const PATH: &str = "/org/freedesktop/UPower/devices/battery_BAT0";
const HISTORY: &str = "/state/ideactl/battery.jsonl";

fn sample_battery() -> Battery {
    Battery {
        path: PATH.to_owned(),
        percent: 97.0,
        state: "full",
        watts: 0.0,
        full_watt_hours: 50.74,
        design_watt_hours: 50.0,
        cycles: Some(64),
        charge_mode: Some("Fast"),
        charge_modes: vec!["Fast", "Standard", "Long Life"],
    }
}

fn upower_reply() -> Value {
    json!({
        "Percentage": { "data": 97 },
        "State": { "data": 4 },
        "EnergyRate": { "data": 0 },
        "EnergyFull": { "data": 50.74 },
        "EnergyFullDesign": { "data": 50 },
        "ChargeCycles": { "data": 64 },
        "ChargeStrategy": { "data": 8 },
        "ChargeStrategiesSupported": { "data": 152 },
    })
}

#[test]
fn finds_the_laptop_battery_among_the_upower_devices() {
    let machine = FakeMachine::default();
    machine.commands.answer_bus(
        "EnumerateDevices",
        json!(["/org/freedesktop/UPower/devices/line_power_ADP0", PATH]),
    );
    assert_eq!(
        find_battery(machine.commands.as_ref()),
        Ok(Some(PATH.to_owned()))
    );
}

#[test]
fn reads_charge_capacity_and_the_charge_modes_the_laptop_accepts() {
    let machine = FakeMachine::default();
    machine.commands.answer_bus("GetAll", upower_reply());
    assert_eq!(
        read_battery(machine.commands.as_ref(), PATH),
        Ok(sample_battery())
    );
}

#[test]
fn shows_unknown_cycles_as_missing_not_as_minus_one() {
    let machine = FakeMachine::default();
    let mut reply = upower_reply();
    reply["ChargeCycles"] = json!({ "data": -1 });
    machine.commands.answer_bus("GetAll", reply);
    assert_eq!(
        read_battery(machine.commands.as_ref(), PATH).map(|battery| battery.cycles),
        Ok(None)
    );
}

#[test]
fn works_without_charge_modes_on_an_older_upower() {
    let machine = FakeMachine::default();
    let mut reply = upower_reply();
    reply
        .as_object_mut()
        .expect("the reply is a dictionary")
        .remove("ChargeStrategiesSupported");
    machine.commands.answer_bus("GetAll", reply);
    let battery = read_battery(machine.commands.as_ref(), PATH).expect("reads the battery");
    assert_eq!(battery.charge_mode, None);
    assert!(battery.charge_modes.is_empty());
}

#[test]
fn compares_the_capacity_with_the_factory_one() {
    let battery = sample_battery();
    let percent = capacity_percent(battery.full_watt_hours, battery.design_watt_hours);
    assert!((percent - 101.48).abs() < 0.005);
}

#[test]
fn sets_the_charge_mode_through_upower() {
    let machine = FakeMachine::default();
    machine.commands.answer("SetChargeStrategy", "");
    assert_eq!(
        set_charge_mode(&machine.ports(), PATH, "Long Life"),
        Ok("Charge mode set to Long Life".to_owned())
    );
    assert!(machine.commands.calls()[0].ends_with("Device SetChargeStrategy s Long Life"));
}

#[test]
fn records_once_a_day() {
    let machine = FakeMachine::default();
    let ports = machine.ports();
    record_capacity(&ports, &sample_battery()).expect("records today");
    let later = Battery {
        full_watt_hours: 49.0,
        ..sample_battery()
    };
    assert_eq!(
        record_capacity(&ports, &later),
        Ok(vec![CapacityRecord {
            day: "2026-12-28".to_owned(),
            full_watt_hours: 50.74,
            design_watt_hours: 50.0,
            cycles: Some(64),
        }])
    );
}

#[test]
fn keeps_older_days_and_lines_it_cannot_read() {
    let machine = FakeMachine::default();
    let older = r#"{"day":"2026-12-01","fullWattHours":51,"designWattHours":50,"cycles":60}"#;
    machine.files.put(HISTORY, format!("{older}\nnot json"));
    let records = record_capacity(&machine.ports(), &sample_battery()).expect("keeps the history");
    let days: Vec<&str> = records.iter().map(|record| record.day.as_str()).collect();
    assert_eq!(days, vec!["2026-12-01", "2026-12-28"]);
    let text = machine
        .files
        .read_text(HISTORY)
        .expect("the history is written");
    assert!(text.starts_with(&format!("{older}\nnot json\n{{")));
}

#[test]
fn writes_nothing_under_dry_run() {
    let machine = FakeMachine {
        dry_run: true,
        ..FakeMachine::default()
    };
    let records = record_capacity(&machine.ports(), &sample_battery()).expect("reports today");
    assert_eq!(records.len(), 1);
    assert!(machine.files.list("/state/ideactl").is_empty());
}
