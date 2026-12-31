//! What `GET /runs` is asked: which section of the list (the archived Runs
//! apart, CONTEXT.md « Archivés à la demande »), the **Filtre de la liste des
//! Runs** and the **Recherche de Runs**, and which page. The interface filters
//! the Runs it holds with the same rules (`frontend/src/run/model/runFilter.ts`);
//! the daemon applies them to the archived Runs it pages, so that a page is
//! full of the Runs asked for (ADR draft « les Runs archivés se paginent côté
//! daemon »).
//!
//! Within an axis, a Run passes on any value (OR); across the axes, on every
//! axis (AND), the search included. The values are the interface's keys:
//!
//! - `project`: `project:<id>` for a Run launched in that Projet, else a
//!   repository path for a Run launched in none;
//! - `pipeline`: a Pipeline's name, [`NONE`] for a Run without one;
//! - `launched_by`: [`MANUAL`] (by hand), [`ANY_TRIGGER`], a Trigger's id,
//!   [`ANY_SOURCE`], or one External source `__source__:<extension>:<label>`.

use chrono::{DateTime, Utc};

use crate::domain::run_search::finds_run;
use crate::domain::run_summary::RunSummary;
use crate::domain::session_run::scope::Sessions;
use crate::domain::state::RunStatus;

/// The key of a Run without a value on its axis.
pub const NONE: &str = "__none__";
/// « Launched by »: a person, by hand.
pub const MANUAL: &str = "__manual__";
/// « Launched by »: any Trigger.
pub const ANY_TRIGGER: &str = "__trigger__";
/// « Launched by »: any External source; with `:<extension>:<label>`, one.
pub const ANY_SOURCE: &str = "__source__";
const PROJECT_PREFIX: &str = "project:";

/// Which Runs of the list, by their section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArchivedScope {
    /// The live list: every Run but the archived ones (the default).
    #[default]
    Exclude,
    /// The section Archived: the archived Runs alone, the most recently
    /// archived first.
    Only,
    /// Every Run, archived ones included.
    Include,
}

/// What the Date axis reads of a Run (CONTEXT.md « Activité d'un Run »).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateMode {
    /// Any activity in the window.
    Active,
    /// Started in the window.
    Started,
}

/// The Date axis: the instants `[from, to)` the interface computed from its
/// day and its time zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateWindow {
    pub mode: DateMode,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

/// `GET /runs`, read off its query string.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunListQuery {
    pub archived: ArchivedScope,
    /// The Runs de session: left out unless asked for.
    pub sessions: Sessions,
    pub projects: Vec<String>,
    pub pipelines: Vec<String>,
    pub launchers: Vec<String>,
    pub date: Option<DateWindow>,
    pub search: String,
    /// The page: `limit` Runs (all without one) from the `offset`-th.
    pub offset: usize,
    pub limit: Option<usize>,
}

fn instant(key: &str, value: Option<&str>) -> Result<Option<DateTime<Utc>>, String> {
    value
        .map(|v| {
            DateTime::parse_from_rfc3339(v)
                .map(|t| t.with_timezone(&Utc))
                .map_err(|_| format!("`{key}` is not an RFC 3339 instant: {v}"))
        })
        .transpose()
}

fn count(key: &str, value: &str) -> Result<usize, String> {
    value
        .parse()
        .map_err(|_| format!("`{key}` is not a count: {value}"))
}

