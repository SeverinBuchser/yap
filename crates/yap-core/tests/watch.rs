//! Seam A: a FileWatch in-process, on real files in the temp folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use yap_core::FileWatch;

/// How long a test waits for the OS to report a change before it fails.
const TIMEOUT: Duration = Duration::from_secs(10);

/// A fresh folder in the temp folder, with every link resolved as the OS reports paths, removed
/// when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("yap-watch-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    fn file(&self, name: &str, content: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A FileWatch with every path it reported so far.
struct Watching {
    watch: FileWatch,
    reported: Arc<Mutex<Vec<PathBuf>>>,
}

impl Watching {
    fn start() -> Self {
        let reported = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&reported);
        let watch = FileWatch::new(move |path| sink.lock().unwrap().push(path.to_path_buf())).unwrap();
        Self { watch, reported }
    }

    fn wait_for_report(&self, path: &Path) {
        let start = Instant::now();
        while !self.reported.lock().unwrap().iter().any(|p| p == path) {
            assert!(start.elapsed() < TIMEOUT, "{} was never reported", path.display());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn reported(&self) -> Vec<PathBuf> {
        self.reported.lock().unwrap().clone()
    }
}

#[test]
fn writing_a_watched_file_reports_it() {
    let folder = Folder::new();
    let file = folder.file("a.md", "before\n");
    let watching = Watching::start();
    watching.watch.watch(&file).unwrap();

    std::fs::write(&file, "after\n").unwrap();

    watching.wait_for_report(&file);
}

#[test]
fn renaming_a_new_file_over_a_watched_one_reports_it() {
    let folder = Folder::new();
    let file = folder.file("a.md", "before\n");
    let watching = Watching::start();
    watching.watch.watch(&file).unwrap();

    let new = folder.file("a.md.tmp", "after\n");
    std::fs::rename(&new, &file).unwrap();

    watching.wait_for_report(&file);
}

#[test]
fn a_file_beside_a_watched_one_is_not_reported() {
    let folder = Folder::new();
    let watched = folder.file("watched.md", "x\n");
    let beside = folder.file("beside.md", "x\n");
    let watching = Watching::start();
    watching.watch.watch(&watched).unwrap();

    std::fs::write(&beside, "changed\n").unwrap();
    std::fs::write(&watched, "changed\n").unwrap();
    watching.wait_for_report(&watched);

    assert!(!watching.reported().contains(&beside), "a file nobody watches was reported");
}

#[test]
fn a_file_watched_twice_is_still_reported_after_one_unwatch() {
    let folder = Folder::new();
    let file = folder.file("a.md", "before\n");
    let watching = Watching::start();
    watching.watch.watch(&file).unwrap();
    watching.watch.watch(&file).unwrap();

    watching.watch.unwatch(&file);
    std::fs::write(&file, "after\n").unwrap();

    watching.wait_for_report(&file);
}

#[test]
fn a_watched_folder_reports_every_file_in_it_even_one_made_later() {
    let folder = Folder::new();
    let watching = Watching::start();
    watching.watch.watch_folder(&folder.0).unwrap();

    let new = folder.file("new.json", "{}");

    watching.wait_for_report(&new);
}

#[test]
fn an_unwatched_folder_reports_nothing() {
    let folder = Folder::new();
    let other = Folder::new();
    let watching = Watching::start();
    watching.watch.watch_folder(&folder.0).unwrap();
    let watched = other.file("a.md", "x\n");
    watching.watch.watch(&watched).unwrap();
    watching.watch.unwatch_folder(&folder.0);

    folder.file("late.json", "{}");
    std::fs::write(&watched, "changed\n").unwrap();
    watching.wait_for_report(&watched);

    assert!(!watching.reported().iter().any(|p| p.starts_with(&folder.0)), "an unwatched folder was reported");
}
