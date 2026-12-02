//! The Défaut d'un Acteur over SQLite (`actor_agent_defaults`): one row per
//! Actor that chose one, keyed by the Actor's JSON like its Apparence.

use pdo_kernel::Actor;
use sqlx::{Row, SqlitePool};

fn key(actor: &Actor) -> String {
    serde_json::to_string(actor).unwrap_or_else(|_| actor.kind().to_string())
}

/// The id of the profile `actor` chose; `None` while it chose none.
pub async fn get(db: &SqlitePool, actor: &Actor) -> Result<Option<String>, sqlx::Error> {
    let row = sqlx::query("SELECT profile_id FROM actor_agent_defaults WHERE actor = ?")
        .bind(key(actor))
        .fetch_optional(db)
        .await?;
    Ok(row.map(|row| row.get::<String, _>("profile_id")))
}

/// Replace `actor`'s choice; `None` removes it.
pub async fn put(
    db: &SqlitePool,
    actor: &Actor,
    profile_id: Option<&str>,
) -> Result<(), sqlx::Error> {
    match profile_id {
        Some(profile_id) => {
            sqlx::query(
                "INSERT INTO actor_agent_defaults (actor, profile_id, updated_at) VALUES (?, ?, ?) \
                 ON CONFLICT(actor) DO UPDATE SET profile_id = excluded.profile_id, updated_at = excluded.updated_at",
            )
            .bind(key(actor))
            .bind(profile_id)
            .bind(pdo_kernel::clock::now_iso())
            .execute(db)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM actor_agent_defaults WHERE actor = ?")
                .bind(key(actor))
                .execute(db)
                .await?;
        }
    }
    Ok(())
}

/// How many Actors chose the profile `profile_id`.
pub async fn naming(db: &SqlitePool, profile_id: &str) -> Result<usize, sqlx::Error> {
    let row = sqlx::query("SELECT COUNT(*) AS n FROM actor_agent_defaults WHERE profile_id = ?")
        .bind(profile_id)
        .fetch_one(db)
        .await?;
    Ok(row.get::<i64, _>("n") as usize)
}
