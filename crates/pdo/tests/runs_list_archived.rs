//! Layer 4 (ADR-0080) — `GET /runs` and the archived Runs (CORE-377, CONTEXT.md
//! « Archivés à la demande »): the live list leaves them out; the section
//! Archived asks for them alone (`archived=only`), the most recently archived
//! first, by pages, and the Filtre de la liste and the Recherche de Runs narrow
//! them on the daemon, the total in `X-Total-Count`.

use pdo_run::domain::event::{Event, EventKind};

use crate::common::TestDaemon;

const REPO: &str = "/tmp/core-377-repo";

fn event(run_id: &str, ts: &str, kind: EventKind, payload: Option<serde_json::Value>) -> Event {
    Event {
        id: None,
        run_id: run_id.to_string(),
        ts: ts.to_string(),
        kind,
        node_id: None,
        iter: None,
        payload,
    }
}

/// A Run of `pipeline`, named `name`, launched in `project`, started on the
/// 20th and, when `archived_at` says so, archived then.
async fn seed(
    daemon: &TestDaemon,
    run_id: &str,
    pipeline: &str,
    name: &str,
    project: Option<&str>,
    archived_at: Option<&str>,
) {
    let mut payload = serde_json::json!({
        "pipeline_name": pipeline,
        "name": name,
        "input": "seeded input",
        "target_repo": REPO,
    });
    if let Some(project) = project {
        payload["project_id"] = serde_json::json!(project);
    }
    let started = event(
        run_id,
        "2026-11-20T10:00:00Z",
        EventKind::RunStarted,
        Some(payload),
    );
    daemon.seed_event(started).await;
    if let Some(at) = archived_at {
        daemon
            .seed_event(event(run_id, at, EventKind::RunArchived, None))
            .await;
    }
}

/// The ids of a list, in its order, and its `X-Total-Count`.
async fn page(daemon: &TestDaemon, query: &str) -> (Vec<String>, usize) {
    let resp = reqwest::get(format!("{}/runs{query}", daemon.url()))
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "GET /runs{query}");
    let total = resp.headers()["x-total-count"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    let body: serde_json::Value = resp.json().await.unwrap();
    let ids = body
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["run_id"].as_str().unwrap().to_string())
        .collect();
    (ids, total)
}

async fn daemon_with_archived_runs() -> TestDaemon {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    seed(
        &daemon,
        "live",
        "implement-loop",
        "Implement CORE-247",
        None,
        None,
    )
    .await;
    seed(
        &daemon,
        "a-old",
        "auto-triage",
        "Retro week 17",
        Some("px"),
        Some("2026-11-21T08:00:00Z"),
    )
    .await;
    seed(
        &daemon,
        "a-mid",
        "implement-loop",
        "triage CORE-310",
        Some("py"),
        Some("2026-11-23T08:00:00Z"),
    )
    .await;
    seed(
        &daemon,
        "a-new",
        "disk-janitor",
        "disk-janitor sweep 54",
        None,
        Some("2026-11-25T08:00:00Z"),
    )
    .await;
    daemon
}

#[tokio::test]
async fn the_live_list_leaves_the_archived_runs_out() {
    let daemon = daemon_with_archived_runs().await;
    assert_eq!(page(&daemon, "").await, (vec!["live".to_string()], 1));
    let (all, total) = page(&daemon, "?archived=include").await;
    assert_eq!(total, 4, "{all:?}");
}

#[tokio::test]
async fn the_archived_runs_come_the_most_recently_archived_first_by_pages() {
    let daemon = daemon_with_archived_runs().await;
    let (ids, total) = page(&daemon, "?archived=only").await;
    assert_eq!(
        (ids, total),
        (vec!["a-new".into(), "a-mid".into(), "a-old".into()], 3)
    );

    assert_eq!(
        page(&daemon, "?archived=only&limit=2").await,
        (vec!["a-new".into(), "a-mid".into()], 3)
    );
    assert_eq!(
        page(&daemon, "?archived=only&limit=2&offset=2").await,
        (vec!["a-old".into()], 3)
    );
    // Its count alone: what the folded section shows.
    assert_eq!(page(&daemon, "?archived=only&limit=0").await, (vec![], 3));

    // An archival records its date, which the list returns.
    let list = daemon.get_json("/runs?archived=only&limit=1").await;
    assert_eq!(list[0]["archived_at"], "2026-11-25T08:00:00Z");
    let live = daemon.get_json("/runs").await;
    assert!(live[0].get("archived_at").is_none(), "{live}");

    // The Run's own detail says it too.
    let detail = daemon.get_json("/runs/a-new").await;
    assert_eq!(detail["archived_at"], "2026-11-25T08:00:00Z");
    let detail = daemon.get_json("/runs/live").await;
    assert!(detail.get("archived_at").is_none(), "{detail}");
}

