use crate::fakes::{FakeMachine, FakeStream};
use ideactl::hardware::fan::FAN_HELPER;
use ideactl::ui::screen::{options, show_panel};
use opentui::testing::TestApp;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

pub const BATTERY: &str = "/org/freedesktop/UPower/devices/battery_BAT0";
pub const NOTES: &str = "https://download.lenovo.com/consumer/mobiles";
pub const DEADLINE: Duration = Duration::from_secs(2);

/// A fake IdeaPad Slim 3 15ARP10 with TuneD, UPower and one newer BIOS.
pub fn fake_laptop() -> FakeMachine {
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

pub fn battery_reply() -> Value {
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

pub const MODULE: &str = "/sys/class/hwmon/hwmon9";
pub const TABLE: &str = "1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56";

pub fn laptop_with_module(mode: &str, target: &str, heat_state: &str) -> FakeMachine {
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

pub struct Terminal(pub TestApp);

impl Terminal {
    pub fn show(machine: &FakeMachine) -> Self {
        Self::show_in(machine, 80, 24)
    }

    pub fn show_in(machine: &FakeMachine, width: u16, height: u16) -> Self {
        let app = TestApp::with_options(width, height, options());
        show_panel(app.app(), machine.ports());
        Self(app)
    }

    /// The readings come from other threads, so it waits for them by the clock.
    pub fn until(&self, done: impl FnMut() -> bool) {
        let in_time = self.0.wait_until(DEADLINE, done);
        assert!(in_time, "timed out on:\n{}", self.0.text());
    }

    /// Waits for a text and returns the whole frame.
    #[track_caller]
    pub fn see(&self, text: &str) -> String {
        let seen = self.0.wait_until(DEADLINE, || self.0.text().contains(text));
        let frame = self.0.text();
        assert!(seen, "no {text:?} in:\n{frame}");
        frame
    }

    pub fn press(&self, keys: &[&str]) {
        keys.iter().for_each(|key| self.0.press(key));
    }
}

/// The row of the frame that holds a text, as the terminal counts rows.
#[track_caller]
pub fn row_of(frame: &str, text: &str) -> u32 {
    let row = frame.lines().position(|line| line.contains(text));
    u32::try_from(row.expect("a row with the text")).unwrap()
}

/// The column of a text in its row, counted in characters: the frame has `›` and `°`.
#[track_caller]
pub fn column_in(frame: &str, row: u32, text: &str) -> u32 {
    let line = frame.lines().nth(row as usize).expect("the row");
    let byte = line.find(text).expect("the text in the row");
    u32::try_from(line[..byte].chars().count()).unwrap()
}

#[track_caller]
pub fn assert_shows(frame: &str, texts: &[&str]) {
    for text in texts {
        assert!(frame.contains(text), "no {text:?} in:\n{frame}");
    }
}

/// The fan speed stream starts with the app, so a cleaning is the last one.
pub fn last_stream(machine: &FakeMachine) -> Arc<FakeStream> {
    machine
        .commands
        .streams()
        .pop()
        .expect("a followed program")
}
