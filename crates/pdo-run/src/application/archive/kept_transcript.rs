//! The **Transcript gardé** of a Run being archived (ADR draft « l'archivage
//! garde le Transcript »): its **Miroir des transcripts**, copied into its
//! durable store with the secrets it recognises masked, BEFORE anything of
//! the Run is removed. Unlike the artifacts (best-effort, ADR-0020), a copy
//! that fails keeps the Run's folders: the archiving is then incomplete,
//! nothing is lost.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use pdo_harness::domain::secret_fingerprint::{KnownSecrets, SecretFingerprint};
use pdo_harness::domain::secret_mask::mask_line;
use pdo_workspace::domain::declared_env::EnvOwner;
use tracing::{info, warn};

use crate::application::paths::{effective_repo_root, mirror_dir};
use crate::application::run_secrets::fingerprints;
use crate::domain::state::RunState;
use crate::Runs;

/// What keeping a Run's transcripts did: where its mirror is, and why the
/// copy failed, if it did.
pub(super) struct Kept {
    pub(super) mirror: PathBuf,
    pub(super) failure: Option<String>,
}

/// Copy the mirror of `run_state`, masked, into its Transcript gardé, the
/// mirror of a Run on the embedded Runner completed first. `None`: the Run
/// has no mirror (no conversation of it is left), nothing to keep.
pub(super) async fn keep(state: &Runs, run_state: &RunState) -> Option<Kept> {
    mirror_last(state, run_state).await;
    let mirror = mirror_dir(&effective_repo_root(state, run_state), &run_state.run_id);
    if !mirror.is_dir() {
        return None;
    }
    let durable = state.durable_run_dir(&run_state.run_id);
    let given = durable.map(|durable| given_secrets(&durable, run_state));
    let kept = state.kept_transcripts_dir(&run_state.run_id);
    let failure = match kept.zip(given) {
        None => Some("no home root: no durable store to keep the transcripts in".to_string()),
        Some((_, Err(cause))) => Some(cause),
        Some((kept, Ok(fingerprints))) => {
            let secrets = KnownSecrets {
                values: declared_secrets(state, run_state).await,
                fingerprints,
            };
            let (from, to) = (mirror.clone(), kept.clone());
            match tokio::task::spawn_blocking(move || copy_masked(&from, &to, &secrets)).await {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some(format!(
                    "cannot write the kept transcripts in {}: {e}",
                    kept.display()
                )),
                Err(e) => Some(format!("the copy of the transcripts stopped: {e}")),
            }
        }
    };
    match &failure {
        None => info!("run {}: transcripts kept", run_state.run_id),
        Some(cause) => warn!(
            "run {}: archiving incomplete, its folders stay: {cause}",
            run_state.run_id
        ),
    }
    Some(Kept { mirror, failure })
}

/// Copy into the mirror of a Run on the embedded Runner what it does not hold
/// yet, its sessions stopped and its staged home merged back: the Transcript
/// gardé is kept from a whole mirror, a Run older than its mirror included.
async fn mirror_last(state: &Runs, run_state: &RunState) {
    if run_state.affectation.runner.is_some() {
        return;
    }
    let events = match crate::application::events::load_events(state, &run_state.run_id).await {
        Ok(events) => events,
        Err(e) => {
            warn!(
                "run {}: its log is unreadable, its mirror kept as it is: {e:#}",
                run_state.run_id
            );
            return;
        }
    };
    let (runner, daemon_root, run) = (
        state.runner_link().runner().clone(),
        state.repo_root.clone(),
        run_state.clone(),
    );
    let _ = tokio::task::spawn_blocking(move || {
        crate::application::node::transcript_mirror::mirror_conversations(
            runner.as_ref(),
            &daemon_root,
            &events,
            &run,
        );
        // Kept then removed: no later copy writes it again.
        runner.seal_mirror(&run.run_id);
    })
    .await;
}