#[tokio::test]
async fn the_filter_and_the_search_narrow_the_archived_runs() {
    let daemon = daemon_with_archived_runs().await;
    // OR within an axis.
    let two = "?archived=only&pipeline=auto-triage&pipeline=disk-janitor";
    assert_eq!(
        page(&daemon, two).await,
        (vec!["a-new".into(), "a-old".into()], 2)
    );
    // AND across the axes: a Projet, or the repository of a Run in none.
    let and = format!("{two}&project=project%3Apx");
    assert_eq!(page(&daemon, &and).await, (vec!["a-old".into()], 1));
    let repo = format!("{two}&project={}", REPO.replace('/', "%2F"));
    assert_eq!(page(&daemon, &repo).await, (vec!["a-new".into()], 1));
    assert_eq!(
        page(&daemon, "?archived=only&launched_by=__manual__")
            .await
            .1,
        3
    );

    // The search, fuzzy: on the name, the Pipeline, the id; with the filter.
    assert_eq!(
        page(&daemon, "?archived=only&q=retro").await,
        (vec!["a-old".into()], 1)
    );
    assert_eq!(
        page(&daemon, "?archived=only&q=loop").await,
        (vec!["a-mid".into()], 1)
    );
    assert_eq!(
        page(&daemon, "?archived=only&q=a-mid").await,
        (vec!["a-mid".into()], 1)
    );
    assert_eq!(
        page(&daemon, "?archived=only&q=loop&pipeline=auto-triage")
            .await
            .1,
        0
    );

    // The Date axis reads the instants the browser computed.
    let window =
        "date_mode=started&date_from=2026-11-20T00%3A00%3A00Z&date_to=2026-11-21T00%3A00%3A00Z";
    assert_eq!(
        page(&daemon, &format!("?archived=only&{window}")).await.1,
        3
    );
}

#[tokio::test]
async fn a_wrong_query_is_refused_with_why() {
    let daemon = daemon_with_archived_runs().await;
    for query in [
        "?archived=maybe",
        "?limit=many",
        "?date_from=2026-11-20T00%3A00%3A00Z",
    ] {
        let resp = reqwest::get(format!("{}/runs{query}", daemon.url()))
            .await
            .unwrap();
        assert_eq!(resp.status(), 400, "{query}");
        let body: serde_json::Value = resp.json().await.unwrap();
        assert!(body["error"].as_str().is_some(), "{query}: {body}");
    }
}

#[tokio::test]
async fn a_live_child_names_its_archived_parent() {
    let daemon = daemon_with_archived_runs().await;
    daemon
        .seed_child_run_in("kid", "implement-loop", REPO, "a-old", "worker")
        .await;
    let live = daemon.get_json("/runs").await;
    let kid = live
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == "kid")
        .unwrap();
    assert_eq!(kid["parent_run_id"], "a-old");
    assert_eq!(kid["parent_name"], "Retro week 17");
    assert_eq!(kid["parent_status"], "archived");
    let root = live
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == "live")
        .unwrap();
    assert!(root.get("parent_status").is_none(), "{root}");
}

/// An archived Run keeps the status it ended on (`archived_from`), which its
/// row in the section Archived draws (CORE-377); a Run archived while it ran
/// ended on none.
#[tokio::test]
async fn an_archived_run_says_the_status_it_ended_on() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    for (run_id, ended) in [
        ("done", Some(EventKind::RunCompleted)),
        ("broke", Some(EventKind::RunFailed)),
        ("held", Some(EventKind::RunHalted)),
        ("idle", Some(EventKind::RunSkipped)),
        ("parked", Some(EventKind::RunPaused)),
        ("cut", None),
    ] {
        seed(&daemon, run_id, "p", run_id, None, None).await;
        if let Some(kind) = ended {
            let payload =
                (kind == EventKind::RunFailed).then(|| serde_json::json!({"reason": "boom"}));
            daemon
                .seed_event(event(run_id, "2026-11-20T11:00:00Z", kind, payload))
                .await;
        }
        daemon
            .seed_event(event(
                run_id,
                "2026-11-21T08:00:00Z",
                EventKind::RunArchived,
                None,
            ))
            .await;
    }
    let list = daemon.get_json("/runs?archived=only").await;
    let ended_on = |id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|r| r["run_id"] == id)
            .unwrap()
            .get("archived_from")
            .cloned()
    };
    assert_eq!(ended_on("done"), Some(serde_json::json!("completed")));
    assert_eq!(ended_on("broke"), Some(serde_json::json!("failed")));
    assert_eq!(ended_on("held"), Some(serde_json::json!("halted")));
    assert_eq!(ended_on("idle"), Some(serde_json::json!("skipped")));
    // Paused, or running: archived live, it ended on no status of its own.
    assert_eq!(ended_on("parked"), None, "{list}");
    assert_eq!(ended_on("cut"), None, "{list}");
    assert_eq!(list[0]["status"], "archived");

    // A live Run has none.
    seed(&daemon, "live", "p", "live", None, None).await;
    let live = daemon.get_json("/runs").await;
    assert!(live[0].get("archived_from").is_none(), "{live}");
}
