use crate::hardware::battery::{Battery, find_battery, read_battery};
use crate::hardware::bios::check_bios_daily;
use crate::hardware::disk::read_disks;
use crate::hardware::fan::{
    FanSource, can_clean_fan, find_fan_module, find_fan_source, follow_fan_speed, read_fan_control,
};
use crate::hardware::history::record_capacity;
use crate::hardware::machine::read_machine;
use crate::hardware::power::PowerMeter;
use crate::hardware::sensors::{SensorPaths, find_sensors, read_number, read_temperatures};
use crate::hardware::tuned::{list_profiles, read_active_profile};
use crate::state::{AppState, Change};
use crate::system::ports::{LineStream, Ports, Reading};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

const ROUND: Duration = Duration::from_secs(1);
/// The battery goes through D-Bus, which costs a process, and changes slowly.
const ROUNDS_PER_BATTERY_READ: u32 = 5;

pub type Publish = Arc<dyn Fn(Change) + Send + Sync>;

/// Keeps the state up to date while the app is open, from its own threads.
pub struct Monitor {
    ports: Ports,
    publish: Publish,
    battery_path: OnceLock<String>,
    fan_stream: OnceLock<Arc<dyn LineStream>>,
    stopped: Mutex<bool>,
    stopping: Condvar,
}

impl Monitor {
    pub fn new(ports: Ports, publish: Publish) -> Arc<Self> {
        Arc::new(Self {
            ports,
            publish,
            battery_path: OnceLock::new(),
            fan_stream: OnceLock::new(),
            stopped: Mutex::new(false),
            stopping: Condvar::new(),
        })
    }

    /// Reads everything once, each part on its own so a slow one does not hold the others.
    pub fn start(self: &Arc<Self>) {
        self.spawn(|monitor| {
            let machine = read_machine(&*monitor.ports.files);
            let (product, bios_version) = (machine.product.clone(), machine.bios_version.clone());
            monitor.publish(|state| state.machine = Some(machine));
            monitor.spawn(move |monitor| monitor.follow_readings(&product));
            monitor.spawn(|monitor| monitor.start_battery());
            monitor.spawn(|monitor| {
                let profiles = list_profiles(&*monitor.ports.commands);
                monitor.publish(|state| state.profiles = Some(profiles));
            });
            monitor.spawn(|monitor| {
                let disks = read_disks(&*monitor.ports.commands);
                monitor.publish(|state| state.disks = Some(disks));
            });
            monitor.spawn(move |monitor| {
                let bios = check_bios_daily(&monitor.ports, &bios_version);
                monitor.publish(|state| state.bios = Some(bios));
            });
        });
    }

    pub fn stop(&self) {
        *self.stopped.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.stopping.notify_all();
        if let Some(stream) = self.fan_stream.get() {
            stream.close();
        }
    }

    pub fn refresh_battery(&self) {
        let Some(path) = self.battery_path.get() else {
            return;
        };
        let battery = read_battery(&*self.ports.commands, path);
        self.publish(|state| state.battery = Some(battery));
    }

    fn spawn(self: &Arc<Self>, work: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let monitor = Arc::clone(self);
        thread::spawn(move || work(&monitor));
    }

    fn publish(&self, change: impl FnOnce(&mut AppState) + Send + 'static) {
        (self.publish)(Box::new(change));
    }

    /// Waits a round. True when the app closed meanwhile.
    fn ends_within_round(&self) -> bool {
        let stopped = self.stopped.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = self
            .stopping
            .wait_timeout_while(stopped, ROUND, |stopped| !*stopped);
        *waited.unwrap_or_else(PoisonError::into_inner).0
    }

    /// The values that change all the time, one round after the other.
    fn follow_readings(self: &Arc<Self>, product: &str) {
        let files = &*self.ports.files;
        let (sensors, module) = (find_sensors(files), find_fan_module(files));
        let source = self.start_fan(product);
        let mut meter = PowerMeter::default();
        for round in 1.. {
            self.publish_performance(&sensors, &mut meter);
            self.publish_kernel_fan(&source, module.as_deref());
            if round % ROUNDS_PER_BATTERY_READ == 0 {
                self.refresh_battery();
            }
            if self.ends_within_round() {
                return;
            }
        }
    }

    fn publish_performance(&self, sensors: &SensorPaths, meter: &mut PowerMeter) {
        let files = &*self.ports.files;
        let temperatures = read_temperatures(files, sensors);
        let (power, profile) = (meter.read(files), read_active_profile(files));
        self.publish(|state| {
            state.temperatures = Some(temperatures);
            state.power = Some(power);
            state.profile = profile;
        });
    }

    fn start_battery(&self) {
        let battery = self.find_and_read_battery();
        self.publish({
            let battery = battery.clone();
            |state| state.battery = Some(battery)
        });
        if let Ok(history) = battery.and_then(|battery| record_capacity(&self.ports, &battery)) {
            self.publish(|state| state.history = history);
        }
    }

    fn find_and_read_battery(&self) -> Reading<Battery> {
        let commands = &*self.ports.commands;
        let path = find_battery(commands)?.ok_or("no battery found")?;
        read_battery(commands, self.battery_path.get_or_init(|| path))
    }

    fn start_fan(self: &Arc<Self>, product: &str) -> FanSource {
        let files = &*self.ports.files;
        let source = find_fan_source(files, product);
        let (shown, can_clean) = (source.clone(), can_clean_fan(files, product));
        self.publish(move |state| {
            state.fan_source = Some(shown);
            state.can_clean = can_clean;
        });
        if source == FanSource::Helper {
            self.spawn(|monitor| monitor.follow_helper());
        }
        source
    }

    fn follow_helper(&self) {
        let stream = self
            .fan_stream
            .get_or_init(|| follow_fan_speed(&self.ports));
        let result = stream.pump(&mut |line| {
            if let Ok(rpm) = line.parse() {
                self.publish(move |state| state.fan_speed = Some(rpm));
            }
        });
        let reason = match result.stderr.trim() {
            "" => "the fan helper stopped".to_owned(),
            reason => reason.to_owned(),
        };
        self.publish(|state| {
            state.fan_source = Some(FanSource::Missing(reason));
            state.fan_speed = None;
        });
    }

    fn publish_kernel_fan(&self, source: &FanSource, module: Option<&str>) {
        let files = &*self.ports.files;
        if let FanSource::Kernel(path) = source {
            let speed = read_number(files, path).and_then(|rpm| u32::try_from(rpm).ok());
            self.publish(move |state| state.fan_speed = speed);
        }
        if let Some(directory) = module {
            let control = read_fan_control(files, directory);
            self.publish(|state| state.fan_control = control);
        }
    }
}
