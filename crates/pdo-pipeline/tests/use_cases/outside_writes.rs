//! What changes a shared draft from outside the canvas (ADR-0088): a file
//! written outside PDO, kept as a version « external edit » and merged in,
//! and a write from the command line (`pdo pipeline draft save`), which
//! lands in the draft as a participant of its Actor and never writes the file.

use std::collections::HashMap;

use pdo_pipeline::adapters::draft_doc::YDraftDocuments;
use pdo_pipeline::application::drafts::{DraftJoin, DraftMessage, DraftWritten};
use pdo_pipeline::application::ports::DraftDocuments;
use pdo_pipeline::application::PipelineError;
use pdo_pipeline::domain::draft::notice::DraftNotice;
use pdo_pipeline::domain::draft::DraftContent;
use serde_json::json;

use crate::fakes::*;

fn world_with_worker() -> World {
    let world = World::new();
    world.registry.put("flow", &pipeline_with_worker("flow"));
    world.registry.put_prompt("flow", "worker", "Do the work.");
    world
}

async fn join(world: &World) -> DraftJoin {
    world
        .pipelines
        .join_draft(&operator(), "flow")
        .await
        .unwrap()
}

/// Change the draft as the participant `join` would, from its own copy.
async fn edit(world: &World, join: &DraftJoin, edit: impl FnOnce(&mut DraftContent)) {
    let copy = YDraftDocuments.load(&join.room.encode()).unwrap();
    let before = copy.content();
    let mut after = before.clone();
    edit(&mut after);
    let update = copy.change(&before, &after);
    world
        .pipelines
        .edit_draft(&join.room, join.connection, &update)
        .await
        .unwrap();
}

fn content(join: &DraftJoin) -> DraftContent {
    YDraftDocuments.load(&join.room.encode()).unwrap().content()
}

