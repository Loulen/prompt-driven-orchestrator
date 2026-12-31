//! What PDO folds out of a file a harness appends to, kept in memory: each
//! file is read once, then only what it gains.
//!
//! One state per file and harness ([`FileState`]): on each read, the state is
//! fed **only the bytes appended since the last one** (a `seek` to where it
//! stopped). A file that shrank, was replaced (another inode) or was rewritten
//! in place (its bytes before that point changed) is folded afresh.
//!
//! The memo is bounded by its capacity: past it, the least recently read file
//! is dropped, and folded again if read again.

use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

/// What is folded out of one file, line by line.
pub(crate) trait FileState: Default {
    /// The byte offset the next [`Self::feed`] starts at: the end of the last
    /// complete line read.
    fn parsed_to(&self) -> u64;

    /// Fold `chunk`, the bytes of `harness`'s file from [`Self::parsed_to`]
    /// on, complete lines only.
    fn feed(&mut self, harness: &str, chunk: &[u8]);
}

/// How many bytes before [`FileState::parsed_to`] are kept, to see that a file
/// was rewritten in place.
const ANCHOR_BYTES: usize = 64;

/// One file's state and what it was folded from.
struct Folded<S> {
    state: S,
    /// The file's identity when its fold began; `None` before the first read.
    identity: Option<u64>,
    /// The last bytes folded, at most [`ANCHOR_BYTES`].
    anchor: Vec<u8>,
}

impl<S: FileState> Folded<S> {
    fn new() -> Self {
        Folded {
            state: S::default(),
            identity: None,
            anchor: Vec::new(),
        }
    }

    fn is_up_to_date(&self, file: &Metadata) -> bool {
        self.identity == Some(file_identity(file)) && self.state.parsed_to() == file.len()
    }

    /// Fold what the file at `path` gained, afresh when it is no longer the
    /// file folded so far. Returns the bytes read, the check of the anchor
    /// aside. Opened and measured here, under the entry's lock: a length taken
    /// before it would be older than what another reader folded meanwhile, and
    /// read as a file that shrank.
    fn catch_up(&mut self, harness: &str, path: &Path) -> io::Result<u64> {
        let mut file = File::open(path)?;
        let metadata = file.metadata()?;
        let (identity, len) = (file_identity(&metadata), metadata.len());
        if self.identity != Some(identity)
            || len < self.state.parsed_to()
            || !self.is_anchored(&mut file)?
        {
            *self = Folded::new();
            self.identity = Some(identity);
        }
        let from = self.state.parsed_to();
        if len <= from {
            return Ok(0);
        }
        file.seek(SeekFrom::Start(from))?;
        let mut chunk = Vec::with_capacity((len - from) as usize);
        file.take(len - from).read_to_end(&mut chunk)?;
        self.state.feed(harness, &chunk);
        let folded = &chunk[..(self.state.parsed_to() - from) as usize];
        self.anchor
            .extend_from_slice(&folded[folded.len().saturating_sub(ANCHOR_BYTES)..]);
        let excess = self.anchor.len().saturating_sub(ANCHOR_BYTES);
        self.anchor.drain(..excess);
        Ok(chunk.len() as u64)
    }

    /// Whether `file` still holds the last bytes folded where they were.
    fn is_anchored(&self, file: &mut File) -> io::Result<bool> {
        let start = self.state.parsed_to() - self.anchor.len() as u64;
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::with_capacity(self.anchor.len());
        file.take(self.anchor.len() as u64)
            .read_to_end(&mut bytes)?;
        Ok(bytes == self.anchor)
    }
}

struct Entry<S> {
    folded: RwLock<Folded<S>>,
    /// Every byte read from the file, the measure of its cost.
    bytes_read: AtomicU64,
    last_read: AtomicU64,
}

impl<S: FileState> Entry<S> {
    fn new() -> Self {
        Entry {
            folded: RwLock::new(Folded::new()),
            bytes_read: AtomicU64::new(0),
            last_read: AtomicU64::new(0),
        }
    }
}

type Key = (String, PathBuf);
type Entries<S> = HashMap<Key, Arc<Entry<S>>>;

/// A bounded memo of file states, keyed by harness and file.
///
/// Each state sits behind a read-write lock: only bringing it up to date
/// writes, its readers read it side by side.
pub(crate) struct FileMemo<S> {
    capacity: usize,
    entries: Mutex<Entries<S>>,
    clock: AtomicU64,
}

impl<S: FileState> FileMemo<S> {
    pub(crate) fn new(capacity: usize) -> Self {
        FileMemo {
            capacity: capacity.max(1),
            entries: Mutex::new(HashMap::new()),
            clock: AtomicU64::new(0),
        }
    }

    /// `f` on the file's state, brought up to date first. A file not memoized
    /// yet takes the place of the least recently read one when the memo is
    /// full.
    pub(crate) fn read<R>(
        &self,
        harness: &str,
        path: &Path,
        f: impl FnOnce(&S) -> R,
    ) -> io::Result<R> {
        self.read_with(harness, path, true, f)
    }

