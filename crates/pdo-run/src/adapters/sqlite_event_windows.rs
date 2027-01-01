//! [`EventWindows`] over the event log of `pdo.db`: the cross-Run reads the
//! Stats cockpit aggregates, as indexed SQL (`idx_events_kind_ts`, and the
//! cohort join index) rather than a replay of every Run.

use std::collections::BTreeSet;

use anyhow::Result;
use pdo_session::domain::hosted_target::HostedTarget;
use pdo_session::domain::names::session_run_session_name;

use super::sqlite_event_store::{sessions_sql, SqliteEventStore};
use crate::application::ports::{
    BoxFuture, EventWindow, EventWindows, NodeStart, RunProject, RunStart,
};
use crate::domain::session_run::scope::Sessions;
use crate::domain::session_run::SESSION;

/// The SQL fragment that narrows a Run-keyed query to the « completed runs
/// only » cohort (#810), or nothing at all. Written once so every read of a
/// window describes the same Runs. `run_alias` names the table the caller's
/// rows are keyed by.
fn completed_only_sql(completed_only: bool, run_alias: &str) -> String {
    if completed_only {
        format!(
            " AND EXISTS (SELECT 1 FROM events done \
               WHERE done.run_id = {run_alias}.run_id AND done.kind = 'run_completed')"
        )
    } else {
        String::new()
    }
}

/// The SQL fragment that narrows a Run-keyed query to the Runs of the window
/// (the ones a caller may read), or nothing at all; the set is bound as one
/// JSON array ([`runs_of`]), after every other parameter.
fn runs_sql(window: &EventWindow<'_>, run_alias: &str) -> String {
    if window.runs.is_some() {
        format!(" AND {run_alias}.run_id IN (SELECT value FROM json_each(?))")
    } else {
        String::new()
    }
}

/// The Runs of the window as the JSON array [`runs_sql`] binds.
fn runs_of(window: &EventWindow<'_>) -> Option<String> {
    window
        .runs
        .map(|runs| serde_json::Value::from(runs.iter().cloned().collect::<Vec<_>>()).to_string())
}

/// A stored payload, `Null` when absent or unreadable.
fn payload_of(text: Option<&str>) -> serde_json::Value {
    text.and_then(|payload| serde_json::from_str(payload).ok())
        .unwrap_or(serde_json::Value::Null)
}

async fn count_by_period(
    db: &sqlx::SqlitePool,
    kind: &str,
    fmt: &str,
    window: EventWindow<'_>,
) -> Result<Vec<(String, i64)>> {
    let sql = format!(
        "SELECT strftime(?, e.ts) AS bucket, COUNT(*) AS count \
         FROM events e WHERE e.kind = ? AND e.ts >= ? AND e.ts < ?{}{}{} \
         GROUP BY bucket ORDER BY bucket",
        completed_only_sql(window.completed_only, "e"),
        sessions_sql(window.sessions, "e"),
        runs_sql(&window, "e"),
    );
    let mut query = sqlx::query_as::<_, (String, i64)>(&sql)
        .bind(fmt)
        .bind(kind)
        .bind(window.from)
        .bind(window.to);
    if let Some(runs) = runs_of(&window) {
        query = query.bind(runs);
    }
    Ok(query.fetch_all(db).await?)
}

async fn run_starts(
    db: &sqlx::SqlitePool,
    fmt: Option<&str>,
    window: EventWindow<'_>,
) -> Result<Vec<RunStart>> {
    let completed = completed_only_sql(window.completed_only, "e");
    let sessions = sessions_sql(window.sessions, "e");
    let runs = runs_sql(&window, "e");
    let bucket = if fmt.is_some() {
        "strftime(?, e.ts)"
    } else {
        "NULL"
    };
    let sql = format!(
        "SELECT e.run_id, e.ts, {bucket} AS bucket, e.payload \
         FROM events e WHERE e.kind = 'run_started' AND e.ts >= ? AND e.ts < ? \
           {completed}{sessions}{runs} \
         ORDER BY e.ts"
    );
    let mut query = sqlx::query_as::<_, (String, String, Option<String>, Option<String>)>(&sql);
    if let Some(fmt) = fmt {
        query = query.bind(fmt);
    }
    query = query.bind(window.from).bind(window.to);
    if let Some(runs) = runs_of(&window) {
        query = query.bind(runs);
    }
    let rows = query.fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .map(|(run_id, ts, bucket, payload)| RunStart {
            run_id,
            ts,
            bucket,
            payload: payload_of(payload.as_deref()),
        })
        .collect())
}

