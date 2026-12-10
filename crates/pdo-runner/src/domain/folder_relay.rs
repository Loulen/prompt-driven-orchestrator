//! What a Runner relays of a live Tentative's folders to a daemon that does
//! not share its disk: its `live/` folder (ADR-0089), read while the node
//! runs, and its outputs (every port folder of the iteration, `live/` aside),
//! which a relaunch on another Runner restores from the daemon's mirror
//! (CORE-505). For each, the files changed since the
//! last report, within a budget, and the ones gone. Pure: the Runner lists
//! the folder, this decides, the Runner reads and sends.

use std::collections::{BTreeMap, BTreeSet};

/// A relayed file larger than this is not relayed (logged once): a live
/// artifact is a status, a page or a few images, not a build product; a
/// larger output still travels with the completion.
pub const MAX_RELAYED_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// How many bytes one report carries at most: what is left waits for the
/// next beat. A single file larger than the budget (and under the folder's
/// per-file cap) still goes, alone.
pub const REPORT_BUDGET_BYTES: u64 = 4 * 1024 * 1024;

/// How many files of one relayed folder are looked at: past it, the rest is
/// not relayed.
pub const MAX_RELAYED_FILES: usize = 512;

/// The live artifacts' folder in an iteration (ADR-0089).
const LIVE: &str = "live";

/// A folder of an iteration the Runner relays while its Tentative runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelayedFolder {
    /// `live/`: the node's live artifacts (ADR-0089).
    Live,
    /// The node's outputs, as written so far (CORE-505): every port folder
    /// of the iteration (`out/`, an image port's folder, …), `live/` and the
    /// daemon's own folders (`_`-prefixed, never seeded) aside.
    Outputs,
}

impl RelayedFolder {
    /// Both folders, in the order a beat relays them.
    pub const ALL: [RelayedFolder; 2] = [RelayedFolder::Live, RelayedFolder::Outputs];

    /// The folders relayed on a link settled on `revision`: the outputs only
    /// to a daemon that speaks
    /// [`OUTPUTS_RELAY_REVISION`](super::contract::OUTPUTS_RELAY_REVISION),
    /// so that an older one never receives an event it does not know.
    pub fn relayed_on(revision: u32) -> Vec<RelayedFolder> {
        Self::ALL
            .into_iter()
            .filter(|f| *f == RelayedFolder::Live || super::contract::carries_outputs(revision))
            .collect()
    }

    /// Its folder in `iteration`, an iteration's folder: `live` for the live
    /// artifacts (the pipeline context's `LIVE_DIR`, which this context does
    /// not depend on); none for the outputs, relayed from the iteration's
    /// folder itself, paths relative to it (`out/output.md`, `shots/a.png`).
    pub fn under(self, iteration: &std::path::Path) -> std::path::PathBuf {
        match self {
            RelayedFolder::Live => iteration.join(LIVE),
            RelayedFolder::Outputs => iteration.to_path_buf(),
        }
    }

    /// How a log names it.
    pub fn label(self) -> &'static str {
        match self {
            RelayedFolder::Live => "live/",
            RelayedFolder::Outputs => "outputs",
        }
    }

    /// Whether `path`, relative to the folder, belongs to it: for the
    /// outputs, anything but `live/` (relayed on its own) and the daemon's
    /// `_`-prefixed folders (`__override__`, which the seed never sends).
    pub fn holds(self, path: &str) -> bool {
        match self {
            RelayedFolder::Live => true,
            RelayedFolder::Outputs => {
                let first = path.split(['/', '\\']).find(|c| !c.is_empty() && *c != ".");
                first.is_some_and(|c| c != LIVE && !c.starts_with('_'))
            }
        }
    }

    /// The largest file of the folder that is relayed.
    pub fn max_file_bytes(self) -> u64 {
        match self {
            RelayedFolder::Live | RelayedFolder::Outputs => MAX_RELAYED_FILE_BYTES,
        }
    }
}

/// What tells one version of a file from the next: its size, its
/// modification time and its inode (a rename onto it changes the inode, even
/// within the same instant).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint {
    pub len: u64,
    pub modified_ns: i128,
    pub inode: u64,
}