    /// [`Self::read`], but a file not memoized yet evicts nothing: when the
    /// memo is full, it is folded for this call only.
    pub(crate) fn read_without_evicting<R>(
        &self,
        harness: &str,
        path: &Path,
        f: impl FnOnce(&S) -> R,
    ) -> io::Result<R> {
        self.read_with(harness, path, false, f)
    }

    fn read_with<R>(
        &self,
        harness: &str,
        path: &Path,
        evict: bool,
        f: impl FnOnce(&S) -> R,
    ) -> io::Result<R> {
        // Opened, not only measured: a file that cannot be takes no entry.
        let metadata = File::open(path)?.metadata()?;
        let Some(entry) = self.entry(harness, path, evict) else {
            let mut once = Folded::<S>::new();
            once.catch_up(harness, path)?;
            return Ok(f(&once.state));
        };
        let up_to_date = {
            let folded = entry.folded.read().unwrap_or_else(|e| e.into_inner());
            folded.is_up_to_date(&metadata)
        };
        if !up_to_date {
            let mut folded = entry.folded.write().unwrap_or_else(|e| e.into_inner());
            let read = folded.catch_up(harness, path)?;
            entry.bytes_read.fetch_add(read, Ordering::Relaxed);
        }
        let folded = entry.folded.read().unwrap_or_else(|e| e.into_inner());
        Ok(f(&folded.state))
    }

    /// Every byte read from `path` so far for `harness`, or `None` when it is
    /// not memoized: what a read costs, measured.
    pub(crate) fn bytes_read(&self, harness: &str, path: &Path) -> Option<u64> {
        let entries = self.lock();
        let entry = entries.get(&key(harness, path))?;
        Some(entry.bytes_read.load(Ordering::Relaxed))
    }

    /// Count `bytes` read from a memoized file outside of its fold.
    pub(crate) fn count_read(&self, harness: &str, path: &Path, bytes: u64) {
        if let Some(entry) = self.lock().get(&key(harness, path)) {
            entry.bytes_read.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Entries<S>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The file's entry, now the most recently read; `None` when the memo is
    /// full of others and `evict` is not set.
    fn entry(&self, harness: &str, path: &Path, evict: bool) -> Option<Arc<Entry<S>>> {
        let now = self.clock.fetch_add(1, Ordering::Relaxed) + 1;
        let key = key(harness, path);
        let mut entries = self.lock();
        if !entries.contains_key(&key) && entries.len() >= self.capacity {
            if !evict {
                return None;
            }
            let oldest = entries
                .iter()
                .min_by_key(|(_, e)| e.last_read.load(Ordering::Relaxed))
                .map(|(k, _)| k.clone());
            if let Some(oldest) = oldest {
                entries.remove(&oldest);
            }
        }
        let entry = entries.entry(key).or_insert_with(|| Arc::new(Entry::new()));
        entry.last_read.fetch_max(now, Ordering::Relaxed);
        Some(entry.clone())
    }
}

fn key(harness: &str, path: &Path) -> Key {
    (harness.to_string(), path.to_path_buf())
}

#[cfg(unix)]
fn file_identity(metadata: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.ino()
}

#[cfg(not(unix))]
fn file_identity(_metadata: &Metadata) -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::AtomicUsize;

    static FOLDS_BEGUN: AtomicUsize = AtomicUsize::new(0);

    /// The complete bytes read, and how many times a fold began.
    struct Length(u64);

    impl Default for Length {
        fn default() -> Self {
            FOLDS_BEGUN.fetch_add(1, Ordering::Relaxed);
            Length(0)
        }
    }

    impl FileState for Length {
        fn parsed_to(&self) -> u64 {
            self.0
        }
        fn feed(&mut self, _harness: &str, chunk: &[u8]) {
            self.0 += chunk.iter().rposition(|b| *b == b'\n').map_or(0, |n| n + 1) as u64;
        }
    }

    /// A `Stop` hook and the sweep read the same live file at once: none takes
    /// what another read meanwhile for a file that shrank.
    #[test]
    fn concurrent_reads_of_a_growing_file_never_fold_it_afresh() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("live.jsonl");
        std::fs::write(&path, "{}\n").unwrap();
        let memo = FileMemo::<Length>::new(4);
        memo.read("claude", &path, |_| ()).unwrap();
        let begun = FOLDS_BEGUN.load(Ordering::Relaxed);

        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..500 {
                        memo.read("claude", &path, |_| ()).unwrap();
                    }
                });
            }
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap();
            for i in 0..500 {
                writeln!(file, "{{\"line\":{i}}}").unwrap();
            }
        });
        let folded = memo.read("claude", &path, |state| state.0).unwrap();
        assert_eq!(folded, std::fs::metadata(&path).unwrap().len());
        assert_eq!(FOLDS_BEGUN.load(Ordering::Relaxed), begun);
    }
}
