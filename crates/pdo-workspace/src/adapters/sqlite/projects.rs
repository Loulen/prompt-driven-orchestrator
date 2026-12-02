//! Persistence for Projets (ADR-0046): the `projects` and `project_members`
//! tables, and `deleted_projects` for what stays of a deleted one (CORE-96).
//! A row exists only once a human names a group.

use sqlx::{Row, SqlitePool};

use crate::application::ports::{BoxFuture, ProjectRepository, StorageError, StoreResult};
use crate::domain::launch_defaults::IncludedRepo;
use crate::domain::project::{project_id, DeletedProject, MemberBranch, Project, StoredSetting};

/// A new Projet id, stamped with the current UTC time.
pub fn generate_project_id() -> String {
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    project_id(&ts, &uuid::Uuid::new_v4().to_string())
}

fn stored(text: Option<String>) -> Option<StoredSetting> {
    text.filter(|s| !s.trim().is_empty()).map(StoredSetting)
}

fn row_to_project(row: &sqlx::sqlite::SqliteRow, members: Members) -> Project {
    let Members {
        members,
        included,
        source_branches,
    } = members;
    Project {
        id: row.get("id"),
        name: row.get("name"),
        harness: row
            .get::<Option<String>, _>("harness")
            .filter(|s| !s.is_empty()),
        auto_fail: row.get::<Option<i64>, _>("auto_fail").map(|v| v != 0),
        agent_choice: stored(row.get::<Option<String>, _>("agent_choice")),
        skills: stored(row.try_get::<Option<String>, _>("skills").unwrap_or(None)),
        members,
        primary_repo: row
            .try_get::<Option<String>, _>("primary_repo")
            .unwrap_or(None)
            .filter(|s| !s.is_empty()),
        included,
        source_branches,
        attributes: Default::default(),
    }
}

/// The members of a Projet in attach order, and those included by default.
struct Members {
    members: Vec<String>,
    included: Vec<IncludedRepo>,
    source_branches: Vec<MemberBranch>,
}

/// The stored form of an inclusion: `NULL` (not included), `rw`, `ro`.
fn inclusion_text(read_only: Option<bool>) -> Option<&'static str> {
    read_only.map(|ro| if ro { "ro" } else { "rw" })
}

async fn members_of(db: &SqlitePool, project_id: &str) -> Result<Members, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT path, included, source_branch FROM project_members WHERE project_id = ? \
         ORDER BY rowid ASC",
    )
    .bind(project_id)
    .fetch_all(db)
    .await?;
    let mut members = Members {
        members: Vec::with_capacity(rows.len()),
        included: Vec::new(),
        source_branches: Vec::new(),
    };
    for row in &rows {
        let path: String = row.get("path");
        let included: Option<String> = row.get("included");
        if let Some(mode @ ("rw" | "ro")) = included.as_deref() {
            members.included.push(IncludedRepo {
                path: path.clone(),
                read_only: mode == "ro",
            });
        }
        let branch: Option<String> = row.get("source_branch");
        if let Some(branch) = branch.filter(|b| !b.trim().is_empty()) {
            members.source_branches.push(MemberBranch {
                path: path.clone(),
                branch,
            });
        }
        members.members.push(path);
    }
    Ok(members)
}

async fn set_source_branch(
    db: &SqlitePool,
    project_id: &str,
    path: &str,
    branch: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE project_members SET source_branch = ? WHERE project_id = ? AND path = ?")
        .bind(branch)
        .bind(project_id)
        .bind(path)
        .execute(db)
        .await?;
    Ok(())
}

async fn set_inclusion(
    db: &SqlitePool,
    project_id: &str,
    path: &str,
    read_only: Option<bool>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE project_members SET included = ? WHERE project_id = ? AND path = ?")
        .bind(inclusion_text(read_only))
        .bind(project_id)
        .bind(path)
        .execute(db)
        .await?;
    Ok(())
}

/// Materialisation on naming (ADR-0046): the only path that creates a
/// `projects` row from a bare name.
pub async fn create(db: &SqlitePool, name: &str) -> Result<Project, sqlx::Error> {
    let id = generate_project_id();
    let now = pdo_kernel::clock::now_iso();
    sqlx::query("INSERT INTO projects (id, name, harness, created_at) VALUES (?, ?, NULL, ?)")
        .bind(&id)
        .bind(name)
        .bind(&now)
        .execute(db)
        .await?;
    Ok(Project::named(id, name))
}

