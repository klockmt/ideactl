use super::fan_curve::{FanLevel, format_curve, parse_curve};
use super::machine::TESTED_PRODUCT;
use super::sensors::{find_hwmon, read_number};
use crate::system::change::apply_change;
use crate::system::ports::{FileStore, LineStream, Ports, Reading};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Installed by the package; the polkit policy names this same path.
pub const FAN_HELPER: &str = "/usr/lib/ideactl/ideactl-fan";

#[derive(Clone, Debug, PartialEq)]
pub enum FanSource {
    /// The file with the kernel's own reading.
    Kernel(String),
    Helper,
    /// Why there is no speed to show.
    Missing(String),
}

/// Prefers the kernel's own reading, which needs no root helper.
pub fn find_fan_source(files: &dyn FileStore, product: &str) -> FanSource {
    let speeds = find_hwmon(files)
        .into_values()
        .map(|directory| format!("{directory}/fan1_input"));
    if let Some(path) = speeds
        .into_iter()
        .find(|path| read_number(files, path).is_some())
    {
        return FanSource::Kernel(path);
    }
    if product != TESTED_PRODUCT {
        return FanSource::Missing(format!("the kernel shows no fan on this model ({product})"));
    }
    if files.exists(FAN_HELPER) {
        return FanSource::Helper;
    }
    FanSource::Missing("needs the ideactl package installed".to_owned())
}

/// Cleaning writes to the embedded controller, so it stays on the machine it was checked on.
pub fn can_clean_fan(files: &dyn FileStore, product: &str) -> bool {
    product == TESTED_PRODUCT && files.exists(FAN_HELPER)
}

/// What to do when the CPU gets hot while a speed is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeatResponse {
    Fan,
    Cpu,
}

/// Lenovo's automatic control, one speed held, or the user's own automatic mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FanMode {
    Automatic,
    Held,
    Curve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeatState {
    Normal,
    Hot,
    Emergency,
}

/// The speed selector, which only the kernel module of ideactl-fan-dkms offers.
#[derive(Clone, Debug, PartialEq)]
pub struct FanControl {
    pub mode: FanMode,
    /// The speed asked for in rpm. On the user's curve, 0 is a stopped fan.
    pub target: u32,
    pub minimum: u32,
    pub maximum: u32,
    pub curve: Vec<FanLevel>,
    pub board_celsius: Option<f64>,
    pub heat_response: HeatResponse,
    pub heat_state: HeatState,
}

/// The module's directory, or `None` without it.
pub fn find_fan_module(files: &dyn FileStore) -> Option<String> {
    find_hwmon(files).remove("ideapad_ec_fan")
}

pub fn read_fan_control(files: &dyn FileStore, directory: &str) -> Option<FanControl> {
    let word = |name: &str| {
        files
            .read_text(&format!("{directory}/{name}"))
            .unwrap_or_default()
    };
    let speed =
        |name: &str| u32::try_from(read_number(files, &format!("{directory}/{name}"))?).ok();
    Some(FanControl {
        mode: match word("mode").trim() {
            "held" => FanMode::Held,
            "curve" => FanMode::Curve,
            _ => FanMode::Automatic,
        },
        target: speed("fan1_target")?,
        minimum: speed("fan1_min")?,
        maximum: speed("fan1_max")?,
        curve: parse_curve(&word("curve"))?,
        board_celsius: read_number(files, &format!("{directory}/temp1_input"))
            .map(|thousandths| thousandths as f64 / 1000.0),
        heat_response: match word("heat_response").trim() {
            "cpu" => HeatResponse::Cpu,
            _ => HeatResponse::Fan,
        },
        heat_state: match word("heat_state").trim() {
            "hot" => HeatState::Hot,
            "emergency" => HeatState::Emergency,
            _ => HeatState::Normal,
        },
    })
}

/// Holds a speed, also after the panel closes. 0 gives the fan back to the automatic control.
pub fn hold_fan_speed(ports: &Ports, rpm: u32) -> Reading<String> {
    let success = match rpm {
        0 => "Fan on Lenovo's automatic".to_owned(),
        _ => format!("Fan held at {rpm} rpm"),
    };
    apply_change(
        ports,
        &["pkexec", FAN_HELPER, "target", &rpm.to_string()],
        &success,
    )
}

/// Runs the user's automatic mode, also after a suspend or a reboot. Without levels it keeps the
/// table it has.
pub fn follow_curve(ports: &Ports, levels: &[FanLevel]) -> Reading<String> {
    let table = format_curve(levels);
    let command = ["pkexec", FAN_HELPER, "curve", &table];
    let words = if levels.is_empty() {
        &command[..3]
    } else {
        &command[..]
    };
    apply_change(ports, words, "Fan on your automatic")
}

pub fn set_heat_response(ports: &Ports, response: HeatResponse) -> Reading<String> {
    let (word, success) = match response {
        HeatResponse::Fan => ("fan", "Heat raises the fan"),
        HeatResponse::Cpu => ("cpu", "Heat slows the CPU"),
    };
    apply_change(ports, &["pkexec", FAN_HELPER, "heat", word], success)
}

/// Starts the helper that reports the speed every second until the app is gone.
pub fn follow_fan_speed(ports: &Ports) -> Arc<dyn LineStream> {
    ports.commands.follow(&["pkexec", FAN_HELPER, "rpm"])
}

/// Hands over each speed in rpm. Blocks until the helper ends and returns why.
pub fn pump_fan_speeds(stream: &dyn LineStream, on_speed: impl Fn(u32)) -> String {
    let result = stream.pump(&mut |line| {
        if let Ok(rpm) = line.parse() {
            on_speed(rpm);
        }
    });
    match result.stderr.trim() {
        "" => "the fan helper stopped".to_owned(),
        reason => reason.to_owned(),
    }
}

const CLEAN: [&str; 3] = ["pkexec", FAN_HELPER, "clean"];

/// A cleaning in progress. The helper runs it to the end even if the app closes.
pub struct Cleaning {
    /// `None` under DRY_RUN=1.
    stream: Option<Arc<dyn LineStream>>,
    cancelled: AtomicBool,
}

impl Cleaning {
    pub fn start(ports: &Ports) -> Self {
        let stream = (!ports.dry_run).then(|| ports.commands.follow(&CLEAN));
        Self {
            stream,
            cancelled: AtomicBool::new(false),
        }
    }

    /// Blocks until the end. Returns the message to show, or the helper's reason.
    pub fn wait(&self, on_seconds_left: impl Fn(u32)) -> Reading<String> {
        let Some(stream) = &self.stream else {
            return Ok(format!("DRY_RUN: would run {}", CLEAN.join(" ")));
        };
        let result = stream.pump(&mut |line| {
            if let Ok(seconds) = line.parse() {
                on_seconds_left(seconds);
            }
        });
        match (result.code, result.stderr.trim()) {
            (0, _) if self.cancelled.load(Ordering::Relaxed) => {
                Ok("Cleaning cancelled, fan on automatic".to_owned())
            }
            (0, _) => Ok("Fan cleaned, back on automatic".to_owned()),
            (_, "") => Err("the fan helper failed".to_owned()),
            (_, reason) => Err(reason.to_owned()),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        if let Some(stream) = &self.stream {
            stream.send("cancel");
        }
    }
}
