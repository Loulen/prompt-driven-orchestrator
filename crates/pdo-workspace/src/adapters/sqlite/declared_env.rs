//! Persistence for the declared variables: one JSON document per (scope, scope
//! id) — the instance, a Projet, a Run. Secret values included: this table is
//! the only place they live, and no read of the API returns them.

use sqlx::{Row, SqlitePool};

use crate::application::ports::{BoxFuture, DeclaredEnvRepository, StorageError, StoreResult};
use crate::domain::declared_env::{DeclaredVar, EnvOwner};

pub(super) async fn init_declared_env(db: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS declared_env (
            scope TEXT NOT NULL,
            scope_id TEXT NOT NULL,
            vars_json TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            PRIMARY KEY (scope, scope_id)
        )",
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The layer stored for `owner`, empty when none is (or it does not parse).
pub async fn load_declared_env(
    db: &SqlitePool,
    owner: &EnvOwner,
) -> Result<Vec<DeclaredVar>, sqlx::Error> {
    let (scope, scope_id) = owner.key();
    let row = sqlx::query("SELECT vars_json FROM declared_env WHERE scope = ? AND scope_id = ?")
        .bind(scope)
        .bind(scope_id)
        .fetch_optional(db)
        .await?;
    Ok(row
        .and_then(|row| serde_json::from_str(&row.get::<String, _>("vars_json")).ok())
        .unwrap_or_default())
}

pub async fn save_declared_env(
    db: &SqlitePool,
    owner: &EnvOwner,
    vars: &[DeclaredVar],
) -> Result<(), sqlx::Error> {
    let (scope, scope_id) = owner.key();
    let json = serde_json::to_string(vars).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "INSERT INTO declared_env (scope, scope_id, vars_json, updated_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(scope, scope_id) DO UPDATE SET
           vars_json = excluded.vars_json, updated_at = excluded.updated_at",
    )
    .bind(scope)
    .bind(scope_id)
    .bind(json)
    .bind(pdo_kernel::clock::now_iso())
    .execute(db)
    .await?;
    Ok(())
}

/// The [`DeclaredEnvRepository`] over the daemon's SQLite database.
#[derive(Clone)]
pub struct SqliteDeclaredEnv {
    db: SqlitePool,
}

impl SqliteDeclaredEnv {
    pub fn new(db: SqlitePool) -> Self {
        Self { db }
    }
}

impl DeclaredEnvRepository for SqliteDeclaredEnv {
    fn load<'a>(&'a self, owner: &'a EnvOwner) -> BoxFuture<'a, StoreResult<Vec<DeclaredVar>>> {
        Box::pin(async move {
            load_declared_env(&self.db, owner)
                .await
                .map_err(|e| StorageError(e.to_string()))
        })
    }

    fn save<'a>(
        &'a self,
        owner: &'a EnvOwner,
        vars: &'a [DeclaredVar],
    ) -> BoxFuture<'a, StoreResult<()>> {
        Box::pin(async move {
            save_declared_env(&self.db, owner, vars)
                .await
                .map_err(|e| StorageError(e.to_string()))
        })
    }
}
