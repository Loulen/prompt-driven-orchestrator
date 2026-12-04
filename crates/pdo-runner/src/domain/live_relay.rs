//! What a Runner relays of a live Tentative's `live/` folder (ADR-0089) to a
//! daemon that does not share its disk: the files changed since the last
//! report, within a budget, and the ones gone. Pure: the Runner lists the
//! folder, this decides, the Runner reads and sends.

use std::collections::{BTreeMap, BTreeSet};

/// A live file larger than this is not relayed (logged once): a live
/// artifact is a status, a page or a few images, not a build product.
pub const MAX_LIVE_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// How many bytes one report carries at most: what is left waits for the
/// next beat. A single file larger than the budget (and under
/// [`MAX_LIVE_FILE_BYTES`]) still goes, alone.
pub const LIVE_REPORT_BUDGET_BYTES: u64 = 4 * 1024 * 1024;

/// How many files of one `live/` folder are looked at: past it, the rest is
/// not relayed.
pub const MAX_LIVE_FILES: usize = 512;

/// What tells one version of a file from the next: its size, its
/// modification time and its inode (a rename onto it changes the inode, even
/// within the same instant).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint {
    pub len: u64,
    pub modified_ns: i128,
    pub inode: u64,
}

/// The files of a `live/` folder as last reported, by path relative to it.
pub type Reported = BTreeMap<String, Fingerprint>;

/// What one report carries, decided from the folder as listed now.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LiveReport {
    /// The files to read and send, in listing order.
    pub send: Vec<(String, Fingerprint)>,
    /// The files reported before and gone since.
    pub removed: Vec<String>,
    /// The files changed but too large to relay.
    pub too_large: Vec<(String, u64)>,
}

impl LiveReport {
    pub fn is_empty(&self) -> bool {
        self.send.is_empty() && self.removed.is_empty()
    }
}

/// A file an agent writes before renaming it onto its target, or a hidden
/// one: never relayed (the daemon's reading leaves them aside too).
pub fn is_scratch(file_name: &str) -> bool {
    file_name.starts_with('.') || file_name.ends_with(".tmp") || file_name.ends_with('~')
}

/// The report of a folder listed as `now` (path relative to it, fingerprint),
/// given what was `reported`: the new and changed files, in order, until
/// `budget` bytes; the reported files no longer listed.
pub fn plan(reported: &Reported, now: &[(String, Fingerprint)], budget: u64) -> LiveReport {
    let mut report = LiveReport::default();
    let mut spent = 0u64;
    for (path, print) in now {
        if reported.get(path) == Some(print) {
            continue;
        }
        if print.len > MAX_LIVE_FILE_BYTES {
            report.too_large.push((path.clone(), print.len));
            continue;
        }
        if !report.send.is_empty() && spent + print.len > budget {
            continue;
        }
        spent += print.len;
        report.send.push((path.clone(), *print));
    }
    let listed: BTreeSet<&str> = now.iter().map(|(p, _)| p.as_str()).collect();
    report.removed = reported
        .keys()
        .filter(|p| !listed.contains(p.as_str()))
        .cloned()
        .collect();
    report
}

/// What was reported once `report` left: the files sent at the version they
/// were read, the removed ones forgotten. A file too large is recorded too,
/// so that it is not logged at every beat.
pub fn record(reported: &mut Reported, report: &LiveReport, sent: &[(String, Fingerprint)]) {
    for (path, print) in sent {
        reported.insert(path.clone(), *print);
    }
    for path in &report.removed {
        reported.remove(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn print(len: u64, modified_ns: i128) -> Fingerprint {
        Fingerprint {
            len,
            modified_ns,
            inode: 1,
        }
    }

    #[test]
    fn a_new_file_is_sent_then_not_again_until_it_changes() {
        let mut reported = Reported::new();
        let now = vec![("status.md".to_string(), print(10, 1))];
        let report = plan(&reported, &now, LIVE_REPORT_BUDGET_BYTES);
        assert_eq!(report.send, now);
        record(&mut reported, &report, &report.send);
        assert!(plan(&reported, &now, LIVE_REPORT_BUDGET_BYTES).is_empty());

        let changed = vec![("status.md".to_string(), print(12, 2))];
        assert_eq!(
            plan(&reported, &changed, LIVE_REPORT_BUDGET_BYTES).send,
            changed
        );
    }

    #[test]
    fn a_rename_onto_a_file_is_a_change_even_in_the_same_instant() {
        let mut reported = Reported::new();
        let before = vec![("status.md".to_string(), print(10, 1))];
        let report = plan(&reported, &before, 100);
        record(&mut reported, &report, &before);
        let renamed = vec![(
            "status.md".to_string(),
            Fingerprint {
                inode: 2,
                ..print(10, 1)
            },
        )];
        assert_eq!(plan(&reported, &renamed, 100).send.len(), 1);
    }

    #[test]
    fn the_budget_holds_what_is_left_for_the_next_report_but_a_large_file_goes_alone() {
        let reported = Reported::new();
        let now = vec![
            ("a.md".to_string(), print(60, 1)),
            ("b.md".to_string(), print(60, 1)),
            ("c.md".to_string(), print(30, 1)),
        ];
        let report = plan(&reported, &now, 100);
        let sent: Vec<&str> = report.send.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(sent, vec!["a.md", "c.md"]);

        let alone = plan(&reported, &[("big.png".to_string(), print(500, 1))], 100);
        assert_eq!(alone.send.len(), 1, "a file over the budget still goes");
    }

    #[test]
    fn a_file_too_large_is_never_sent_and_said_once() {
        let mut reported = Reported::new();
        let now = vec![("huge.png".to_string(), print(MAX_LIVE_FILE_BYTES + 1, 1))];
        let report = plan(&reported, &now, LIVE_REPORT_BUDGET_BYTES);
        assert!(report.send.is_empty());
        assert_eq!(report.too_large.len(), 1);
        record(&mut reported, &report, &now);
        let again = plan(&reported, &now, LIVE_REPORT_BUDGET_BYTES);
        assert!(again.too_large.is_empty() && again.is_empty());
    }

    #[test]
    fn a_file_gone_is_reported_removed_once() {
        let mut reported = Reported::new();
        let now = vec![("old.md".to_string(), print(1, 1))];
        let first = plan(&reported, &now, 100);
        record(&mut reported, &first, &now);
        let report = plan(&reported, &[], 100);
        assert_eq!(report.removed, vec!["old.md".to_string()]);
        record(&mut reported, &report, &[]);
        assert!(plan(&reported, &[], 100).is_empty());
    }

    #[test]
    fn scratch_files_are_the_ones_the_daemon_leaves_aside() {
        assert!(is_scratch(".status.md.swp"));
        assert!(is_scratch("status.md.tmp"));
        assert!(is_scratch("status.md~"));
        assert!(!is_scratch("status.md"));
    }
}
