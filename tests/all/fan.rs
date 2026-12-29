use crate::fakes::{FakeFiles, FakeMachine};
use ideactl::hardware::fan::{
    Cleaning, FAN_HELPER, FanControl, FanMode, FanSource, HeatResponse, HeatState, can_clean_fan,
    find_fan_module, find_fan_source, follow_curve, follow_fan_speed, hold_fan_speed,
    pump_fan_speeds, read_fan_control, set_heat_response,
};
use ideactl::hardware::fan_curve::FanLevel;
use std::cell::RefCell;

const MODULE: &str = "/sys/class/hwmon/hwmon9";

fn module_files() -> FakeFiles {
    let files = FakeFiles::default();
    files
        .put(&format!("{MODULE}/name"), "ideapad_ec_fan\n")
        .put(&format!("{MODULE}/mode"), "curve\n")
        .put(&format!("{MODULE}/curve"), "1000:65:46 4700:84:56\n")
        .put(&format!("{MODULE}/temp1_input"), "41000\n")
        .put(&format!("{MODULE}/fan1_target"), "3500\n")
        .put(&format!("{MODULE}/fan1_min"), "1000\n")
        .put(&format!("{MODULE}/fan1_max"), "4700\n")
        .put(&format!("{MODULE}/heat_response"), "cpu\n")
        .put(&format!("{MODULE}/heat_state"), "hot\n");
    files
}

#[test]
fn fan_source_prefers_the_kernels_reading_over_the_root_helper() {
    let files = FakeFiles::default();
    files
        .put(FAN_HELPER, "")
        .put("/sys/class/hwmon/hwmon9/name", "yogafan\n")
        .put("/sys/class/hwmon/hwmon9/fan1_input", "0\n");
    assert_eq!(
        find_fan_source(&files, "83MM"),
        FanSource::Kernel("/sys/class/hwmon/hwmon9/fan1_input".to_owned())
    );
}

#[test]
fn fan_source_uses_the_helper_only_on_the_tested_model() {
    let files = FakeFiles::default();
    files.put(FAN_HELPER, "");
    assert_eq!(find_fan_source(&files, "83MM"), FanSource::Helper);
    assert!(matches!(
        find_fan_source(&files, "82KU"),
        FanSource::Missing(_)
    ));
    assert!(!can_clean_fan(&files, "82KU"));
}

#[test]
fn fan_source_says_what_is_missing_without_the_package() {
    assert_eq!(
        find_fan_source(&FakeFiles::default(), "83MM"),
        FanSource::Missing("needs the ideactl package installed".to_owned())
    );
}

#[test]
fn fan_speed_ignores_anything_that_is_not_a_number() {
    let machine = FakeMachine::default();
    let stream = follow_fan_speed(&machine.ports());
    let streams = machine.commands.streams();
    for line in ["2100", "", "error", "0"] {
        streams[0].emit(line);
    }
    streams[0].finish(0, "");
    let speeds = RefCell::new(Vec::new());
    let reason = pump_fan_speeds(&*stream, |rpm| speeds.borrow_mut().push(rpm));
    assert_eq!(speeds.into_inner(), vec![2100, 0]);
    assert_eq!(reason, "the fan helper stopped");
}

#[test]
fn fan_control_reads_the_kernel_module_and_is_missing_without_it() {
    assert_eq!(find_fan_module(&FakeFiles::default()), None);
    assert_eq!(find_fan_module(&module_files()), Some(MODULE.to_owned()));
    assert_eq!(
        read_fan_control(&module_files(), MODULE),
        Some(FanControl {
            mode: FanMode::Curve,
            target: 3500,
            minimum: 1000,
            maximum: 4700,
            curve: vec![
                FanLevel {
                    rpm: 1000,
                    cpu: 65,
                    board: 46,
                },
                FanLevel {
                    rpm: 4700,
                    cpu: 84,
                    board: 56,
                },
            ],
            board_celsius: Some(41.0),
            heat_response: HeatResponse::Cpu,
            heat_state: HeatState::Hot,
        })
    );
}

#[test]
fn fan_control_disappears_when_the_module_is_unloaded() {
    assert_eq!(read_fan_control(&FakeFiles::default(), MODULE), None);
}

#[test]
fn fan_control_holds_a_speed_and_sets_the_answer_to_heat_through_the_helper() {
    let machine = FakeMachine::default();
    machine.commands.answer("pkexec", "");
    let ports = machine.ports();
    assert_eq!(
        hold_fan_speed(&ports, 3500),
        Ok("Fan held at 3500 rpm".to_owned())
    );
    assert_eq!(
        hold_fan_speed(&ports, 0),
        Ok("Fan on Lenovo's automatic".to_owned())
    );
    assert_eq!(
        set_heat_response(&ports, HeatResponse::Cpu),
        Ok("Heat slows the CPU".to_owned())
    );
    assert_eq!(
        follow_curve(&ports, &[]),
        Ok("Fan on your automatic".to_owned())
    );
    let level = FanLevel {
        rpm: 1000,
        cpu: 65,
        board: 46,
    };
    assert_eq!(
        follow_curve(&ports, &[level]),
        Ok("Fan on your automatic".to_owned())
    );
    assert_eq!(
        machine.commands.calls(),
        vec![
            format!("pkexec {FAN_HELPER} target 3500"),
            format!("pkexec {FAN_HELPER} target 0"),
            format!("pkexec {FAN_HELPER} heat cpu"),
            format!("pkexec {FAN_HELPER} curve"),
            format!("pkexec {FAN_HELPER} curve 1000:65:46"),
        ]
    );
}

#[test]
fn cleaning_counts_down_and_ends_with_a_message() {
    let machine = FakeMachine::default();
    let cleaning = Cleaning::start(&machine.ports());
    let streams = machine.commands.streams();
    streams[0].emit("60");
    streams[0].finish(0, "");
    let seconds = RefCell::new(Vec::new());
    assert_eq!(
        cleaning.wait(|left| seconds.borrow_mut().push(left)),
        Ok("Fan cleaned, back on automatic".to_owned())
    );
    assert_eq!(seconds.into_inner(), vec![60]);
}

#[test]
fn cleaning_cancels_by_asking_the_helper_which_puts_the_fan_back() {
    let machine = FakeMachine::default();
    let cleaning = Cleaning::start(&machine.ports());
    cleaning.cancel();
    let streams = machine.commands.streams();
    streams[0].finish(0, "");
    assert_eq!(streams[0].sent(), vec!["cancel".to_owned()]);
    assert_eq!(
        cleaning.wait(|_| {}),
        Ok("Cleaning cancelled, fan on automatic".to_owned())
    );
}

#[test]
fn cleaning_shows_why_the_helper_refused() {
    let machine = FakeMachine::default();
    let cleaning = Cleaning::start(&machine.ports());
    machine.commands.streams()[0].finish(1, "ideactl-fan: the CPU is at 80 °C\n");
    let reason = cleaning.wait(|_| {}).unwrap_err();
    assert!(reason.contains("the CPU is at 80 °C"));
}

#[test]
fn cleaning_never_starts_the_helper_under_dry_run() {
    let machine = FakeMachine {
        dry_run: true,
        ..FakeMachine::default()
    };
    let cleaning = Cleaning::start(&machine.ports());
    let message = cleaning.wait(|_| {}).unwrap();
    assert!(message.contains("would run pkexec"));
    assert!(machine.commands.calls().is_empty());
}
