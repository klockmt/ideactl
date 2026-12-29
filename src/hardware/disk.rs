use crate::system::busctl::{BusProperties, BusTarget, call_bus, texts_from};
use crate::system::ports::{CommandRunner, Reading};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub model: String,
    pub percent_used: f64,
    pub hours: f64,
    pub written_bytes: f64,
    pub media_errors: f64,
    pub warnings: Vec<String>,
}

const UDISKS: &str = "org.freedesktop.UDisks2";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";
const MANAGER: BusTarget<'static> = BusTarget {
    service: UDISKS,
    path: "/org/freedesktop/UDisks2",
    interface: "org.freedesktop.DBus.ObjectManager",
};

/// Reads every NVMe disk through UDisks, which needs no password.
/// shortcut: SATA disks are left out, add UDisks' Drive.Ata when a laptop needs it.
pub fn read_disks(commands: &dyn CommandRunner) -> Reading<Vec<Disk>> {
    let objects = call_bus(commands, MANAGER, "GetManagedObjects", &[])?;
    let Value::Object(entries) = objects else {
        return Err("UDisks sent no list of disks".to_owned());
    };
    entries
        .iter()
        .filter(|(_, interfaces)| interfaces.get(NVME).is_some())
        .map(|(path, interfaces)| read_disk(commands, path, interfaces))
        .collect()
}

fn read_disk(commands: &dyn CommandRunner, path: &str, interfaces: &Value) -> Reading<Disk> {
    let drive = BusProperties::from_variants(interfaces.get(DRIVE).unwrap_or(&Value::Null))?;
    let controller = BusProperties::from_variants(interfaces.get(NVME).unwrap_or(&Value::Null))?;
    let target = BusTarget {
        service: UDISKS,
        path,
        interface: NVME,
    };
    let reply = call_bus(commands, target, "SmartGetAttributes", &["a{sv}", "0"])?;
    let smart = BusProperties::from_variants(&reply)?;
    Ok(Disk {
        model: model_of(&drive),
        percent_used: smart.number("percent_used")?,
        hours: controller.number("SmartPowerOnHours")?,
        written_bytes: smart.number("total_data_written")?,
        media_errors: smart.number("media_errors")?,
        warnings: texts_from(
            controller
                .get("SmartCriticalWarning")
                .unwrap_or(&Value::Null),
        )?,
    })
}

fn model_of(drive: &BusProperties) -> String {
    match drive.get("Model") {
        None | Some(Value::Null) => "NVMe disk".to_owned(),
        Some(Value::String(model)) => model.clone(),
        Some(other) => other.to_string(),
    }
}
