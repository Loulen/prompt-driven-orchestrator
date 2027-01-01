//! The **Run de session** (CONTEXT.md): a Run of one agent, opened by an
//! extension under a key of its own, driven by its gestures and by whoever
//! holds its terminal, and which never completes. Its `RunStarted` carries
//! what it was opened with ([`SESSION`]); each gesture on it is a
//! `CommandIssued` of its log, and the session its extension reads is the fold
//! of that log ([`record::record_of`]).

pub mod opener;
pub mod record;
pub mod scope;

use std::path::{Path, PathBuf};

use pdo_extension_api::{HostedConfig, OpenSession};
use pdo_harness::agent_choice::AgentChoice;
use pdo_kernel::Actor;
use pdo_pipeline::domain::pipeline::{parse_pipeline, PipelineDef};
use pdo_session::domain::hosted_target::HostedTarget;
use pdo_session::domain::names::{session_run_session_name, HOSTED_NODE};
use pdo_session::domain::support::SUPPORT_OPENER;
use serde::{Deserialize, Serialize};

use crate::domain::event::{Event, EventKind};

/// The key of a `RunStarted` payload that makes a Run a Run de session.
pub const SESSION: &str = "session";

/// Its commands, in the log of the Run.
pub const TERMINATE: &str = "session_terminate";
pub const RELAUNCH: &str = "session_relaunch";
pub const CONFIGURE: &str = "session_configure";
pub const ZOOM: &str = "session_zoom";

/// The iteration its agent runs at: a relaunch is another Tentative of it.
pub const ITER: i64 = 1;

/// What a Run de session was opened with, its configuration and who started
/// it as its commands left them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionRun {
    /// The extension that opened it.
    pub extension: String,
    pub open: OpenSession,
    /// The folder of the daemon's machine it works in, used as it is: the core
    /// writes nothing in it. `None`: in its Run's own tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_place: Option<PathBuf>,
    /// Who opened it, or relaunched it last.
    #[serde(skip)]
    pub starter: Option<Actor>,
}

impl SessionRun {
    pub fn new(extension: &str, open: &OpenSession, in_place: Option<PathBuf>) -> Self {
        Self {
            extension: extension.to_string(),
            open: open.clone(),
            in_place,
            starter: None,
        }
    }

    /// The session a `RunStarted` payload opens; `None` for any other Run.
    pub fn of_started(payload: &serde_json::Value) -> Option<Self> {
        serde_json::from_value(payload.get(SESSION)?.clone()).ok()
    }

    /// Whether it is an Agent de support, which the core opens for a person.
    pub fn is_support(&self) -> bool {
        self.extension == SUPPORT_OPENER
    }

    /// What the Operations on the session of the Run `run_id` are asked on.
    pub fn target(&self, run_id: &str) -> HostedTarget {
        HostedTarget::new(
            &session_run_session_name(run_id),
            &self.extension,
            &self.open.key,
            self.open.project.as_deref(),
        )
    }

    /// The name of its Run, as people read it: the title its extension gave,
    /// else its id and the key.
    pub fn run_name(&self) -> String {
        match self.open.title.as_deref().map(str::trim) {
            Some(title) => title.to_string(),
            None => format!("{}: {}", self.extension, self.open.key),
        }
    }
}

/// The agent `config` asks for, for the Run tier of its Run; `None` when it
/// names nothing. `default_harness` when it names no harness.
pub fn agent_choice(config: &HostedConfig, default_harness: &str) -> Option<AgentChoice> {
    let named = |value: &Option<String>| {
        let value = value.as_deref()?.trim();
        (!value.is_empty()).then(|| value.to_string())
    };
    let (harness, model, effort) = (
        named(&config.harness),
        named(&config.model),
        named(&config.effort),
    );
    if harness.is_none() && model.is_none() && effort.is_none() {
        return None;
    }
    Some(AgentChoice::Custom {
        harness: harness.unwrap_or_else(|| default_harness.to_string()),
        model,
        effort,
    })
}

/// The command `event` issued on a Run de session, with its payload.
pub fn command_of(event: &Event) -> Option<(&str, &serde_json::Value)> {
    if event.kind != EventKind::CommandIssued {
        return None;
    }
    let payload = event.payload.as_ref()?;
    Some((payload.get("command")?.as_str()?, payload))
}

