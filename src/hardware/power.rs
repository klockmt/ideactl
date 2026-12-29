use crate::system::ports::FileStore;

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
    pub fn read(&mut self, _files: &dyn FileStore) -> PowerState {
        todo!("{}", self.fresh)
    }
}

pub fn decode_table(_table: &[u8]) -> Option<PowerReading> {
    todo!()
}
