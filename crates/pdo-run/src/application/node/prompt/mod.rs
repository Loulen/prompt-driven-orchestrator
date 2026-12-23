//! A node's prompt: the runtime preamble ([`preamble`]) over what the node
//! reads and writes ([`inputs`]), a `script` node's environment
//! ([`script_env`]), and the Pipeline Manager's own prompt ([`manager`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pdo_pipeline::domain::pipeline::{NodeDef, PipelineDef, PortType};

mod inputs;
mod interface_template;
mod manager;
mod preamble;
mod script_env;
mod sections;

pub use inputs::*;
pub use interface_template::{
    deliver_interface_template, delivered_template, template_delivery_path,
};
pub use manager::*;
pub use preamble::build_preamble;
pub use script_env::*;

/// The image extensions a Run's attachments are told apart by.
pub const ALLOWED_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"];

pub struct InputResolution {
    pub port_name: String,
    /// The upstream node the input comes from.
    pub source_node: String,
    /// A single wire is a one-element list (empty when its upstream has produced
    /// nothing in this Run, ADR-0086); a `repeated`/pooled input is one path
    /// per COMPLETED source iteration (empty when none completed). Never a raw
    /// `iter-*` glob, which could not exclude a failed iter.
    pub paths: Vec<PathBuf>,
    pub repeated: bool,
    /// Sourced from the Start node's user prompt (`_input/output.md`); the entry
    /// node's prompt label adapts to `prompt_required`.
    pub from_start: bool,
    /// The source is a `files` output: each path is a folder to read whole.
    pub folder: bool,
}

pub struct OutputDeclaration {
    pub port_name: String,
    pub path: PathBuf,
    pub port_type: PortType,
}

#[derive(Debug, Clone)]
pub struct ForEachContext {
    pub current_item: String,
    pub current_iter: i64,
    pub total: i64,
}

/// A secondary repo made visible to a node (ADR-0042/0047), already resolved to
/// its **absolute snapshot path** so this pure module never touches the run-dir
/// path math. That path is identical on host and in the sandbox (invariant D3).
///
/// `read_only` is the ADR-0047 opt-in: `false` (the default) means the node may
/// modify/commit/deliver the repo; `true` restores read-only-context semantics.
pub struct SecondaryRepoContext {
    pub alias: String,
    pub abs_path: String,
    pub sha: String,
    /// The branch the snapshot was pinned from; `None` when pinned from `HEAD`.
    pub base_branch: Option<String>,
    pub read_only: bool,
}

/// Build the per-node secondary-repo view from the Run's frozen pins.
///
/// The nodes' sub-worktrees do NOT inherit the snapshots (they are siblings under
/// the run dir and `.pdo/` is gitignored), so a node can only reach a secondary
/// by **absolute path** — hence resolving it here. Shared by both spawn sites, so
/// the preamble and the script env can never disagree.
pub fn secondary_repo_contexts(
    run_dir: &Path,
    pins: &[crate::domain::state::RepoPin],
) -> Vec<SecondaryRepoContext> {
    pins.iter()
        .map(|pin| SecondaryRepoContext {
            alias: pin.alias.clone(),
            abs_path: pdo_workspace::domain::worktree_layout::secondary_snapshot_in(
                run_dir, &pin.alias,
            )
            .to_string_lossy()
            .to_string(),
            sha: pin.sha.clone(),
            base_branch: crate::domain::run_branches::base_branch(pin).map(str::to_string),
            read_only: pin.read_only,
        })
        .collect()
}

