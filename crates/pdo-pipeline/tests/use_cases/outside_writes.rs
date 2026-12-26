//! What changes a shared draft from outside the canvas (ADR-0088): a file
//! written outside PDO, kept as a version « external edit » and merged in,
//! and a write from the command line (`pdo pipeline draft save`), which
//! lands in the draft as a participant of its Actor and never writes the file.

use std::collections::HashMap;

use pdo_pipeline::adapters::draft_doc::YDraftDocuments;
use pdo_pipeline::application::drafts::{DraftJoin, DraftMessage, DraftWritten};
use pdo_pipeline::application::ports::DraftDocuments;
use pdo_pipeline::application::{PipelineError, SaveOutcome};
use pdo_pipeline::domain::draft::notice::DraftNotice;
use pdo_pipeline::domain::draft::DraftContent;
use pdo_pipeline::domain::version::SaveAs;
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

/// The canvas states fields a file leaves out (`else: false` beside a
/// condition, `waypoints: null` on a route set back to auto), and an edge or a
/// port has no `id` to be found by: what the command line read of it is still
/// the same element.
#[tokio::test]
async fn a_command_line_write_lands_on_an_edge_and_a_port_the_canvas_edited() {
    let world = world_with_worker();
    let mut alice = join(&world).await;
    let copy = YDraftDocuments.load(&alice.room.encode()).unwrap();
    edit(&world, &alice, |c| {
        let edge = &mut c.pipeline["edges"][1];
        edge["when"] = json!({"iter": {"not_in": [3, 4]}});
        edge["else"] = json!(false);
        edge["mode"] = json!("auto");
        edge["waypoints"] = json!(null);
        // A port as the editor adds one: its name alone.
        c.pipeline["nodes"][1]["outputs"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": "notes"}));
    })
    .await;
    let read = world
        .pipelines
        .read_draft(&operator(), "flow")
        .await
        .unwrap();
    assert!(read.yaml.contains("[3, 4]"), "{}", read.yaml);

    assert!(read.yaml.contains("- { name: notes }"), "{}", read.yaml);

    let yaml = read
        .yaml
        .replace("[3, 4]", "[1, 2]")
        .replace("{ name: notes }", "{ name: notes, instructions: Short. }");
    let fields = world
        .pipelines
        .write_draft(&operator(), "flow", &yaml, &HashMap::new())
        .await
        .unwrap()
        .fields;

    assert_eq!(
        fields,
        vec!["outputs of worker", "edge worker \u{2192} end"]
    );
    let draft = content(&alice);
    let edges = draft.pipeline["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[1]["when"], json!({"iter": {"not_in": [1, 2]}}));
    assert_eq!(edges[1]["mode"], "auto", "the canvas' own change stays");
    let outputs = worker(&draft)["outputs"].clone();
    assert_eq!(outputs.as_array().unwrap().len(), 2, "{outputs}");
    assert_eq!(outputs[1]["name"], "notes");
    assert_eq!(outputs[1]["instructions"], "Short.");
    // The open canvas hears all of it.
    let mut told = Vec::new();
    while let Ok(message) = alice.messages.try_recv() {
        match message {
            DraftMessage::Update { update, .. } => copy.apply_update(&update).unwrap(),
            DraftMessage::Notice(DraftNotice::CommandLine { fields, .. }) => told.push(fields),
            _ => {}
        }
    }
    assert_eq!(copy.content(), draft);
    assert_eq!(told, vec![fields]);
}

/// The same edge changed on the canvas after the command line read it: its
/// write does not find it, and does not say it was saved.
#[tokio::test]
async fn a_command_line_write_that_does_not_land_is_not_said_saved() {
    let world = world_with_worker();
    let mut alice = join(&world).await;
    let when = |c: &mut DraftContent, laps: serde_json::Value| {
        c.pipeline["edges"][1]["when"] = json!({"iter": {"in": laps}});
    };
    edit(&world, &alice, |c| when(c, json!([3, 4]))).await;
    let read = world
        .pipelines
        .read_draft(&operator(), "flow")
        .await
        .unwrap();
    edit(&world, &alice, |c| when(c, json!([5]))).await;

    let yaml = read.yaml.replace("[3, 4]", "[1, 2]");
    let fields = world
        .pipelines
        .write_draft(&operator(), "flow", &yaml, &HashMap::new())
        .await
        .unwrap()
        .fields;

    assert_eq!(fields, Vec::<String>::new());
    assert!(notices(&mut alice).is_empty());
    assert_eq!(
        content(&alice).pipeline["edges"][1]["when"],
        json!({"iter": {"in": [5]}})
    );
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

/// The YAML another tool wrote: the worker renamed.
fn renamed_outside() -> String {
    pipeline_with_worker("flow").replace("name: Worker", "name: Reviewer")
}

/// v1 kept, and Alice in the draft, the worker moved there, unsaved.
async fn drafted() -> (World, DraftJoin) {
    let world = world_with_worker();
    world.pipelines.versions("flow").await.unwrap();
    let alice = join(&world).await;
    edit(&world, &alice, |c| {
        c.pipeline["nodes"][1]["view"] = json!({"x": 10, "y": 20});
    })
    .await;
    (world, alice)
}

/// What Alice's editor serializes: the draft, without the outside change.
fn alices_yaml(name: &str) -> String {
    pipeline_with_worker(name).replace(
        "    type: agent\n",
        "    type: agent\n    view: { x: 10, y: 20 }\n",
    )
}

/// The save of Alice's editor, which has not heard of the outside write.
async fn save_as(
    world: &World,
    draft: DraftContent,
    yaml: &str,
    save_as: SaveAs,
) -> Result<SaveOutcome, PipelineError> {
    let prompts = HashMap::from([("worker".to_string(), "Do the work.".to_string())]);
    world
        .pipelines
        .save_draft(&operator(), "flow", yaml, &prompts, &draft, &save_as)
        .await
}

fn write_outside(world: &World) {
    world.registry.put("flow", &renamed_outside());
    world.registry.put_prompt("flow", "worker", "Do the work.");
}

fn numbers_and_externals(world: &World, id: &str) -> Vec<(u32, bool)> {
    world
        .versions
        .titles(id)
        .iter()
        .map(|(n, _)| (*n, world.versions.of(id, *n).unwrap().meta.external))
        .collect()
}

#[tokio::test]
async fn a_save_right_after_an_outside_write_keeps_it_first() {
    let (world, mut alice) = drafted().await;
    let draft = content(&alice);
    write_outside(&world);

    let saved = save_as(&world, draft, &alices_yaml("flow"), SaveAs::new_version())
        .await
        .unwrap();

    assert_eq!(saved.version.number, 3);
    assert_eq!(
        world.versions.titles("flow"),
        vec![
            (1, "1.0".into()),
            (2, "external edit".into()),
            (3, "v3".into())
        ]
    );
    let outside = world.versions.of("flow", 2).unwrap();
    assert!(outside.meta.external);
    assert_eq!(outside.meta.author, None);
    assert_eq!(outside.yaml, renamed_outside());
    assert_eq!(
        world.versions.of("flow", 3).unwrap().meta.author,
        Some(operator())
    );
    assert_eq!(
        world.registry.get("flow").unwrap().yaml,
        alices_yaml("flow")
    );

    // The draft holds both changes; the outside one is left to save.
    let merged = content(&alice);
    assert_eq!(worker(&merged)["name"], "Reviewer");
    assert_eq!(worker(&merged)["view"], json!({"x": 10, "y": 20}));
    assert_eq!(alice.room.changes(), 1);
    assert_eq!(
        notices(&mut alice),
        vec![DraftNotice::ExternalEdit {
            file: "flow.yaml".into(),
            version: outside.meta.reference(),
            fields: vec!["name of worker".into()],
        }]
    );

    // The watcher, late, finds nothing more.
    world
        .pipelines
        .file_written_outside("flow", "/r/flow.yaml")
        .await;
    assert_eq!(world.versions.titles("flow").len(), 3);
    assert!(notices(&mut alice).is_empty());
    assert_eq!(alice.room.changes(), 1);
}

#[tokio::test]
async fn a_prompt_written_outside_before_a_save_is_kept_and_named() {
    let (world, mut alice) = drafted().await;
    let draft = content(&alice);
    world.registry.put_prompt("flow", "worker", "Review it.");

    save_as(&world, draft, &alices_yaml("flow"), SaveAs::new_version())
        .await
        .unwrap();

    assert_eq!(
        world.versions.of("flow", 2).unwrap().prompts["worker"],
        "Review it."
    );
    assert_eq!(
        world.versions.of("flow", 3).unwrap().prompts["worker"],
        "Do the work."
    );
    assert_eq!(content(&alice).prompts["worker"], "Review it.");
    let heard = notices(&mut alice);
    assert!(
        matches!(&heard[..], [DraftNotice::ExternalEdit { file, .. }] if file == "worker.md"),
        "{heard:?}"
    );
}

#[tokio::test]
async fn a_plain_save_keeps_an_outside_write_first() {
    let world = world_with_worker();
    world.pipelines.versions("flow").await.unwrap();
    write_outside(&world);
    let saved = world
        .pipelines
        .save(
            &operator(),
            "flow",
            &alices_yaml("flow"),
            &HashMap::from([("worker".to_string(), "Do the work.".to_string())]),
        )
        .await
        .unwrap();
    assert_eq!(saved.version.number, 3);
    assert_eq!(
        numbers_and_externals(&world, "flow"),
        [(1, false), (2, true), (3, false)]
    );
}

#[tokio::test]
async fn a_replacement_never_replaces_the_outside_write_it_just_kept() {
    let (world, alice) = drafted().await;
    let draft = content(&alice);
    write_outside(&world);
    let replacing = SaveAs {
        new_version: false,
        ..SaveAs::new_version()
    };
    let saved = save_as(&world, draft, &alices_yaml("flow"), replacing)
        .await
        .unwrap();
    assert_eq!(
        (saved.version.number, saved.version.title.as_str()),
        (3, "v3")
    );
    assert_eq!(
        world.versions.of("flow", 2).unwrap().yaml,
        renamed_outside()
    );
}

#[tokio::test]
async fn keep_old_keeps_the_outside_write_apart_and_in_the_history() {
    let (world, alice) = drafted().await;
    let draft = content(&alice);
    write_outside(&world);
    let keeping = SaveAs {
        keep_old: true,
        ..SaveAs::new_version()
    };
    let saved = save_as(&world, draft, &alices_yaml("flow"), keeping)
        .await
        .unwrap();
    let kept = world.registry.get(&saved.kept.unwrap().id).unwrap();
    assert!(kept.yaml.contains("name: flow (v2)"), "{}", kept.yaml);
    assert!(kept.yaml.contains("name: Reviewer"), "{}", kept.yaml);
    assert_eq!(
        numbers_and_externals(&world, "flow"),
        [(1, false), (2, true), (3, false)]
    );
}

#[tokio::test]
async fn a_save_that_renames_carries_the_outside_write_along() {
    let (world, alice) = drafted().await;
    let draft = content(&alice);
    write_outside(&world);
    let saved = save_as(&world, draft, &alices_yaml("stream"), SaveAs::new_version())
        .await
        .unwrap();
    assert_eq!(saved.id, "stream");
    assert_eq!(
        numbers_and_externals(&world, "stream"),
        [(1, false), (2, true), (3, false)]
    );
    assert!(world.versions.titles("flow").is_empty());
}

#[tokio::test]
async fn an_overwrite_keeps_an_outside_write_first() {
    let (world, mut alice) = drafted().await;
    world.registry.put_prompt("flow", "worker", "Review it.");
    world
        .pipelines
        .overwrite(
            &operator(),
            "flow",
            &alices_yaml("flow"),
            &HashMap::from([("worker".to_string(), "Run it.".to_string())]),
        )
        .await
        .unwrap();
    assert_eq!(
        numbers_and_externals(&world, "flow"),
        [(1, false), (2, true), (3, false)]
    );
    assert_eq!(
        world.versions.of("flow", 2).unwrap().prompts["worker"],
        "Review it."
    );
    assert_eq!(
        world.versions.of("flow", 3).unwrap().prompts["worker"],
        "Run it."
    );
    let heard = notices(&mut alice);
    assert!(
        matches!(&heard[..], [DraftNotice::ExternalEdit { file, .. }] if file == "worker.md"),
        "{heard:?}"
    );
}

#[tokio::test]
async fn a_save_over_an_outside_write_that_does_not_read_keeps_no_version_of_it() {
    let (world, mut alice) = drafted().await;
    let draft = content(&alice);
    world.registry.put("flow", "name: flow\nnodes: [unclosed");
    let saved = save_as(&world, draft, &alices_yaml("flow"), SaveAs::new_version())
        .await
        .unwrap();
    assert_eq!(saved.version.number, 2);
    assert_eq!(
        numbers_and_externals(&world, "flow"),
        [(1, false), (2, false)]
    );
    assert!(notices(&mut alice).is_empty());
}

#[tokio::test]
async fn a_refused_save_keeps_no_version_of_an_outside_write() {
    let world = world_with_worker();
    world.pipelines.versions("flow").await.unwrap();
    write_outside(&world);
    let refused = save_as(
        &world.refusing_over("read only"),
        DraftContent::default(),
        &alices_yaml("flow"),
        SaveAs::new_version(),
    )
    .await;
    assert!(matches!(refused, Err(PipelineError::Denied(_))));
    assert_eq!(world.versions.titles("flow").len(), 1);
    assert_eq!(world.registry.get("flow").unwrap().yaml, renamed_outside());
}

#[tokio::test]
async fn an_outside_write_that_cannot_be_kept_fails_the_save_with_nothing_written() {
    let (world, alice) = drafted().await;
    let draft = content(&alice);
    write_outside(&world);
    world.versions.refuse_puts();
    let failed = save_as(&world, draft, &alices_yaml("flow"), SaveAs::new_version()).await;
    assert!(matches!(failed, Err(PipelineError::Storage(_))));
    assert_eq!(world.versions.titles("flow").len(), 1);
    assert_eq!(world.registry.get("flow").unwrap().yaml, renamed_outside());
}

#[tokio::test]
async fn a_save_with_no_outside_write_keeps_no_external_edit() {
    let (world, mut alice) = drafted().await;
    let draft = content(&alice);
    for save_as_ in [
        SaveAs::new_version(),
        SaveAs {
            new_version: false,
            ..SaveAs::new_version()
        },
        SaveAs {
            keep_old: true,
            ..SaveAs::new_version()
        },
    ] {
        save_as(&world, draft.clone(), &alices_yaml("flow"), save_as_)
            .await
            .unwrap();
    }
    assert_eq!(
        numbers_and_externals(&world, "flow"),
        [(1, false), (2, false), (3, false)]
    );
    assert!(notices(&mut alice).is_empty());
    assert_eq!(alice.room.changes(), 0);
}