async fn node_starts(
    db: &sqlx::SqlitePool,
    fmt: &str,
    window: EventWindow<'_>,
) -> Result<Vec<NodeStart>> {
    type Row = (
        String,
        String,
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<i64>,
        Option<String>,
    );
    let sql = format!(
        "SELECT strftime(?, cohort.ts), cohort.ts, cohort.run_id, cohort.payload, event.id, \
                event.node_id, event.iter, event.payload \
         FROM events cohort \
         JOIN events event ON event.run_id = cohort.run_id AND event.kind = 'node_started' \
         WHERE cohort.kind = 'run_started' AND cohort.ts >= ? AND cohort.ts < ?{}{}{} \
         ORDER BY cohort.ts, event.id",
        completed_only_sql(window.completed_only, "cohort"),
        sessions_sql(window.sessions, "cohort"),
        runs_sql(&window, "cohort"),
    );
    let mut query = sqlx::query_as::<_, Row>(&sql)
        .bind(fmt)
        .bind(window.from)
        .bind(window.to);
    if let Some(runs) = runs_of(&window) {
        query = query.bind(runs);
    }
    let rows = query.fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .map(
            |(bucket, run_ts, run_id, run_payload, event_id, node_id, iter, payload)| NodeStart {
                bucket,
                run_id,
                run_ts,
                run_payload: payload_of(run_payload.as_deref()),
                event_id,
                node_id,
                iter,
                payload: payload_of(payload.as_deref()),
            },
        )
        .collect())
}

async fn nodes_started_under(
    db: &sqlx::SqlitePool,
    pipeline: &str,
    unknown: &str,
) -> Result<BTreeSet<String>> {
    let sql = format!(
        "SELECT DISTINCT ns.node_id FROM events ns \
         JOIN events rs ON rs.run_id = ns.run_id AND rs.kind = 'run_started' \
         WHERE ns.kind = 'node_started' AND ns.node_id IS NOT NULL \
           AND COALESCE(json_extract(rs.payload, '$.pipeline_id'), \
                        json_extract(rs.payload, '$.pipeline_name'), ?) = ?{}",
        sessions_sql(Sessions::Hidden, "rs"),
    );
    let rows: Vec<(String,)> = sqlx::query_as(&sql)
        .bind(unknown)
        .bind(pipeline)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

async fn latest_run_start(
    db: &sqlx::SqlitePool,
    pipeline: &str,
    unknown: &str,
) -> Result<Option<serde_json::Value>> {
    let sql = format!(
        "SELECT e.payload FROM events e WHERE e.kind = 'run_started' \
           AND COALESCE(json_extract(e.payload, '$.pipeline_id'), \
                        json_extract(e.payload, '$.pipeline_name'), ?) = ?{} \
         ORDER BY e.ts DESC LIMIT 1",
        sessions_sql(Sessions::Hidden, "e"),
    );
    let payload: Option<(Option<String>,)> = sqlx::query_as(&sql)
        .bind(unknown)
        .bind(pipeline)
        .fetch_optional(db)
        .await?;
    Ok(payload
        .map(|(text,)| payload_of(text.as_deref()))
        .filter(|payload| !payload.is_null()))
}

async fn child_run_starts(db: &sqlx::SqlitePool) -> Result<Vec<RunStart>> {
    let sql = format!(
        "SELECT e.run_id, e.ts, e.payload FROM events e \
         WHERE e.kind = 'run_started' \
           AND json_extract(e.payload, '$.parent_run_id') IS NOT NULL \
           AND EXISTS (SELECT 1 FROM events p WHERE p.kind = 'run_started' \
                       AND p.run_id = json_extract(e.payload, '$.parent_run_id'){}){} \
         ORDER BY e.ts, e.id",
        sessions_sql(Sessions::Hidden, "p"),
        sessions_sql(Sessions::Hidden, "e"),
    );
    let rows = sqlx::query_as::<_, (String, String, Option<String>)>(&sql)
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(run_id, ts, payload)| RunStart {
            run_id,
            ts,
            bucket: None,
            payload: payload_of(payload.as_deref()),
        })
        .collect())
}

