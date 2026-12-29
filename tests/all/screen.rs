use crate::fakes::{FakeMachine, FakeStream};
use ideactl::hardware::fan::FAN_HELPER;
use ideactl::ui::screen::{options, show_panel};
use opentui::testing::TestApp;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const BATTERY: &str = "/org/freedesktop/UPower/devices/battery_BAT0";
const NOTES: &str = "https://download.lenovo.com/consumer/mobiles";
const DEADLINE: Duration = Duration::from_secs(2);

/// A fake IdeaPad Slim 3 15ARP10 with TuneD, UPower and one newer BIOS.
fn fake_laptop() -> FakeMachine {
    let laptop = FakeMachine::default();
    laptop
        .files
        .put("/sys/class/dmi/id/product_name", "83MM\n")
        .put(
            "/sys/class/dmi/id/product_version",
            "IdeaPad Slim 3 15ARP10\n",
        )
        .put("/sys/class/dmi/id/bios_version", "QBCN29WW\n")
        .put("/sys/class/hwmon/hwmon5/name", "k10temp\n")
        .put("/sys/class/hwmon/hwmon5/temp1_input", "46625\n")
        .put("/etc/tuned/active_profile", "Balanced\n")
        .put(FAN_HELPER, "");
    let profiles = json!(["Balanced", "Gaming-mode", "Kernel-comp", "Ultra-Saver"]);
    laptop
        .commands
        .answer_bus(" profiles", profiles)
        .answer_bus("switch_profile", json!([true, "OK"]))
        .answer_bus("EnumerateDevices", json!([BATTERY]))
        .answer_bus("GetAll", battery_reply())
        .answer("SetChargeStrategy", "")
        .answer("xdg-open", "")
        .answer_bus("GetManagedObjects", json!({}));
    let notes = "Summary of changes\n1) Disable Genesys Cardreader D3Cold.";
    laptop.http.page(&format!("{NOTES}/qbcn29ww.txt"), "");
    laptop.http.page(&format!("{NOTES}/qbcn32ww.txt"), notes);
    laptop
}

fn battery_reply() -> Value {
    json!({
        "Percentage": { "data": 97 },
        "State": { "data": 4 },
        "EnergyRate": { "data": 0 },
        "EnergyFull": { "data": 50.74 },
        "EnergyFullDesign": { "data": 50 },
        "ChargeCycles": { "data": 64 },
        "ChargeStrategy": { "data": 8 },
        "ChargeStrategiesSupported": { "data": 152 },
    })
}

struct Terminal(TestApp);

impl Terminal {
    fn show(machine: &FakeMachine) -> Self {
        Self::show_in(machine, 80, 24)
    }

    fn show_in(machine: &FakeMachine, width: u16, height: u16) -> Self {
        let app = TestApp::with_options(width, height, options());
        show_panel(app.app(), machine.ports());
        Self(app)
    }

    /// The readings come from other threads, so it waits for them by the clock.
    fn until(&self, done: impl FnMut() -> bool) {
        let in_time = self.0.wait_until(DEADLINE, done);
        assert!(in_time, "timed out on:\n{}", self.0.text());
    }

    /// Waits for a text and returns the whole frame.
    #[track_caller]
    fn see(&self, text: &str) -> String {
        let seen = self.0.wait_until(DEADLINE, || self.0.text().contains(text));
        let frame = self.0.text();
        assert!(seen, "no {text:?} in:\n{frame}");
        frame
    }

    fn press(&self, keys: &[&str]) {
        keys.iter().for_each(|key| self.0.press(key));
    }
}

#[track_caller]
fn assert_shows(frame: &str, texts: &[&str]) {
    for text in texts {
        assert!(frame.contains(text), "no {text:?} in:\n{frame}");
    }
}

/// The fan speed stream starts with the app, so a cleaning is the last one.
fn last_stream(machine: &FakeMachine) -> Arc<FakeStream> {
    machine
        .commands
        .streams()
        .pop()
        .expect("a followed program")
}

mod main_screen {
    use super::*;

    #[test]
    fn shows_the_five_blocks_in_80x24() {
        let laptop = fake_laptop();
        let frame = Terminal::show(&laptop).see("QBCN32WW is out");
        assert_shows(
            &frame,
            &[
                "IdeaPad Slim 3 15ARP10",
                "1 Performance",
                "Profile   Balanced",
                "CPU       47 °C",
                "2 Health",
                "Battery   OK, 101 %",
                "3 Battery",
                "Charge    97 %, full",
                "4 Fan",
                "5 Firmware",
                "Installed QBCN29WW",
                "q quits",
            ],
        );
    }

