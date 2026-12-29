use super::blocks::{
    Block, battery_lines, battery_verdict, capacity_text, disk_verdict, fan_lines, latest_line,
    sensor_lines,
};
use super::lines::{Line, Tone, field, line, loading};
use crate::hardware::battery::{Battery, set_charge_mode};
use crate::hardware::bios::{BiosCheck, BiosRelease, support_page};
use crate::hardware::disk::Disk;
use crate::hardware::fan::{
    FanControl, FanMode, HeatResponse, follow_curve, hold_fan_speed, set_heat_response,
};
use crate::hardware::history::CapacityRecord;
use crate::hardware::machine::Machine;
use crate::hardware::tuned::switch_profile;
use crate::state::AppState;
use crate::system::change::apply_change;
use crate::system::ports::{Ports, Reading};
use std::sync::Arc;

/// A change to the machine. It runs on its own thread and returns the message to show.
pub type Run = Arc<dyn Fn(&Ports) -> Reading<String> + Send + Sync>;

#[derive(Clone)]
pub enum Action {
    Run(Run),
    /// Asks first: it is loud and disturbs the cooling.
    Clean,
    /// Opens the table of the user's automatic mode.
    EditCurve,
}

#[derive(Clone)]
pub struct Choice {
    pub label: String,
    /// `None` for a plain action, which is never "the current one".
    pub active: Option<bool>,
    pub action: Action,
}

#[derive(Clone, Default)]
pub struct Detail {
    pub lines: Vec<Line>,
    pub choices: Vec<Choice>,
}

const HISTORY_ROWS: usize = 10;

const HEALTH_RULE: &str = "Attention means: battery under 80 %, disk 80 % worn, or any disk error.";

/// Detached: without a desktop, xdg-open lasts as long as the browser it starts.
const OPEN_IN_BROWSER: [&str; 4] = [
    "sh",
    "-c",
    r#"setsid -f xdg-open "$1" >/dev/null 2>&1"#,
    "sh",
];

// Not 1500: there the fan swings between 1400 and 1600.
const FAN_SPEEDS: [u32; 10] = [1000, 1200, 1800, 2200, 2500, 3000, 3500, 4000, 4500, 4700];

const HEAT_CHOICES: [(HeatResponse, &str); 2] = [
    (HeatResponse::Fan, "When hot: raise the fan"),
    (HeatResponse::Cpu, "When hot: slow the CPU"),
];

/// What a block shows once opened: more lines, and what can be changed there.
pub fn detail_of(block: Block, state: &AppState) -> Detail {
    match block {
        Block::Performance => performance_detail(state),
        Block::Battery => battery_detail(state),
        Block::Health => health_detail(state),
        Block::Fan => fan_detail(state),
        Block::Firmware => firmware_detail(state),
    }
}

fn runs(
    label: impl Into<String>,
    active: Option<bool>,
    run: impl Fn(&Ports) -> Reading<String> + Send + Sync + 'static,
) -> Choice {
    Choice {
        label: label.into(),
        active,
        action: Action::Run(Arc::new(run)),
    }
}

fn plain(label: &str, action: Action) -> Choice {
    Choice {
        label: label.to_owned(),
        active: None,
        action,
    }
}

fn performance_detail(state: &AppState) -> Detail {
    let mut lines = sensor_lines(state);
    let choices = match &state.profiles {
        None => Vec::new(),
        Some(Err(_)) => {
            lines.push(line(
                "TuneD switches the profiles. Install and start it.",
                Tone::Attention,
            ));
            Vec::new()
        }
        Some(Ok(names)) => names
            .iter()
            .map(|name| profile_choice(name, state.profile.as_deref()))
            .collect(),
    };
    Detail { lines, choices }
}

fn profile_choice(name: &str, active: Option<&str>) -> Choice {
    let owned = name.to_owned();
    runs(name, Some(active == Some(name)), move |ports| {
        switch_profile(ports, &owned)
    })
}

