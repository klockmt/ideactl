use crate::system::ports::FileStore;

const DRIVER: &str = "/sys/kernel/ryzen_smu_drv";
const SERVICES: &str = "/sys/fs/cgroup/system.slice";

/// Where each value sits in the table, in 32-bit floats. Same order as in ryzenadj.
const PEAK_LIMIT: usize = 2;
const PACKAGE_POWER: usize = 3;
const SUSTAINED_LIMIT: usize = 4;
const TEMPERATURE_LIMIT: usize = 16;

/// Table layouts checked against ryzenadj. Any other version may keep something else there.
const KNOWN_TABLES: [u32; 1] = [0x45_0005];

#[derive(Clone, Debug, PartialEq)]
pub struct PowerReading {
    pub watts: f32,
    pub peak_limit: f32,
    pub sustained_limit: f32,
    pub temperature_limit: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PowerState {
    Measured(PowerReading),
    /// ryzen-klock is writing the limits, so they are about to change.
    Applying,
    Unavailable,
}

/// Reads watts and limits from the CPU's power table, which the ryzen_smu module exposes.
#[derive(Default)]
pub struct PowerMeter {
    fresh: bool,
}

impl PowerMeter {
    /// Never reads while ryzen-klock runs: ryzenadj and this table share the SMU, which takes one
    /// caller. Its service sleeps 3 s before calling ryzenadj, longer than the time between two
    /// reads.
    pub fn read(&mut self, files: &dyn FileStore) -> PowerState {
        if is_ryzen_klock_running(files) {
            self.fresh = false;
            return PowerState::Applying;
        }
        let Some(power) = read_table(files) else {
            return PowerState::Unavailable;
        };
        // The first read after a pause returns the table from before the pause.
        if !self.fresh {
            self.fresh = true;
            return PowerState::Applying;
        }
        PowerState::Measured(power)
    }
}

fn is_ryzen_klock_running(files: &dyn FileStore) -> bool {
    files
        .list(SERVICES)
        .iter()
        .any(|unit| unit.starts_with("ryzen-klock") && unit.ends_with(".service"))
}

fn read_table(files: &dyn FileStore) -> Option<PowerReading> {
    let version = files.read_bytes(&format!("{DRIVER}/pm_table_version"))?;
    if !KNOWN_TABLES.contains(&u32::from_le_bytes(word_at(&version, 0)?)) {
        return None;
    }
    let table = files.read_bytes(&format!("{DRIVER}/pm_table"))?;
    decode_table(&table)
}

/// Returns `None` for a table too short to hold the last value.
pub fn decode_table(table: &[u8]) -> Option<PowerReading> {
    let float = |index: usize| word_at(table, index).map(f32::from_le_bytes);
    Some(PowerReading {
        watts: float(PACKAGE_POWER)?,
        peak_limit: float(PEAK_LIMIT)?,
        sustained_limit: float(SUSTAINED_LIMIT)?,
        temperature_limit: float(TEMPERATURE_LIMIT)?,
    })
}

/// The 32-bit word at `index`, counted in words. `None` past the end of the table.
fn word_at(bytes: &[u8], index: usize) -> Option<[u8; 4]> {
    let start = index * 4;
    bytes.get(start..start + 4)?.try_into().ok()
}
