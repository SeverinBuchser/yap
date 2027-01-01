//! Seam A: the log of what went wrong in a window's page.

mod common;

use common::Folder;
use yap_core::ProblemLog;

fn logged(folder: &Folder) -> String {
    std::fs::read_to_string(folder.path().join("yap/problems.log")).unwrap()
}

#[test]
fn each_problem_is_a_line_of_the_log_with_yaps_version() {
    let folder = Folder::new();
    let log = ProblemLog::in_data_folder(&folder.path().join("yap"));

    log.note("the page of history isn't over its Card").unwrap();
    log.note("two\nlines").unwrap();

    let version = yap_core::VERSION;
    assert_eq!(
        logged(&folder),
        format!("yap {version}: the page of history isn't over its Card\nyap {version}: two lines\n")
    );
}

#[test]
fn a_log_that_has_grown_large_starts_again() {
    let folder = Folder::new();
    let log = ProblemLog::in_data_folder(&folder.path().join("yap"));
    folder.write("yap/problems.log", &"x".repeat(300_000));

    log.note("the newest").unwrap();

    assert_eq!(logged(&folder), format!("yap {}: the newest\n", yap_core::VERSION));
}