fn battery_detail(state: &AppState) -> Detail {
    match &state.battery {
        None => Detail {
            lines: vec![loading()],
            choices: Vec::new(),
        },
        Some(Err(reason)) => Detail {
            lines: vec![line(reason, Tone::Attention)],
            choices: Vec::new(),
        },
        Some(Ok(battery)) => Detail {
            lines: battery_detail_lines(battery, &state.history),
            choices: charge_mode_choices(battery),
        },
    }
}

fn battery_detail_lines(battery: &Battery, history: &[CapacityRecord]) -> Vec<Line> {
    let mut lines = battery_lines(battery);
    lines.push(line("", Tone::Normal));
    lines.extend(history_lines(history));
    lines
}

fn charge_mode_choices(battery: &Battery) -> Vec<Choice> {
    battery
        .charge_modes
        .iter()
        .map(|&mode| {
            let path = battery.path.clone();
            runs(
                charge_mode_label(mode),
                Some(battery.charge_mode == Some(mode)),
                move |ports| set_charge_mode(ports, &path, mode),
            )
        })
        .collect()
}

fn charge_mode_label(mode: &'static str) -> &'static str {
    match mode {
        "Fast" => "Fast: charges quicker",
        "Long Life" => "Long Life: stops before full, best when always plugged in",
        other => other,
    }
}

fn history_lines(history: &[CapacityRecord]) -> Vec<Line> {
    if history.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![line(
        "Capacity on the days this panel was opened",
        Tone::Muted,
    )];
    let shown = history.len().saturating_sub(HISTORY_ROWS);
    lines.extend(history[shown..].iter().map(record_line));
    lines
}

fn record_line(record: &CapacityRecord) -> Line {
    let capacity = capacity_text(record.full_watt_hours, record.design_watt_hours);
    let energy = format!("{:.1} Wh", record.full_watt_hours);
    let cycles = record
        .cycles
        .map_or(String::new(), |cycles| format!("  {cycles} cycles"));
    line(
        format!("{}  {capacity:>5}  {energy}{cycles}", record.day),
        Tone::Normal,
    )
}

fn health_detail(state: &AppState) -> Detail {
    let (Some(battery), Some(disks)) = (&state.battery, &state.disks) else {
        return Detail {
            lines: vec![loading()],
            choices: Vec::new(),
        };
    };
    let mut lines = vec![match battery {
        Ok(battery) => battery_verdict(battery),
        Err(reason) => line(reason, Tone::Attention),
    }];
    lines.extend(disks_detail_lines(disks));
    lines.extend([line("", Tone::Normal), line(HEALTH_RULE, Tone::Muted)]);
    Detail {
        lines,
        choices: Vec::new(),
    }
}

fn disks_detail_lines(disks: &Reading<Vec<Disk>>) -> Vec<Line> {
    match disks {
        Ok(disks) => disks.iter().flat_map(disk_lines).collect(),
        Err(reason) => vec![line(reason, Tone::Attention)],
    }
}

fn disk_lines(disk: &Disk) -> Vec<Line> {
    vec![
        disk_verdict(disk),
        line("", Tone::Normal),
        line(&disk.model, Tone::Normal),
        field(
            "Written",
            format!("{:.1} TB", disk.written_bytes / 1e12),
            Tone::Normal,
        ),
        field("Used for", format!("{} hours", disk.hours), Tone::Normal),
        field("Errors", disk.media_errors.to_string(), Tone::Normal),
    ]
}

fn fan_detail(state: &AppState) -> Detail {
    let mut lines = fan_lines(state);
    let mut choices = Vec::new();
    if let Some(control) = &state.fan_control {
        lines.extend(control_lines(control));
        choices.extend(speed_choices(control));
        choices.extend(heat_choices(control));
    }
    if state.can_clean {
        choices.push(plain("Clean the dust for 1 minute", Action::Clean));
    }
    Detail { lines, choices }
}

fn control_lines(control: &FanControl) -> Vec<Line> {
    let mut lines = Vec::new();
    if let Some(celsius) = control.board_celsius {
        lines.push(field("Board", format!("{celsius} °C"), Tone::Normal));
    }
    lines.extend(control_notes());
    lines
}

fn control_notes() -> Vec<Line> {
    vec![
        line("", Tone::Normal),
        line(
            "My automatic stops the fan while it is cool, and stays after a reboot.",
            Tone::Muted,
        ),
        line(
            "A held speed stays after this panel closes, until a suspend or a reboot.",
            Tone::Muted,
        ),
        line(
            "Hot is 85 °C. At 100 °C the fan goes to full speed in any case.",
            Tone::Muted,
        ),
    ]
}

fn speed_choices(control: &FanControl) -> Vec<Choice> {
    let mode = control.mode;
    let mut choices = vec![
        runs(
            "Lenovo automatic",
            Some(mode == FanMode::Automatic),
            |ports| hold_fan_speed(ports, 0),
        ),
        runs("My automatic", Some(mode == FanMode::Curve), |ports| {
            follow_curve(ports, &[])
        }),
        plain("Change my automatic", Action::EditCurve),
    ];
    choices.extend(held_speed_choices(control));
    choices
}

fn held_speed_choices(control: &FanControl) -> Vec<Choice> {
    FAN_SPEEDS
        .into_iter()
        .filter(|rpm| (control.minimum..=control.maximum).contains(rpm))
        .map(|rpm| {
            let held = control.mode == FanMode::Held && rpm == control.target;
            runs(format!("{rpm} rpm"), Some(held), move |ports| {
                hold_fan_speed(ports, rpm)
            })
        })
        .collect()
}

fn heat_choices(control: &FanControl) -> Vec<Choice> {
    HEAT_CHOICES
        .into_iter()
        .map(|(response, label)| {
            runs(
                label,
                Some(response == control.heat_response),
                move |ports| set_heat_response(ports, response),
            )
        })
        .collect()
}

fn firmware_detail(state: &AppState) -> Detail {
    let Some(machine) = &state.machine else {
        return Detail {
            lines: vec![loading()],
            choices: Vec::new(),
        };
    };
    let page = support_page(&machine.bios_version);
    Detail {
        lines: firmware_lines(machine, state.bios.as_ref()),
        choices: vec![runs("Open Lenovo's page", None, move |ports| {
            open_page(ports, page)
        })],
    }
}

fn firmware_lines(machine: &Machine, bios: Option<&Reading<BiosCheck>>) -> Vec<Line> {
    let installed = format!("{}, {}", machine.bios_version, machine.bios_date);
    let mut lines = vec![
        field("Installed", installed, Tone::Normal),
        latest_line(bios),
    ];
    lines.extend(bios_detail_lines(bios));
    lines.extend([
        line("", Tone::Normal),
        line("Lenovo only publishes a Windows installer.", Tone::Muted),
        line(
            "An update may reset the settings changed in the BIOS.",
            Tone::Muted,
        ),
    ]);
    lines
}

fn bios_detail_lines(bios: Option<&Reading<BiosCheck>>) -> Vec<Line> {
    match bios {
        None => Vec::new(),
        Some(Err(reason)) => vec![line(reason, Tone::Muted)],
        Some(Ok(check)) => check.newer.iter().flat_map(release_lines).collect(),
    }
}

fn release_lines(release: &BiosRelease) -> Vec<Line> {
    let mut lines = vec![line("", Tone::Normal), line(&release.version, Tone::Normal)];
    lines.extend(
        release
            .changes
            .iter()
            .map(|change| line(format!("  {change}"), Tone::Normal)),
    );
    lines
}

fn open_page(ports: &Ports, page: &str) -> Reading<String> {
    let argv = [&OPEN_IN_BROWSER[..], &[page][..]].concat();
    apply_change(ports, &argv, &format!("Opened {page}"))
}
