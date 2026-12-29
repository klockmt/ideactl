//! The real machine: programs, files and HTTP through the standard library and curl.

use super::ports::{
    CommandResult, CommandRunner, FileStore, HttpClient, HttpReply, LineStream, Ports, Reading,
};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

const HTTP_TIMEOUT_SECONDS: &str = "10";

/// The real machine. `variable` looks a name up in the environment.
pub fn linux_ports(variable: impl Fn(&str) -> Option<String>) -> Ports {
    Ports {
        commands: Arc::new(LinuxCommands),
        files: Arc::new(LinuxFiles),
        http: Arc::new(CurlHttp),
        today: run_program(&["date", "+%F"]).stdout.trim().to_owned(),
        state_directory: state_directory(&variable),
        dry_run: variable("DRY_RUN").as_deref() == Some("1"),
    }
}

/// $XDG_STATE_HOME when it is set, otherwise ~/.local/state, then the app's own folder.
fn state_directory(variable: &dyn Fn(&str) -> Option<String>) -> String {
    let state_home = match variable("XDG_STATE_HOME") {
        Some(home) if !home.is_empty() => home,
        _ => format!("{}/.local/state", variable("HOME").unwrap_or_default()),
    };
    PathBuf::from(state_home)
        .join("ideactl")
        .to_string_lossy()
        .into_owned()
}

struct LinuxCommands;

impl CommandRunner for LinuxCommands {
    fn run(&self, argv: &[&str]) -> CommandResult {
        run_program(argv)
    }

    fn follow(&self, argv: &[&str]) -> Arc<dyn LineStream> {
        Arc::new(FollowedProgram::start(argv))
    }
}

/// The program and its arguments. An empty `argv` names no program, so the spawn fails.
fn program(argv: &[&str]) -> Command {
    let mut command = Command::new(argv.first().copied().unwrap_or_default());
    command.args(argv.iter().skip(1));
    command
}

/// A program that cannot start gives code 127 with the reason in `stderr`.
fn run_program(argv: &[&str]) -> CommandResult {
    match program(argv).stdin(Stdio::null()).output() {
        Ok(output) => CommandResult {
            code: exit_code(output.status),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        },
        Err(error) => CommandResult {
            code: 127,
            stdout: String::new(),
            stderr: not_started(argv, &error),
        },
    }
}

fn not_started(argv: &[&str], error: &io::Error) -> String {
    format!("cannot run {}: {error}", argv.first().unwrap_or(&""))
}

/// A program killed by a signal has no exit code, and counts as a failure.
fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

/// A program run with its input open. `pump` reads its lines on one thread while `send` and
/// `close` come from another.
struct FollowedProgram {
    input: Mutex<Option<ChildStdin>>,
    /// Taken by the first `pump`.
    process: Mutex<Option<Process>>,
    /// Set by `close`: `pump` stops at the next line, which drops the output and ends the program.
    closed: AtomicBool,
}

enum Process {
    Running {
        child: Child,
        stdout: ChildStdout,
        stderr: ChildStderr,
    },
    /// Why the program did not start.
    Failed(String),
}

impl FollowedProgram {
    fn start(argv: &[&str]) -> Self {
        let spawned = program(argv)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        match spawned {
            Ok(child) => Self::from_child(child),
            Err(error) => Self::new(None, Process::Failed(not_started(argv, &error))),
        }
    }

    fn from_child(mut child: Child) -> Self {
        let input = child.stdin.take();
        let process = match (child.stdout.take(), child.stderr.take()) {
            (Some(stdout), Some(stderr)) => Process::Running {
                child,
                stdout,
                stderr,
            },
            _ => Process::Failed("the program's output pipes are missing".to_owned()),
        };
        Self::new(input, process)
    }

    fn new(input: Option<ChildStdin>, process: Process) -> Self {
        Self {
            input: Mutex::new(input),
            process: Mutex::new(Some(process)),
            closed: AtomicBool::new(false),
        }
    }