/// Every Projet, newest first.
pub async fn list(db: &SqlitePool) -> Result<Vec<Project>, sqlx::Error> {
    let rows = sqlx::query("SELECT * FROM projects ORDER BY created_at DESC")
        .fetch_all(db)
        .await?;
    let mut projects = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: String = row.get("id");
        let members = members_of(db, &id).await?;
        projects.push(row_to_project(row, members));
    }
    Ok(projects)
}

pub async fn get(db: &SqlitePool, id: &str) -> Result<Option<Project>, sqlx::Error> {
    let row = sqlx::query("SELECT * FROM projects WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?;
    match row {
        Some(row) => {
            let members = members_of(db, id).await?;
            Ok(Some(row_to_project(&row, members)))
        }
        None => Ok(None),
    }
}

/// The Projets `path` is a member of, compared **verbatim** (ADR-0033), in the
/// order it joined them.
pub async fn containing(db: &SqlitePool, path: &str) -> Result<Vec<Project>, sqlx::Error> {
    let rows =
        sqlx::query("SELECT project_id FROM project_members WHERE path = ? ORDER BY rowid ASC")
            .bind(path)
            .fetch_all(db)
            .await?;
    let mut projects = Vec::with_capacity(rows.len());
    for row in &rows {
        if let Some(project) = get(db, &row.get::<String, _>("project_id")).await? {
            projects.push(project);
        }
    }
    Ok(projects)
}

/// The Projet the rule before ADR-0087 gave a Run working in `path`: the one
/// `path` joined first, when memberships were still one per path. Read by the
/// one migration that records that Projet on the existing Runs.
pub async fn first_project_containing(
    db: &SqlitePool,
    path: &str,
) -> Result<Option<String>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT project_id FROM project_members WHERE path = ? ORDER BY rowid ASC LIMIT 1",
    )
    .bind(path)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|row| row.get::<String, _>("project_id")))
}

/// Set one column of a Projet. `sql` is one of the `UPDATE` literals below.
async fn set_column<'q, T>(
    db: &SqlitePool,
    sql: &'static str,
    id: &'q str,
    value: T,
) -> Result<(), sqlx::Error>
where
    T: 'q + sqlx::Encode<'q, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite> + Send,
{
    sqlx::query(sql).bind(value).bind(id).execute(db).await?;
    Ok(())
}

const SET_NAME: &str = "UPDATE projects SET name = ? WHERE id = ?";
const SET_HARNESS: &str = "UPDATE projects SET harness = ? WHERE id = ?";
const SET_AUTO_FAIL: &str = "UPDATE projects SET auto_fail = ? WHERE id = ?";
const SET_AGENT_CHOICE: &str = "UPDATE projects SET agent_choice = ? WHERE id = ?";
const SET_SKILLS: &str = "UPDATE projects SET skills = ? WHERE id = ?";
const SET_PRIMARY_REPO: &str = "UPDATE projects SET primary_repo = ? WHERE id = ?";

async fn add_member(db: &SqlitePool, project_id: &str, path: &str) -> Result<(), sqlx::Error> {
    let now = pdo_kernel::clock::now_iso();
    sqlx::query("INSERT INTO project_members (path, project_id, created_at) VALUES (?, ?, ?)")
        .bind(path)
        .bind(project_id)
        .bind(&now)
        .execute(db)
        .await?;
    Ok(())
}

async fn delete(db: &SqlitePool, id: &str) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query(
        "INSERT OR REPLACE INTO deleted_projects (id, name, deleted_at)
         SELECT id, name, ? FROM projects WHERE id = ?",
    )
    .bind(pdo_kernel::clock::now_iso())
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM project_members WHERE project_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let res = sqlx::query("DELETE FROM projects WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(res.rows_affected() > 0)
}

async fn deleted(db: &SqlitePool) -> Result<Vec<DeletedProject>, sqlx::Error> {
    let rows =
        sqlx::query("SELECT id, name FROM deleted_projects ORDER BY deleted_at DESC, rowid DESC")
            .fetch_all(db)
            .await?;
    Ok(rows
        .iter()
        .map(|row| DeletedProject {
            id: row.get("id"),
            name: row.get("name"),
        })
        .collect())
}

fn store<T>(result: Result<T, sqlx::Error>) -> StoreResult<T> {
    result.map_err(|e| StorageError(e.to_string()))
}

/// The [`ProjectRepository`] over the daemon's SQLite database.
#[derive(Clone)]
pub struct SqliteProjects {
    db: SqlitePool,
}

