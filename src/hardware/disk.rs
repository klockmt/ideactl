use crate::system::ports::{CommandRunner, Reading};

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub model: String,
    pub percent_used: f64,
    pub hours: f64,
    pub written_bytes: f64,
    pub media_errors: f64,
    pub warnings: Vec<String>,
}

/// Reads every NVMe disk through UDisks, which needs no password.
/// shortcut: SATA disks are left out, add UDisks' Drive.Ata when a laptop needs it.
pub fn read_disks(_commands: &dyn CommandRunner) -> Reading<Vec<Disk>> {
    todo!()
}
