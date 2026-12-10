//! Seam A: the app menu's update item, which shows where self-update stands and what a click does.

use yap_core::update::{Action, Release, SharedStatus, Status};

fn release(tag: &str) -> Release {
    Release { tag: tag.into(), version: tag.parse().unwrap(), assets: Vec::new() }
}

#[test]
fn before_any_lookup_the_item_checks_for_updates() {
    let status = Status::default();

    assert_eq!(status.label(), "Check for Updates…");
    assert_eq!(status.action(), Action::Check);
}

#[test]
fn an_offered_release_is_named_and_installed_on_click() {
    let status = Status::Available(release("v0.2.0"));

    assert_eq!(status.label(), "Install yap 0.2.0");
    assert_eq!(status.action(), Action::Install(release("v0.2.0")));
}

#[test]
fn clicking_does_nothing_while_a_lookup_or_install_runs() {
    assert_eq!(Status::Checking.action(), Action::Wait);
    assert_eq!(Status::Installing("0.2.0".parse().unwrap()).action(), Action::Wait);
}

#[test]
fn an_installed_update_offers_the_restart() {
    let status = Status::Installed("0.2.0".parse().unwrap());

    assert_eq!(status.label(), "Restart to Run yap 0.2.0");
    assert_eq!(status.action(), Action::Restart);
}

#[test]
fn a_failure_lets_the_user_try_again() {
    let status = Status::Failed("offline".into());

    assert_eq!(status.action(), Action::Check);
}

#[test]
fn a_lookup_may_start_unless_one_runs_or_an_update_is_installing_or_installed() {
    assert!(Status::Idle.can_check());
    assert!(Status::Failed("offline".into()).can_check());
    assert!(Status::Available(release("v0.2.0")).can_check());
    assert!(!Status::Checking.can_check());
    assert!(!Status::Installing("0.2.0".parse().unwrap()).can_check());
    assert!(!Status::Installed("0.2.0".parse().unwrap()).can_check());
}

#[test]
fn a_lookup_finding_a_newer_release_offers_it() {
    let status = Status::Idle.after_lookup(Ok(Some(release("v0.2.0"))), true);

    assert_eq!(status, Status::Available(release("v0.2.0")));
}

#[test]
fn a_lookup_the_user_asked_for_says_when_yap_is_current_or_the_lookup_failed() {
    assert_eq!(Status::Idle.after_lookup(Ok(None), false), Status::Current);
    assert_eq!(Status::Idle.after_lookup(Err("offline".into()), false), Status::Failed("offline".into()));
}

#[test]
fn the_daily_lookup_leaves_the_item_as_it_was_when_it_finds_nothing_or_fails() {
    let before = Status::Available(release("v0.2.0"));

    assert_eq!(before.clone().after_lookup(Ok(None), true), before);
    assert_eq!(Status::Idle.after_lookup(Err("offline".into()), true), Status::Idle);
}

#[test]
fn an_install_ends_installed_or_failed() {
    let version: yap_core::update::Version = "0.2.0".parse().unwrap();

    assert_eq!(Status::after_install(version.clone(), Ok(())), Status::Installed(version.clone()));
    assert_eq!(Status::after_install(version, Err("disk full".into())), Status::Failed("disk full".into()));
}

fn version(text: &str) -> yap_core::update::Version {
    text.parse().unwrap()
}

#[test]
fn a_lookup_that_finishes_after_yap_update_installed_leaves_the_restart_offered() {
    let shared = SharedStatus::default();
    let before = shared.begin_check().unwrap();

    shared.installed(version("0.2.0"));
    let changed = shared.end_check(before, Ok(Some(release("v0.3.0"))), false);

    assert!(!changed);
    assert_eq!(shared.get(), Status::Installed(version("0.2.0")));
}

#[test]
fn a_lookup_does_not_start_while_another_runs() {
    let shared = SharedStatus::default();

    let first = shared.begin_check();
    let second = shared.begin_check();

    assert!(first.is_some());
    assert!(second.is_none());
    assert_eq!(shared.get(), Status::Checking);
}

#[test]
fn a_lookup_ends_in_what_it_found() {
    let shared = SharedStatus::default();
    let before = shared.begin_check().unwrap();

    let changed = shared.end_check(before, Ok(Some(release("v0.2.0"))), false);

    assert!(changed);
    assert_eq!(shared.get(), Status::Available(release("v0.2.0")));
}

#[test]
fn only_one_of_two_installs_of_the_offered_release_starts() {
    let shared = SharedStatus::default();
    let before = shared.begin_check().unwrap();
    shared.end_check(before, Ok(Some(release("v0.2.0"))), false);

    let first = shared.begin_install();
    let second = shared.begin_install();

    assert_eq!(first, Some(release("v0.2.0")));
    assert_eq!(second, None);
    assert_eq!(shared.get(), Status::Installing(version("0.2.0")));
}

#[test]
fn nothing_installs_when_no_release_is_offered() {
    let shared = SharedStatus::default();

    assert_eq!(shared.begin_install(), None);
    assert_eq!(shared.get(), Status::Idle);
}

#[test]
fn an_install_ends_installed_or_failed_in_the_shared_status() {
    let shared = SharedStatus::default();

    shared.end_install(version("0.2.0"), Ok(()));
    assert_eq!(shared.get(), Status::Installed(version("0.2.0")));

    let shared = SharedStatus::default();
    shared.end_install(version("0.2.0"), Err("disk full".into()));
    assert_eq!(shared.get(), Status::Failed("disk full".into()));
}

#[test]
fn a_restart_is_only_allowed_once_an_update_is_installed() {
    let shared = SharedStatus::default();
    let not_yet = shared.restart_allowed();
    shared.installed(version("0.2.0"));

    assert!(!not_yet);
    assert!(shared.restart_allowed());
}