impl RunListQuery {
    /// The query of a query string's decoded pairs. The pairs it does not
    /// know are left to others (the attribute filters), as a list always
    /// ignored its unknown parameters; a known one with a wrong value is
    /// refused, with why.
    pub fn from_pairs<K: AsRef<str>, V: AsRef<str>>(
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self, String> {
        let mut query = Self::default();
        let (mut mode, mut from, mut to) = (None, None, None);
        for (key, value) in pairs {
            let (key, value) = (key.as_ref(), value.as_ref().to_string());
            match key {
                "archived" => {
                    query.archived = match value.as_str() {
                        "only" => ArchivedScope::Only,
                        "include" => ArchivedScope::Include,
                        "exclude" | "" => ArchivedScope::Exclude,
                        other => {
                            return Err(format!("`archived` is only, include or exclude: {other}"))
                        }
                    }
                }
                "sessions" => {
                    query.sessions = Sessions::parse(&value)
                        .ok_or_else(|| format!("`sessions` is hidden, shown or only: {value}"))?
                }
                "project" => query.projects.push(value),
                "pipeline" => query.pipelines.push(value),
                "launched_by" => query.launchers.push(value),
                "q" => query.search = value,
                "offset" => query.offset = count(key, &value)?,
                "limit" => query.limit = Some(count(key, &value)?),
                "date_mode" => mode = Some(value),
                "date_from" => from = Some(value),
                "date_to" => to = Some(value),
                _ => {}
            }
        }
        let from = instant("date_from", from.as_deref())?;
        let to = instant("date_to", to.as_deref())?;
        query.date = match (from, to) {
            (None, None) => None,
            (Some(from), Some(to)) => Some(DateWindow {
                mode: match mode.as_deref() {
                    None | Some("active") => DateMode::Active,
                    Some("started") => DateMode::Started,
                    Some(other) => {
                        return Err(format!("`date_mode` is active or started: {other}"))
                    }
                },
                from,
                to,
            }),
            _ => return Err("`date_from` and `date_to` go together".to_string()),
        };
        Ok(query)
    }

    /// Whether `run`, whose primary repository is `effective_repo`, is one of
    /// the Runs asked for: in the section, on every axis, found by the search.
    pub fn keeps(&self, run: &RunSummary, effective_repo: &str) -> bool {
        let archived = run.status == RunStatus::Archived;
        let in_section = match self.archived {
            ArchivedScope::Exclude => !archived,
            ArchivedScope::Only => archived,
            ArchivedScope::Include => true,
        };
        in_section
            && self.sessions.keeps(run.session.is_some())
            && any_of(&self.projects, |v| on_project(run, effective_repo, v))
            && any_of(&self.pipelines, |v| pipeline_key(run) == v)
            && any_of(&self.launchers, |v| launched_by(run, v))
            && self.date.as_ref().is_none_or(|w| in_window(run, w))
            && finds_run(
                &self.search,
                run.name.as_deref(),
                &shown_beside_its_name(run),
                &run.run_id,
            )
    }
}

/// An axis without a value narrows nothing.
fn any_of(values: &[String], passes: impl Fn(&str) -> bool) -> bool {
    values.is_empty() || values.iter().any(|v| passes(v))
}

fn on_project(run: &RunSummary, effective_repo: &str, value: &str) -> bool {
    match value.strip_prefix(PROJECT_PREFIX) {
        Some(id) => run.project_id.as_deref() == Some(id),
        None => run.project_id.is_none() && effective_repo == value,
    }
}

/// What the row of `run` says beside its name, and the search looks in: its
/// Pipeline, or what opened its session.
fn shown_beside_its_name(run: &RunSummary) -> String {
    match &run.session {
        None => run.pipeline_name.clone(),
        Some(opener) => match &opener.name {
            None => opener.kind.clone(),
            Some(name) => format!("{} · {name}", opener.kind),
        },
    }
}

/// A Run de session runs no Pipeline.
fn pipeline_key(run: &RunSummary) -> &str {
    if run.session.is_some() || run.pipeline_name.trim().is_empty() {
        NONE
    } else {
        &run.pipeline_name
    }
}

fn launched_by(run: &RunSummary, value: &str) -> bool {
    match (&run.provenance, value) {
        (_, ANY_TRIGGER) => run.triggered_by.is_some(),
        (provenance, ANY_SOURCE) => provenance.is_some(),
        (Some(p), _) => value == format!("{ANY_SOURCE}:{}:{}", p.extension, p.label),
        (None, MANUAL) => run.triggered_by.is_none(),
        (None, trigger) => run.triggered_by.as_deref() == Some(trigger),
    }
}

fn parse(ts: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(ts)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// The interface's rule (`runDateFilter.ts`): « Started » reads the start;
/// « Active » any span of activity touching the window, the start for a Run
/// without one.
fn in_window(run: &RunSummary, window: &DateWindow) -> bool {
    let inside = |t: Option<DateTime<Utc>>| t.is_some_and(|t| t >= window.from && t < window.to);
    let started = run.started_at.as_deref().and_then(parse);
    if window.mode == DateMode::Started || run.activity.is_empty() {
        return inside(started);
    }
    run.activity.iter().any(|span| {
        let (from, to) = (parse(&span.from), parse(&span.to));
        from.is_some_and(|f| f < window.to) && to.is_some_and(|t| t >= window.from)
    })
}

/// When `run` was archived, for the order of the section Archived: its
/// recorded date, else its end (a Run archived before the date was kept),
/// else its start. An instant, so that two of one second compare whatever
/// their fraction.
pub fn archived_order_key(run: &RunSummary) -> Option<DateTime<Utc>> {
    [&run.archived_at, &run.completed_at, &run.started_at]
        .into_iter()
        .find_map(|at| at.as_deref().and_then(parse))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::provenance::RunProvenance;
    use crate::domain::run_activity::ActivitySpan;
    use crate::domain::session_run::opener::SessionOpener;

    fn run(id: &str, pipeline: &str) -> RunSummary {
        RunSummary {
            run_id: id.to_string(),
            pipeline_name: pipeline.to_string(),
            status: RunStatus::Completed,
            stalled: false,
            name: None,
            started_at: Some("2026-11-20T10:00:00Z".to_string()),
            completed_at: None,
            left_queue_at: None,
            never_had_a_runner: false,
            preparation: None,
            preparation_failure: None,
            set_aside: None,
            archived_at: None,
            archived_from: None,
            archive_incomplete: None,
            failure_reason: None,
            awaiting_reason: None,
            awaiting_reason_code: None,
            waiting_for_started_nodes: None,
            triggered_by: None,
            created_by: None,
            provenance: None,
            parent_run_id: None,
            parent_node_id: None,
            target_repo: None,
            no_repo: false,
            run_dir: None,
            sandboxed: false,
            pipeline_id: None,
            pipeline_version: None,
            project_id: None,
            last_activity_at: None,
            activity: Vec::new(),
            nodes: Vec::new(),
            node_names: Default::default(),
            session: None,
        }
    }

    fn query(pairs: &[(&str, &str)]) -> RunListQuery {
        RunListQuery::from_pairs(pairs.iter().copied()).unwrap()
    }

    #[test]
    fn the_live_list_leaves_the_archived_runs_out() {
        let mut archived = run("a", "p");
        archived.status = RunStatus::Archived;
        let live = run("l", "p");
        let default = query(&[]);
        assert!(default.keeps(&live, "/r") && !default.keeps(&archived, "/r"));
        let only = query(&[("archived", "only")]);
        assert!(!only.keeps(&live, "/r") && only.keeps(&archived, "/r"));
        let all = query(&[("archived", "include")]);
        assert!(all.keeps(&live, "/r") && all.keeps(&archived, "/r"));
    }

    #[test]
    fn a_value_of_an_axis_or_another_and_every_axis() {
        let mut p1 = run("1", "p1");
        p1.project_id = Some("x".to_string());
        let mut p2 = run("2", "p2");
        p2.project_id = Some("y".to_string());
        let p3 = run("3", "p3");
        let q = query(&[
            ("pipeline", "p1"),
            ("pipeline", "p2"),
            ("project", "project:x"),
        ]);
        assert!(q.keeps(&p1, "/r"));
        assert!(!q.keeps(&p2, "/r"), "another Projet");
        assert!(!q.keeps(&p3, "/r"), "another Pipeline");
        // A repository stands for the Runs launched in no Projet.
        assert!(query(&[("project", "/r")]).keeps(&p3, "/r"));
        assert!(!query(&[("project", "/r")]).keeps(&p1, "/r"));
    }

    #[test]
    fn launched_by_hand_a_trigger_or_a_source() {
        let by_hand = run("h", "p");
        let mut triggered = run("t", "p");
        triggered.triggered_by = Some("trg-1".to_string());
        let mut sourced = run("s", "p");
        sourced.provenance = Some(RunProvenance {
            label: "CORE-1".to_string(),
            link: "#/x".to_string(),
            extension: "acme".to_string(),
        });
        let keeps = |v: &str, r: &RunSummary| query(&[("launched_by", v)]).keeps(r, "/r");
        assert!(keeps(MANUAL, &by_hand) && !keeps(MANUAL, &triggered) && !keeps(MANUAL, &sourced));
        assert!(
            keeps(ANY_TRIGGER, &triggered)
                && keeps("trg-1", &triggered)
                && !keeps("trg-2", &triggered)
        );
        assert!(keeps(ANY_SOURCE, &sourced) && keeps("__source__:acme:CORE-1", &sourced));
        assert!(!keeps(ANY_SOURCE, &by_hand));
    }

    #[test]
    fn the_date_window_reads_the_activity_or_the_start() {
        let mut r = run("r", "p");
        r.activity = vec![ActivitySpan {
            from: "2026-11-22T09:00:00Z".to_string(),
            to: "2026-11-22T11:00:00Z".to_string(),
        }];
        let window = |mode: &str| {
            query(&[
                ("date_mode", mode),
                ("date_from", "2026-11-22T00:00:00Z"),
                ("date_to", "2026-11-23T00:00:00Z"),
            ])
        };
        assert!(window("active").keeps(&r, "/r"));
        assert!(!window("started").keeps(&r, "/r"), "started on the 20th");
    }

    #[test]
    fn the_search_is_fuzzy_and_with_the_filter() {
        let mut r = run("20261130-190153-4a98277", "implement-loop");
        r.name = Some("Retro week 17".to_string());
        assert!(query(&[("q", "retro")]).keeps(&r, "/r"));
        assert!(query(&[("q", "loop")]).keeps(&r, "/r"));
        assert!(query(&[("q", "4a98")]).keeps(&r, "/r"));
        assert!(!query(&[("q", "loop"), ("pipeline", "other")]).keeps(&r, "/r"));
        assert!(!query(&[("q", "zzz")]).keeps(&r, "/r"));
    }

    #[test]
    fn the_sessions_are_left_out_unless_asked_for() {
        let plain = run("r", "session");
        let mut session = run("s", "session");
        session.session = Some(SessionOpener {
            extension: "test".to_string(),
            kind: "Board".to_string(),
            name: Some("Sprint 12".to_string()),
            link: None,
        });
        let kept = |pairs: &[(&str, &str)]| {
            let query = query(pairs);
            [query.keeps(&plain, "/r"), query.keeps(&session, "/r")]
        };
        assert_eq!(kept(&[]), [true, false]);
        assert_eq!(kept(&[("sessions", "hidden")]), [true, false]);
        assert_eq!(kept(&[("sessions", "shown")]), [true, true]);
        assert_eq!(kept(&[("sessions", "only")]), [false, true]);
        // Its search reads what opened it, never the name of its Pipeline.
        let found = |q: &str| kept(&[("sessions", "shown"), ("q", q)]);
        assert_eq!(found("sprint"), [false, true]);
        assert_eq!(found("board"), [false, true]);
        assert_eq!(found("session"), [true, false]);
        // It runs no Pipeline: no Pipeline's filter keeps it.
        let by_pipeline = [("sessions", "shown"), ("pipeline", "session")];
        assert_eq!(kept(&by_pipeline), [true, false]);
    }

    #[test]
    fn a_wrong_value_is_refused() {
        for pairs in [
            vec![("sessions", "all")],
            vec![("archived", "maybe")],
            vec![("limit", "-1")],
            vec![
                ("date_from", "yesterday"),
                ("date_to", "2026-11-23T00:00:00Z"),
            ],
            vec![("date_from", "2026-11-22T00:00:00Z")],
        ] {
            assert!(RunListQuery::from_pairs(pairs).is_err());
        }
        // Unknown pairs are another reader's (the attribute filters).
        assert!(RunListQuery::from_pairs([("attr.acme/k", "v")]).is_ok());
    }

    #[test]
    fn the_archived_order_falls_back_on_the_end() {
        let mut r = run("r", "p");
        r.completed_at = Some("2026-11-21T00:00:00Z".to_string());
        assert_eq!(archived_order_key(&r), parse("2026-11-21T00:00:00Z"));
        r.archived_at = Some("2026-11-25T00:00:00Z".to_string());
        assert_eq!(archived_order_key(&r), parse("2026-11-25T00:00:00Z"));
        // Within one second, the fraction counts.
        let mut later = r.clone();
        later.archived_at = Some("2026-11-25T00:00:00.123Z".to_string());
        assert!(archived_order_key(&later) > archived_order_key(&r));
    }
}
