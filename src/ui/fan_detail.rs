use super::blocks::fan_lines;
use super::lines::{Line, Tone, field, line};
use super::model::{Action, Choice, Detail, Group, plain, runs};
use crate::hardware::fan::{
    FanControl, FanMode, HeatResponse, follow_curve, hold_fan_speed, set_heat_response,
};
use crate::state::AppState;

// Not 1500: there the fan swings between 1400 and 1600.
const FAN_SPEEDS: [u32; 10] = [1000, 1200, 1800, 2200, 2500, 3000, 3500, 4000, 4500, 4700];

const LENOVO_NOTE: &str = "Lenovo's own table sets the speed.";
const MY_NOTE: &str = "Your table sets the speed and stops the fan when cool. Kept after a reboot.";
const CHANGE_NOTE: &str = "Change your table. Enter saves it and uses it.";
const HOLD_NOTE: &str = "Left and Right pick a speed. Enter holds it until a suspend or a reboot.";
const RAISE_NOTE: &str = "Hot is 85 °C: the fan speeds up. At 100 °C it goes to full speed.";
const SLOW_NOTE: &str =
    "Hot is 85 °C: the CPU slows instead. At 100 °C the fan goes to full speed.";
// The helper refuses to start otherwise.
const CLEAN_NOTE: &str =
    "The fan gets loud in turns. Needs Lenovo automatic and a CPU below 70 °C.";

/// The speeds on the hold row and the one it shows.
pub struct SpeedPick {
    pub speeds: Vec<u32>,
    pub index: usize,
}

/// The speeds the fan takes, and the one the row shows: the one the user picked, else the held one,
/// else the middle one. `None` without the kernel module, which is what can hold a speed.
pub fn speed_pick(state: &AppState, picked: Option<usize>) -> Option<SpeedPick> {
    let control = state.fan_control.as_ref()?;
    let speeds: Vec<u32> = FAN_SPEEDS
        .into_iter()
        .filter(|rpm| (control.minimum..=control.maximum).contains(rpm))
        .collect();
    if speeds.is_empty() {
        return None;
    }
    let index = picked
        .unwrap_or_else(|| held_index(control, &speeds))
        .min(speeds.len() - 1);
    Some(SpeedPick { speeds, index })
}

fn held_index(control: &FanControl, speeds: &[u32]) -> usize {
    let held = control.mode == FanMode::Held;
    speeds
        .iter()
        .position(|&rpm| held && rpm == control.target)
        .unwrap_or(speeds.len() / 2)
}

/// What the fan block shows: its values, then the choices in named groups.
pub fn fan_detail(state: &AppState, picked: Option<usize>) -> Detail {
    let mut readings = fan_lines(state);
    let Some(control) = &state.fan_control else {
        return Detail {
            readings,
            groups: care_group(state),
            ..Detail::default()
        };
    };
    readings.extend(board_lines(control));
    Detail {
        readings,
        groups: controlled_groups(state, control, picked),
        ..Detail::default()
    }
}

/// The groups of a fan the module controls: the modes, the speed row, the answers to heat, and
/// the care.
fn controlled_groups(state: &AppState, control: &FanControl, picked: Option<usize>) -> Vec<Group> {
    let mut groups = vec![Group {
        name: "Follow",
        choices: mode_choices(control),
    }];
    if let Some(pick) = speed_pick(state, picked) {
        groups.push(Group {
            name: "Hold speed",
            choices: vec![hold_choice(control, pick)],
        });
    }
    groups.push(Group {
        name: "When hot",
        choices: heat_choices(control),
    });
    groups.extend(care_group(state));
    groups
}

fn board_lines(control: &FanControl) -> Vec<Line> {
    control.board_celsius.map_or_else(Vec::new, |celsius| {
        vec![field("Board", format!("{celsius} °C"), Tone::Normal)]
    })
}

fn mode_choices(control: &FanControl) -> Vec<Choice> {
    vec![
        runs(
            "Lenovo automatic",
            Some(control.mode == FanMode::Automatic),
            LENOVO_NOTE,
            |ports| hold_fan_speed(ports, 0),
        ),
        runs(
            "My automatic",
            Some(control.mode == FanMode::Curve),
            MY_NOTE,
            |ports| follow_curve(ports, &[]),
        ),
        plain("Change my automatic", CHANGE_NOTE, Action::EditCurve),
    ]
}

fn hold_choice(control: &FanControl, pick: SpeedPick) -> Choice {
    let rpm = pick.speeds[pick.index];
    Choice {
        label: format!("← {rpm} rpm →"),
        active: Some(control.mode == FanMode::Held && control.target == rpm),
        action: Action::Hold(rpm),
        note: HOLD_NOTE,
    }
}

fn heat_choices(control: &FanControl) -> Vec<Choice> {
    [
        (HeatResponse::Fan, "Raise the fan", RAISE_NOTE),
        (HeatResponse::Cpu, "Slow the CPU", SLOW_NOTE),
    ]
    .into_iter()
    .map(|(response, label, note)| {
        runs(
            label,
            Some(response == control.heat_response),
            note,
            move |ports| set_heat_response(ports, response),
        )
    })
    .collect()
}

fn care_group(state: &AppState) -> Vec<Group> {
    if !state.can_clean {
        return Vec::new();
    }
    let clean = plain("Clean the dust for 1 minute", CLEAN_NOTE, Action::Clean);
    vec![Group {
        name: "Care",
        choices: vec![clean],
    }]
}

/// Replaces the choices while the cleaning waits for an answer. The footer names the keys.
pub fn cleaning_question() -> Vec<Line> {
    vec![
        line("Clean the dust for 1 minute?", Tone::Attention),
        line(
            "The fan gets loud and slows down in turns. It goes back to automatic after.",
            Tone::Normal,
        ),
    ]
}
