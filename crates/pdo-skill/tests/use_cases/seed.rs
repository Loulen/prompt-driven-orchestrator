//! The seed at startup (#722, ADR-0064; #588, ADR-0069).

use pdo_skill::application::Upload;
use pdo_skill::domain::error::SkillError;
use pdo_skill::domain::seed::{
    SeedOutcome, COMPONENTS_SKILL_ID, COMPONENTS_SKILL_MD, INTERACTIVE_SKILL_ID,
    INTERACTIVE_SKILL_MD, PIPELINE_DOCTOR_FILES, PIPELINE_DOCTOR_SKILL_ID,
    PIPELINE_DOCTOR_SKILL_MD, SEEDED_FOLDER_ID, SEEDED_FOLDER_NAME, SEEDED_SKILL_ID,
    SEEDED_SKILL_MD, STARTER_PIPELINES_SKILL_ID, STARTER_PIPELINES_SKILL_MD, STARTER_TEMPLATES,
};

use crate::fakes::{fixture, op, skill_md, Fixture};

/// The outcome of one seed pass for `pdo-orchestrate`.
async fn seed_orchestrate(f: &Fixture) -> SeedOutcome {
    f.skills
        .seed()
        .await
        .unwrap()
        .into_iter()
        .find(|(id, _)| *id == SEEDED_SKILL_ID)
        .map(|(_, outcome)| outcome)
        .expect("pdo-orchestrate is seeded")
}

#[tokio::test]
async fn first_seed_creates_row_folder_and_content() {
    let f = fixture();
    assert_eq!(seed_orchestrate(&f).await, SeedOutcome::Created);
    let skill = f.index.one(SEEDED_SKILL_ID).unwrap();
    assert_eq!(skill.name, "pdo-orchestrate");
    assert_eq!(f.folders.one(SEEDED_FOLDER_ID).unwrap().name, "PDO");
    assert_eq!(skill.folder_id.as_deref(), Some(SEEDED_FOLDER_ID));
    assert_eq!(
        f.content.text(SEEDED_SKILL_ID, "SKILL.md").unwrap(),
        SEEDED_SKILL_MD
    );
    // The seed is the daemon's own transition: no Autorisation d'opération.
    assert!(f.host.asked().is_empty());
}

#[tokio::test]
async fn the_seed_carries_a_list_both_toggle_skills_land_in_the_pdo_folder() {
    let f = fixture();
    let outcomes = f.skills.seed().await.unwrap();
    assert_eq!(
        outcomes,
        vec![
            (SEEDED_SKILL_ID, SeedOutcome::Created),
            (INTERACTIVE_SKILL_ID, SeedOutcome::Created),
            (COMPONENTS_SKILL_ID, SeedOutcome::Created),
            (STARTER_PIPELINES_SKILL_ID, SeedOutcome::Created),
            (PIPELINE_DOCTOR_SKILL_ID, SeedOutcome::Created),
        ]
    );
    let components = f.index.one(COMPONENTS_SKILL_ID).unwrap();
    assert_eq!(components.name, "pdo-components");
    assert_eq!(components.folder_id.as_deref(), Some(SEEDED_FOLDER_ID));
    assert!(components.locked);
    assert_eq!(
        f.content.text(COMPONENTS_SKILL_ID, "SKILL.md").unwrap(),
        COMPONENTS_SKILL_MD
    );
    let interactive = f.index.one(INTERACTIVE_SKILL_ID).unwrap();
    assert_eq!(interactive.name, "pdo-interactive");
    assert_eq!(interactive.folder_id.as_deref(), Some(SEEDED_FOLDER_ID));
    assert!(interactive.locked);
    assert_eq!(
        f.content.text(INTERACTIVE_SKILL_ID, "SKILL.md").unwrap(),
        INTERACTIVE_SKILL_MD
    );
}

#[tokio::test]
async fn a_second_seed_is_a_noop() {
    let f = fixture();
    f.skills.seed().await.unwrap();
    assert!(f
        .skills
        .seed()
        .await
        .unwrap()
        .iter()
        .all(|(_, outcome)| *outcome == SeedOutcome::Unchanged));
}

#[tokio::test]
async fn a_version_bump_rewrites_the_content_keeping_id_and_row() {
    let f = fixture();
    f.skills.seed().await.unwrap();
    let before = f.index.one(SEEDED_SKILL_ID).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    let bumped = SEEDED_SKILL_MD.replace("skill_version: 4", "skill_version: 5");
    let outcome = f
        .skills
        .seed_with(
            SEEDED_SKILL_ID,
            SEEDED_FOLDER_ID,
            SEEDED_FOLDER_NAME,
            &bumped,
            &[],
        )
        .await
        .unwrap();
    assert_eq!(outcome, SeedOutcome::Updated);
    let after = f.index.one(SEEDED_SKILL_ID).unwrap();
    assert_eq!(after.id, before.id);
    assert_eq!(after.created_at, before.created_at);
    assert_eq!(after.folder_id.as_deref(), Some(SEEDED_FOLDER_ID));
    assert_ne!(after.updated_at, before.updated_at);
    assert_eq!(f.content.text(SEEDED_SKILL_ID, "SKILL.md").unwrap(), bumped);
}

