use crate::fakes::FakeMachine;
use ideactl::system::busctl::{BusTarget, call_bus, read_bus_properties, texts_from};
use ideactl::system::change::apply_change;
use ideactl::system::linux::{linux_ports, split_curl_output};
use ideactl::system::ports::{HttpReply, LineStream};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const TARGET: BusTarget<'static> = BusTarget {
    service: "org.example",
    path: "/a",
    interface: "org.example.A",
};

/// A directory under the system's temporary folder, removed when the test ends.
struct ScratchDirectory(PathBuf);

impl ScratchDirectory {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ideactl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("a scratch directory");
        Self(path)
    }

    fn join(&self, relative: &str) -> String {
        self.0.join(relative).to_string_lossy().into_owned()
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The environment as the lookup that `linux_ports` takes.
fn environment(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let owned: Vec<(String, String)> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    move |wanted: &str| {
        owned
            .iter()
            .find(|(name, _)| name.as_str() == wanted)
            .map(|(_, value)| value.clone())
    }
}

#[test]
fn call_bus_returns_the_first_result_of_a_call() {
    let machine = FakeMachine::default();
    machine
        .commands
        .answer_bus("active_profile", json!("Balanced"));
    assert_eq!(
        call_bus(&*machine.commands, TARGET, "active_profile", &[]),
        Ok(json!("Balanced"))
    );
    assert_eq!(
        machine.commands.calls(),
        vec!["busctl --system --json=short call org.example /a org.example.A active_profile"]
    );
}

#[test]
fn call_bus_names_the_service_and_the_reason_when_a_call_fails() {
    let machine = FakeMachine::default();
    machine.commands.fail("profiles", "Unit not found\n");
    assert_eq!(
        call_bus(&*machine.commands, TARGET, "profiles", &[]),
        Err("org.example profiles: Unit not found".to_owned())
    );
}

#[test]
fn read_bus_properties_takes_properties_out_of_their_variants() {
    let machine = FakeMachine::default();
    machine.commands.answer_bus(
        "GetAll s org.example.A",
        json!({ "Percentage": { "type": "d", "data": 97 } }),
    );
    let properties = read_bus_properties(&*machine.commands, TARGET).expect("the properties");
    assert_eq!(properties.get("Percentage"), Some(&json!(97)));
}

#[test]
fn texts_from_refuses_a_list_with_something_other_than_text() {
    assert_eq!(
        texts_from(&json!(["a", 1])),
        Err(r#"expected a list of texts, got ["a",1]"#.to_owned())
    );
}

#[test]
fn apply_change_runs_the_command_and_returns_the_success_message() {
    let machine = FakeMachine::default();
    machine.commands.answer("do it", "");
    assert_eq!(
        apply_change(&machine.ports(), &["do", "it"], "Done"),
        Ok("Done".to_owned())
    );
}

#[test]
fn apply_change_runs_nothing_under_dry_run() {
    let machine = FakeMachine {
        dry_run: true,
        ..FakeMachine::default()
    };
    assert_eq!(
        apply_change(&machine.ports(), &["do", "it"], "Done"),
        Ok("DRY_RUN: would run do it".to_owned())
    );
    assert!(machine.commands.calls().is_empty());
}

#[test]
fn apply_change_fails_with_what_the_command_printed() {
    let machine = FakeMachine::default();
    machine.commands.fail("do it", "not authorized\n");
    assert_eq!(
        apply_change(&machine.ports(), &["do", "it"], "Done"),
        Err("not authorized".to_owned())
    );
}

#[test]
fn linux_ports_reads_the_environment() {
    let ports = linux_ports(environment(&[("XDG_STATE_HOME", "/s"), ("DRY_RUN", "1")]));
    assert_eq!(ports.state_directory, "/s/ideactl");
    assert!(ports.dry_run);
}

#[test]
fn linux_ports_writes_a_file_in_a_new_directory_and_leaves_no_temporary_file() {
    let scratch = ScratchDirectory::new("write");
    let files = linux_ports(environment(&[])).files;
    let target = scratch.join("new/a.txt");
    assert_eq!(files.write_text(&target, "hello"), Ok(()));
    assert_eq!(files.read_text(&target), Some("hello".to_owned()));
    assert_eq!(files.list(&scratch.join("new")), vec!["a.txt".to_owned()]);
}

#[test]
fn linux_ports_returns_none_for_a_missing_file_and_127_for_a_missing_program() {
    let scratch = ScratchDirectory::new("missing");
    let ports = linux_ports(environment(&[]));
    assert_eq!(ports.files.read_text(&scratch.join("missing")), None);
    let result = ports.commands.run(&["ideactl-no-such-program"]);
    assert_eq!(result.code, 127);
    assert!(result.stderr.contains("cannot run ideactl-no-such-program"));
}

#[test]
fn linux_ports_reports_a_missing_program_instead_of_throwing_when_following_it() {
    let stream = linux_ports(environment(&[]))
        .commands
        .follow(&["ideactl-no-such-program"]);
    stream.close();
    assert_eq!(stream.pump(&mut |_: &str| {}).code, 127);
}

#[test]
fn linux_ports_follows_a_program_line_by_line_and_can_talk_to_it() {
    let stream = linux_ports(environment(&[])).commands.follow(&[
        "sh",
        "-c",
        "echo ready; read -r word; echo got $word",
    ]);
    stream.send("cancel");
    let mut lines: Vec<String> = Vec::new();
    let result = stream.pump(&mut |line: &str| lines.push(line.to_owned()));
    assert_eq!(result.code, 0);
    assert_eq!(lines, vec!["ready".to_owned(), "got cancel".to_owned()]);
}

#[test]
fn linux_ports_ends_a_program_that_ignores_its_input_when_the_stream_closes() {
    let stream: Arc<dyn LineStream> = linux_ports(environment(&[])).commands.follow(&[
        "bash",
        "-c",
        "trap '' PIPE; while echo tick; do sleep 0.05; done; exit 3",
    ]);
    let pumping = Arc::clone(&stream);
    let worker = thread::spawn(move || pumping.pump(&mut |_: &str| {}));
    thread::sleep(Duration::from_millis(100));
    stream.close();
    let result = worker.join().expect("the pump thread");
    assert_eq!(result.code, 3);
}

#[test]
fn split_curl_output_separates_the_body_from_the_status_code() {
    assert_eq!(
        split_curl_output("hello\nworld\n200"),
        Ok(HttpReply {
            status: 200,
            body: "hello\nworld".to_owned(),
        })
    );
}

#[test]
fn split_curl_output_accepts_an_empty_body() {
    assert_eq!(
        split_curl_output("\n404"),
        Ok(HttpReply {
            status: 404,
            body: String::new(),
        })
    );
}

#[test]
fn split_curl_output_refuses_output_without_a_status_code() {
    assert_eq!(
        split_curl_output("hello\nnot a code"),
        Err(r#"expected an HTTP status code after the body, got "not a code""#.to_owned())
    );
}

#[test]
fn curl_refuses_plain_http_without_connecting() {
    let result = linux_ports(environment(&[])).http.get("http://localhost/");
    assert!(result.is_err());
}