pub struct AugmentContext<'a> {
    pub pipeline: &'a PipelineDef,
    pub node: &'a NodeDef,
    pub run_id: &'a str,
    pub iter: i64,
    pub artifacts_dir: &'a Path,
    pub variables: &'a HashMap<String, serde_yaml::Value>,
    #[allow(dead_code)]
    pub daemon_url: &'a str,
    pub foreach_context: Option<ForEachContext>,
    /// For isolated / merge nodes: the per-iteration sub-worktree the
    /// agent must edit in. Set to `None` for nodes that run directly in the
    /// pipeline worktree (non-isolated, switch, loop, etc.).
    pub source_worktree_dir: Option<&'a Path>,
    /// For a NON-isolated agent/script (#654 / ADR-0060): the Run's shared
    /// worktree it works in. Mutually exclusive with `source_worktree_dir` — the
    /// two render the same "Source code edits" section from the two isolations —
    /// and `None` for anything that spawns no session.
    pub shared_worktree_dir: Option<&'a Path>,
    pub input_images: Vec<String>,
    /// Non-image files uploaded alongside the prompt (#779), discovered in
    /// `_input/` at spawn like `input_images`. Entry nodes only.
    pub input_files: Vec<String>,
    /// Whether the Start node's user prompt carries non-whitespace content.
    /// Precomputed by the daemon (which owns the artifacts dir and the read
    /// error) so `build_preamble` stays pure. Only consulted for the
    /// prompt-optional entry-node preamble.
    pub start_prompt_present: bool,
    /// Per upstream source node, the iteration whose artifacts this NodeRun reads
    /// — the source's latest COMPLETED iteration. A source absent from the map
    /// falls back to the consumer's own `iter` (positional), preserving
    /// override/injection flows where nothing has completed yet.
    pub source_iters: HashMap<String, i64>,
    /// Per source node feeding a `repeated` incoming edge, its COMPLETED
    /// iterations (ascending). Precomputed by the daemon: this module is pure and
    /// cannot hold a `RunState`. A source absent from the map (or mapping to an
    /// empty `Vec`) pools nothing — failed iterations stay quarantined, and no raw
    /// `iter-*` glob is ever handed to an agent or script.
    pub repeated_iters: HashMap<String, Vec<i64>>,
    /// The upstream nodes with nothing to read, and why
    /// ([`crate::domain::input_resolution::absent_sources`]): their inputs are
    /// named absent in the preamble instead of pointing at a file that does not
    /// exist — not available yet (ADR-0086), or a branch not taken (ADR-0082).
    /// Precomputed by the daemon, like `source_iters`.
    pub absent_sources: HashMap<String, crate::domain::input_resolution::Absence>,
    /// Secondary repos visible to this node; empty for a mono-repo Run. Nodes
    /// reach these ONLY by absolute path, so `build_preamble` prints the paths and
    /// `build_script_env` exposes them as `PDO_SECONDARY_REPOS` plus
    /// `PDO_WRITABLE_SECONDARY_REPOS`.
    pub secondary_repos: Vec<SecondaryRepoContext>,
    /// The sub-worktree was reused **in place** at `restart_node`, so a prior
    /// agent's uncommitted work is still there. Always `false` on the start/retry
    /// path, where a reuse is unreachable by construction.
    pub reused_sub_worktree: bool,
    /// Every interrupted git operation the reused sub-worktree carries, in scan
    /// order — `index.lock` FIRST, because its instruction ("remove it before
    /// anything else") depends on that position. Empty means no notice.
    pub interrupted_git_ops: &'a [String],
    /// The partial output a previous INTERRUPTED attempt left on disk for this
    /// iteration (ADR-0049). A same-iter re-spawn never wipes it, so
    /// `build_preamble` surfaces it as input to build on — never a target to
    /// clobber. Empty on a first spawn and on a clean restart.
    pub partial_outputs: &'a [std::path::PathBuf],
    /// The text the extensions place at the very top of the preamble (API
    /// 0.8), before `# PDO Runtime Preamble`; `None` when they give none.
    pub extension_preamble: Option<&'a str>,
    /// The instance's Public URL the session receives as `PDO_PUBLIC_URL`.
    /// Every launch carries it (the core adds it to the launch's contribution,
    /// the machine's address by default); `None` only for a context built
    /// without a launch, and the preamble then says nothing of it.
    pub public_url: Option<&'a str>,
    /// The node's harness declares a native question tool PDO frames with its
    /// hooks (CORE-349 / CORE-350): they declare the wait as the dialog opens,
    /// so the preamble tells the agent not to declare it itself before the
    /// dialog. Precomputed off the harness catalogue at spawn, like the other
    /// fields; `false` for a script node or a context built without a launch.
    pub question_tool_framed: bool,
    /// The branch the Run started from
    /// ([`crate::domain::run_branches::source_branch`]), which the session also
    /// receives as `PDO_SOURCE_BRANCH`; `None` for a Run cut from `HEAD`.
    pub source_branch: Option<&'a str>,
}

/// Whether `harness` declares a native question tool PDO frames with its hooks
/// ([`AugmentContext::question_tool_framed`]): read off the catalogue
/// (ADR-0051), never off the name. `None` (a script node) frames nothing.
pub fn question_tool_framed(harness: Option<&str>) -> bool {
    harness.is_some_and(|h| pdo_harness::probes::question_tool(h).is_some())
}

/// The prompt a session receives: the preamble, the author's prompt, the
/// Consigne du modèle when the delivered template has one (CORE-627), then the
/// toggles' invocation lines. Without template nor toggle, the preamble and
/// the author's prompt only.
pub fn build_full_prompt(ctx: &AugmentContext<'_>, role_prompt: &str) -> String {
    let mut prompt = format!("{}---\n\n{role_prompt}", build_preamble(ctx));
    if let Some(usage) = interface_template::usage_prompt(ctx.node) {
        prompt.push_str(&format!("\n\n---\n\n{}", usage.trim_end()));
    }
    if let Some(lines) = toggle_invocations(ctx.node.interactive, ctx.node.orchestrator) {
        prompt.push_str(&format!("\n\n---\n\n{lines}"));
    }
    prompt
}

/// The invocation lines PDO files AFTER the role prompt for the node's toggles
/// (#588 / ADR-0069 §2): `/pdo-interactive` when `interactive` is on,
/// `/pdo-orchestrate` when `orchestrator` is on, in that **spawn order**, one per
/// line, and nothing else — no prose (the seeded skill carries the conduct).
/// Rendered to the session, never editable, never in the author's textarea; the
/// inspector mirrors this exact text under the prompt (`NodeInspector`), byte
/// for byte, so the toggle and the text cannot drift. `None` when no toggle is
/// on: the prompt is then byte-identical to a plain node's.
pub fn toggle_invocations(interactive: bool, orchestrator: bool) -> Option<String> {
    let mut lines: Vec<&str> = Vec::new();
    if interactive {
        lines.push("/pdo-interactive");
    }
    if orchestrator {
        lines.push("/pdo-orchestrate");
    }
    if lines.is_empty() {
        return None;
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Some(out)
}

#[cfg(test)]
mod tests;