/// Remove the mirror once kept, and the Run's default folder of its
/// repository when nothing else is left in it (a Run under a Racine des
/// Runs has its mirror there, outside its run dir).
pub(super) fn drop_mirror(state: &Runs, kept: &Kept, run_id: &str) {
    if kept.failure.is_some() || !kept.mirror.exists() {
        return;
    }
    // A repository that is `$HOME` has its mirror where the copy went.
    if state
        .kept_transcripts_dir(run_id)
        .is_some_and(|copy| copy == kept.mirror)
    {
        return;
    }
    if let Err(e) = std::fs::remove_dir_all(&kept.mirror) {
        warn!("failed to remove the mirror {}: {e}", kept.mirror.display());
        return;
    }
    if let Some(parent) = kept.mirror.parent() {
        let _ = std::fs::remove_dir(parent);
    }
}

/// The values of the declared secret variables a session of the Run may
/// have received: the instance's, its Projet's and its own.
async fn declared_secrets(state: &Runs, run_state: &RunState) -> Vec<String> {
    let mut owners = vec![EnvOwner::Instance, EnvOwner::Run(run_state.run_id.clone())];
    if let Some(project) = &run_state.project_id {
        owners.push(EnvOwner::Project(project.clone()));
    }
    let mut secrets = Vec::new();
    for owner in owners {
        let vars = match state.projects.declared_env(&owner).await {
            Ok(vars) => vars,
            Err(e) => {
                warn!(
                    "run {}: the declared secrets of {owner:?} are unreadable, \
                     not masked in its kept transcripts: {e}",
                    run_state.run_id
                );
                continue;
            }
        };
        secrets.extend(
            vars.into_iter()
                .filter(|var| var.secret)
                .filter_map(|var| var.value),
        );
    }
    secrets
}

/// What finds the Secrets confiés of the Run in its transcripts. `Err`: it
/// was given some, and nothing can find them: its transcripts are not kept
/// rather than kept with a secret in them.
fn given_secrets(durable: &Path, run_state: &RunState) -> Result<Vec<SecretFingerprint>, String> {
    match fingerprints::remembered(durable) {
        Ok(Some(known)) => Ok(known),
        Ok(None) if run_state.secrets.never_given() => Ok(Vec::new()),
        Ok(None) => Err(format!(
            "the secrets given to the Run cannot be masked in its transcripts: {} is missing",
            durable.join(fingerprints::FINGERPRINTS).display()
        )),
        Err(e) => Err(format!(
            "the secrets given to the Run cannot be masked in its transcripts: {} is unreadable: {e}",
            durable.join(fingerprints::FINGERPRINTS).display()
        )),
    }
}

/// Copy the tree `from` into `to`, every text line masked: written beside
/// `to` first, then moved in place, so a reader never sees half a copy.
pub(crate) fn copy_masked(from: &Path, to: &Path, secrets: &KnownSecrets) -> std::io::Result<()> {
    let staging = to.with_extension("partial");
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    copy_tree(from, &staging, secrets)?;
    if to.is_dir() {
        std::fs::remove_dir_all(to)?;
    }
    std::fs::rename(&staging, to).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&staging);
    })
}

fn copy_tree(from: &Path, to: &Path, secrets: &KnownSecrets) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target, secrets)?;
        } else if kind.is_file() {
            copy_file_masked(&entry.path(), &target, secrets)?;
        }
    }
    Ok(())
}

/// Copy one file line by line, each line that is text masked, any other
/// line as it is. A private key spread over lines (a text file, not JSONL)
/// loses every line up to its end: its first line holds the marker.
fn copy_file_masked(from: &Path, to: &Path, secrets: &KnownSecrets) -> std::io::Result<()> {
    let mut reader = std::io::BufReader::new(std::fs::File::open(from)?);
    let mut writer = std::io::BufWriter::new(std::fs::File::create(to)?);
    let mut line = Vec::new();
    let mut in_key = false;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            writer.write_all(&line)?;
            continue;
        };
        if in_key {
            in_key = !text.contains("-----END ");
            continue;
        }
        in_key = opens_a_key(text);
        writer.write_all(mask_line(text, secrets).as_bytes())?;
    }
    writer.flush()
}

