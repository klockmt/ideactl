use ideactl::system::ports::{
    CommandResult, CommandRunner, FileStore, HttpClient, HttpReply, LineStream, Ports, Reading,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

/// Answers a command by the last registered text that the command line contains.
#[derive(Default)]
pub struct FakeCommands {
    calls: Mutex<Vec<String>>,
    streams: Mutex<Vec<Arc<FakeStream>>>,
    answers: Mutex<Vec<(String, CommandResult)>>,
}

impl FakeCommands {
    pub fn answer(&self, fragment: &str, stdout: &str) -> &Self {
        self.answer_with(fragment, 0, stdout, "")
    }

    pub fn fail(&self, fragment: &str, stderr: &str) -> &Self {
        self.answer_with(fragment, 1, "", stderr)
    }

    pub fn answer_bus(&self, fragment: &str, first: Value) -> &Self {
        self.answer(
            fragment,
            &json!({ "type": "?", "data": [first] }).to_string(),
        )
    }

    fn answer_with(&self, fragment: &str, code: i32, stdout: &str, stderr: &str) -> &Self {
        let result = CommandResult {
            code,
            stdout: stdout.into(),
            stderr: stderr.into(),
        };
        self.answers.lock().unwrap().push((fragment.into(), result));
        self
    }

    /// Every command line so far, run or followed.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    pub fn called(&self, fragment: &str) -> bool {
        self.calls().iter().any(|call| call.contains(fragment))
    }

    pub fn streams(&self) -> Vec<Arc<FakeStream>> {
        self.streams.lock().unwrap().clone()
    }
}

impl CommandRunner for FakeCommands {
    fn run(&self, argv: &[&str]) -> CommandResult {
        let line = argv.join(" ");
        self.calls.lock().unwrap().push(line.clone());
        let answers = self.answers.lock().unwrap();
        let answer = answers
            .iter()
            .rev()
            .find(|(fragment, _)| line.contains(fragment));
        answer
            .map(|(_, result)| result.clone())
            .unwrap_or_else(|| CommandResult {
                code: 1,
                stdout: String::new(),
                stderr: format!("no answer for: {line}"),
            })
    }

    fn follow(&self, argv: &[&str]) -> Arc<dyn LineStream> {
        self.calls.lock().unwrap().push(argv.join(" "));
        let stream = Arc::new(FakeStream::default());
        self.streams.lock().unwrap().push(Arc::clone(&stream));
        stream
    }
}

/// A followed program that prints and ends when the test says so.
#[derive(Default)]
pub struct FakeStream {
    printed: Mutex<Printed>,
    changed: Condvar,
    sent: Mutex<Vec<String>>,
    closed: Mutex<bool>,
}

#[derive(Default)]
struct Printed {
    lines: VecDeque<String>,
    result: Option<CommandResult>,
}

impl FakeStream {
    pub fn emit(&self, line: &str) {
        self.printed.lock().unwrap().lines.push_back(line.into());
        self.changed.notify_all();
    }

    pub fn finish(&self, code: i32, stderr: &str) {
        let result = CommandResult {
            code,
            stdout: String::new(),
            stderr: stderr.into(),
        };
        self.printed.lock().unwrap().result = Some(result);
        self.changed.notify_all();
    }

    pub fn sent(&self) -> Vec<String> {
        self.sent.lock().unwrap().clone()
    }

    pub fn is_closed(&self) -> bool {
        *self.closed.lock().unwrap()
    }
}

impl LineStream for FakeStream {
    fn pump(&self, on_line: &mut dyn FnMut(&str)) -> CommandResult {
        loop {
            let idle = |printed: &mut Printed| printed.lines.is_empty() && printed.result.is_none();
            let printed = self.printed.lock().unwrap();
            let mut printed = self.changed.wait_while(printed, idle).unwrap();
            let Some(line) = printed.lines.pop_front() else {
                return printed.result.clone().unwrap_or_default();
            };
            drop(printed);
            on_line(&line);
        }
    }

