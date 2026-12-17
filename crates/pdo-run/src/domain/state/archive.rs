//! An **Archivage incomplet** (CONTEXT.md): a Run archived whose teardown
//! could not keep or remove everything, as its `RunArchiveIncomplete` says.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why a Run's archiving is incomplete, and what it left on the disk.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ArchiveIncomplete {
    /// What failed, in words.
    pub cause: String,
    /// The folders the teardown left in place, so that nothing is lost.
    #[serde(default)]
    pub left_on_disk: Vec<String>,
    /// How many bytes those folders hold, measured when it was found; absent
    /// on an event written before it was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bytes_left: Option<u64>,
    /// When the teardown found it.
    pub at: String,
}

impl ArchiveIncomplete {
    /// The Archivage incomplet a `RunArchiveIncomplete` payload carries, at `ts`.
    pub fn of_payload(payload: Option<&serde_json::Value>, ts: &str) -> Self {
        let text = |key: &str| {
            payload
                .and_then(|p| p.get(key))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string()
        };
        let left_on_disk = payload
            .and_then(|p| p.get("left_on_disk"))
            .and_then(|v| v.as_array())
            .map(|paths| {
                paths
                    .iter()
                    .filter_map(|p| p.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            cause: text("cause"),
            left_on_disk,
            bytes_left: payload
                .and_then(|p| p.get("bytes_left"))
                .and_then(|v| v.as_u64()),
            at: ts.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::project;
    use crate::domain::state::RunStatus;

    fn event(kind: EventKind, payload: Option<serde_json::Value>) -> Event {
        Event {
            id: None,
            run_id: "r1".into(),
            ts: "2026-12-17T10:00:00Z".into(),
            kind,
            node_id: None,
            iter: None,
            payload,
        }
    }

    #[test]
    fn an_archive_incomplete_is_projected_on_the_archived_run() {
        let started = event(
            EventKind::RunStarted,
            Some(serde_json::json!({ "pipeline_name": "p" })),
        );
        let archived = event(EventKind::RunArchived, None);
        let state = project(&[started.clone(), archived.clone()]).unwrap();
        assert_eq!(state.archive_incomplete, None);

        let incomplete = event(
            EventKind::RunArchiveIncomplete,
            Some(serde_json::json!({
                "cause": "disk full",
                "left_on_disk": ["/r/1"],
                "bytes_left": 1_500_000_000_u64,
            })),
        );
        let state = project(&[started, archived, incomplete]).unwrap();
        assert_eq!(state.status, RunStatus::Archived);
        let found = state.archive_incomplete.unwrap();
        assert_eq!(found.cause, "disk full");
        assert_eq!(found.left_on_disk, vec!["/r/1".to_string()]);
        assert_eq!(found.bytes_left, Some(1_500_000_000));
        assert_eq!(found.at, "2026-12-17T10:00:00Z");
    }

    #[test]
    fn an_archive_incomplete_written_before_its_size_was_measured_has_none() {
        let payload = serde_json::json!({ "cause": "disk full", "left_on_disk": [] });
        let found = super::ArchiveIncomplete::of_payload(Some(&payload), "t");
        assert_eq!(found.bytes_left, None);
    }

    #[test]
    fn a_teardown_done_clears_the_archive_incomplete() {
        let started = event(
            EventKind::RunStarted,
            Some(serde_json::json!({ "pipeline_name": "p" })),
        );
        let incomplete = event(
            EventKind::RunArchiveIncomplete,
            Some(serde_json::json!({ "cause": "disk full", "left_on_disk": ["/r/1"] })),
        );
        let events = [
            started,
            event(EventKind::RunArchived, None),
            incomplete,
            event(EventKind::RunTeardownDone, None),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Archived);
        assert_eq!(state.archive_incomplete, None);
    }
}
