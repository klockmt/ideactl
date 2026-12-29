use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const HELPER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/helper/ideactl-fan");
const POLICY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/helper/io.github.klockmt.ideactl.policy"
);
const FAN_MODE: &str = "sys/bus/platform/devices/VPC2004:00/fan_mode";
const TEMPERATURE: &str = "sys/class/hwmon/hwmon5/temp1_input";
const FAN_MODULE: &str = "sys/class/hwmon/hwmon9";
const SAVED_CURVE: &str = "etc/ideactl/fan-curve";
const TABLE: &str = "1000:60:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56";
const DEADLINE: Duration = Duration::from_secs(5);
static LAPTOPS: AtomicU64 = AtomicU64::new(0);

/// Runs the real helper on a fake tree: it only accepts one when it is not root.
struct FakeLaptop {
    root: PathBuf,
}

impl FakeLaptop {
    fn create() -> Self {
        let number = LAPTOPS.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("ideactl-fan-{}-{number}", std::process::id()));
        let laptop = Self { root };
        laptop.put("sys/class/dmi/id/product_name", b"83MM\n");
        laptop.put("sys/class/hwmon/hwmon5/name", b"k10temp\n");
        laptop.put(TEMPERATURE, b"46625\n");
        laptop.put(FAN_MODE, b"133\n");
        laptop.put("sys/kernel/debug/ec/ec0/io", &[9, 9, 9, 9, 9, 9, 21, 9]);
        laptop
    }

    fn put(&self, path: &str, content: &[u8]) {
        let file = self.root.join(path);
        let folder = file.parent().expect("a fake file has a folder");
        fs::create_dir_all(folder).expect("create a fake folder");
        fs::write(&file, content).expect("write a fake file");
    }

    fn set_module(&self, file: &str, value: &str) {
        self.put(
            &format!("{FAN_MODULE}/{file}"),
            format!("{value}\n").as_bytes(),
        );
    }

    fn load_fan_module(&self) {
        self.set_module("name", "ideapad_ec_fan");
        self.set_module("fan1_target", "0");
        self.set_module("heat_response", "fan");
        self.set_module("mode", "automatic");
        self.set_module("curve", "the module's own");
    }

    fn read(&self, path: &str) -> String {
        let text = fs::read_to_string(self.root.join(path)).expect("read a fake file");
        text.trim().to_string()
    }

    fn read_module(&self, file: &str) -> String {
        self.read(&format!("{FAN_MODULE}/{file}"))
    }

    fn fan_mode(&self) -> String {
        self.read(FAN_MODE)
    }

    fn has(&self, path: &str) -> bool {
        self.root.join(path).exists()
    }

    fn start(&self, args: &[&str]) -> Helper {
        self.start_with(args, 1, &[])
    }

    fn start_with(&self, args: &[&str], seconds: u32, environment: &[(&str, &str)]) -> Helper {
        let child = Command::new(HELPER)
            .args(args)
            .env_clear()
            .env("IDEACTL_FAKE_ROOT", &self.root)
            .env("IDEACTL_CLEAN_SECONDS", seconds.to_string())
            .envs(environment.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the helper");
        Helper { child }
    }

    fn wait_for_mode(&self, mode: &str) {
        let deadline = Instant::now() + DEADLINE;
        while self.fan_mode() != mode {
            assert!(
                Instant::now() < deadline,
                "the fan mode did not become {mode} within 5 seconds"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for FakeLaptop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A helper run, killed with its test so that no child outlives the test that started it.
struct Helper {
    child: Child,
}

impl Helper {
    fn first_line(&mut self) -> String {
        let stdout = self.child.stdout.take().expect("the output is still open");
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let _ = BufReader::new(stdout).read_line(&mut line);
            let _ = sender.send(line);
        });
        receiver
            .recv_timeout(DEADLINE)
            .expect("the helper printed nothing within 5 seconds")
    }

    fn send_cancel(&mut self) {
        let input = self.child.stdin.as_mut().expect("the input is still open");
        input
            .write_all(b"cancel\n")
            .expect("send cancel to the helper");
        input.flush().expect("flush the helper's input");
    }

    fn close_input(&mut self) {
        self.child.stdin = None;
    }

    fn close_output(&mut self) {
        self.child.stdout = None;
    }

    fn send_signal(&self, signal: &str) {
        let status = Command::new("kill")
            .args(["-s", signal])
            .arg(self.child.id().to_string())
            .status()
            .expect("run kill");
        assert!(status.success(), "kill could not send {signal}");
    }

    fn wait_for_exit(&mut self) -> ExitStatus {
        let deadline = Instant::now() + DEADLINE;
        loop {
            if let Some(status) = self.child.try_wait().expect("ask the helper's state") {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "the helper did not exit within 5 seconds"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn end_of(&mut self) -> (Option<i32>, String) {
        let code = self.wait_for_exit().code();
        let mut reason = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            stderr
                .read_to_string(&mut reason)
                .expect("read the helper's message");
        }
        (code, reason)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn run_to_end(laptop: &FakeLaptop, args: &[&str]) -> (Option<i32>, String) {
    laptop.start(args).end_of()
}

mod rpm {
    use super::*;

    #[test]
    fn shows_a_nearly_stopped_fan_as_stopped_not_as_7000_rpm() {
        let laptop = FakeLaptop::create();
        laptop.put("sys/kernel/debug/ec/ec0/io", &[9, 9, 9, 9, 9, 9, 70, 9]);
        let mut child = laptop.start(&["rpm"]);
        assert_eq!(child.first_line(), "0\n");
    }

    #[test]
    fn prints_the_speed_and_ends_when_nobody_reads_it() {
        let laptop = FakeLaptop::create();
        let mut child = laptop.start(&["rpm"]);
        assert_eq!(child.first_line(), "2100\n");
        assert!(child.wait_for_exit().code().is_some());
    }
}

mod clean {
    use super::*;

    #[test]
    fn cleans_then_goes_back_to_automatic() {
        let laptop = FakeLaptop::create();
        let mut child = laptop.start(&["clean"]);
        laptop.wait_for_mode("2");
        assert_eq!(child.end_of().0, Some(0));
        assert_eq!(laptop.fan_mode(), "0");
    }

    #[test]
    fn goes_back_to_automatic_at_once_when_cancelled() {
        let laptop = FakeLaptop::create();
        let mut child = laptop.start_with(&["clean"], 60, &[]);
        laptop.wait_for_mode("2");
        child.send_cancel();
        assert_eq!(child.end_of().0, Some(0));
        assert_eq!(laptop.fan_mode(), "0");
    }

    #[test]
    fn runs_to_the_end_when_the_app_and_its_terminal_close() {
        let laptop = FakeLaptop::create();
        let mut child = laptop.start_with(&["clean"], 2, &[]);
        laptop.wait_for_mode("2");
        child.close_input();
        child.close_output();
        child.send_signal("SIGHUP");
        thread::sleep(Duration::from_millis(300));
        assert_eq!(laptop.fan_mode(), "2");
        child.wait_for_exit();
        assert_eq!(laptop.fan_mode(), "0");
    }

    #[test]
    fn goes_back_to_automatic_when_the_system_stops_it() {
        let laptop = FakeLaptop::create();
        let mut child = laptop.start_with(&["clean"], 60, &[]);
        laptop.wait_for_mode("2");
        child.send_signal("SIGTERM");
        child.wait_for_exit();
        assert_eq!(laptop.fan_mode(), "0");
    }

    #[test]
    fn does_not_start_on_a_hot_cpu() {
        let laptop = FakeLaptop::create();
        laptop.put(TEMPERATURE, b"70000\n");
        let (code, reason) = run_to_end(&laptop, &["clean"]);
        assert_eq!(code, Some(1));
        assert!(reason.contains("the CPU is at 70 °C"));
        assert_eq!(laptop.fan_mode(), "133");
    }

    #[test]
    fn stops_when_the_cpu_heats_up_in_the_middle() {
        let laptop = FakeLaptop::create();
        let mut child = laptop.start_with(&["clean"], 60, &[]);
        laptop.wait_for_mode("2");
        laptop.put(TEMPERATURE, b"85000\n");
        let (code, reason) = child.end_of();
        assert_eq!(code, Some(1));
        assert!(reason.contains("the CPU reached 85 °C"));
        assert_eq!(laptop.fan_mode(), "0");
    }

    #[test]
    fn does_not_run_twice_at_the_same_time() {
        let laptop = FakeLaptop::create();
        let mut first = laptop.start_with(&["clean"], 60, &[]);
        laptop.wait_for_mode("2");
        let (_, reason) = run_to_end(&laptop, &["clean"]);
        assert!(reason.contains("already cleaning"));
        first.send_signal("SIGTERM");
        first.wait_for_exit();
    }

    #[test]
    fn changes_nothing_under_dry_run() {
        let laptop = FakeLaptop::create();
        let mut child = laptop.start_with(&["clean"], 1, &[("DRY_RUN", "1")]);
        assert_eq!(child.end_of().0, Some(0));
        assert_eq!(laptop.fan_mode(), "133");
    }
}

mod target_and_heat {
    use super::*;

    #[test]
    fn holds_a_speed_and_goes_back_to_automatic() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        assert_eq!(run_to_end(&laptop, &["target", "3500"]).0, Some(0));
        assert_eq!(laptop.read_module("fan1_target"), "3500");
        assert_eq!(run_to_end(&laptop, &["target", "0"]).0, Some(0));
        assert_eq!(laptop.read_module("fan1_target"), "0");
    }

    #[test]
    fn sets_what_to_do_about_heat() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        assert_eq!(run_to_end(&laptop, &["heat", "cpu"]).0, Some(0));
        assert_eq!(laptop.read_module("heat_response"), "cpu");
    }

    #[test]
    fn refuses_anything_but_a_number_or_the_two_answers() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        for words in [
            "target",
            "target -1",
            "target 3500x",
            "target 0x10",
            "target 99999",
        ] {
            let args: Vec<&str> = words.split(' ').collect();
            assert!(run_to_end(&laptop, &args).1.contains("usage"));
        }
        assert!(run_to_end(&laptop, &["heat", "off"]).1.contains("usage"));
        assert!(
            run_to_end(&laptop, &["target", "3500", "1"])
                .1
                .contains("usage")
        );
        assert_eq!(laptop.read_module("fan1_target"), "0");
    }

    #[test]
    fn says_what_is_missing_without_the_kernel_module() {
        let laptop = FakeLaptop::create();
        let (_, reason) = run_to_end(&laptop, &["target", "3500"]);
        assert!(reason.contains("ideactl-fan-dkms"));
    }

    #[test]
    fn does_not_mix_a_held_speed_with_the_cleaning() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        for mode in ["held", "curve"] {
            laptop.set_module("mode", mode);
            assert!(
                run_to_end(&laptop, &["clean"])
                    .1
                    .contains("Lenovo's automatic first")
            );
        }
        assert_eq!(laptop.fan_mode(), "133");
        laptop.set_module("mode", "automatic");
        let mut cleaning = laptop.start_with(&["clean"], 60, &[]);
        laptop.wait_for_mode("2");
        assert!(
            run_to_end(&laptop, &["target", "3500"])
                .1
                .contains("cleaning")
        );
        cleaning.send_signal("SIGTERM");
        cleaning.wait_for_exit();
    }

    #[test]
    fn changes_nothing_under_dry_run() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        let mut child = laptop.start_with(&["target", "3500"], 1, &[("DRY_RUN", "1")]);
        assert_eq!(child.end_of().0, Some(0));
        assert_eq!(laptop.read_module("fan1_target"), "0");
    }
}

mod curve {
    use super::*;

    #[test]
    fn starts_the_users_automatic_with_the_modules_own_table() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        assert_eq!(run_to_end(&laptop, &["curve"]).0, Some(0));
        assert_eq!(laptop.read_module("mode"), "curve");
        assert_eq!(laptop.read_module("curve"), "the module's own");
    }

    #[test]
    fn takes_a_table_starts_it_and_brings_both_back_when_the_module_loads_again() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        assert_eq!(run_to_end(&laptop, &["curve", TABLE]).0, Some(0));
        assert_eq!(laptop.read_module("curve"), TABLE);
        assert_eq!(laptop.read_module("mode"), "curve");
        assert_eq!(laptop.read(SAVED_CURVE), TABLE);
        laptop.load_fan_module();
        assert_eq!(run_to_end(&laptop, &["restore"]).0, Some(0));
        assert_eq!(laptop.read_module("curve"), TABLE);
        assert_eq!(laptop.read_module("mode"), "curve");
    }

    #[test]
    fn a_held_speed_or_lenovos_automatic_ends_it_for_the_next_start_too() {
        let laptop = FakeLaptop::create();
        for rpm in ["3500", "0"] {
            laptop.load_fan_module();
            run_to_end(&laptop, &["curve", TABLE]);
            run_to_end(&laptop, &["target", rpm]);
            laptop.load_fan_module();
            assert_eq!(run_to_end(&laptop, &["restore"]).0, Some(0));
            assert_eq!(laptop.read_module("mode"), "automatic");
            assert_eq!(laptop.read_module("curve"), TABLE);
        }
    }

    #[test]
    fn restores_nothing_when_nothing_was_chosen() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        assert_eq!(run_to_end(&laptop, &["restore"]).0, Some(0));
        assert_eq!(laptop.read_module("mode"), "automatic");
    }

    #[test]
    fn refuses_what_is_not_a_table_and_saves_nothing() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        let too_long = "1".repeat(200);
        for table in [
            "",
            "$(id)",
            "1000:65:46;id",
            "../../etc/passwd",
            too_long.as_str(),
        ] {
            assert!(run_to_end(&laptop, &["curve", table]).1.contains("usage"));
        }
        assert_eq!(laptop.read_module("mode"), "automatic");
        assert!(!laptop.has(SAVED_CURVE));
    }

    #[test]
    fn changes_nothing_under_dry_run() {
        let laptop = FakeLaptop::create();
        laptop.load_fan_module();
        let mut child = laptop.start_with(&["curve", TABLE], 1, &[("DRY_RUN", "1")]);
        assert_eq!(child.end_of().0, Some(0));
        assert_eq!(laptop.read_module("mode"), "automatic");
        assert!(!laptop.has(SAVED_CURVE));
    }
}

mod limits {
    use super::*;

    #[test]
    fn refuses_another_model_and_any_other_word() {
        let laptop = FakeLaptop::create();
        assert!(run_to_end(&laptop, &["2"]).1.contains("usage"));
        laptop.put("sys/class/dmi/id/product_name", b"82KU\n");
        assert!(
            run_to_end(&laptop, &["clean"])
                .1
                .contains("not tested on 82KU")
        );
        assert_eq!(laptop.fan_mode(), "133");
    }

    #[test]
    fn the_policy_frees_only_this_program() {
        let policy = fs::read_to_string(POLICY).expect("read the polkit policy");
        assert_eq!(policy.matches("<action ").count(), 1);
        assert!(policy.contains(r#"exec.path">/usr/lib/ideactl/ideactl-fan</annotate>"#));
    }
}
