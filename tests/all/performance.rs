use crate::fakes::{FakeFiles, FakeMachine};
use ideactl::hardware::machine::read_machine;
use ideactl::hardware::power::{PowerMeter, PowerState, decode_table};
use ideactl::hardware::sensors::{Temperatures, find_sensors, read_temperatures};
use ideactl::hardware::tuned::{list_profiles, read_active_profile, switch_profile};

const SMU: &str = "/sys/kernel/ryzen_smu_drv";
const KLOCK_UNIT: &str = "/sys/fs/cgroup/system.slice/ryzen-klock-apply.service/cgroup.procs";

fn files_with_power_table(version: u32) -> FakeFiles {
    let mut floats = [0.0_f32; 20];
    floats[..5].copy_from_slice(&[54.0, 6.5, 54.0, 7.7, 35.0]);
    floats[16] = 90.0;
    let table: Vec<u8> = floats
        .iter()
        .flat_map(|float| float.to_le_bytes())
        .collect();
    let files = FakeFiles::default();
    files
        .put(&format!("{SMU}/pm_table_version"), version.to_le_bytes())
        .put(&format!("{SMU}/pm_table"), table);
    files
}

#[test]
fn machine_reads_the_model_and_the_bios() {
    let files = FakeFiles::default();
    files
        .put("/sys/class/dmi/id/product_name", "83MM\n")
        .put("/sys/class/dmi/id/bios_version", "QBCN29WW\n");
    let machine = read_machine(&files);
    assert_eq!(machine.product, "83MM");
    assert_eq!(machine.bios_version, "QBCN29WW");
}

#[test]
fn tuned_lists_only_the_tuned_next_profiles_from_saving_to_power() {
    let installed = [
        "Balanced",
        "Gaming-mode",
        "Kernel-comp",
        "Ultra-Saver",
        "aws",
        "balanced",
    ];
    let machine = FakeMachine::default();
    machine
        .commands
        .answer_bus(" profiles", serde_json::json!(installed));
    assert_eq!(
        list_profiles(&*machine.commands),
        Ok(vec![
            "Ultra-Saver".to_owned(),
            "Balanced".to_owned(),
            "Gaming-mode".to_owned(),
            "Kernel-comp".to_owned(),
        ])
    );
}

#[test]
fn tuned_lists_what_tuned_has_when_tuned_next_is_missing() {
    let machine = FakeMachine::default();
    machine
        .commands
        .answer_bus(" profiles", serde_json::json!(["balanced", "powersave"]));
    assert_eq!(
        list_profiles(&*machine.commands),
        Ok(vec!["balanced".to_owned(), "powersave".to_owned()])
    );
}

#[test]
fn tuned_switches_through_tuned_only() {
    let machine = FakeMachine::default();
    machine
        .commands
        .answer_bus("switch_profile", serde_json::json!([true, "OK"]));
    let ports = machine.ports();
    assert_eq!(
        switch_profile(&ports, "Balanced"),
        Ok("Profile set to Balanced".to_owned())
    );
    assert_eq!(
        machine.commands.calls(),
        vec![
            "busctl --system --json=short call com.redhat.tuned /Tuned com.redhat.tuned.control switch_profile s Balanced"
        ]
    );
}

#[test]
fn tuned_reports_a_switch_that_tuned_refused() {
    let machine = FakeMachine::default();
    machine.commands.answer_bus(
        "switch_profile",
        serde_json::json!([false, "Requested profile 'x' doesn't exist."]),
    );
    assert_eq!(
        switch_profile(&machine.ports(), "x"),
        Err("TuneD refused the profile: Requested profile 'x' doesn't exist.".to_owned())
    );
}

#[test]
fn tuned_has_no_active_profile_without_tuned() {
    assert_eq!(read_active_profile(&FakeFiles::default()), None);
}

