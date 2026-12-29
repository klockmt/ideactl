use super::blocks::{
    Block, battery_lines, battery_verdict, capacity_text, disk_verdict, latest_line, mode_line,
    sensor_lines,
};
use super::fan_detail::fan_detail;
use super::lines::{Line, Tone, field, line, loading};
use super::model::{Choice, Detail, Group, one_group, runs};
use crate::hardware::battery::{Battery, set_charge_mode};
use crate::hardware::bios::{BiosCheck, BiosRelease, support_page};
use crate::hardware::disk::Disk;
use crate::hardware::history::CapacityRecord;
use crate::hardware::machine::Machine;
use crate::hardware::tuned::switch_profile;
use crate::state::AppState;
use crate::system::change::apply_change;
use crate::system::ports::{Ports, Reading};

const HISTORY_ROWS: usize = 10;

const HEALTH_RULE: &str = "Attention means: battery under 80 %, disk 80 % worn, or any disk error.";
const FIRMWARE_NOTE: &str =
    "Lenovo gives only a Windows installer. An update may reset the BIOS settings.";
const CHARGE_FAST_NOTE: &str = "Charges quicker.";
const CHARGE_LONG_LIFE_NOTE: &str = "Stops before full. Best when always plugged in.";

/// Detached: without a desktop, xdg-open lasts as long as the browser it starts.
const OPEN_IN_BROWSER: [&str; 4] = [
    "sh",
    "-c",
    r#"setsid -f xdg-open "$1" >/dev/null 2>&1"#,
    "sh",
];

/// What a block shows once opened. `speed_pick` is the speed the user picked on the fan's hold row.
pub fn detail_of(block: Block, state: &AppState, speed_pick: Option<usize>) -> Detail {
    match block {
        Block::Performance => performance_detail(state),
        Block::Battery => battery_detail(state),
        Block::Health => health_detail(state),
        Block::Fan => fan_detail(state, speed_pick),
        Block::Firmware => firmware_detail(state),
    }
}

fn only_readings(line: Line) -> Detail {
    Detail {
        readings: vec![line],
        ..Detail::default()
    }
}

fn performance_detail(state: &AppState) -> Detail {
    let mut readings = sensor_lines(state);
    let groups = profile_groups(state, &mut readings);
    Detail {
        readings,
        groups,
        ..Detail::default()
    }
}

/// The profiles to choose from. Without TuneD the readings say so instead.
fn profile_groups(state: &AppState, readings: &mut Vec<Line>) -> Vec<Group> {
    match &state.profiles {
        None => Vec::new(),
        Some(Err(_)) => {
            readings.push(line(
                "TuneD switches the profiles. Install and start it.",
                Tone::Attention,
            ));
            Vec::new()
        }
        Some(Ok(names)) => one_group(
            "Profile",
            names
                .iter()
                .map(|name| profile_choice(name, state.profile.as_deref()))
                .collect(),
        ),
    }
}

fn profile_choice(name: &str, active: Option<&str>) -> Choice {
    let owned = name.to_owned();
    runs(name, Some(active == Some(name)), "", move |ports| {
        switch_profile(ports, &owned)
    })
}

fn battery_detail(state: &AppState) -> Detail {
    match &state.battery {
        None => only_readings(loading()),
        Some(Err(reason)) => only_readings(line(reason, Tone::Attention)),
        Some(Ok(battery)) => battery_choices_detail(battery, state),
    }
}

/// The choices show the charge mode, so the mode is a reading only when there are no choices.
fn battery_choices_detail(battery: &Battery, state: &AppState) -> Detail {
    let choices = charge_mode_choices(battery);
    let mut readings = battery_lines(battery);
    if choices.is_empty() {
        readings.extend(mode_line(battery));
    }
    Detail {
        readings,
        groups: one_group("Mode", choices),
        after: history_lines(&state.history),
        question: Vec::new(),
    }
}

fn charge_mode_choices(battery: &Battery) -> Vec<Choice> {
    battery
        .charge_modes
        .iter()
        .map(|&mode| {
            let path = battery.path.clone();
            runs(
                mode,
                Some(battery.charge_mode == Some(mode)),
                charge_mode_note(mode),
                move |ports| set_charge_mode(ports, &path, mode),
            )
        })
        .collect()
}

fn charge_mode_note(mode: &str) -> &'static str {
    match mode {
        "Fast" => CHARGE_FAST_NOTE,
        "Long Life" => CHARGE_LONG_LIFE_NOTE,
        _ => "",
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
        return only_readings(loading());
    };
    let mut readings = vec![match battery {
        Ok(battery) => battery_verdict(battery),
        Err(reason) => line(reason, Tone::Attention),
    }];
    readings.extend(disks_detail_lines(disks));
    Detail {
        readings,
        after: vec![line(HEALTH_RULE, Tone::Muted)],
        ..Detail::default()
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

fn firmware_detail(state: &AppState) -> Detail {
    let Some(machine) = &state.machine else {
        return only_readings(loading());
    };
    let page = support_page(&machine.bios_version);
    Detail {
        readings: firmware_lines(machine, state.bios.as_ref()),
        groups: one_group(
            "Update",
            vec![runs(
                "Open Lenovo's page",
                None,
                FIRMWARE_NOTE,
                move |ports| open_page(ports, page),
            )],
        ),
        ..Detail::default()
    }
}

fn firmware_lines(machine: &Machine, bios: Option<&Reading<BiosCheck>>) -> Vec<Line> {
    let installed = format!("{}, {}", machine.bios_version, machine.bios_date);
    let mut lines = vec![
        field("Installed", installed, Tone::Normal),
        latest_line(bios),
    ];
    lines.extend(bios_detail_lines(bios));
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