async fn run_projects(db: &sqlx::SqlitePool) -> Result<Vec<RunProject>> {
    let sql = format!(
        "SELECT e.run_id, json_extract(e.payload, '$.project_id'), \
                json_extract(e.payload, '$.{SESSION}.extension'), \
                json_extract(e.payload, '$.{SESSION}.open.key') \
         FROM events e WHERE e.kind = 'run_started' ORDER BY e.ts, e.id"
    );
    let rows = sqlx::query_as::<_, (String, Option<String>, Option<String>, Option<String>)>(&sql)
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(run_id, project_id, extension, key)| {
            let project_id = project_id.filter(|id| !id.is_empty());
            let session = extension.map(|extension| {
                let name = session_run_session_name(&run_id);
                let key = key.unwrap_or_default();
                HostedTarget::new(&name, &extension, &key, project_id.as_deref())
            });
            RunProject {
                run_id,
                project_id,
                session,
            }
        })
        .collect())
}

impl EventWindows for SqliteEventStore {
    fn count_by_period<'a>(
        &'a self,
        kind: &'a str,
        bucket_format: &'a str,
        window: EventWindow<'a>,
    ) -> BoxFuture<'a, Result<Vec<(String, i64)>>> {
        Box::pin(count_by_period(self.pool(), kind, bucket_format, window))
    }

    fn run_starts<'a>(
        &'a self,
        bucket_format: Option<&'a str>,
        window: EventWindow<'a>,
    ) -> BoxFuture<'a, Result<Vec<RunStart>>> {
        Box::pin(run_starts(self.pool(), bucket_format, window))
    }

    fn node_starts<'a>(
        &'a self,
        bucket_format: &'a str,
        window: EventWindow<'a>,
    ) -> BoxFuture<'a, Result<Vec<NodeStart>>> {
        Box::pin(node_starts(self.pool(), bucket_format, window))
    }

    fn nodes_started_under<'a>(
        &'a self,
        pipeline: &'a str,
        unknown: &'a str,
    ) -> BoxFuture<'a, Result<BTreeSet<String>>> {
        Box::pin(nodes_started_under(self.pool(), pipeline, unknown))
    }

    fn latest_run_start<'a>(
        &'a self,
        pipeline: &'a str,
        unknown: &'a str,
    ) -> BoxFuture<'a, Result<Option<serde_json::Value>>> {
        Box::pin(latest_run_start(self.pool(), pipeline, unknown))
    }

    fn child_run_starts(&self) -> BoxFuture<'_, Result<Vec<RunStart>>> {
        Box::pin(child_run_starts(self.pool()))
    }

    fn run_projects(&self) -> BoxFuture<'_, Result<Vec<RunProject>>> {
        Box::pin(run_projects(self.pool()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::sqlite_event_store::init;

    async fn store() -> SqliteEventStore {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        init(&db).await.unwrap();
        SqliteEventStore::new(db)
    }

    async fn insert(
        store: &SqliteEventStore,
        run: &str,
        ts: &str,
        kind: &str,
        node: Option<&str>,
        payload: serde_json::Value,
    ) {
        sqlx::query(
            "INSERT INTO events (run_id, ts, kind, node_id, iter, payload) \
             VALUES (?, ?, ?, ?, 1, ?)",
        )
        .bind(run)
        .bind(ts)
        .bind(kind)
        .bind(node)
        .bind(payload.to_string())
        .execute(store.pool())
        .await
        .unwrap();
    }

    fn window(completed_only: bool) -> EventWindow<'static> {
        EventWindow {
            from: "2026-07-15T00:00:00Z",
            to: "2026-07-17T00:00:00Z",
            completed_only,
            runs: None,
            sessions: Sessions::Hidden,
        }
    }

    async fn seeded() -> SqliteEventStore {
        let store = store().await;
        let p1 = serde_json::json!({ "pipeline_id": "p1", "pipeline_name": "One" });
        let named = serde_json::json!({ "pipeline_name": "Named" });
        insert(
            &store,
            "r1",
            "2026-07-15T09:00:00Z",
            "run_started",
            None,
            p1,
        )
        .await;
        insert(
            &store,
            "r1",
            "2026-07-15T09:01:00Z",
            "node_started",
            Some("a"),
            serde_json::json!({}),
        )
        .await;
        insert(
            &store,
            "r1",
            "2026-07-15T10:00:00Z",
            "run_completed",
            None,
            serde_json::json!({}),
        )
        .await;
        insert(
            &store,
            "r2",
            "2026-07-16T09:00:00Z",
            "run_started",
            None,
            named,
        )
        .await;
        insert(
            &store,
            "r2",
            "2026-07-16T09:01:00Z",
            "node_started",
            Some("b"),
            serde_json::json!({}),
        )
        .await;
        insert(
            &store,
            "r2",
            "2026-07-16T09:02:00Z",
            "run_failed",
            None,
            serde_json::json!({}),
        )
        .await;
        insert(
            &store,
            "r3",
            "2026-07-18T09:00:00Z",
            "run_started",
            None,
            serde_json::json!({}),
        )
        .await;
        insert(
            &store,
            "r3",
            "2026-07-18T09:01:00Z",
            "node_started",
            Some("c"),
            serde_json::json!({}),
        )
        .await;
        store
    }

    #[tokio::test]
    async fn a_window_counts_per_period_and_narrows_to_the_completed_runs() {
        let store = seeded().await;
        let all = store
            .count_by_period("run_started", "%Y-%m-%d", window(false))
            .await
            .unwrap();
        assert_eq!(
            all,
            vec![("2026-07-15".to_string(), 1), ("2026-07-16".to_string(), 1)]
        );
        let completed = store
            .count_by_period("run_started", "%Y-%m-%d", window(true))
            .await
            .unwrap();
        assert_eq!(completed, vec![("2026-07-15".to_string(), 1)]);
    }

    #[tokio::test]
    async fn the_cohort_and_its_node_starts_are_the_runs_started_in_the_window() {
        let store = seeded().await;
        let starts = store
            .run_starts(Some("%Y-%m"), window(false))
            .await
            .unwrap();
        assert_eq!(
            starts.iter().map(|s| s.run_id.as_str()).collect::<Vec<_>>(),
            ["r1", "r2"]
        );
        assert_eq!(starts[0].bucket.as_deref(), Some("2026-07"));
        assert_eq!(starts[0].payload["pipeline_id"], "p1");
        let bare = store.run_starts(None, window(true)).await.unwrap();
        assert_eq!(bare.len(), 1);
        assert_eq!(bare[0].bucket, None);

        let nodes = store.node_starts("%Y-%m-%d", window(false)).await.unwrap();
        assert_eq!(
            nodes
                .iter()
                .map(|n| (n.run_id.as_str(), n.node_id.as_deref()))
                .collect::<Vec<_>>(),
            [("r1", Some("a")), ("r2", Some("b"))]
        );
        assert_eq!(nodes[1].run_payload["pipeline_name"], "Named");
    }

    #[tokio::test]
    async fn a_window_narrows_to_the_runs_it_names() {
        let store = seeded().await;
        let only_r2: BTreeSet<String> = ["r2".to_string()].into();
        let narrowed = EventWindow {
            runs: Some(&only_r2),
            ..window(false)
        };
        assert_eq!(
            store
                .count_by_period("run_started", "%Y-%m-%d", narrowed)
                .await
                .unwrap(),
            vec![("2026-07-16".to_string(), 1)]
        );
        let starts = store.run_starts(Some("%Y-%m"), narrowed).await.unwrap();
        assert_eq!(
            starts.iter().map(|s| s.run_id.as_str()).collect::<Vec<_>>(),
            ["r2"]
        );
        let bare = store.run_starts(None, narrowed).await.unwrap();
        assert_eq!(bare.len(), 1);
        let nodes = store.node_starts("%Y-%m-%d", narrowed).await.unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].run_id, "r2");

        let none = BTreeSet::new();
        let empty = EventWindow {
            runs: Some(&none),
            ..window(false)
        };
        assert!(store
            .count_by_period("run_failed", "%Y-%m-%d", empty)
            .await
            .unwrap()
            .is_empty());
        assert!(store.run_starts(None, empty).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn every_run_is_listed_with_the_project_of_its_launch() {
        let store = store().await;
        insert(
            &store,
            "r1",
            "2026-07-15T09:00:00Z",
            "run_started",
            None,
            serde_json::json!({ "project_id": "p1" }),
        )
        .await;
        insert(
            &store,
            "r2",
            "2026-07-16T09:00:00Z",
            "run_started",
            None,
            serde_json::json!({ "project_id": null }),
        )
        .await;
        insert(
            &store,
            "r1",
            "2026-07-16T10:00:00Z",
            "run_completed",
            None,
            serde_json::json!({}),
        )
        .await;
        assert_eq!(
            store.run_projects().await.unwrap(),
            vec![
                RunProject {
                    run_id: "r1".into(),
                    project_id: Some("p1".into()),
                    session: None,
                },
                RunProject {
                    run_id: "r2".into(),
                    project_id: None,
                    session: None,
                },
            ]
        );
    }

    #[tokio::test]
    async fn a_pipelines_history_reads_by_id_then_name_then_the_unknown_key() {
        let store = seeded().await;
        let under = |pipeline: &'static str| {
            let store = &store;
            async move {
                store
                    .nodes_started_under(pipeline, "(unknown)")
                    .await
                    .unwrap()
            }
        };
        assert_eq!(under("p1").await, BTreeSet::from(["a".to_string()]));
        assert_eq!(under("Named").await, BTreeSet::from(["b".to_string()]));
        assert_eq!(under("(unknown)").await, BTreeSet::from(["c".to_string()]));
        let latest = store.latest_run_start("p1", "(unknown)").await.unwrap();
        assert_eq!(latest.unwrap()["pipeline_name"], "One");
        assert_eq!(
            store.latest_run_start("nope", "(unknown)").await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn the_child_runs_are_the_runs_whose_parent_the_log_still_holds() {
        let store = seeded().await;
        let child =
            |parent: &str| serde_json::json!({ "pipeline_name": "Kid", "parent_run_id": parent });
        // Out of every window: a child is reached whatever its own start.
        insert(
            &store,
            "c1",
            "2026-08-01T09:00:00Z",
            "run_started",
            None,
            child("r1"),
        )
        .await;
        insert(
            &store,
            "c2",
            "2026-07-15T09:30:00Z",
            "run_started",
            None,
            child("c1"),
        )
        .await;
        // Its parent was forgotten: no `run_started` left, it is a root again.
        insert(
            &store,
            "orphan",
            "2026-07-15T09:40:00Z",
            "run_started",
            None,
            child("gone"),
        )
        .await;

        let children = store.child_run_starts().await.unwrap();
        assert_eq!(
            children
                .iter()
                .map(|s| s.run_id.as_str())
                .collect::<Vec<_>>(),
            ["c2", "c1"]
        );
        assert_eq!(children[1].payload["parent_run_id"], "r1");
        assert_eq!(children[1].ts, "2026-08-01T09:00:00Z");
        assert_eq!(children[1].bucket, None);
    }

    #[tokio::test]
    async fn a_window_counts_the_sessions_only_when_asked() {
        let store = seeded().await;
        let at = "2026-07-16T11:00:00Z";
        // A session that would read as the Pipeline « One », and the Run its
        // agent launched.
        let opened = serde_json::json!({ "pipeline_name": "p1", "session": { "extension": "x" } });
        insert(&store, "s1", at, "run_started", None, opened).await;
        let none = serde_json::json!({});
        insert(&store, "s1", at, "node_started", Some("agent"), none).await;
        let launched = serde_json::json!({ "pipeline_name": "Kid", "parent_run_id": "s1" });
        insert(&store, "kid", at, "run_started", None, launched).await;

        let started = |sessions| {
            let store = &store;
            async move {
                let window = EventWindow {
                    sessions,
                    ..window(false)
                };
                let starts = store.run_starts(None, window).await.unwrap();
                let nodes = store.node_starts("%Y", window).await.unwrap();
                let counts = store.count_by_period("node_started", "%Y", window).await;
                let counted = counts.unwrap().first().map_or(0, |(_, n)| *n);
                assert_eq!(nodes.len() as i64, counted);
                let mut ids: Vec<String> = starts.into_iter().map(|s| s.run_id).collect();
                ids.sort();
                (ids.join(" "), counted)
            }
        };
        assert_eq!(started(Sessions::Hidden).await, ("kid r1 r2".into(), 2));
        assert_eq!(started(Sessions::Shown).await, ("kid r1 r2 s1".into(), 3));
        assert_eq!(started(Sessions::Only).await, ("s1".into(), 1));

        let under = store.nodes_started_under("p1", "?").await.unwrap();
        assert_eq!(under, BTreeSet::from(["a".to_string()]));
        let latest = store.latest_run_start("p1", "?").await.unwrap();
        assert_eq!(latest.unwrap()["pipeline_name"], "One");
        assert!(store.child_run_starts().await.unwrap().is_empty());
        let projects = store.run_projects().await.unwrap();
        let sessions: Vec<_> = projects.iter().filter(|r| r.session.is_some()).collect();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].run_id, "s1");
    }

    #[tokio::test]
    async fn init_installs_the_idempotent_session_cohort_join_index() {
        let store = store().await;
        init(store.pool()).await.unwrap();
        let columns = sqlx::query_scalar::<_, String>(
            "SELECT name FROM pragma_index_info('idx_events_run_kind_id') ORDER BY seqno",
        )
        .fetch_all(store.pool())
        .await
        .unwrap();
        assert_eq!(columns, vec!["run_id", "kind", "id"]);
    }
}
