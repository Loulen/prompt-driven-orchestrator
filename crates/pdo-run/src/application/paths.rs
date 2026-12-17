//! Where a Run's files are: its repository, its run-scoped pipeline and
//! prompts, its durable copy once archived.

use std::path::{Path, PathBuf};

use crate::domain::state;
use crate::Runs;
use pdo_runner::application::sandboxes::TranscriptLocations;
pub use pdo_workspace::domain::worktree_layout::shared_tree_in;
use pdo_workspace::domain::worktree_layout::{
    default_run_dir, node_tree_in, secondary_snapshot_in, sub_worktree_in,
};

/// Resolve the repository a Run works in, for a **projected** `RunState`.
///
/// The fallback to the daemon's `repo_root` is deliberate and permanent (ADR-0033):
/// `run_started` events written before the create boundary was hardened legitimately
/// carry `target_repo: null`, and every caller here is a READ. Making this fallible
/// or removing the fallback would break re-reading the whole history.
///
/// Do NOT "restore symmetry" with the create boundary: the asymmetry IS the design.
/// `target_repo` is required where there is a caller to answer 400 to, and resolved
/// where there is only a past record to interpret.
///
/// A **Run sans dépôt** (CORE-383) has none, and is NEVER resolved to the
/// daemon's root (ADR-0119): its root is its run dir, which
/// is no git repository, so a git call there fails as outside a repository.
/// Every git effect of the daemon checks `no_repo` first anyway.
pub fn effective_repo_root(state: &Runs, run_state: &state::RunState) -> PathBuf {
    effective_repo_root_with(&state.repo_root, run_state)
}

/// [`effective_repo_root`], the daemon's root being `daemon_root`.
pub fn effective_repo_root_with(daemon_root: &Path, run_state: &state::RunState) -> PathBuf {
    if run_state.place.no_repo {
        return run_dir_with(daemon_root, run_state);
    }
    repo_of(daemon_root, run_state.target_repo.as_deref())
}

/// The one read policy of a Run's transcripts once its Runner may no longer
/// hold them, the archived variant first (as [`archived_or_live_artifacts_dir`]
/// for its artifacts): its **Transcript gardé** (only its archiving writes
/// it), else its **mirror** when [`reads_its_mirror`]. `None`: neither, ask
/// its Runner. The Run's detail, its search, its cost and Stats all read
/// through it.
pub fn kept_or_mirrored_transcripts(
    repo_root: &Path,
    run_state: &state::RunState,
) -> Option<TranscriptLocations> {
    kept_transcripts_dir(&run_state.run_id)
        .filter(|kept| kept.is_dir())
        .map(TranscriptLocations::copied_under)
        .or_else(|| {
            reads_its_mirror(run_state)
                .then(|| TranscriptLocations::mirrored(repo_root, &run_state.run_id))
                .flatten()
        })
}

/// Whether a Run's transcripts are read from its mirror, when it has one: a
/// Run on a provided Runner always (nothing else of it is on the daemon's
/// disk); a Run on the embedded Runner once it is no longer live. While it
/// lives, its harness's own files are the live source: the mirror only gets
/// a Tentative's conversation once it ended.
pub fn reads_its_mirror(run_state: &state::RunState) -> bool {
    run_state.affectation.runner.is_some() || !run_state.status.is_live()
}

/// A Run's **Transcript gardé**: the masked copy of its mirror its archiving
/// writes in its durable store. `None` when `$HOME` is unset.
pub fn kept_transcripts_dir(run_id: &str) -> Option<PathBuf> {
    durable_run_dir(run_id).map(|durable| durable.join(KEPT_TRANSCRIPTS))
}

/// The folder of the Transcript gardé in a Run's durable store.
pub const KEPT_TRANSCRIPTS: &str = "transcripts";

/// Where the daemon keeps a Run's **Miroir des transcripts**: in the Run's
/// default folder of its repository, `repo_root`, whatever the Racine des
/// Runs put its run dir.
pub fn mirror_dir(repo_root: &Path, run_id: &str) -> PathBuf {
    pdo_runner::application::sandboxes::mirror_transcripts_root(repo_root, run_id)
}

