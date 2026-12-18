//! `pdo.db`'s journal: WAL with `synchronous=NORMAL`, so a read never waits
//! for a write, an existing base converts at its first open, and the previous
//! binary still reads it.

use std::path::Path;
use std::time::Duration;

use sqlx::{Connection, SqliteConnection};

use super::{connect_options, open};

async fn pragma(db: &sqlx::SqlitePool, name: &str) -> String {
    let row: (String,) = sqlx::query_as(&format!("SELECT CAST({name} AS TEXT) FROM pragma_{name}"))
        .fetch_one(db)
        .await
        .unwrap();
    row.0
}

#[tokio::test]
async fn a_fresh_base_opens_in_wal_with_synchronous_normal() {
    let root = tempfile::tempdir().unwrap();

    let (db, _) = open(root.path()).await.unwrap();

    assert_eq!(pragma(&db, "journal_mode").await, "wal");
    // 1 = NORMAL, per connection: every pool connection gets it.
    assert_eq!(pragma(&db, "synchronous").await, "1");
    db.close().await;
}

#[tokio::test]
async fn an_existing_base_in_delete_mode_converts_at_its_first_open() {
    let root = tempfile::tempdir().unwrap();
    let db_path = root.path().join(".pdo").join("pdo.db");
    std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let mut legacy = SqliteConnection::connect(&format!("sqlite:{}?mode=rwc", db_path.display()))
        .await
        .unwrap();
    sqlx::query("PRAGMA journal_mode=DELETE")
        .execute(&mut legacy)
        .await
        .unwrap();
    sqlx::query("CREATE TABLE kept (v TEXT)")
        .execute(&mut legacy)
        .await
        .unwrap();
    sqlx::query("INSERT INTO kept VALUES ('before')")
        .execute(&mut legacy)
        .await
        .unwrap();
    legacy.close().await.unwrap();

    let (db, _) = open(root.path()).await.unwrap();

    assert_eq!(pragma(&db, "journal_mode").await, "wal");
    let (v,): (String,) = sqlx::query_as("SELECT v FROM kept")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(v, "before");
    db.close().await;
}

/// The reported stall: a write that reaches EXCLUSIVE (its commit, or here a
/// cache spill) made every read wait, then fail with `database is locked`.
#[tokio::test]
async fn a_read_does_not_wait_for_a_write_in_progress() {
    let root = tempfile::tempdir().unwrap();
    let (db, _) = open(root.path()).await.unwrap();
    sqlx::query("CREATE TABLE big (v BLOB)")
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO big VALUES (x'00')")
        .execute(&db)
        .await
        .unwrap();

    let mut writer = db.acquire().await.unwrap();
    // A tiny cache: the transaction spills to the file before its commit.
    sqlx::query("PRAGMA cache_size = 10")
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000) \
         INSERT INTO big SELECT randomblob(2048) FROM n",
    )
    .execute(&mut *writer)
    .await
    .unwrap();

    let read = tokio::time::timeout(
        Duration::from_secs(1),
        sqlx::query_as::<_, (i64,)>("SELECT count(*) FROM big").fetch_one(&db),
    )
    .await
    .expect("the read waited for the write")
    .unwrap();
    assert_eq!(read.0, 1, "the last committed snapshot");

    sqlx::query("COMMIT").execute(&mut *writer).await.unwrap();
    drop(writer);
    let (after,): (i64,) = sqlx::query_as("SELECT count(*) FROM big")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(after, 2001);
    db.close().await;
}

/// `prepare`'s seed connection is built from the same options: `synchronous`
/// is per connection and never persisted in the file.
#[tokio::test]
async fn the_seed_connection_options_carry_synchronous_normal() {
    let root = tempfile::tempdir().unwrap();
    let db_path = root.path().join("pdo.db");

    let seed = sqlx::SqlitePool::connect_with(connect_options(&db_path))
        .await
        .unwrap();

    assert_eq!(pragma(&seed, "synchronous").await, "1");
    assert_eq!(pragma(&seed, "journal_mode").await, "wal");
    seed.close().await;
}

/// The previous binary opens `pdo.db` by URL, naming no journal mode: it keeps
/// the WAL and reads what the new one wrote (a Retour automatique, a downgrade).
#[tokio::test]
async fn the_previous_binary_still_reads_a_wal_base() {
    let root = tempfile::tempdir().unwrap();
    let (db, db_path) = open(root.path()).await.unwrap();
    sqlx::query("CREATE TABLE kept (v TEXT)")
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO kept VALUES ('written in wal')")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;

    let previous = previous_binary_open(&db_path).await;

    let (v,): (String,) = sqlx::query_as("SELECT v FROM kept")
        .fetch_one(&previous)
        .await
        .unwrap();
    assert_eq!(v, "written in wal");
    assert_eq!(pragma(&previous, "journal_mode").await, "wal");
    previous.close().await;
}

/// The exact call of the binaries before WAL.
async fn previous_binary_open(db_path: &Path) -> sqlx::SqlitePool {
    sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&format!("sqlite:{}?mode=rwc", db_path.display()))
        .await
        .unwrap()
}