    #[test]
    fn follows_the_fan_speed() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.until(|| laptop.commands.streams().len() == 1);
        last_stream(&laptop).emit("2100");
        terminal.see("Speed     2100 rpm");
    }

    #[test]
    fn keeps_the_other_blocks_when_the_machine_offers_little() {
        let machine = FakeMachine::default();
        let terminal = Terminal::show(&machine);
        let frame = terminal.see("TuneD is not running");
        assert!(!frame.contains("automatic"), "{frame}");
        assert_shows(&frame, &["5 Firmware"]);
        assert!(!terminal.see("could not check").contains("up to date"));
    }

    #[test]
    fn shows_the_reason_when_the_fan_helper_is_refused() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.until(|| laptop.commands.streams().len() == 1);
        last_stream(&laptop).finish(127, "Not authorized\n");
        assert_shows(&terminal.see("Not authorized"), &["4 Fan"]);
    }

    #[test]
    fn stops_the_fan_helper_when_it_closes() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.until(|| laptop.commands.streams().len() == 1);
        drop(terminal);
        assert!(last_stream(&laptop).is_closed());
    }

    #[test]
    fn quits_with_q() {
        let terminal = Terminal::show(&fake_laptop());
        assert!(!terminal.0.app().is_quitting());
        terminal.press(&["q"]);
        assert!(terminal.0.app().is_quitting());
    }
}

mod open_block {
    use super::*;

    #[test]
    fn switches_the_profile_with_the_arrows_and_enter() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.see("Profile   Balanced");
        terminal.press(&["enter"]);
        assert_shows(&terminal.see("Kernel-comp"), &["› ● Balanced"]);
        terminal.press(&["down"]);
        terminal.see("› ○ Gaming-mode");
        terminal.press(&["enter"]);
        terminal.see("Profile set to Gaming-mode");
        assert!(
            laptop
                .commands
                .calls()
                .iter()
                .any(|call| call.ends_with("s Gaming-mode"))
        );
    }

    #[test]
    fn starts_on_the_current_choice_even_if_it_is_read_later() {
        let terminal = Terminal::show(&fake_laptop());
        terminal.press(&["enter"]);
        terminal.see("› ● Balanced");
    }

    #[test]
    fn sets_the_charge_mode_with_the_mouse() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode      Fast");
        terminal.press(&["3"]);
        let frame = terminal.see("Long Life:");
        let row = frame
            .lines()
            .position(|text| text.contains("Long Life:"))
            .unwrap();
        terminal.0.click(8, u16::try_from(row).unwrap());
        terminal.see("Charge mode set to Long Life");
    }

    #[test]
    fn opens_a_block_with_the_mouse() {
        let terminal = Terminal::show(&fake_laptop());
        let frame = terminal.see("Mode      Fast");
        let row = frame
            .lines()
            .position(|text| text.contains("Mode      Fast"))
            .unwrap();
        terminal.0.click(45, u16::try_from(row).unwrap());
        terminal.see("› ● Fast: charges quicker");
    }

    #[test]
    fn shows_what_the_newer_bios_changes_and_opens_lenovos_page() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.see("QBCN32WW is out");
        terminal.press(&["5"]);
        terminal.see("Disable Genesys Cardreader D3Cold.");
        terminal.press(&["enter"]);
        terminal.see("Opened https://support.lenovo.com");
        assert!(
            laptop
                .commands
                .calls()
                .iter()
                .any(|call| call.ends_with("/ds573329"))
        );
    }

    #[test]
    fn shows_the_reason_of_a_failed_change() {
        let laptop = fake_laptop();
        laptop.commands.fail("switch_profile", "Access denied");
        let terminal = Terminal::show(&laptop);
        terminal.see("Profile   Balanced");
        terminal.press(&["enter"]);
        terminal.see("› ● Balanced");
        terminal.press(&["enter"]);
        terminal.see("Access denied");
    }

    #[test]
    fn changes_nothing_under_dry_run() {
        let laptop = FakeMachine {
            dry_run: true,
            ..fake_laptop()
        };
        let terminal = Terminal::show(&laptop);
        terminal.see("DRY_RUN: nothing will be changed");
        terminal.see("Profile   Balanced");
        terminal.press(&["enter"]);
        terminal.see("› ● Balanced");
        terminal.press(&["enter"]);
        terminal.see("DRY_RUN: would run busctl");
        assert!(!laptop.commands.called("switch_profile"));
    }
}

mod cleaning {
    use super::*;

    fn open_fan(laptop: &FakeMachine) -> Terminal {
        let terminal = Terminal::show(laptop);
        terminal.until(|| laptop.commands.streams().len() == 1);
        terminal.press(&["4"]);
        terminal.see("Clean the dust");
        terminal.press(&["enter"]);
        terminal.see("Enter starts, Esc cancels");
        terminal
    }

    #[test]
    fn asks_first_and_esc_at_the_question_starts_nothing() {
        let laptop = fake_laptop();
        let terminal = open_fan(&laptop);
        terminal.press(&["escape"]);
        terminal.see("Esc goes back");
        assert_eq!(laptop.commands.streams().len(), 1);
    }

    #[test]
    fn counts_down_and_esc_cancels_it_without_leaving_the_block() {
        let laptop = fake_laptop();
        let terminal = open_fan(&laptop);
        terminal.press(&["enter"]);
        terminal.until(|| laptop.commands.streams().len() == 2);
        last_stream(&laptop).emit("59");
        terminal.see("cleaning, 59 s left");
        terminal.press(&["escape"]);
        assert_eq!(last_stream(&laptop).sent(), ["cancel"]);
        last_stream(&laptop).finish(0, "");
        assert_shows(
            &terminal.see("Cleaning cancelled"),
            &["Mode      automatic"],
        );
    }
}