/// A Run's own folder (CONTEXT.md § *Racine des Runs*): the one its
/// `RunStarted` froze, else — every Run created with no Racine des Runs —
/// `<effective repo>/.pdo/runs/<id>/`. Every path of a Run is under it.
pub fn run_dir(state: &Runs, run_state: &state::RunState) -> PathBuf {
    run_dir_with(&state.repo_root, run_state)
}

/// [`run_dir`], the daemon's root being `daemon_root` (the read-side fallback
/// of a historical Run that names no repository, ADR-0033).
pub fn run_dir_with(daemon_root: &Path, run_state: &state::RunState) -> PathBuf {
    run_dir_of(
        daemon_root,
        &run_state.run_id,
        run_state.place.run_dir.as_deref(),
        run_state.target_repo.as_deref(),
    )
}

/// [`run_dir`] of a Run read from its Résumé (`RunSummary`): the lists and
/// the background measures, which hold no projected state.
pub fn run_dir_of_summary(
    state: &Runs,
    summary: &crate::domain::run_summary::RunSummary,
) -> PathBuf {
    run_dir_of(
        &state.repo_root,
        &summary.run_id,
        summary.run_dir.as_deref(),
        summary.target_repo.as_deref(),
    )
}

/// Whether a `RunStarted` payload is a Run sans dépôt's (CORE-383).
pub fn no_repo_of_started(payload: &serde_json::Value) -> bool {
    payload.get("no_repo").and_then(|v| v.as_bool()) == Some(true)
}

/// The run dir a `RunStarted` payload froze: its `run_dir`, else the default
/// one in its `target_repo`, else in `daemon_root`.
pub fn run_dir_of_started(
    daemon_root: &Path,
    run_id: &str,
    payload: &serde_json::Value,
) -> PathBuf {
    let text = |key: &str| payload.get(key).and_then(|v| v.as_str());
    run_dir_of(daemon_root, run_id, text("run_dir"), text("target_repo"))
}

/// The effective repository of a Run from its `RunStarted` payload (the
/// reads that hold no projected state, Stats): its run dir for a Run sans
/// dépôt, else its `target_repo`, else `daemon_root` ([`effective_repo_root`]).
pub fn effective_repo_of_started(
    daemon_root: &Path,
    run_id: &str,
    payload: &serde_json::Value,
) -> PathBuf {
    if no_repo_of_started(payload) {
        return run_dir_of_started(daemon_root, run_id, payload);
    }
    payload
        .get("target_repo")
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .unwrap_or_else(|| daemon_root.to_path_buf())
}

/// A run dir from its frozen `run_dir` and `target_repo`.
pub(crate) fn run_dir_of(
    daemon_root: &Path,
    run_id: &str,
    run_dir: Option<&str>,
    target_repo: Option<&str>,
) -> PathBuf {
    match run_dir {
        Some(dir) => PathBuf::from(dir),
        None => default_run_dir(
            &target_repo
                .map(PathBuf::from)
                .unwrap_or_else(|| daemon_root.to_path_buf()),
            run_id,
        ),
    }
}

/// The tree a Run's shared nodes, its Manager and its shell work in: `work/`
/// for a Run sans dépôt, its worktree otherwise.
pub fn run_worktree(state: &Runs, run_state: &state::RunState) -> PathBuf {
    shared_tree_in(&run_dir(state, run_state), run_state.place.no_repo)
}

/// Where a node iteration works: its sub-worktree when isolated, the Run's
/// shared tree otherwise; every node of a Run sans dépôt works in `work/`.
pub fn node_working_dir(
    state: &Runs,
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
    isolated: bool,
) -> PathBuf {
    node_tree_in(
        &run_dir(state, run_state),
        run_state.place.no_repo,
        isolated,
        node_id,
        iter,
    )
}

/// The folder a sandboxed Run's harness is told to trust, which covers every
/// session's working folder: the repository, as always, while the run dir is
/// in it; the run dir itself when the Racine des Runs (or a Run sans dépôt)
/// put it elsewhere (CORE-383).
pub fn sandbox_trust_root<'a>(repo_root: &'a Path, run_dir: &'a Path) -> &'a Path {
    if run_dir.starts_with(repo_root) {
        repo_root
    } else {
        run_dir
    }
}

