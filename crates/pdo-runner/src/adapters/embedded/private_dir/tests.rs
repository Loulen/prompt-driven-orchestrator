//! The Dossier privé of a Run in the environment of its sessions, over
//! in-memory tmux.

use std::path::Path;
use std::sync::Mutex;

use super::*;
use crate::adapters::embedded::testing::{FakeTmux, LossySink, NoProfiles};
use crate::adapters::embedded::EmbeddedOptions;

/// An embedded Runner whose home is `home`, its private folders made by
/// `dirs` (`None`: itself).
fn runner(home: &Path, dirs: Option<Arc<dyn RunnerPrivateDirs>>) -> Arc<EmbeddedRunner> {
    EmbeddedRunner::new(
        Arc::new(FakeTmux::default()),
        Arc::new(NoProfiles),
        Arc::new(LossySink::default()),
        EmbeddedOptions {
            sandbox_home_override: Some(home.to_path_buf()),
            private_dirs: dirs,
            ..EmbeddedOptions::default()
        },
    )
}

fn env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn value<'a>(env: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    env.iter()
        .filter(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
        .collect()
}

#[test]
fn a_session_is_told_its_runs_folder_and_each_variable_that_marks_it() {
    let home = tempfile::tempdir().unwrap();
    let runner = runner(home.path(), None);
    let given = env(&[
        ("TOOL_CONFIG", "@@PDO_RUN_PRIVATE_DIR@@/config"),
        ("ALONE", "@@PDO_RUN_PRIVATE_DIR@@"),
        ("OTHER", "/etc/{run_private_dir}"),
        ("PDO_RUN_PRIVATE_DIR", "/tmp/hijack"),
    ]);

    let one = runner.private_env("r1", &given).unwrap();
    let two = runner.private_env("r2", &given).unwrap();

    let dir = home.path().join(".pdo/private/r1");
    let dir = dir.to_str().unwrap();
    assert!(Path::new(dir).is_dir(), "made before the session");
    assert_eq!(
        value(&one, "PDO_RUN_PRIVATE_DIR"),
        [dir],
        "never an extension's"
    );
    assert_eq!(value(&one, "ALONE"), [dir]);
    assert_eq!(value(&one, "TOOL_CONFIG"), [format!("{dir}/config")]);
    assert_eq!(value(&one, "OTHER"), ["/etc/{run_private_dir}"]);
    assert_ne!(value(&two, "ALONE"), value(&one, "ALONE"));
}

#[test]
fn a_folder_that_cannot_be_made_fails_the_launch_saying_why() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".pdo"), "a file").unwrap();
    let refused = runner(home.path(), None)
        .private_env("r1", &[])
        .unwrap_err();
    assert!(
        refused.to_string().contains("private folder"),
        "{refused:#}"
    );
}

/// An extension's folders: what was asked of it, and its answer.
struct Theirs {
    asked: Mutex<Vec<String>>,
    answer: fn() -> Result<PathBuf, String>,
}

impl RunnerPrivateDirs for Theirs {
    fn create(&self, run_id: &str) -> Result<PathBuf, String> {
        self.asked.lock().unwrap().push(format!("create {run_id}"));
        (self.answer)()
    }
    fn remove(&self, run_id: &str) -> Result<(), String> {
        self.asked.lock().unwrap().push(format!("remove {run_id}"));
        Err("still in use".into())
    }
}

fn theirs(answer: fn() -> Result<PathBuf, String>) -> Arc<Theirs> {
    Arc::new(Theirs {
        asked: Mutex::default(),
        answer,
    })
}

#[test]
fn an_extension_that_keeps_the_folders_makes_and_removes_them() {
    let home = tempfile::tempdir().unwrap();
    let dirs = theirs(|| Ok("/srv/sessions/r1".into()));
    let runner = runner(home.path(), Some(dirs.clone()));

    let given = env(&[("ALONE", "@@PDO_RUN_PRIVATE_DIR@@")]);
    let resolved = runner.private_env("r1", &given).unwrap();
    assert_eq!(value(&resolved, "ALONE"), ["/srv/sessions/r1"]);
    let left = runner.drop_private_dir("r1").unwrap_err();
    assert!(left.to_string().contains("still in use"));

    assert_eq!(*dirs.asked.lock().unwrap(), ["create r1", "remove r1"]);
    assert!(!home.path().join(".pdo").exists(), "the core makes none");
}

#[test]
fn an_extension_that_refuses_panics_or_answers_no_path_fails_the_launch() {
    let home = tempfile::tempdir().unwrap();
    let answers: [(fn() -> Result<PathBuf, String>, &str); 3] = [
        (|| Err("no such user".into()), "no such user"),
        (|| panic!("a bug"), "panicked"),
        (|| Ok("relative/r1".into()), "absolute path"),
    ];
    for (answer, why) in answers {
        let refused = runner(home.path(), Some(theirs(answer)))
            .private_env("r1", &[])
            .unwrap_err();
        assert!(refused.to_string().contains(why), "{refused:#}");
    }
}