mod fan_control {
    use super::*;

    const MODULE: &str = "/sys/class/hwmon/hwmon9";
    const TABLE: &str = "1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56";

    fn laptop_with_module(mode: &str, target: &str, heat_state: &str) -> FakeMachine {
        let laptop = fake_laptop();
        let files = [
            ("name", "ideapad_ec_fan\n"),
            ("mode", mode),
            ("curve", TABLE),
            ("temp1_input", "41000\n"),
            ("fan1_input", "2100\n"),
            ("fan1_target", target),
            ("fan1_min", "1000\n"),
            ("fan1_max", "4700\n"),
            ("heat_response", "fan\n"),
            ("heat_state", heat_state),
        ];
        for (name, content) in files {
            laptop.files.put(&format!("{MODULE}/{name}"), content);
        }
        laptop.commands.answer("pkexec", "");
        laptop
    }

    #[test]
    fn offers_the_automatics_the_speeds_and_the_two_answers_to_heat() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode      Lenovo automatic");
        terminal.press(&["4"]);
        let frame = terminal.see("› ● Lenovo automatic");
        assert_shows(
            &frame,
            &["○ My automatic", "Change my automatic", "○ 4700 rpm"],
        );
        terminal.press(&["down"]);
        terminal.see("› ○ My automatic");
        terminal.press(&["enter"]);
        terminal.see("Fan on your automatic");
        terminal.press(&["down", "down"]);
        terminal.see("› ○ 1000 rpm");
        terminal.press(&["enter"]);
        terminal.see("Fan held at 1000 rpm");
        let calls = laptop.commands.calls();
        assert!(calls.contains(&format!("pkexec {FAN_HELPER} curve")));
        assert!(calls.contains(&format!("pkexec {FAN_HELPER} target 1000")));
    }

    #[test]
    fn changes_the_table_and_uses_it_or_leaves_it_alone() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Lenovo automatic");
        terminal.press(&["4"]);
        terminal.see("› ● Lenovo automatic");
        terminal.press(&["down", "down"]);
        terminal.see("› Change my automatic");
        terminal.press(&["enter"]);
        terminal.see("[65 °C]");
        terminal.press(&["left"]);
        terminal.see("[64 °C]");
        terminal.press(&["escape"]);
        terminal.see("› Change my automatic");
        assert!(!laptop.commands.called("curve"));
        terminal.press(&["enter"]);
        terminal.see("[65 °C]");
        terminal.press(&["left"]);
        terminal.see("[64 °C]");
        terminal.press(&["enter"]);
        terminal.see("Fan on your automatic");
        let table = TABLE.replace("1000:65", "1000:64");
        assert!(
            laptop
                .commands
                .calls()
                .contains(&format!("pkexec {FAN_HELPER} curve {table}"))
        );
    }

    #[test]
    fn shows_what_the_fan_is_doing_and_the_reaction_to_heat() {
        let held = laptop_with_module("held", "3500", "hot");
        let frame = Terminal::show(&held).see("hot, raising the fan");
        assert_shows(&frame, &["held at 3500 rpm"]);
        let stopped = laptop_with_module("curve", "0", "normal");
        Terminal::show(&stopped).see("my automatic, stopped");
    }

    #[test]
    fn reads_the_speed_from_the_module_without_the_root_helper() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        Terminal::show(&laptop).see("Speed     2100 rpm");
        assert!(laptop.commands.streams().is_empty());
    }
}

mod narrow_terminal {
    use super::*;

    #[test]
    fn puts_the_blocks_in_one_column_and_scrolls_to_the_selected_one() {
        let terminal = Terminal::show_in(&fake_laptop(), 50, 14);
        let frame = terminal.see("Profile   Balanced");
        assert!(!frame.contains("5 Firmware"), "{frame}");
        terminal.press(&["tab"; 4]);
        terminal.see("5 Firmware");
    }

    #[test]
    fn comes_back_to_the_selected_block() {
        let terminal = Terminal::show_in(&fake_laptop(), 50, 14);
        terminal.see("Profile   Balanced");
        terminal.press(&["tab"; 4]);
        terminal.see("5 Firmware");
        terminal.press(&["enter"]);
        terminal.see("Open Lenovo's page");
        terminal.press(&["escape"]);
        terminal.see("5 Firmware");
    }

    #[test]
    fn keeps_what_the_user_scrolled_to_while_the_values_change() {
        let laptop = fake_laptop();
        let terminal = Terminal::show_in(&laptop, 50, 14);
        terminal.see("Profile   Balanced");
        terminal.press(&["pagedown"; 4]);
        terminal.see("5 Firmware");
        laptop
            .files
            .put("/sys/class/hwmon/hwmon5/temp1_input", "61000\n");
        std::thread::sleep(Duration::from_millis(1200));
        terminal.see("5 Firmware");
    }
}
