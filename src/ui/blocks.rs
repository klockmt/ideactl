use super::lines::{Line, Tone, field, line, loading, metered, sentence};
use crate::hardware::battery::{Battery, capacity_percent};
use crate::hardware::bios::BiosCheck;
use crate::hardware::disk::Disk;
use crate::hardware::fan::{FanControl, FanMode, FanSource, HeatResponse, HeatState};
use crate::hardware::health::{Problems, battery_problems, disk_problems};
use crate::hardware::power::{PowerReading, PowerState};
use crate::hardware::sensors::Temperatures;
use crate::state::AppState;
use crate::system::ports::Reading;

/// The fastest speed the fan takes, when the kernel module does not say.
const FAN_SCALE_RPM: u32 = 4700;
/// The scale of the CPU meter: the module's own limit is 100 °C.
const CPU_SCALE_CELSIUS: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Performance,
    Health,
    Battery,
    Fan,
    Firmware,
}

impl Block {
    /// In the order of their number keys.
    pub const ALL: [Self; 5] = [
        Self::Performance,
        Self::Health,
        Self::Battery,
        Self::Fan,
        Self::Firmware,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Health => "Health",
            Self::Battery => "Battery",
            Self::Fan => "Fan",
            Self::Firmware => "Firmware",
        }
    }
}

/// Where each block sits on the main screen.
pub const COLUMNS: [&[Block]; 2] = [
    &[Block::Performance, Block::Health],
    &[Block::Battery, Block::Fan, Block::Firmware],
];

/// The few lines each block shows on the main screen.
pub fn summary_of(block: Block, state: &AppState) -> Vec<Line> {
    match block {
        Block::Performance => performance_summary(state),
        Block::Battery => battery_summary(state),
        Block::Health => health_summary(state),
        Block::Fan => fan_lines(state),
        Block::Firmware => firmware_summary(state),
    }
}

fn performance_summary(state: &AppState) -> Vec<Line> {
    let mut lines = vec![profile_line(state)];
    lines.extend(sensor_lines(state));
    lines
}

fn profile_line(state: &AppState) -> Line {
    match (&state.profile, &state.profiles) {
        (Some(profile), _) => field("Profile", profile, Tone::Good),
        (None, None) => loading(),
        (None, Some(Ok(_))) => line("No active profile", Tone::Attention),
        (None, Some(Err(_))) => line("TuneD is not running", Tone::Attention),
    }
}

/// Temperatures and power, as the Performance block and its details show them.
pub fn sensor_lines(state: &AppState) -> Vec<Line> {
    let Some(temperatures) = &state.temperatures else {
        return Vec::new();
    };
    let mut lines = temperature_lines(temperatures);
    lines.extend(power_lines(state.power.as_ref()));
    lines
}

fn temperature_lines(temperatures: &Temperatures) -> Vec<Line> {
    let clock = temperatures
        .cpu_gigahertz
        .map_or(String::new(), |ghz| format!(", {ghz:.1} GHz"));
    let mut lines = Vec::new();
    if let Some(celsius) = temperatures.cpu_celsius {
        let text = format!("{} °C{clock}", celsius.round());
        lines.push(metered(
            "CPU",
            celsius / CPU_SCALE_CELSIUS,
            text,
            Tone::Normal,
        ));
    }
    if let Some(celsius) = temperatures.gpu_celsius {
        let text = format!("{} °C", celsius.round());
        lines.push(field("Graphics", text, Tone::Normal));
    }
    lines
}

fn power_lines(power: Option<&PowerState>) -> Vec<Line> {
    match power {
        None | Some(PowerState::Unavailable) => Vec::new(),
        Some(PowerState::Applying) => vec![field("Power", "reading the limits…", Tone::Muted)],
        Some(PowerState::Measured(reading)) => measured_power_lines(reading),
    }
}

fn measured_power_lines(reading: &PowerReading) -> Vec<Line> {
    let limits = format!(
        "{} W peak, {} W, {} °C",
        reading.peak_limit.round(),
        reading.sustained_limit.round(),
        reading.temperature_limit.round(),
    );
    vec![
        field("Power", format!("{:.1} W", reading.watts), Tone::Normal),
        field("Limits", limits, Tone::Normal),
    ]
}

fn battery_summary(state: &AppState) -> Vec<Line> {
    match &state.battery {
        None => vec![loading()],
        Some(Ok(battery)) => {
            let mut lines = battery_lines(battery);
            lines.extend(mode_line(battery));
            lines
        }
        Some(Err(reason)) => vec![line(reason, Tone::Attention)],
    }
}

/// The charge, its state, capacity and cycles of the battery.
pub fn battery_lines(battery: &Battery) -> Vec<Line> {
    let mut lines = vec![
        charge_line(battery),
        state_line(battery),
        capacity_line(battery),
    ];
    lines.extend(
        battery
            .cycles
            .map(|cycles| field("Cycles", cycles.to_string(), Tone::Normal)),
    );
    lines
}

/// The charge mode in use. The block shows it as a reading only when it has no choices of its own.
pub fn mode_line(battery: &Battery) -> Option<Line> {
    battery
        .charge_mode
        .map(|mode| field("Mode", mode, Tone::Normal))
}

fn charge_line(battery: &Battery) -> Line {
    let percent = format!("{} %", battery.percent.round());
    metered("Charge", battery.percent / 100.0, percent, Tone::Normal)
}

