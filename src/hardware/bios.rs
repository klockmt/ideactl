use crate::system::ports::{HttpClient, Ports, Reading};
use serde::{Deserialize, Serialize};
use std::thread;

const DOWNLOADS: &str = "https://download.lenovo.com/consumer/mobiles";
const SUPPORT_HOME: &str = "https://support.lenovo.com";
const SUPPORT_PAGES: &[(&str, &str)] = &[(
    "QBCN",
    "https://support.lenovo.com/us/en/downloads/ds573329",
)];

/// Lenovo skips numbers (QBCN31WW was never published), so one missing page does not mean the end.
/// shortcut: more than 10 numbers skipped in a row would hide an update, raise it if that happens.
const NUMBERS_AHEAD: u32 = 10;

const SUMMARY_HEADING: &str = "summary of changes";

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

/// "QBCN29WW" is number 29 of the QBCN family. Other formats return None.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BiosVersion<'a> {
    pub family: &'a str,
    pub number: u32,
}

pub fn parse_bios_version(version: &str) -> Option<BiosVersion<'_>> {
    let family = version.get(..4)?;
    let digits = version.get(4..)?.strip_suffix("WW")?;
    let family_ok = family
        .bytes()
        .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit());
    let digits_ok = digits.len() == 2 && digits.bytes().all(|byte| byte.is_ascii_digit());
    if !family_ok || !digits_ok {
        return None;
    }
    Some(BiosVersion {
        family,
        number: digits.parse().ok()?,
    })
}

pub fn support_page(installed: &str) -> &'static str {
    let family = parse_bios_version(installed).map_or("", |version| version.family);
    SUPPORT_PAGES
        .iter()
        .find(|(name, _)| *name == family)
        .map_or(SUPPORT_HOME, |(_, page)| *page)
}

/// Asks Lenovo at most once a day. A failed check is not kept, so the next start tries again.
pub fn check_bios_daily(ports: &Ports, installed: &str) -> Reading<BiosCheck> {
    let path = format!("{}/bios.json", ports.state_directory);
    let saved = read_saved_check(ports, &path);
    if let Some(last) = saved.filter(|last| last.day == ports.today && last.installed == installed)
    {
        return Ok(last);
    }
    let check = BiosCheck {
        installed: installed.to_owned(),
        day: ports.today.clone(),
        newer: find_newer_releases(&*ports.http, installed)?,
    };
    if !ports.dry_run {
        save_check(ports, &path, &check)?;
    }
    Ok(check)
}

fn read_saved_check(ports: &Ports, path: &str) -> Option<BiosCheck> {
    let text = ports.files.read_text(path)?;
    serde_json::from_str(&text).ok()
}

fn save_check(ports: &Ports, path: &str, check: &BiosCheck) -> Reading<()> {
    let text = serde_json::to_string(check).map_err(|error| error.to_string())?;
    ports.files.write_text(path, &text)
}

/// Looks for the release notes of the next versions. The address pattern is not documented, so the
/// installed version is looked up first: if it is missing, nothing can be said about newer ones.
pub fn find_newer_releases(http: &dyn HttpClient, installed: &str) -> Reading<Vec<BiosRelease>> {
    let version = parse_bios_version(installed)
        .ok_or_else(|| format!("BIOS {installed} does not follow Lenovo's numbering"))?;
    if read_notes(http, installed)?.is_none() {
        return Err(format!("Lenovo's server does not list {installed}"));
    }
    let names = newer_names(&version);
    let notes = fetch_all_notes(http, &names)?;
    Ok(names
        .into_iter()
        .zip(notes)
        .filter_map(|(name, text)| {
            text.map(|text| BiosRelease {
                version: name,
                changes: parse_changes(&text),
            })
        })
        .collect())
}

/// The names of the next NUMBERS_AHEAD versions of the same family, such as "QBCN30WW".
fn newer_names(version: &BiosVersion) -> Vec<String> {
    (1..=NUMBERS_AHEAD)
        .map(|step| format!("{}{:02}WW", version.family, version.number + step))
        .collect()
}

/// Every lookup starts before the first one is joined, so they run at the same time. The first
/// failure in the order of `names` is the error.
fn fetch_all_notes(http: &dyn HttpClient, names: &[String]) -> Reading<Vec<Option<String>>> {
    let replies = thread::scope(|scope| {
        let lookups: Vec<_> = names
            .iter()
            .map(|name| scope.spawn(move || read_notes(http, name)))
            .collect();
        lookups
            .into_iter()
            .map(|lookup| {
                lookup
                    .join()
                    .unwrap_or_else(|_| Err("a Lenovo lookup stopped unexpectedly".to_owned()))
            })
            .collect::<Vec<_>>()
    });
    replies.into_iter().collect()
}

/// A 404 means Lenovo does not publish that version; any other refusal is an error.
fn read_notes(http: &dyn HttpClient, version: &str) -> Reading<Option<String>> {
    let reply = http.get(&format!("{DOWNLOADS}/{}.txt", version.to_ascii_lowercase()))?;
    match reply.status {
        200 => Ok(Some(reply.body)),
        404 => Ok(None),
        status => Err(format!("Lenovo's server answered {status} for {version}")),
    }
}

/// Takes the "1) …" items after "Summary of changes", without the empty "N/A" ones.
pub fn parse_changes(notes: &str) -> Vec<String> {
    summary_text(notes)
        .split('\n')
        .filter_map(change_item)
        .collect()
}

/// The text after the first "Summary of changes" up to the next one, ignoring case.
fn summary_text(notes: &str) -> &str {
    let lowered = notes.to_ascii_lowercase();
    let Some(start) = lowered.find(SUMMARY_HEADING) else {
        return "";
    };
    let rest = notes
        .get(start + SUMMARY_HEADING.len()..)
        .unwrap_or_default();
    let end = rest
        .to_ascii_lowercase()
        .find(SUMMARY_HEADING)
        .unwrap_or(rest.len());
    rest.get(..end).unwrap_or_default()
}

/// The item of a "1) …" line. The text comes from the network and goes to a terminal, so every
/// character outside printable ASCII is dropped before the line is read.
fn change_item(line: &str) -> Option<String> {
    let printable: String = line
        .chars()
        .filter(|character| (' '..='~').contains(character))
        .collect();
    let body = printable.trim_start_matches(' ');
    let after_digits = body.trim_start_matches(|character: char| character.is_ascii_digit());
    if after_digits.len() == body.len() {
        return None;
    }
    let item = after_digits.strip_prefix(')')?.trim();
    (!item.is_empty() && !item.eq_ignore_ascii_case("N/A")).then(|| item.to_owned())
}