fn worker(content: &DraftContent) -> serde_json::Value {
    content.pipeline["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == "worker")
        .unwrap()
        .clone()
}

fn notices(join: &mut DraftJoin) -> Vec<DraftNotice> {
    let mut heard = Vec::new();
    while let Ok(message) = join.messages.try_recv() {
        if let DraftMessage::Notice(notice) = message {
            heard.push(notice);
        }
    }
    heard
}

#[tokio::test]
async fn a_file_written_outside_is_a_version_merged_into_the_draft_with_a_notice() {
    let world = world_with_worker();
    world.pipelines.versions("flow").await.unwrap();
    let mut alice = join(&world).await;
    edit(&world, &alice, |c| {
        c.pipeline["nodes"][1]["view"] = json!({"x": 10, "y": 20});
    })
    .await;
    world.registry.put(
        "flow",
        &pipeline_with_worker("flow").replace("name: Worker", "name: Reviewer"),
    );
    world.registry.put_prompt("flow", "worker", "Review it.");

    world
        .pipelines
        .file_written_outside("flow", "/registry/flow.yaml")
        .await;

    assert_eq!(
        world.versions.titles("flow"),
        vec![(1, "1.0".into()), (2, "external edit".into())]
    );
    let kept = world.versions.of("flow", 2).unwrap();
    assert!(kept.meta.external);
    assert_eq!(kept.meta.author, None);
    assert!(kept.yaml.contains("name: Reviewer"));
    assert!(world.events.3.lock().unwrap().contains(&"flow".to_string()));
    // Both changes are there: the draft's move, the file's name and prompt.
    let merged = content(&alice);
    assert_eq!(worker(&merged)["name"], "Reviewer");
    assert_eq!(worker(&merged)["view"], json!({"x": 10, "y": 20}));
    assert_eq!(merged.prompts["worker"], "Review it.");
    assert_eq!(alice.room.changes(), 1);
    let DraftNotice::ExternalEdit {
        file,
        version,
        fields,
    } = notices(&mut alice).pop().unwrap()
    else {
        panic!("an external edit is announced");
    };
    assert_eq!(file, "flow.yaml");
    assert_eq!(
        (version.number, version.title.as_str()),
        (2, "external edit")
    );
    assert_eq!(fields, vec!["name of worker", "prompt of worker"]);
}

#[tokio::test]
async fn the_same_outside_write_heard_twice_is_one_version() {
    let world = world_with_worker();
    world.pipelines.versions("flow").await.unwrap();
    world.registry.put_prompt("flow", "worker", "Review it.");
    world
        .pipelines
        .file_written_outside("flow", "/r/flow.yaml")
        .await;
    world
        .pipelines
        .file_written_outside("flow", "/r/flow.prompts/worker.md")
        .await;
    assert_eq!(world.versions.titles("flow").len(), 2);
}

#[tokio::test]
async fn a_pipeline_with_no_version_yet_becomes_v1_as_written() {
    let world = world_with_worker();
    world
        .pipelines
        .file_written_outside("flow", "/r/flow.yaml")
        .await;
    assert_eq!(world.versions.titles("flow"), vec![(1, "1.0".into())]);
}

#[tokio::test]
async fn a_command_line_write_lands_in_the_draft_never_the_file() {
    let world = world_with_worker();
    let mut alice = join(&world).await;
    // Alice renamed the end node meanwhile, unsaved.
    edit(&world, &alice, |c| {
        c.pipeline["nodes"][2]["name"] = json!("Finish");
    })
    .await;
    let file = world.registry.get("flow").unwrap();

    let yaml = pipeline_with_worker("flow").replace("name: Worker", "name: Builder");
    let prompts = HashMap::from([("worker".to_string(), "Build it.".to_string())]);
    let fields = world
        .pipelines
        .write_draft(&operator(), "flow", &yaml, &prompts)
        .await
        .unwrap()
        .fields;

    assert_eq!(fields, vec!["name of worker", "prompt of worker"]);
    let after = world.registry.get("flow").unwrap();
    assert_eq!(
        (after.yaml, after.prompts),
        (file.yaml, file.prompts),
        "no file is written"
    );
    let draft = content(&alice);
    assert_eq!(worker(&draft)["name"], "Builder");
    assert_eq!(draft.prompts["worker"], "Build it.");
    assert_eq!(
        draft.pipeline["nodes"][2]["name"], "Finish",
        "Alice's change stays"
    );
    // It sat in the draft as an assistant of its Actor for its write, then
    // left: Alice is alone again.
    assert_eq!(alice.room.summary().participants.len(), 1);
    let heard = notices(&mut alice);
    assert!(matches!(
        heard.last(),
        Some(DraftNotice::CommandLine { actor, fields, .. })
            if *actor == operator() && fields.len() == 2
    ));
}

#[tokio::test]
async fn a_command_line_reads_the_draft_and_its_next_write_keeps_its_last() {
    let world = world_with_worker();
    let alice = join(&world).await;
    edit(&world, &alice, |c| {
        c.pipeline["nodes"][2]["name"] = json!("Finish");
    })
    .await;
    let read = world
        .pipelines
        .read_draft(&operator(), "flow")
        .await
        .unwrap();
    // The draft, in the shape of a file: its keys in order, a short map on one line.
    for written in [
        "name: flow\nversion: \"1.0\"\nnodes:\n  - id: start\n    name: Start\n",
        "name: Finish\n",
        "\nedges:\n  - source: { node: start, port: user_prompt }\n",
    ] {
        assert!(read.yaml.contains(written), "{written}\nin\n{}", read.yaml);
    }
    assert_eq!(read.prompts["worker"], "Do the work.");

    // First write: the worker renamed.
    let first = read.yaml.replace("Worker", "Builder");
    world
        .pipelines
        .write_draft(&operator(), "flow", &first, &HashMap::new())
        .await
        .unwrap();
    // Alice changes the start node meanwhile.
    edit(&world, &alice, |c| {
        c.pipeline["nodes"][0]["name"] = json!("Begin");
    })
    .await;
    // Second write, from its own last one: a prompt only.
    let prompts = HashMap::from([("worker".to_string(), "Build it.".to_string())]);
    let fields = world
        .pipelines
        .write_draft(&operator(), "flow", &first, &prompts)
        .await
        .unwrap()
        .fields;
    assert_eq!(fields, vec!["prompt of worker"]);

    let draft = content(&alice);
    assert_eq!(worker(&draft)["name"], "Builder");
    assert_eq!(draft.prompts["worker"], "Build it.");
    assert_eq!(draft.pipeline["nodes"][0]["name"], "Begin");
    assert_eq!(draft.pipeline["nodes"][2]["name"], "Finish");
}

#[tokio::test]
async fn a_command_line_write_does_not_hold_a_draft_open() {
    let world = world_with_worker();
    let alice = join(&world).await;
    let yaml = pipeline_with_worker("flow").replace("name: Worker", "name: Builder");
    world
        .pipelines
        .write_draft(&operator(), "flow", &yaml, &HashMap::new())
        .await
        .unwrap();
    assert_eq!(alice.room.summary().participants.len(), 1);
    world
        .pipelines
        .leave_draft(&alice.room, alice.connection)
        .await;
    assert!(world.pipelines.draft_summaries().await["flow"]
        .participants
        .is_empty());
}

/// Writes `yaml` into the draft, with a prompt for the node `prompt_of`.
async fn write(world: &World, yaml: &str, prompt_of: &str) -> Result<DraftWritten, PipelineError> {
    let prompts = HashMap::from([(prompt_of.to_string(), "Do it.".to_string())]);
    world
        .pipelines
        .write_draft(&operator(), "flow", yaml, &prompts)
        .await
}

#[tokio::test]
async fn a_command_line_write_that_makes_no_sense_changes_nothing_and_one_that_cannot_run_is_told()
{
    let world = world_with_worker();
    let alice = join(&world).await;
    let yaml = pipeline_with_worker("flow");
    let unreadable = write(&world, "nodes: [unclosed", "worker").await;
    assert!(unreadable.is_err());
    let stranger = write(&world, &yaml, "ghost").await;
    assert!(
        matches!(&stranger, Err(PipelineError::BadRequest(why)) if why.contains("no node ghost")),
        "{stranger:?}"
    );
    assert_eq!(alice.room.changes(), 0);
    assert_eq!(alice.room.summary().participants.len(), 1);

    let told = write(&world, &with_an_edge_to_no_node(&yaml), "worker").await;
    let told = told.unwrap().diagnostics;
    assert!(told.len() == 1 && told[0].contains("'ghost'"), "{told:?}");
}

#[tokio::test]
async fn a_file_that_does_not_read_has_no_draft_to_write_into() {
    let world = World::new();
    world.registry.put("flow", "name: flow\nnodes: []\n");
    let read = world
        .pipelines
        .read_draft(&operator(), "flow")
        .await
        .unwrap();
    assert_eq!(read.yaml, "name: flow\nnodes: []\n", "the file itself");

    let refused = world
        .pipelines
        .write_draft(
            &operator(),
            "flow",
            &pipeline_with_worker("flow"),
            &HashMap::new(),
        )
        .await;
    assert!(matches!(refused, Err(PipelineError::NoDraft)));
    assert_eq!(
        world.registry.get("flow").unwrap().yaml,
        "name: flow\nnodes: []\n",
        "nothing written"
    );
    assert!(world.versions.of("flow", 2).is_none(), "no version");
}

#[tokio::test]
async fn an_outside_write_that_does_not_read_is_no_version() {
    let world = world_with_worker();
    world.pipelines.versions("flow").await.unwrap();
    world.registry.put("flow", "name: flow\nnodes: [unclosed");
    world
        .pipelines
        .file_written_outside("flow", "/r/flow.yaml")
        .await;
    assert_eq!(world.versions.titles("flow").len(), 1);
    assert!(world.events.3.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_draft_only_a_command_line_wrote_into_closes_with_nobody_listed() {
    let world = world_with_worker();
    let yaml = pipeline_with_worker("flow").replace("name: Worker", "name: Builder");
    world
        .pipelines
        .write_draft(&operator(), "flow", &yaml, &HashMap::new())
        .await
        .unwrap();
    let announced = world.events.last_draft("flow").unwrap();
    assert!(announced.participants.is_empty(), "{announced:?}");
    assert_eq!(announced.changes, 1);
}