#[tokio::test]
async fn an_erased_or_corrupted_folder_is_reseeded() {
    let f = fixture();
    f.skills.seed().await.unwrap();
    f.content.trees.lock().unwrap().remove(SEEDED_SKILL_ID);
    assert_eq!(seed_orchestrate(&f).await, SeedOutcome::Updated);
    assert_eq!(
        f.content.text(SEEDED_SKILL_ID, "SKILL.md").unwrap(),
        SEEDED_SKILL_MD
    );
    f.content
        .trees
        .lock()
        .unwrap()
        .get_mut(SEEDED_SKILL_ID)
        .unwrap()
        .insert("SKILL.md".into(), b"corrupted".to_vec());
    assert_eq!(seed_orchestrate(&f).await, SeedOutcome::Updated);
    assert_eq!(
        f.content.text(SEEDED_SKILL_ID, "SKILL.md").unwrap(),
        SEEDED_SKILL_MD
    );
}

#[tokio::test]
async fn a_user_skill_already_owning_the_label_is_left_alone() {
    let f = fixture();
    let user = f
        .skills
        .create_skill(&op(), &skill_md("tdd"), Some("pdo-orchestrate"), None)
        .await
        .unwrap();
    assert!(matches!(
        seed_orchestrate(&f).await,
        SeedOutcome::Skipped { .. }
    ));
    assert!(f.index.one(SEEDED_SKILL_ID).is_none());
    // The other seeded skill is not held hostage by the skipped one.
    assert!(f.index.one(INTERACTIVE_SKILL_ID).is_some());
    assert_eq!(f.index.one(&user.id).unwrap().name, "pdo-orchestrate");
}

#[tokio::test]
async fn an_existing_root_folder_named_pdo_is_adopted_not_duplicated() {
    let f = fixture();
    let existing = f.skills.create_folder(&op(), "PDO", None).await.unwrap();
    f.skills.seed().await.unwrap();
    let skill = f.index.one(SEEDED_SKILL_ID).unwrap();
    assert_eq!(skill.folder_id.as_deref(), Some(existing.id.as_str()));
    assert!(f.folders.one(SEEDED_FOLDER_ID).is_none());
}

#[tokio::test]
async fn the_seeded_skill_is_locked_against_every_bank_write() {
    let f = fixture();
    f.skills.seed().await.unwrap();
    let id = SEEDED_SKILL_ID;
    let locked = |r: Result<(), SkillError>| matches!(r, Err(SkillError::Locked { .. }));
    assert!(locked(f.skills.delete_skill(&op(), id).await.map(|_| ())));
    assert!(locked(
        f.skills
            .update_skill(&op(), id, Some("renamed"), None)
            .await
            .map(|_| ())
    ));
    assert!(locked(
        f.skills
            .save_file(&op(), id, "SKILL.md", &skill_md("tdd"))
            .await
            .map(|_| ())
    ));
    let upload = Upload {
        path: "notes.md".into(),
        data: b"x".to_vec(),
    };
    let outcome = f.skills.upload_files(&op(), id, vec![upload]).await;
    assert!(matches!(outcome.failure, Some(SkillError::Locked { .. })));
    assert!(locked(
        f.skills
            .save_file(&op(), id, "notes.md", "x")
            .await
            .map(|_| ())
    ));
    assert!(locked(f.skills.delete_file(&op(), id, "notes.md").await));
    // Still there after every refusal.
    assert!(f.index.one(id).is_some());
}

