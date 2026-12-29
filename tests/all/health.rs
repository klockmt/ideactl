use crate::fakes::FakeMachine;
use ideactl::hardware::battery::Battery;
use ideactl::hardware::disk::{Disk, read_disks};
use ideactl::hardware::health::{battery_problems, disk_problems};
use serde_json::json;

fn sample_disk() -> Disk {
    Disk {
        model: "SAMSUNG MZAMX512HCLV-00BL2".to_owned(),
        percent_used: 20.0,
        hours: 1140.0,
        written_bytes: 6_841_523_200_000.0,
        media_errors: 0.0,
        warnings: Vec::new(),
    }
}

fn battery_holding(full_watt_hours: f64) -> Battery {
    Battery {
        path: "/battery_BAT0".to_owned(),
        percent: 97.0,
        state: "full",
        watts: 0.0,
        full_watt_hours,
        design_watt_hours: 50.0,
        cycles: Some(64),
        charge_mode: None,
        charge_modes: Vec::new(),
    }
}

#[test]
fn reads_the_nvme_disk_and_skips_the_usb_one() {
    let machine = FakeMachine::default();
    machine.commands.answer_bus(
        "GetManagedObjects",
        json!({
            "/org/freedesktop/UDisks2/drives/internal": {
                "org.freedesktop.UDisks2.Drive": { "Model": { "data": "SAMSUNG MZAMX512HCLV-00BL2" } },
                "org.freedesktop.UDisks2.NVMe.Controller": {
                    "SmartPowerOnHours": { "data": 1140 },
                    "SmartCriticalWarning": { "data": [] },
                },
            },
            "/org/freedesktop/UDisks2/drives/usb": {
                "org.freedesktop.UDisks2.Drive": { "Model": { "data": "USB disk" } },
            },
        }),
    );
    machine.commands.answer_bus(
        "SmartGetAttributes",
        json!({
            "percent_used": { "data": 20 },
            "total_data_written": { "data": 6_841_523_200_000_i64 },
            "media_errors": { "data": 0 },
        }),
    );
    assert_eq!(
        read_disks(machine.commands.as_ref()),
        Ok(vec![sample_disk()])
    );
}

#[test]
fn a_battery_needs_attention_below_80_percent_of_the_factory_capacity() {
    assert_eq!(
        battery_problems(&battery_holding(40.0)),
        Vec::<String>::new()
    );
    assert_eq!(
        battery_problems(&battery_holding(39.9)),
        vec!["holds 79 % of its factory capacity".to_owned()]
    );
}

#[test]
fn a_disk_needs_attention_from_80_percent_of_wear() {
    let worn = |percent_used: f64| Disk {
        percent_used,
        ..sample_disk()
    };
    assert_eq!(disk_problems(&worn(79.0)), Vec::<String>::new());
    assert_eq!(disk_problems(&worn(80.0)), vec!["80 % worn".to_owned()]);
}

#[test]
fn a_disk_needs_attention_for_any_error_or_warning() {
    let disk = Disk {
        media_errors: 1.0,
        warnings: vec!["spare".to_owned()],
        ..sample_disk()
    };
    assert_eq!(
        disk_problems(&disk),
        vec![
            "warns about spare".to_owned(),
            "1 read or write errors".to_owned()
        ]
    );
}