/// Kept apart from the charge: with the watts it is too long for a column of a 80-column screen.
fn state_line(battery: &Battery) -> Line {
    let flow = if battery.watts > 0.0 {
        format!(", {:.1} W", battery.watts)
    } else {
        String::new()
    };
    field(
        "State",
        format!("{}{flow}", sentence(battery.state)),
        Tone::Normal,
    )
}

fn capacity_line(battery: &Battery) -> Line {
    let capacity = capacity_text(battery.full_watt_hours, battery.design_watt_hours);
    let energy = format!(
        "{:.1} of {:.1} Wh",
        battery.full_watt_hours, battery.design_watt_hours
    );
    field("Capacity", format!("{capacity}, {energy}"), Tone::Normal)
}

/// The share of the factory capacity that is left, rounded down as the screen shows it.
pub fn capacity_text(full_watt_hours: f64, design_watt_hours: f64) -> String {
    format!(
        "{} %",
        capacity_percent(full_watt_hours, design_watt_hours).floor()
    )
}

fn health_summary(state: &AppState) -> Vec<Line> {
    let (Some(battery), Some(disks)) = (&state.battery, &state.disks) else {
        return vec![loading()];
    };
    let mut lines = vec![match battery {
        Ok(battery) => battery_verdict(battery),
        Err(reason) => field("Battery", reason, Tone::Attention),
    }];
    match disks {
        Ok(disks) => lines.extend(disks.iter().map(disk_verdict)),
        Err(reason) => lines.push(field("Disk", reason, Tone::Attention)),
    }
    lines
}

pub fn battery_verdict(battery: &Battery) -> Line {
    let number = capacity_text(battery.full_watt_hours, battery.design_watt_hours);
    verdict("Battery", battery_problems(battery), number)
}

pub fn disk_verdict(disk: &Disk) -> Line {
    verdict(
        "Disk",
        disk_problems(disk),
        format!("{} % worn", disk.percent_used),
    )
}

fn verdict(label: &str, problems: Problems, number: String) -> Line {
    if problems.is_empty() {
        return field(label, format!("OK, {number}"), Tone::Good);
    }
    field(
        label,
        format!("Attention: {}", problems.join(", ")),
        Tone::Attention,
    )
}

/// The speed, the mode and the heat reaction of the fan.
pub fn fan_lines(state: &AppState) -> Vec<Line> {
    let Some(source) = &state.fan_source else {
        return vec![loading()];
    };
    let scale = state
        .fan_control
        .as_ref()
        .map_or(FAN_SCALE_RPM, |control| control.maximum);
    let mut lines = vec![speed_line(source, state.fan_speed, scale)];
    // Without the helper or the module nothing here knows or changes the mode.
    if state.can_clean || state.fan_control.is_some() {
        lines.push(field("Mode", fan_mode(state), Tone::Normal));
    }
    if let Some(control) = &state.fan_control {
        lines.extend(heat_lines(control));
    }
    lines
}

fn speed_line(source: &FanSource, speed: Option<u32>, scale: u32) -> Line {
    match source {
        FanSource::Missing(reason) => line(reason, Tone::Muted),
        FanSource::Kernel(_) | FanSource::Helper => match speed {
            Some(rpm) => metered(
                "Speed",
                f64::from(rpm) / f64::from(scale),
                format!("{rpm} rpm"),
                Tone::Normal,
            ),
            None => field("Speed", "reading…", Tone::Muted),
        },
    }
}

fn fan_mode(state: &AppState) -> String {
    if let Some(seconds) = state.cleaning_left {
        return format!("Cleaning, {seconds} s left");
    }
    let Some(control) = &state.fan_control else {
        return "Automatic".to_owned();
    };
    match control.mode {
        FanMode::Automatic => "Lenovo automatic".to_owned(),
        FanMode::Held => format!("Held at {} rpm", control.target),
        FanMode::Curve if control.target == 0 => "My automatic, stopped".to_owned(),
        FanMode::Curve => format!("My automatic, {} rpm", control.target),
    }
}

fn heat_lines(control: &FanControl) -> Vec<Line> {
    match control.heat_state {
        HeatState::Normal => Vec::new(),
        HeatState::Hot => vec![field(
            "Heat",
            hot_reaction(control.heat_response),
            Tone::Attention,
        )],
        HeatState::Emergency => vec![field("Heat", "Emergency, full speed", Tone::Attention)],
    }
}

fn hot_reaction(response: HeatResponse) -> &'static str {
    match response {
        HeatResponse::Fan => "Hot, raising the fan",
        HeatResponse::Cpu => "Hot, slowing the CPU",
    }
}

fn firmware_summary(state: &AppState) -> Vec<Line> {
    let Some(machine) = &state.machine else {
        return vec![loading()];
    };
    vec![
        field("Installed", &machine.bios_version, Tone::Normal),
        latest_line(state.bios.as_ref()),
    ]
}

/// Compares the installed BIOS with the newest release Lenovo published.
pub fn latest_line(bios: Option<&Reading<BiosCheck>>) -> Line {
    match bios {
        None => field("Latest", "asking Lenovo…", Tone::Muted),
        Some(Err(_)) => field("Latest", "could not check", Tone::Attention),
        Some(Ok(check)) => match check.newer.last() {
            None => field("Latest", "up to date", Tone::Good),
            Some(latest) => field(
                "Latest",
                format!("{} is out", latest.version),
                Tone::Attention,
            ),
        },
    }
}
