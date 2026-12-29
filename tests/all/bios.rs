use crate::fakes::FakeMachine;
use ideactl::hardware::bios::{
    BiosVersion, check_bios_daily, find_newer_releases, parse_bios_version, parse_changes,
    support_page,
};
use ideactl::system::ports::FileStore;

const NOTES_30: &str = "Installation README
1. Click the file link to download the file from the web page.

Summary of changes
==================
QBCN30WW:
BIOS Notification    :
1. Fixed
  1) N/A

3. Modified
  1) Optimize code related logic.\r
  2) Enhancement to address security vulnerability CVE-2025-54502.
==========
";

fn url(version: &str) -> String {
    format!("https://download.lenovo.com/consumer/mobiles/{version}.txt")
}

/// Lenovo's server with QBCN29WW installed, QBCN30WW and QBCN32WW published, QBCN31WW skipped.
fn lenovo_server() -> FakeMachine {
    let machine = FakeMachine::default();
    machine
        .http
        .page(&url("qbcn29ww"), "installed")
        .page(&url("qbcn30ww"), NOTES_30)
        .page(
            &url("qbcn32ww"),
            "Summary of changes\n 1) Disable Genesys Cardreader D3Cold.",
        );
    machine
}

#[test]
fn reads_lenovos_version_numbers() {
    assert_eq!(
        parse_bios_version("QBCN29WW"),
        Some(BiosVersion {
            family: "QBCN",
            number: 29,
        })
    );
    assert_eq!(parse_bios_version("F.23"), None);
}

#[test]
fn takes_only_the_changes_from_the_release_notes() {
    assert_eq!(
        parse_changes(NOTES_30),
        vec![
            "Optimize code related logic.".to_owned(),
            "Enhancement to address security vulnerability CVE-2025-54502.".to_owned(),
        ]
    );
}

#[test]
fn removes_terminal_control_codes_from_the_release_notes() {
    assert_eq!(
        parse_changes("Summary of changes\n1) a\x1b]0;owned\x07b"),
        vec!["a]0;ownedb".to_owned()]
    );
}

#[test]
fn keeps_working_around_multi_byte_text() {
    assert_eq!(
        parse_changes("Résumé Summary of changes é\n1) Fix ü\n"),
        vec!["Fix".to_owned()]
    );
}

#[test]
fn finds_every_newer_release_also_after_a_skipped_number() {
    let machine = lenovo_server();
    let versions: Vec<String> = find_newer_releases(&*machine.http, "QBCN29WW")
        .expect("the newer releases")
        .into_iter()
        .map(|release| release.version)
        .collect();
    assert_eq!(versions, vec!["QBCN30WW", "QBCN32WW"]);
}

#[test]
fn never_says_up_to_date_when_the_installed_version_is_not_listed() {
    let machine = FakeMachine::default();
    assert_eq!(
        find_newer_releases(&*machine.http, "QBCN29WW"),
        Err("Lenovo's server does not list QBCN29WW".to_owned())
    );
}

#[test]
fn never_says_up_to_date_when_the_server_refuses_one_of_the_pages() {
    let machine = lenovo_server();
    machine.http.page_with(&url("qbcn33ww"), 503, "");
    assert_eq!(
        find_newer_releases(&*machine.http, "QBCN29WW"),
        Err("Lenovo's server answered 503 for QBCN33WW".to_owned())
    );
}

#[test]
fn asks_lenovo_once_a_day() {
    let machine = lenovo_server();
    let ports = machine.ports();
    let first = check_bios_daily(&ports, "QBCN29WW").expect("the first check");
    let requests = machine.http.requests().len();
    assert_eq!(check_bios_daily(&ports, "QBCN29WW"), Ok(first));
    assert_eq!(machine.http.requests().len(), requests);
}

#[test]
fn asks_again_after_a_bios_update_on_the_same_day() {
    let machine = lenovo_server();
    let ports = machine.ports();
    check_bios_daily(&ports, "QBCN29WW").expect("the first check");
    let second = check_bios_daily(&ports, "QBCN32WW").expect("the second check");
    assert!(second.newer.is_empty());
}

#[test]
fn does_not_keep_a_failed_check() {
    let machine = FakeMachine::default();
    machine.http.set_offline(true);
    assert_eq!(
        check_bios_daily(&machine.ports(), "QBCN29WW"),
        Err("network is unreachable".to_owned())
    );
    assert!(machine.files.list("/state/ideactl").is_empty());
}

#[test]
fn opens_the_page_of_the_known_model_or_lenovos_support() {
    assert!(support_page("QBCN29WW").ends_with("/ds573329"));
    assert_eq!(support_page("ABCD10WW"), "https://support.lenovo.com");
}