/// Whether `line` starts a private key it does not end.
fn opens_a_key(line: &str) -> bool {
    line.trim_start().starts_with("-----BEGIN ")
        && line.contains("PRIVATE KEY")
        && !line.contains("-----END ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_masks_every_text_file_and_replaces_a_previous_one() {
        let root = tempfile::tempdir().unwrap();
        let mirror = root.path().join("mirror");
        std::fs::create_dir_all(mirror.join("-w")).unwrap();
        std::fs::write(
            mirror.join("-w/s.jsonl"),
            format!(
                "{{\"text\":\"{}xY12ab34CD56ef78GH90\"}}\n{{\"text\":\"Hidden-Value\"}}\n",
                ["glp", "at-"].concat()
            ),
        )
        .unwrap();
        std::fs::write(mirror.join("blob.bin"), [0xff, 0xfe, b'\n', 0x00]).unwrap();
        std::fs::write(
            mirror.join("key.txt"),
            "before\n-----BEGIN RSA <PK>-----\nMIIEsecret\n-----END RSA <PK>-----\nafter\n"
                .replace("<PK>", &["PRIVATE", " KEY"].concat()),
        )
        .unwrap();
        let kept = root.path().join("durable/transcripts");
        std::fs::create_dir_all(kept.join("stale")).unwrap();

        let secrets = KnownSecrets {
            values: vec!["Hidden-Value".to_string()],
            ..Default::default()
        };
        copy_masked(&mirror, &kept, &secrets).unwrap();

        let text = std::fs::read_to_string(kept.join("-w/s.jsonl")).unwrap();
        assert!(!text.contains("xY12ab34"), "{text}");
        assert!(!text.contains("Hidden-Value"), "{text}");
        assert_eq!(text.lines().count(), 2);
        assert_eq!(
            std::fs::read(kept.join("blob.bin")).unwrap(),
            [0xff, 0xfe, b'\n', 0x00]
        );
        let key = std::fs::read_to_string(kept.join("key.txt")).unwrap();
        assert!(!key.contains("MIIEsecret"), "{key}");
        assert!(
            key.starts_with("before\n") && key.ends_with("after\n"),
            "{key}"
        );
        assert!(!kept.join("stale").exists());
        assert!(!root.path().join("durable/transcripts.partial").exists());
    }

    #[test]
    fn a_copy_that_cannot_land_fails_and_leaves_no_partial_copy() {
        let root = tempfile::tempdir().unwrap();
        let mirror = root.path().join("mirror");
        std::fs::create_dir_all(&mirror).unwrap();
        std::fs::write(mirror.join("s.jsonl"), "{}\n").unwrap();
        let kept = root.path().join("transcripts");
        std::fs::write(&kept, "a file where the copy goes").unwrap();

        assert!(copy_masked(&mirror, &kept, &KnownSecrets::default()).is_err());
        assert!(!root.path().join("transcripts.partial").exists());
        assert!(mirror.join("s.jsonl").is_file());
    }

    #[test]
    fn a_run_given_a_secret_nothing_finds_again_keeps_no_transcript() {
        let durable = tempfile::tempdir().unwrap();
        let mut run = RunState::new("r1".into(), "p".into());
        assert_eq!(given_secrets(durable.path(), &run), Ok(Vec::new()));

        run.secrets.erased.push("DEMO".into());
        let missing = given_secrets(durable.path(), &run).unwrap_err();
        assert!(missing.contains("missing"), "{missing}");

        fingerprints::remember(durable.path(), "blue-horse").unwrap();
        assert!(!given_secrets(durable.path(), &run).unwrap().is_empty());

        std::fs::write(durable.path().join(fingerprints::FINGERPRINTS), "[{").unwrap();
        let unreadable = given_secrets(durable.path(), &run).unwrap_err();
        assert!(unreadable.contains("unreadable"), "{unreadable}");
    }
}