    /// Errors are drained on another thread, so a program that writes a lot to them never blocks
    /// on a full pipe while its lines are being read.
    fn read_to_end(
        &self,
        mut child: Child,
        stdout: ChildStdout,
        stderr: ChildStderr,
        on_line: &mut dyn FnMut(&str),
    ) -> CommandResult {
        let stderr_text = thread::scope(|scope| {
            let drain = scope.spawn(move || drain_text(stderr));
            self.read_lines(stdout, on_line);
            drain.join().unwrap_or_default()
        });
        let code = child.wait().map_or(1, exit_code);
        CommandResult {
            code,
            stdout: String::new(),
            stderr: stderr_text,
        }
    }

    fn read_lines(&self, stdout: ChildStdout, on_line: &mut dyn FnMut(&str)) {
        let mut reader = BufReader::new(stdout);
        let mut bytes = Vec::new();
        while !self.closed.load(Ordering::SeqCst) {
            bytes.clear();
            if reader.read_until(b'\n', &mut bytes).is_err() {
                break;
            }
            let Some(line) = bytes.strip_suffix(b"\n") else {
                break;
            };
            on_line(&String::from_utf8_lossy(line));
        }
    }
}

impl LineStream for FollowedProgram {
    fn pump(&self, on_line: &mut dyn FnMut(&str)) -> CommandResult {
        let process = lock(&self.process).take();
        match process {
            Some(Process::Running {
                child,
                stdout,
                stderr,
            }) => self.read_to_end(child, stdout, stderr, on_line),
            Some(Process::Failed(reason)) => CommandResult {
                code: 127,
                stdout: String::new(),
                stderr: reason,
            },
            None => CommandResult {
                code: 1,
                stdout: String::new(),
                stderr: "the program's output was already read".to_owned(),
            },
        }
    }

    /// The program may already be gone, so a failed write is not reported.
    fn send(&self, line: &str) {
        if let Some(input) = lock(&self.input).as_mut() {
            let _ = writeln!(input, "{line}").and_then(|()| input.flush());
        }
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        lock(&self.input).take();
    }
}

fn drain_text(mut stream: impl Read) -> String {
    let mut bytes = Vec::new();
    let _ = stream.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A panic in another thread must not stop the app from talking to the program, so a poisoned
/// lock is still used.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct LinuxFiles;

impl FileStore for LinuxFiles {
    fn read_text(&self, path: &str) -> Option<String> {
        self.read_bytes(path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    fn read_bytes(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(path).ok()
    }

    fn list(&self, directory: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(directory) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        names.sort();
        names
    }

    fn exists(&self, path: &str) -> bool {
        Path::new(path).exists()
    }

    fn write_text(&self, path: &str, text: &str) -> Reading<()> {
        write_replacing(Path::new(path), text).map_err(|error| error.to_string())
    }
}

/// Replaces the file in one step, so closing the app midway never leaves half of it.
fn write_replacing(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = format!("{}.{}.tmp", path.display(), process::id());
    fs::write(&temporary, text)?;
    fs::rename(&temporary, path)
}

struct CurlHttp;

impl HttpClient for CurlHttp {
    fn get(&self, url: &str) -> Reading<HttpReply> {
        let result = run_program(&[
            "curl",
            // Without the user's .curlrc, which could change what is printed. It must come first.
            "--disable",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--max-time",
            HTTP_TIMEOUT_SECONDS,
            "--write-out",
            "\n%{http_code}",
            url,
        ]);
        if result.code != 0 {
            return Err(result.stderr.trim().to_owned());
        }
        split_curl_output(&result.stdout)
    }
}

/// curl prints the body, then the status code on the last line.
pub fn split_curl_output(output: &str) -> Reading<HttpReply> {
    let (body, last_line) = output.rsplit_once('\n').unwrap_or(("", output));
    let status = last_line
        .trim()
        .parse()
        .map_err(|_| format!("expected an HTTP status code after the body, got {last_line:?}"))?;
    Ok(HttpReply {
        status,
        body: body.to_owned(),
    })
}
