use crate::system::ports::{HttpClient, Ports, Reading};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BiosRelease {
    pub version: String,
    pub changes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BiosCheck {
    pub installed: String,
    pub day: String,
    /// Releases after the installed one, oldest first.
    pub newer: Vec<BiosRelease>,
}

pub fn support_page(_installed: &str) -> &'static str {
    todo!()
}

/// Asks Lenovo at most once a day. A failed check is not kept, so the next start tries again.
pub fn check_bios_daily(_ports: &Ports, _installed: &str) -> Reading<BiosCheck> {
    todo!()
}

/// Looks for the release notes of the next versions. The address pattern is not documented, so the
/// installed version is looked up first: if it is missing, nothing can be said about newer ones.
pub fn find_newer_releases(_http: &dyn HttpClient, _installed: &str) -> Reading<Vec<BiosRelease>> {
    todo!()
}

/// Takes the "1) …" items after "Summary of changes", without the empty "N/A" ones.
pub fn parse_changes(_notes: &str) -> Vec<String> {
    todo!()
}