/// One seed pass of a test skill `x` carrying `files`, into « PDO ».
async fn seed_x(f: &Fixture, skill: &str, files: &[(&str, &str)]) -> SeedOutcome {
    f.skills
        .seed_with("x", SEEDED_FOLDER_ID, SEEDED_FOLDER_NAME, skill, files)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_starter_pipelines_skill_lands_locked_with_its_five_templates() {
    let f = fixture();
    f.skills.seed().await.unwrap();
    let skill = f.index.one(STARTER_PIPELINES_SKILL_ID).unwrap();
    assert_eq!(skill.name, "pdo-starter-pipelines");
    assert_eq!(skill.folder_id.as_deref(), Some(SEEDED_FOLDER_ID));
    assert!(skill.locked);
    assert_eq!(
        f.content
            .text(STARTER_PIPELINES_SKILL_ID, "SKILL.md")
            .unwrap(),
        STARTER_PIPELINES_SKILL_MD
    );
    assert_eq!(STARTER_TEMPLATES.len(), 5);
    for (path, content) in STARTER_TEMPLATES {
        assert_eq!(
            f.content.text(STARTER_PIPELINES_SKILL_ID, path).as_deref(),
            Some(*content),
            "{path}"
        );
    }
    // Locked like the toggle skills: its templates are not editable.
    let refused = f
        .skills
        .save_file(
            &op(),
            STARTER_PIPELINES_SKILL_ID,
            STARTER_TEMPLATES[0].0,
            "x",
        )
        .await;
    assert!(matches!(refused, Err(SkillError::Locked { .. })));
}

#[tokio::test]
async fn a_seeded_skill_with_files_is_unchanged_until_one_of_them_changes() {
    let f = fixture();
    let md = skill_md("x");
    let files = [("templates/a.yaml", "a: 1\n"), ("b.md", "b")];
    assert_eq!(seed_x(&f, &md, &files).await, SeedOutcome::Created);
    assert_eq!(f.content.text("x", "templates/a.yaml").unwrap(), "a: 1\n");
    assert_eq!(f.content.text("x", "b.md").unwrap(), "b");
    assert_eq!(seed_x(&f, &md, &files).await, SeedOutcome::Unchanged);

    // A file of the built-in copy changed: rewritten, the others kept.
    let changed = [("templates/a.yaml", "a: 2\n"), ("b.md", "b")];
    assert_eq!(seed_x(&f, &md, &changed).await, SeedOutcome::Updated);
    assert_eq!(f.content.text("x", "templates/a.yaml").unwrap(), "a: 2\n");
    assert_eq!(f.content.text("x", "b.md").unwrap(), "b");

    // A file erased or added on disk: the folder is rewritten as the copy.
    f.content
        .trees
        .lock()
        .unwrap()
        .get_mut("x")
        .unwrap()
        .remove("b.md");
    assert_eq!(seed_x(&f, &md, &changed).await, SeedOutcome::Updated);
    assert_eq!(f.content.text("x", "b.md").unwrap(), "b");

    // A file the new version drops goes with the rewrite.
    let fewer = [("templates/a.yaml", "a: 2\n")];
    assert_eq!(seed_x(&f, &md, &fewer).await, SeedOutcome::Updated);
    assert!(f.content.text("x", "b.md").is_none());
}

#[tokio::test]
async fn a_version_bump_of_the_starter_skill_rewrites_its_templates() {
    let f = fixture();
    f.skills.seed().await.unwrap();
    // An older copy on disk: an earlier SKILL.md and a stale template.
    let older = STARTER_PIPELINES_SKILL_MD.replace("skill_version: 1", "skill_version: 0");
    let stale: Vec<(&str, &str)> = STARTER_TEMPLATES
        .iter()
        .map(|(path, _)| (*path, "pdo_pipeline: 1\n"))
        .collect();
    f.skills
        .seed_with(
            STARTER_PIPELINES_SKILL_ID,
            SEEDED_FOLDER_ID,
            SEEDED_FOLDER_NAME,
            &older,
            &stale,
        )
        .await
        .unwrap();
    let outcomes = f.skills.seed().await.unwrap();
    assert!(outcomes.contains(&(STARTER_PIPELINES_SKILL_ID, SeedOutcome::Updated)));
    for (path, content) in STARTER_TEMPLATES {
        assert_eq!(
            f.content.text(STARTER_PIPELINES_SKILL_ID, path).as_deref(),
            Some(*content),
            "{path}"
        );
    }
}

#[tokio::test]
async fn pipeline_doctor_lands_locked_with_its_references() {
    let f = fixture();
    f.skills.seed().await.unwrap();
    let doctor = f.index.one(PIPELINE_DOCTOR_SKILL_ID).unwrap();
    assert_eq!(doctor.name, "pipeline-doctor");
    assert_eq!(doctor.folder_id.as_deref(), Some(SEEDED_FOLDER_ID));
    assert!(doctor.locked);
    assert_eq!(
        f.content
            .text(PIPELINE_DOCTOR_SKILL_ID, "SKILL.md")
            .unwrap(),
        PIPELINE_DOCTOR_SKILL_MD
    );
    assert!(!PIPELINE_DOCTOR_FILES.is_empty());
    for (path, content) in PIPELINE_DOCTOR_FILES {
        assert!(path.starts_with("references/"), "{path}");
        assert_eq!(
            f.content.text(PIPELINE_DOCTOR_SKILL_ID, path).as_deref(),
            Some(*content),
            "{path}"
        );
    }
    let again = f.skills.seed().await.unwrap();
    assert!(again.contains(&(PIPELINE_DOCTOR_SKILL_ID, SeedOutcome::Unchanged)));
}