/// The files of a relayed folder as last reported, by path relative to it.
pub type Reported = BTreeMap<String, Fingerprint>;

/// What one report carries, decided from the folder as listed now.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FolderReport {
    /// The files to read and send, in listing order.
    pub send: Vec<(String, Fingerprint)>,
    /// The files reported before and gone since.
    pub removed: Vec<String>,
    /// The files changed but too large to relay.
    pub too_large: Vec<(String, u64)>,
}

impl FolderReport {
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
/// `budget` bytes; the reported files no longer listed. A file over the
/// folder's cap is said too large instead.
pub fn plan(
    folder: RelayedFolder,
    reported: &Reported,
    now: &[(String, Fingerprint)],
    budget: u64,
) -> FolderReport {
    let mut report = FolderReport::default();
    let mut spent = 0u64;
    for (path, print) in now {
        if reported.get(path) == Some(print) {
            continue;
        }
        if print.len > folder.max_file_bytes() {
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
pub fn record(reported: &mut Reported, report: &FolderReport, sent: &[(String, Fingerprint)]) {
    for (path, print) in sent {
        reported.insert(path.clone(), *print);
    }
    for path in &report.removed {
        reported.remove(path);
    }
}

/// What was reported, its versions forgotten (the link was opened again):
/// every file is sent again, and one gone meanwhile is still said removed.
pub fn forget_versions(reported: &mut Reported) {
    for print in reported.values_mut() {
        *print = Fingerprint {
            len: 0,
            modified_ns: i128::MIN,
            inode: 0,
        };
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
        let report = plan(RelayedFolder::Live, &reported, &now, REPORT_BUDGET_BYTES);
        assert_eq!(report.send, now);
        record(&mut reported, &report, &report.send);
        assert!(plan(RelayedFolder::Live, &reported, &now, REPORT_BUDGET_BYTES).is_empty());

        let changed = vec![("status.md".to_string(), print(12, 2))];
        assert_eq!(
            plan(
                RelayedFolder::Live,
                &reported,
                &changed,
                REPORT_BUDGET_BYTES
            )
            .send,
            changed
        );
    }

    #[test]
    fn a_rename_onto_a_file_is_a_change_even_in_the_same_instant() {
        let mut reported = Reported::new();
        let before = vec![("status.md".to_string(), print(10, 1))];
        let report = plan(RelayedFolder::Live, &reported, &before, 100);
        record(&mut reported, &report, &before);
        let renamed = vec![(
            "status.md".to_string(),
            Fingerprint {
                inode: 2,
                ..print(10, 1)
            },
        )];
        assert_eq!(
            plan(RelayedFolder::Live, &reported, &renamed, 100)
                .send
                .len(),
            1
        );
    }

    #[test]
    fn the_budget_holds_what_is_left_for_the_next_report_but_a_large_file_goes_alone() {
        let reported = Reported::new();
        let now = vec![
            ("a.md".to_string(), print(60, 1)),
            ("b.md".to_string(), print(60, 1)),
            ("c.md".to_string(), print(30, 1)),
        ];
        let report = plan(RelayedFolder::Live, &reported, &now, 100);
        let sent: Vec<&str> = report.send.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(sent, vec!["a.md", "c.md"]);

        let alone = plan(
            RelayedFolder::Live,
            &reported,
            &[("big.png".to_string(), print(500, 1))],
            100,
        );
        assert_eq!(alone.send.len(), 1, "a file over the budget still goes");
    }

    #[test]
    fn a_file_too_large_is_never_sent_and_said_once() {
        let mut reported = Reported::new();
        let now = vec![("huge.png".to_string(), print(MAX_RELAYED_FILE_BYTES + 1, 1))];
        let report = plan(RelayedFolder::Live, &reported, &now, REPORT_BUDGET_BYTES);
        assert!(report.send.is_empty());
        assert_eq!(report.too_large.len(), 1);
        record(&mut reported, &report, &now);
        let again = plan(RelayedFolder::Live, &reported, &now, REPORT_BUDGET_BYTES);
        assert!(again.too_large.is_empty() && again.is_empty());
    }

    #[test]
    fn a_file_gone_is_reported_removed_once() {
        let mut reported = Reported::new();
        let now = vec![("old.md".to_string(), print(1, 1))];
        let first = plan(RelayedFolder::Live, &reported, &now, 100);
        record(&mut reported, &first, &now);
        let report = plan(RelayedFolder::Live, &reported, &[], 100);
        assert_eq!(report.removed, vec!["old.md".to_string()]);
        record(&mut reported, &report, &[]);
        assert!(plan(RelayedFolder::Live, &reported, &[], 100).is_empty());
    }

    #[test]
    fn scratch_files_are_the_ones_the_daemon_leaves_aside() {
        assert!(is_scratch(".status.md.swp"));
        assert!(is_scratch("status.md.tmp"));
        assert!(is_scratch("status.md~"));
        assert!(!is_scratch("status.md"));
    }

    #[test]
    fn the_outputs_are_planned_like_the_live_folder_under_the_same_caps() {
        let mut reported = Reported::new();
        let now = vec![
            ("output.md".to_string(), print(10, 1)),
            ("shot.png".to_string(), print(MAX_RELAYED_FILE_BYTES + 1, 1)),
        ];
        let first = plan(RelayedFolder::Outputs, &reported, &now, REPORT_BUDGET_BYTES);
        assert_eq!(first.send, vec![now[0].clone()]);
        assert_eq!(first.too_large.len(), 1);
        record(&mut reported, &first, &now);
        let gone = plan(RelayedFolder::Outputs, &reported, &[], REPORT_BUDGET_BYTES);
        assert_eq!(gone.removed, vec!["output.md", "shot.png"]);
    }

    #[test]
    fn each_folder_names_its_place_in_the_iteration() {
        let iteration = std::path::Path::new("n/iter-1");
        assert_eq!(RelayedFolder::Live.under(iteration), iteration.join("live"));
        assert_eq!(RelayedFolder::Outputs.under(iteration), iteration);
        assert_eq!(
            RelayedFolder::Outputs.max_file_bytes(),
            MAX_RELAYED_FILE_BYTES
        );
    }

    #[test]
    fn the_outputs_are_every_port_folder_but_live_and_the_daemons_own() {
        let outputs = RelayedFolder::Outputs;
        assert!(outputs.holds("out/output.md"));
        assert!(outputs.holds("shots/proof.png"));
        assert!(outputs.holds("report.html/output.html"));
        assert!(outputs.holds("./shots/proof.png"));
        assert!(!outputs.holds("live/status.md"));
        assert!(!outputs.holds("live"));
        assert!(!outputs.holds("__override__/in/output.md"));
        assert!(!outputs.holds(""));
        assert!(RelayedFolder::Live.holds("status.md"));
    }

    #[test]
    fn the_outputs_are_relayed_only_on_a_link_that_carries_them() {
        use super::super::contract::{DRAIN_REVISION, OUTPUTS_RELAY_REVISION};
        assert_eq!(
            RelayedFolder::relayed_on(DRAIN_REVISION),
            vec![RelayedFolder::Live]
        );
        assert_eq!(RelayedFolder::relayed_on(0), vec![RelayedFolder::Live]);
        assert_eq!(
            RelayedFolder::relayed_on(OUTPUTS_RELAY_REVISION),
            vec![RelayedFolder::Live, RelayedFolder::Outputs]
        );
    }

    #[test]
    fn once_the_versions_are_forgotten_every_file_goes_again_and_one_gone_is_said_removed() {
        let mut reported = Reported::new();
        let now = vec![
            ("kept.md".to_string(), print(1, 1)),
            ("gone.md".to_string(), print(1, 1)),
        ];
        let first = plan(RelayedFolder::Outputs, &reported, &now, 100);
        record(&mut reported, &first, &now);
        forget_versions(&mut reported);
        let again = plan(RelayedFolder::Outputs, &reported, &now[..1], 100);
        assert_eq!(again.send, vec![now[0].clone()]);
        assert_eq!(again.removed, vec!["gone.md".to_string()]);
    }
}
