//! The names of the Runs and of their Nodes, by Run id, in memory (API 0.37):
//! what an extension's [`Host::run_names`](pdo_extension_api::Host::run_names)
//! reads, synchronously.
//!
//! Fed from the Résumés de Run only (ADR-0084): every Résumé at boot, then the
//! Résumé of a Run each time it starts, is renamed or archived. An archived Run
//! keeps its names (API 0.48): one entry per Run of the log, under 1 KiB
//! each, dropped when the Run is forgotten. A forgotten Run has no entry:
//! the caller shows its id. Nothing here does I/O.

use std::collections::HashMap;
use std::sync::RwLock;

use pdo_extension_api::RunNames;

use crate::domain::run_summary::RunSummary;

/// Run id → its names.
#[derive(Debug, Default)]
pub struct RunNameBook(RwLock<HashMap<String, RunNames>>);

impl RunNameBook {
    /// The names of `run_id`; `None` for a Run the book does not hold.
    pub fn get(&self, run_id: &str) -> Option<RunNames> {
        self.read().get(run_id).cloned()
    }

    /// Hold the names `summary` gives its Run, archived or not.
    pub fn apply(&self, summary: &RunSummary) {
        self.write()
            .insert(summary.run_id.clone(), names_of(summary));
    }

    /// Forget `run_id`.
    pub fn remove(&self, run_id: &str) {
        self.write().remove(run_id);
    }

    /// Hold exactly the names of `summaries`, archived Runs included,
    /// dropping every other one: the loading at boot.
    pub fn replace<'a>(&self, summaries: impl IntoIterator<Item = &'a RunSummary>) {
        *self.write() = summaries
            .into_iter()
            .map(|summary| (summary.run_id.clone(), names_of(summary)))
            .collect();
    }

    // A panic while holding the lock leaves a table that is still a table:
    // keep serving it.
    fn read(&self) -> std::sync::RwLockReadGuard<'_, HashMap<String, RunNames>> {
        self.0
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, RunNames>> {
        self.0
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The names of the Run `summary` resumes: its name, else its Pipeline's,
/// and its named Nodes.
fn names_of(summary: &RunSummary) -> RunNames {
    let name = summary
        .name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| summary.pipeline_name.clone());
    summary
        .node_names
        .iter()
        .fold(RunNames::new(name), |names, (id, name)| {
            names.with_node(id, name)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};
    use crate::domain::run_summary::summarize;
    use crate::domain::state::RunStatus;

    fn summary(run: &str, name: Option<&str>) -> RunSummary {
        let mut payload = serde_json::json!({
            "pipeline_name": "p",
            "node_defs": [
                { "id": "chat", "name": "Assistant", "node_type": "agent", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
            ],
        });
        if let Some(name) = name {
            payload["name"] = serde_json::json!(name);
        }
        summarize(&[Event {
            id: None,
            run_id: run.into(),
            ts: "2026-11-26T10:00:00Z".into(),
            kind: EventKind::RunStarted,
            node_id: None,
            iter: None,
            payload: Some(payload),
        }])
        .unwrap()
    }

    fn archived(run: &str) -> RunSummary {
        RunSummary {
            status: RunStatus::Archived,
            ..summary(run, Some("Vieux"))
        }
    }

    #[test]
    fn a_run_is_named_by_its_name_else_its_pipeline_archived_or_not() {
        let book = RunNameBook::default();
        book.replace(&[
            summary("r1", Some("Démo")),
            summary("r2", None),
            archived("r3"),
        ]);
        assert_eq!(
            book.get("r1"),
            Some(RunNames::new("Démo").with_node("chat", "Assistant"))
        );
        assert_eq!(book.get("r2").map(|names| names.name).as_deref(), Some("p"));
        assert_eq!(
            book.get("r3"),
            Some(RunNames::new("Vieux").with_node("chat", "Assistant"))
        );
        assert_eq!(book.get("unknown"), None);
    }

    #[test]
    fn an_empty_name_falls_back_to_the_pipeline() {
        let book = RunNameBook::default();
        book.apply(&summary("r1", Some("")));
        assert_eq!(book.get("r1").map(|names| names.name).as_deref(), Some("p"));
    }

    #[test]
    fn a_run_keeps_its_name_once_archived_and_loses_it_once_removed() {
        let book = RunNameBook::default();
        book.apply(&summary("r1", Some("Vieux")));
        book.apply(&summary("r2", Some("Autre")));
        book.apply(&archived("r1"));
        assert_eq!(
            book.get("r1").map(|names| names.name).as_deref(),
            Some("Vieux")
        );
        book.remove("r2");
        assert_eq!(book.get("r2"), None);
        book.remove("never");
    }

    #[test]
    fn replacing_drops_every_run_not_listed() {
        let book = RunNameBook::default();
        book.apply(&summary("r1", Some("Démo")));
        book.replace(&[summary("r2", None)]);
        assert_eq!(book.get("r1"), None);
        assert!(book.get("r2").is_some());
    }

    /// What the book holds on the heap for its entries, approximately: the
    /// bytes of every string plus the fixed part of each `String` and map
    /// entry. Allocator rounding and the spare capacity of the tables are
    /// left out.
    fn heap_bytes(book: &RunNameBook) -> usize {
        const STRING: usize = std::mem::size_of::<String>();
        book.read()
            .iter()
            .map(|(id, names)| {
                id.len()
                    + std::mem::size_of::<(String, RunNames)>()
                    + names.name.len()
                    + names
                        .nodes
                        .iter()
                        .map(|(id, name)| id.len() + name.len() + 2 * STRING)
                        .sum::<usize>()
            })
            .sum()
    }

    /// A Run of the log as the largest of a real instance (322 bytes of
    /// text, 10 named Nodes): a name of 60 bytes, 10 named Nodes, each a
    /// 10-byte id and a 14-byte name.
    fn large_archived(run: String) -> RunSummary {
        let mut summary = archived(&run);
        summary.name = Some("n".repeat(60));
        summary.node_names = (0..10)
            .map(|i| (format!("{i:0>10}"), "m".repeat(14)))
            .collect();
        summary
    }

    #[test]
    fn an_archived_run_costs_under_a_kilobyte_and_forgetting_frees_it() {
        let book = RunNameBook::default();
        let runs: Vec<RunSummary> = (0..1_000)
            .map(|i| large_archived(format!("20261204-000000-{i:07}")))
            .collect();
        book.replace(&runs);
        let per_run = heap_bytes(&book) / runs.len();
        assert!(per_run < 1_024, "{per_run} bytes per archived Run");
        for run in &runs {
            book.remove(&run.run_id);
        }
        assert_eq!(heap_bytes(&book), 0);
    }
}
