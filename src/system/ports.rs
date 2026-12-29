//! What the rest of the program may ask of the machine. Tests use the fakes in tests/all/fakes.rs.
//!
//! Every call blocks until it has its answer, so none is made on the thread that draws.

use std::sync::Arc;

/// A value read from the machine, or why it is not there. The screen shows the reason.
pub type Reading<T> = Result<T, String>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandResult {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// A program that keeps printing lines until it ends or is told to stop.
pub trait LineStream: Send + Sync {
    /// Hands over each line until the program ends. The result has no `stdout`.
    fn pump(&self, on_line: &mut dyn FnMut(&str)) -> CommandResult;
    fn send(&self, line: &str);
    /// Closes its input. The app cannot signal a root process: the helper ends by itself once the
    /// app is gone.
    fn close(&self);
}

pub trait CommandRunner: Send + Sync {
    /// A program that cannot start gives code 127 and the reason in `stderr`.
    fn run(&self, argv: &[&str]) -> CommandResult;
    fn follow(&self, argv: &[&str]) -> Arc<dyn LineStream>;
}

/// Reads return `None` when the file is missing or refuses the read.
pub trait FileStore: Send + Sync {
    fn read_text(&self, path: &str) -> Option<String>;
    fn read_bytes(&self, path: &str) -> Option<Vec<u8>>;
    /// The names in a directory, sorted. Empty when it cannot be read.
    fn list(&self, directory: &str) -> Vec<String>;
    fn exists(&self, path: &str) -> bool;
    fn write_text(&self, path: &str, text: &str) -> Reading<()>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpReply {
    pub status: u16,
    pub body: String,
}

pub trait HttpClient: Send + Sync {
    fn get(&self, url: &str) -> Reading<HttpReply>;
}

#[derive(Clone)]
pub struct Ports {
    pub commands: Arc<dyn CommandRunner>,
    pub files: Arc<dyn FileStore>,
    pub http: Arc<dyn HttpClient>,
    /// The local day when the panel opened, as YYYY-MM-DD.
    pub today: String,
    pub state_directory: String,
    pub dry_run: bool,
}
