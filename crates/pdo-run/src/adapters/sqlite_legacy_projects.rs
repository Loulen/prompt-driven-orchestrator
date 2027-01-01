//! The Projet of the Runs written before it was recorded in their log.

use anyhow::{Context, Result};

/// ADR-0087's one migration of the existing Runs: each `run_started` written
/// before the Projet was recorded (no `project_id` key) receives the Projet
/// the rule before ADR-0087 gave it — `legacy_project` of its primary
/// repository (the daemon's repo root when it names none), or of another
/// spelling of it — else `null` (no Projet). Idempotent: a `run_started`
/// carrying the key, `null` included, is never touched again, so a later
/// change of the members moves no Run. How many Runs it recorded. A damaged
/// payload is left as it is: it must not keep the daemon from starting.
///
/// Runs at boot, before the Résumés are checked: the caller rebuilds them when
/// it recorded any.
pub async fn record_legacy_projects<F, Fut>(
    db: &sqlx::SqlitePool,
    repo_root: &std::path::Path,
    legacy_project: F,
) -> Result<usize>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<Option<String>>>,
{
    let starts: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT id, json_extract(payload, '$.target_repo') FROM events \
         WHERE kind = 'run_started' AND json_valid(payload) \
           AND json_type(CASE WHEN json_valid(payload) THEN payload END, '$.project_id') IS NULL",
    )
    .fetch_all(db)
    .await
    .context("failed to read the runs without a recorded project")?;
    if starts.is_empty() {
        return Ok(0);
    }
    let mut recorded = Vec::with_capacity(starts.len());
    for (id, target_repo) in &starts {
        let repo = target_repo
            .clone()
            .unwrap_or_else(|| repo_root.to_string_lossy().into_owned());
        let mut project = None;
        for spelling in pdo_kernel::repository_path::member_spellings(&repo) {
            if let Some(found) = legacy_project(spelling).await? {
                project = Some(found);
                break;
            }
        }
        recorded.push((*id, project));
    }
    let mut tx = db.begin().await?;
    for (id, project) in &recorded {
        sqlx::query(
            "UPDATE events SET payload = json_set(payload, '$.project_id', ?) WHERE id = ?",
        )
        .bind(project)
        .bind(id)
        .execute(&mut *tx)
        .await
        .context("failed to record the project of a run")?;
    }
    tx.commit()
        .await
        .context("failed to commit the projects of the runs")?;
    Ok(recorded.len())
}