#[test]
fn sensors_finds_the_sensors_by_driver_name_and_reads_the_fastest_core() {
    let files = FakeFiles::default();
    files
        .put("/sys/class/hwmon/hwmon4/name", "amdgpu\n")
        .put("/sys/class/hwmon/hwmon4/temp1_input", "46000\n")
        .put("/sys/class/hwmon/hwmon5/name", "k10temp\n")
        .put("/sys/class/hwmon/hwmon5/temp1_input", "46625\n")
        .put(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq",
            "1200000\n",
        )
        .put(
            "/sys/devices/system/cpu/cpu1/cpufreq/scaling_cur_freq",
            "3161665\n",
        )
        .put("/sys/devices/system/cpu/cpufreq/boost", "1\n");
    assert_eq!(
        read_temperatures(&files, &find_sensors(&files)),
        Temperatures {
            cpu_celsius: Some(46.625),
            gpu_celsius: Some(46.0),
            cpu_gigahertz: Some(3.161665),
        }
    );
}

#[test]
fn sensors_leaves_out_what_the_machine_does_not_have() {
    let files = FakeFiles::default();
    assert_eq!(
        read_temperatures(&files, &find_sensors(&files)),
        Temperatures::default()
    );
}

#[test]
fn sensors_counts_only_the_cores_not_cpufreq_or_cpuidle() {
    let files = FakeFiles::default();
    files
        .put(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq",
            "1200000\n",
        )
        .put(
            "/sys/devices/system/cpu/cpuidle/current_driver",
            "acpi_idle\n",
        )
        .put("/sys/devices/system/cpu/cpufreq/boost", "1\n");
    assert_eq!(
        find_sensors(&files).cpu_clocks,
        ["/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq"]
    );
}

#[test]
fn power_meter_throws_away_the_first_read_which_is_old() {
    let files = files_with_power_table(0x45_0005);
    let mut meter = PowerMeter::default();
    assert_eq!(meter.read(&files), PowerState::Applying);
    let PowerState::Measured(power) = meter.read(&files) else {
        panic!("the second read should be measured");
    };
    assert_eq!(power.peak_limit, 54.0);
    assert_eq!(power.sustained_limit, 35.0);
    assert_eq!(power.temperature_limit, 90.0);
}

#[test]
fn power_meter_never_touches_the_table_while_ryzen_klock_runs() {
    let files = files_with_power_table(0x45_0005);
    files.put(KLOCK_UNIT, "42\n");
    let mut meter = PowerMeter::default();
    assert_eq!(meter.read(&files), PowerState::Applying);
    assert!(files.reads().is_empty());
}

#[test]
fn power_meter_throws_away_the_first_read_after_ryzen_klock_ends_too() {
    let files = files_with_power_table(0x45_0005);
    let mut meter = PowerMeter::default();
    meter.read(&files);
    files.put(KLOCK_UNIT, "42\n");
    meter.read(&files);
    files.remove(KLOCK_UNIT);
    assert_eq!(meter.read(&files), PowerState::Applying);
    assert!(matches!(meter.read(&files), PowerState::Measured(_)));
}

#[test]
fn power_meter_shows_no_watts_for_a_table_layout_that_was_not_checked() {
    let files = files_with_power_table(0x40_0005);
    assert_eq!(PowerMeter::default().read(&files), PowerState::Unavailable);
}

#[test]
fn power_meter_shows_no_watts_when_the_table_version_is_short() {
    let files = FakeFiles::default();
    files
        .put(&format!("{SMU}/pm_table_version"), [0x05_u8, 0x00])
        .put(&format!("{SMU}/pm_table"), [0_u8; 80]);
    assert_eq!(PowerMeter::default().read(&files), PowerState::Unavailable);
}

#[test]
fn power_table_shorter_than_its_last_value_gives_no_reading() {
    assert_eq!(decode_table(&[0_u8; 67]), None);
    assert!(decode_table(&[0_u8; 68]).is_some());
}
