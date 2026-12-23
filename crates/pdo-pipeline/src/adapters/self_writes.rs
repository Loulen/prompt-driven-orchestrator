//! The writes the daemon makes to a pipeline file on its own behalf. The
//! watcher reads them to tell the daemon's own saves from an outside edit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// A write that never ended (a panic) stops passing for one under way.
const UNDER_WAY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
enum SelfWrite {
    UnderWay(Instant),
    /// The modification time it left on the file; `None`: it removed it.
    Left(Option<SystemTime>),
}

/// The files the daemon wrote and the watcher has not seen settle yet, shared
/// by every writer and the watcher (a clone shares the same record).
#[derive(Clone, Default)]
pub struct SelfWrites(Arc<Mutex<HashMap<PathBuf, SelfWrite>>>);

impl SelfWrites {
    pub fn new() -> Self {
        Self::default()
    }

    /// Run `write`, the daemon's own write (or removal) of the file at `path`,
    /// and remember the modification time it leaves. That time, and not how
    /// long ago the write was, is what tells it from an outside edit: the file
    /// may settle late (a read puts it off), and the edit may come right after.
    pub fn record<T, E>(&self, path: &Path, write: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let under_way = SelfWrite::UnderWay(Instant::now());
        let before = self.lock().insert(path.to_path_buf(), under_way);
        let done = write();
        // A refused write left the file as it was, the daemon's or not.
        let after = match done {
            Ok(_) => Some(SelfWrite::Left(modified(path))),
            Err(_) => before,
        };
        let mut writes = self.lock();
        match after {
            Some(after) => writes.insert(path.to_path_buf(), after),
            None => writes.remove(path),
        };
        done
    }

    /// Whether the file at `path` is as the daemon's last write left it. Asked
    /// once per write, when the file settles: the write is then forgotten.
    pub fn take(&self, path: &Path) -> bool {
        let mut writes = self.lock();
        match writes.get(path).copied() {
            Some(SelfWrite::UnderWay(since)) => since.elapsed() < UNDER_WAY,
            Some(SelfWrite::Left(left)) => {
                writes.remove(path);
                left == modified(path)
            }
            None => false,
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, SelfWrite>> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Give the file another modification time, as a later write does.
    fn edit_outside(path: &Path) {
        let later = modified(path).unwrap() + Duration::from_millis(10);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(later).unwrap();
    }

    #[test]
    fn a_write_is_the_daemons_until_someone_writes_over_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.yaml");
        let writes = SelfWrites::new();
        writes.record(&path, || std::fs::write(&path, "a")).unwrap();
        assert!(writes.clone().take(&path));
        assert!(!writes.take(&path), "asked once per write");

        writes.record(&path, || std::fs::write(&path, "b")).unwrap();
        edit_outside(&path);
        assert!(!writes.take(&path));
    }

    #[test]
    fn a_removal_is_the_daemons_until_the_file_is_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        std::fs::write(&path, "a").unwrap();
        let writes = SelfWrites::new();
        writes
            .record(&path, || std::fs::remove_file(&path))
            .unwrap();
        assert!(writes.take(&path));

        std::fs::write(&path, "a").unwrap();
        writes
            .record(&path, || std::fs::remove_file(&path))
            .unwrap();
        std::fs::write(&path, "written outside").unwrap();
        assert!(!writes.take(&path));
    }

    #[test]
    fn a_refused_write_changes_nothing_to_whose_the_file_is() {
        let dir = tempfile::tempdir().unwrap();
        let (own, other) = (dir.path().join("own.yaml"), dir.path().join("other.yaml"));
        let writes = SelfWrites::new();
        writes.record(&own, || std::fs::write(&own, "a")).unwrap();
        std::fs::write(&other, "a").unwrap();
        for path in [&own, &other] {
            assert_eq!(
                writes.record(path, || Err::<(), _>("refused")),
                Err("refused")
            );
        }
        assert!(writes.take(&own));
        assert!(!writes.take(&other));
    }
}