/// A node iteration's sub-worktree, in the Run's run dir.
pub fn sub_worktree(
    state: &Runs,
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> PathBuf {
    sub_worktree_in(&run_dir(state, run_state), node_id, iter)
}

/// A secondary's snapshot, in the Run's run dir.
pub fn secondary_snapshot(state: &Runs, run_state: &state::RunState, alias: &str) -> PathBuf {
    secondary_snapshot_in(&run_dir(state, run_state), alias)
}

/// [`effective_repo_root`] of a Run whose `target_repo` is `target_repo` (a
/// Résumé de Run's, ADR-0084).
pub fn effective_repo_of(state: &Runs, target_repo: Option<&str>) -> PathBuf {
    repo_of(&state.repo_root, target_repo)
}

/// A Run's `target_repo`, else the daemon's root `daemon_root` (ADR-0033).
fn repo_of(daemon_root: &Path, target_repo: Option<&str>) -> PathBuf {
    target_repo
        .map(PathBuf::from)
        .unwrap_or_else(|| daemon_root.to_path_buf())
}

/// The `effective_repo` a Run's surfaces show (the Runs list, the disk
/// health, the reapable Runs): its repository, or `""` for a Run sans dépôt
/// (CORE-383), never the daemon's root it does not live in.
pub fn effective_repo_shown(state: &Runs, no_repo: bool, target_repo: Option<&str>) -> String {
    if no_repo {
        return String::new();
    }
    effective_repo_of(state, target_repo)
        .to_string_lossy()
        .into_owned()
}

/// The Run's own copy of its pipeline, in its run dir.
pub fn run_scoped_pipeline_path(run_dir: &Path) -> PathBuf {
    run_dir.join("pipeline.yaml")
}

/// The Run's own copy of its prompts, in its run dir.
pub fn run_scoped_prompts_dir(run_dir: &Path) -> PathBuf {
    run_dir.join("pipeline.prompts")
}

/// A run's artifacts dir: the durable global store when the run is `Archived` (its
/// repo-local worktree is gone, or going), the live worktree otherwise.
pub fn archived_or_live_artifacts_dir(
    state: &Runs,
    run_state: &state::RunState,
    run_id: &str,
) -> PathBuf {
    let live = run_worktree(state, run_state)
        .join(".pdo")
        .join("artifacts");
    archived_or_live(run_state, run_id, "artifacts", live)
}

/// `entry` of an `Archived` Run's durable store; while its teardown has not
/// copied it there yet, its `live` path while it is still there
/// (ADR draft « l'archivage répond avant le démontage »).
fn archived_or_live(
    run_state: &state::RunState,
    run_id: &str,
    entry: &str,
    live: PathBuf,
) -> PathBuf {
    if run_state.status != state::RunStatus::Archived {
        return live;
    }
    match durable_run_dir(run_id).map(|durable| durable.join(entry)) {
        Some(durable) if durable.exists() || !live.exists() => durable,
        _ => live,
    }
}

/// A run's `pipeline.yaml`: durable store when `Archived`, else the live run-scoped
/// path.
pub fn archived_or_live_pipeline_yaml(
    state: &Runs,
    run_state: &state::RunState,
    run_id: &str,
) -> PathBuf {
    let live = run_scoped_pipeline_path(&run_dir(state, run_state));
    archived_or_live(run_state, run_id, "pipeline.yaml", live)
}

/// A run's prompts dir: durable store when `Archived`, else the live run-scoped path.
pub fn archived_or_live_prompts_dir(
    state: &Runs,
    run_state: &state::RunState,
    run_id: &str,
) -> PathBuf {
    let live = run_scoped_prompts_dir(&run_dir(state, run_state));
    archived_or_live(run_state, run_id, "pipeline.prompts", live)
}

/// The instance registry of the pipeline context. A test binary of the
/// workspace (debug build, run from cargo's build directory: this crate's
/// tests, the composition root's, the daemon's integration tests) keeps it inside
/// its temporary repository, as the pipeline context's own registry does (see
/// [`pdo_pipeline::adapters::registry::instance_pipeline_dir`]): a test never
/// reads the real `~/.pdo/pipelines`.
pub fn instance_pipeline_dir(repo_root: &Path) -> Option<PathBuf> {
    if cfg!(test) || cargo_test_binary() {
        return Some(repo_root.join(".pdo").join("pipelines"));
    }
    pdo_pipeline::adapters::registry::instance_pipeline_dir(repo_root)
}

/// A debug test binary, recognised by where cargo puts it: `<profile>/deps/`
/// up to cargo 1.99, `<profile>/build/<package>/<hash>/out/` since cargo 1.100
/// (its new build-dir layout). The daemon's own binary is never in either.
fn cargo_test_binary() -> bool {
    cfg!(debug_assertions)
        && std::env::current_exe()
            .ok()
            .is_some_and(|exe| is_cargo_test_binary_path(&exe))
}

fn is_cargo_test_binary_path(exe: &Path) -> bool {
    let names: Vec<_> = exe
        .ancestors()
        .skip(1)
        .take(4)
        .map(|dir| dir.file_name().and_then(|name| name.to_str()).unwrap_or(""))
        .collect();
    matches!(names.as_slice(), ["deps", ..] | ["out", _, _, "build"])
}

pub fn resolve_pipeline_path(repo_root: &std::path::Path, pipeline_name: &str) -> PathBuf {
    instance_pipeline_dir(repo_root)
        .unwrap_or_else(|| repo_root.join(".pdo").join("pipelines"))
        .join(format!("{pipeline_name}.yaml"))
}

#[allow(dead_code)]
pub fn repo_pipeline_path(repo_root: &std::path::Path, pipeline_name: &str) -> PathBuf {
    repo_root
        .join(".pdo")
        .join("pipelines")
        .join(format!("{pipeline_name}.yaml"))
}

/// The pipeline a live Run reads: its own copy, else the registry's (a Run
/// whose copy is gone). The registry is the daemon's, never the Run's repo.
pub fn resolve_run_pipeline_path(state: &Runs, run_state: &state::RunState) -> PathBuf {
    let run_scoped = run_scoped_pipeline_path(&run_dir(state, run_state));
    if run_scoped.exists() {
        run_scoped
    } else {
        // A Run sans dépôt reads the daemon's registry, never its run dir's.
        let registry_root = if run_state.place.no_repo {
            state.repo_root.clone()
        } else {
            effective_repo_root(state, run_state)
        };
        resolve_pipeline_path(&registry_root, &run_state.pipeline_name)
    }
}

pub fn dirs_next_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Durable, repo-independent home for a run's preserved outputs (ADR-0020). Under
/// `$HOME`, so it survives `cleanup_run`'s `remove_dir_all(<repo>/.pdo/runs/<id>)`.
/// `None` when `$HOME` is unset — callers skip, never fail teardown.
pub fn durable_run_dir(run_id: &str) -> Option<PathBuf> {
    dirs_next_home().map(|home| home.join(".pdo").join("runs").join(run_id))
}

#[cfg(test)]
mod tests {
    use super::{is_cargo_test_binary_path, sandbox_trust_root};
    use std::path::Path;

    #[test]
    fn the_sandbox_trusts_the_repository_or_the_run_dir_outside_it() {
        let repo = Path::new("/code/api");
        let inside = Path::new("/code/api/.pdo/runs/r1");
        let outside = Path::new("/mnt/runs/api/r1");
        assert_eq!(sandbox_trust_root(repo, inside), repo);
        assert_eq!(sandbox_trust_root(repo, outside), outside);
    }

    #[test]
    fn a_test_binary_is_recognised_in_both_cargo_layouts() {
        // Up to cargo 1.99.
        assert!(is_cargo_test_binary_path(Path::new(
            "/w/target/debug/deps/lifecycle-0123abcd"
        )));
        // Since cargo 1.100 (build-dir layout).
        assert!(is_cargo_test_binary_path(Path::new(
            "/w/target/debug/build/pdo-run/0123abcd/out/lifecycle-0123abcd"
        )));
    }

    #[test]
    fn the_daemon_binary_is_not_a_test_binary() {
        assert!(!is_cargo_test_binary_path(Path::new("/w/target/debug/pdo")));
        assert!(!is_cargo_test_binary_path(Path::new("/usr/local/bin/pdo")));
        assert!(!is_cargo_test_binary_path(Path::new(
            "/w/target/debug/build/out"
        )));
    }
}