/// The command `command` on the Run de session `run_id`, for its log.
pub fn command(run_id: &str, command: &str, mut payload: serde_json::Value) -> Event {
    payload["command"] = serde_json::json!(command);
    of_run(run_id, EventKind::CommandIssued, payload)
}

/// The end of the Run de session `run_id`, for `cause`.
pub fn halted_by(run_id: &str, cause: &str) -> Event {
    let payload = serde_json::json!({ "message": cause });
    of_run(run_id, EventKind::RunHalted, payload)
}

fn of_run(run_id: &str, kind: EventKind, payload: serde_json::Value) -> Event {
    Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: None,
        iter: None,
        payload: Some(payload),
    }
}

/// The configuration a [`CONFIGURE`] carries.
pub fn configuration_of(payload: &serde_json::Value) -> Option<HostedConfig> {
    serde_json::from_value(payload.get("config")?.clone()).ok()
}

/// The pipeline of a Run de session: its one agent, interactive, wired to
/// nothing, not even to the `Start` and the `End` every pipeline has: it starts
/// with its Run, and nothing completes it.
pub fn pipeline_yaml(name: &str) -> String {
    let name = serde_json::json!(name);
    format!(
        "\
name: {name}
prompt_required: false
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
  - id: {HOSTED_NODE}
    name: {name}
    type: agent
    interactive: true
    isolated_worktree: false
"
    )
}

/// [`pipeline_yaml`], read.
pub fn pipeline_of(yaml: &str) -> Result<PipelineDef, String> {
    parse_pipeline(yaml)
        .map(|parsed| parsed.pipeline)
        .map_err(|e| e.to_string())
}

/// Where the agent of `run` works: the folder it was opened in, else its Run's
/// `tree`.
pub fn working_dir<'a>(session: &'a SessionRun, tree: &'a Path) -> &'a Path {
    session.in_place.as_deref().unwrap_or(tree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_pipeline::domain::pipeline::NodeType;

    #[test]
    fn its_pipeline_is_one_interactive_agent_wired_to_nothing() {
        let pipeline = pipeline_of(&pipeline_yaml("notes: \"plan\"")).unwrap();
        assert_eq!(pipeline.name, "notes: \"plan\"");
        assert!(!pipeline.prompt_required);
        assert!(pipeline.edges.is_empty());
        let [start, end, node] = pipeline.nodes.as_slice() else {
            panic!(
                "one agent between a start and an end, not {:?}",
                pipeline.nodes
            );
        };
        assert_eq!(start.node_type, NodeType::Start);
        assert_eq!(end.node_type, NodeType::End);
        assert_eq!(node.id, HOSTED_NODE);
        assert_eq!(node.node_type, NodeType::Agent);
        assert!(node.interactive);
        assert!(
            pdo_pipeline::domain::pipeline::start_leads_nowhere(&pipeline).is_none(),
            "it starts by itself"
        );
    }

    #[test]
    fn it_chooses_an_agent_only_when_its_configuration_names_one() {
        assert_eq!(agent_choice(&HostedConfig::default(), "claude"), None);
        let blank = HostedConfig::default().with_model("  ");
        assert_eq!(agent_choice(&blank, "claude"), None);
        assert_eq!(
            agent_choice(&HostedConfig::default().with_model("opus"), "claude"),
            Some(AgentChoice::Custom {
                harness: "claude".into(),
                model: Some("opus".into()),
                effort: None,
            })
        );
    }

    #[test]
    fn it_reads_back_what_it_was_opened_with() {
        let open = OpenSession::agent("k").in_project("p1");
        let session = SessionRun::new("test", &open, Some("/w".into()));
        let payload = serde_json::json!({ SESSION: session });
        assert_eq!(SessionRun::of_started(&payload), Some(session.clone()));
        assert_eq!(session.run_name(), "test: k");
        let titled = SessionRun::new("test", &open.clone().titled(" Plan "), None);
        assert_eq!(titled.run_name(), "Plan");
        assert_eq!(working_dir(&session, Path::new("/tree")), Path::new("/w"));
        assert_eq!(SessionRun::of_started(&serde_json::json!({})), None);
    }
}