impl SqliteProjects {
    pub fn new(db: SqlitePool) -> Self {
        Self { db }
    }
}

impl ProjectRepository for SqliteProjects {
    fn list(&self) -> BoxFuture<'_, StoreResult<Vec<Project>>> {
        Box::pin(async move { store(list(&self.db).await) })
    }
    fn get<'a>(&'a self, id: &'a str) -> BoxFuture<'a, StoreResult<Option<Project>>> {
        Box::pin(async move { store(get(&self.db, id).await) })
    }
    fn containing<'a>(&'a self, path: &'a str) -> BoxFuture<'a, StoreResult<Vec<Project>>> {
        Box::pin(async move { store(containing(&self.db, path).await) })
    }
    fn create<'a>(&'a self, name: &'a str) -> BoxFuture<'a, StoreResult<Project>> {
        Box::pin(async move { store(create(&self.db, name).await) })
    }
    fn rename<'a>(&'a self, id: &'a str, name: &'a str) -> BoxFuture<'a, StoreResult<()>> {
        Box::pin(async move { store(set_column(&self.db, SET_NAME, id, name).await) })
    }
    fn set_harness<'a>(
        &'a self,
        id: &'a str,
        harness: Option<&'a str>,
    ) -> BoxFuture<'a, StoreResult<()>> {
        Box::pin(async move { store(set_column(&self.db, SET_HARNESS, id, harness).await) })
    }
    fn set_auto_fail<'a>(
        &'a self,
        id: &'a str,
        auto_fail: Option<bool>,
    ) -> BoxFuture<'a, StoreResult<()>> {
        // `NULL` is "states none", distinct from a stored `false`.
        let stored: Option<i64> = auto_fail.map(i64::from);
        Box::pin(async move { store(set_column(&self.db, SET_AUTO_FAIL, id, stored).await) })
    }
    fn set_agent_choice<'a>(
        &'a self,
        id: &'a str,
        choice: Option<StoredSetting>,
    ) -> BoxFuture<'a, StoreResult<()>> {
        let text = choice.map(|c| c.0);
        Box::pin(async move { store(set_column(&self.db, SET_AGENT_CHOICE, id, text).await) })
    }
    fn set_skills<'a>(
        &'a self,
        id: &'a str,
        skills: Option<StoredSetting>,
    ) -> BoxFuture<'a, StoreResult<()>> {
        let text = skills.map(|s| s.0);
        Box::pin(async move { store(set_column(&self.db, SET_SKILLS, id, text).await) })
    }
    fn set_primary_repo<'a>(
        &'a self,
        id: &'a str,
        repo: Option<&'a str>,
    ) -> BoxFuture<'a, StoreResult<()>> {
        Box::pin(async move { store(set_column(&self.db, SET_PRIMARY_REPO, id, repo).await) })
    }
    fn set_inclusion<'a>(
        &'a self,
        id: &'a str,
        path: &'a str,
        read_only: Option<bool>,
    ) -> BoxFuture<'a, StoreResult<()>> {
        Box::pin(async move { store(set_inclusion(&self.db, id, path, read_only).await) })
    }
    fn set_source_branch<'a>(
        &'a self,
        id: &'a str,
        path: &'a str,
        branch: Option<&'a str>,
    ) -> BoxFuture<'a, StoreResult<()>> {
        Box::pin(async move { store(set_source_branch(&self.db, id, path, branch).await) })
    }
    fn add_member<'a>(&'a self, id: &'a str, path: &'a str) -> BoxFuture<'a, StoreResult<()>> {
        Box::pin(async move { store(add_member(&self.db, id, path).await) })
    }
    fn remove_member<'a>(&'a self, id: &'a str, path: &'a str) -> BoxFuture<'a, StoreResult<()>> {
        Box::pin(async move {
            store(
                sqlx::query("DELETE FROM project_members WHERE project_id = ? AND path = ?")
                    .bind(id)
                    .bind(path)
                    .execute(&self.db)
                    .await
                    .map(|_| ()),
            )
        })
    }
    fn delete<'a>(&'a self, id: &'a str) -> BoxFuture<'a, StoreResult<bool>> {
        Box::pin(async move { store(delete(&self.db, id).await) })
    }

    fn deleted(&self) -> BoxFuture<'_, StoreResult<Vec<DeletedProject>>> {
        Box::pin(async move { store(deleted(&self.db).await) })
    }
}
