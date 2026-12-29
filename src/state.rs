use crate::hardware::battery::Battery;
use crate::hardware::bios::BiosCheck;
use crate::hardware::disk::Disk;
use crate::hardware::fan::{FanControl, FanSource};
use crate::hardware::history::CapacityRecord;
use crate::hardware::machine::Machine;
use crate::hardware::power::PowerState;
use crate::hardware::sensors::Temperatures;
use crate::system::ports::Reading;

/// Everything the screen shows. `None` means it was not read yet.
#[derive(Clone, Debug, Default)]
pub struct AppState {
    pub machine: Option<Machine>,
    pub profile: Option<String>,
    pub profiles: Option<Reading<Vec<String>>>,
    pub temperatures: Option<Temperatures>,
    pub power: Option<PowerState>,
    pub battery: Option<Reading<Battery>>,
    pub history: Vec<CapacityRecord>,
    pub disks: Option<Reading<Vec<Disk>>>,
    pub fan_source: Option<FanSource>,
    pub fan_speed: Option<u32>,
    /// `None` without the kernel module.
    pub fan_control: Option<FanControl>,
    pub can_clean: bool,
    /// Seconds left of a cleaning, or `None` when none is running.
    pub cleaning_left: Option<u32>,
    pub bios: Option<Reading<BiosCheck>>,
}

/// One update of the state, sent from the thread that read the value to the one that draws.
pub type Change = Box<dyn FnOnce(&mut AppState) + Send>;