    fn send(&self, line: &str) {
        self.sent.lock().unwrap().push(line.into());
    }

    fn close(&self) {
        *self.closed.lock().unwrap() = true;
    }
}

#[derive(Default)]
pub struct FakeFiles {
    contents: Mutex<BTreeMap<String, Vec<u8>>>,
    reads: Mutex<Vec<String>>,
}

impl FakeFiles {
    pub fn put(&self, path: &str, content: impl AsRef<[u8]>) -> &Self {
        self.contents
            .lock()
            .unwrap()
            .insert(path.into(), content.as_ref().into());
        self
    }

    pub fn remove(&self, path: &str) {
        self.contents.lock().unwrap().remove(path);
    }

    /// The path of every read so far.
    pub fn reads(&self) -> Vec<String> {
        self.reads.lock().unwrap().clone()
    }

    fn paths(&self) -> Vec<String> {
        self.contents.lock().unwrap().keys().cloned().collect()
    }
}

impl FileStore for FakeFiles {
    fn read_text(&self, path: &str) -> Option<String> {
        String::from_utf8(self.read_bytes(path)?).ok()
    }

    fn read_bytes(&self, path: &str) -> Option<Vec<u8>> {
        self.reads.lock().unwrap().push(path.into());
        self.contents.lock().unwrap().get(path).cloned()
    }

    fn list(&self, directory: &str) -> Vec<String> {
        let paths = self.paths();
        let inside = paths
            .iter()
            .filter_map(|path| path.strip_prefix(directory)?.strip_prefix('/'));
        let names = inside.filter_map(|path| path.split('/').next());
        names
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn exists(&self, path: &str) -> bool {
        self.paths().iter().any(|known| known == path) || !self.list(path).is_empty()
    }

    fn write_text(&self, path: &str, text: &str) -> Reading<()> {
        self.put(path, text);
        Ok(())
    }
}

/// Answers 404 to any address that was not registered, like Lenovo's server.
#[derive(Default)]
pub struct FakeHttp {
    pages: Mutex<BTreeMap<String, HttpReply>>,
    requests: Mutex<Vec<String>>,
    offline: Mutex<bool>,
}

impl FakeHttp {
    pub fn page(&self, url: &str, body: &str) -> &Self {
        self.page_with(url, 200, body)
    }

    pub fn page_with(&self, url: &str, status: u16, body: &str) -> &Self {
        self.pages.lock().unwrap().insert(
            url.into(),
            HttpReply {
                status,
                body: body.into(),
            },
        );
        self
    }

    pub fn set_offline(&self, offline: bool) {
        *self.offline.lock().unwrap() = offline;
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl HttpClient for FakeHttp {
    fn get(&self, url: &str) -> Reading<HttpReply> {
        self.requests.lock().unwrap().push(url.into());
        if *self.offline.lock().unwrap() {
            return Err("network is unreachable".into());
        }
        let page = self.pages.lock().unwrap().get(url).cloned();
        Ok(page.unwrap_or(HttpReply {
            status: 404,
            body: String::new(),
        }))
    }
}

/// A machine with nothing on it. Tests keep it to fill it and to see what was asked.
pub struct FakeMachine {
    pub commands: Arc<FakeCommands>,
    pub files: Arc<FakeFiles>,
    pub http: Arc<FakeHttp>,
    pub today: &'static str,
    pub dry_run: bool,
}

impl Default for FakeMachine {
    fn default() -> Self {
        Self {
            commands: Arc::default(),
            files: Arc::default(),
            http: Arc::default(),
            today: "2026-12-28",
            dry_run: false,
        }
    }
}

impl FakeMachine {
    pub fn ports(&self) -> Ports {
        Ports {
            commands: self.commands.clone(),
            files: self.files.clone(),
            http: self.http.clone(),
            today: self.today.into(),
            state_directory: "/state/ideactl".into(),
            dry_run: self.dry_run,
        }
    }
}
