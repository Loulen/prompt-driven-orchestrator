//! What the daemon registers for an installed extension: an [`Extension`]
//! whose manifest, screen and routes come from its handshake and whose hooks
//! cross the channel to its process. The core's contexts cannot tell it from a
//! compiled extension.
//!
//! `cli` / `run_cli`, `skills` and `on_call` (the Appel entre Extensions) cross
//! it too, with the bytes of a command line in base64.
//!
//! Every hook is forwarded except `runner_provider`, `runner_transport` and
//! `runner_private_dirs` (a Runner cannot be provided by an installed extension), and only if the
//! extension declared it. When the process is down, past its deadline or
//! answers nonsense, the hook answers the neutral answer: `authorize` refuses,
//! `validate_create` refuses, every other hook takes the trait's default.

use std::sync::Arc;
use std::time::Duration;

use pdo_extension_api::channel::*;
use pdo_extension_api::{
    Actor, ActorDisplay, Admission, Attributes, Authorization, BugReport, BugReportDestination,
    BugReportSent, CallRefused, CliInvocation, CliOutput, CliSpec, EntityRef, Extension,
    ExtensionCall, ExtensionSkill, GitEnv, GitOperation, GuardEnd, Manifest, NodeEnv, NodeLaunch,
    Operation, RequestParts, ResourceKind, SessionLaunch, TriggerRef, UiContributions, Verb,
};

/// A command line may run as long as the user lets it.
const CLI_DEADLINE: Duration = Duration::from_secs(600);
/// An Appel entre Extensions is a question, not a job.
const CALL_DEADLINE: Duration = Duration::from_secs(30);

use super::link::Link;

/// The registered face of an installed extension.
pub struct RemoteExtension {
    manifest: Manifest,
    ui: Option<UiContributions>,
    cli: Option<CliSpec>,
    skills: Vec<ExtensionSkill>,
    link: Arc<Link>,
}

impl RemoteExtension {
    pub(super) fn new(handshake: &Handshake, link: Arc<Link>) -> Self {
        Self {
            manifest: handshake.manifest.clone(),
            ui: handshake.ui.clone(),
            cli: handshake.cli.clone(),
            skills: handshake.skills.clone(),
            link,
        }
    }

    /// Whether `operation` restarts, updates or removes this very extension.
    fn is_own_repair(&self, operation: &Operation) -> bool {
        let repair = match &operation.verb {
            Verb::Delete | Verb::Update => true,
            Verb::Action(action) => action == "restart",
            _ => false,
        };
        repair
            && operation.resource == ResourceKind::InstalledExtension
            && operation.target.as_deref() == Some(self.link.id())
    }

    fn unavailable(&self) -> String {
        format!("the extension `{}` is unavailable", self.link.id())
    }
}

impl Extension for RemoteExtension {
    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn ui(&self) -> Option<UiContributions> {
        self.ui.clone()
    }

    fn cli(&self) -> Option<CliSpec> {
        self.cli.clone()
    }

    fn run_cli(&self, invocation: &CliInvocation) -> CliOutput {
        use base64::engine::general_purpose::STANDARD as BASE64;
        use base64::Engine;
        let request = CliRequest {
            args: invocation.args.clone(),
            stdin: BASE64.encode(&invocation.stdin),
            actor: invocation.actor.clone(),
            cwd: invocation.cwd.as_ref().map(|cwd| cwd.display().to_string()),
        };
        let answer = serde_json::to_vec(&request)
            .map_err(|e| e.to_string())
            .and_then(|body| self.link.relay(CLI_PATH, &body, CLI_DEADLINE))
            .and_then(|bytes| {
                serde_json::from_slice::<CliReply>(&bytes)
                    .map_err(|e| format!("its answer is not as expected: {e}"))
            })
            .and_then(|reply| {
                let bytes = |text: &str| BASE64.decode(text.as_bytes()).map_err(|e| e.to_string());
                let mut output = CliOutput::success(bytes(&reply.stdout)?);
                output.stderr = bytes(&reply.stderr)?;
                output.code = reply.code;
                Ok(output)
            });
        answer.unwrap_or_else(|why| {
            CliOutput::failure(1, format!("cannot run its command line: {why}\n"))
        })
    }

    fn skills(&self) -> Vec<ExtensionSkill> {
        self.skills.clone()
    }

    fn on_call(&self, call: &ExtensionCall) -> Result<serde_json::Value, CallRefused> {
        let reply = serde_json::to_vec(call)
            .map_err(|e| e.to_string())
            .and_then(|body| self.link.relay(CALL_PATH, &body, CALL_DEADLINE))
            .and_then(|bytes| {
                serde_json::from_slice::<CallReply>(&bytes)
                    .map_err(|e| format!("its answer is not as expected: {e}"))
            });
        match reply {
            Ok(answer) => answer,
            Err(why) => Err(CallRefused::failed(why)),
        }
    }

    fn identify(&self, request: &RequestParts) -> Option<Actor> {
        self.link
            .ask::<_, Option<Actor>>(Hook::Identify, &RequestHead::of(request))
            .flatten()
    }

    fn admit(&self, request: &RequestParts) -> Admission {
        self.link
            .ask::<_, Option<Admission>>(Hook::Admit, &RequestHead::of(request))
            .flatten()
            .unwrap_or(Admission::Admit)
    }

    fn display_name(&self, actor: &Actor) -> Option<ActorDisplay> {
        self.link
            .ask::<_, DisplayAnswer>(
                Hook::DisplayName,
                &ActorRequest {
                    actor: actor.clone(),
                },
            )
            .and_then(|answer| answer.display)
    }

    fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
        // A down extension refuses, except the gestures that bring it back:
        // restarting or removing it. Otherwise the one that vetoes everything
        // would lock its own repair out, with no process left to say yes.
        if self.is_own_repair(operation) && self.link.is_unavailable() {
            return Authorization::Allow;
        }
        self.link
            .ask(
                Hook::Authorize,
                &AuthorizeRequest {
                    actor: actor.clone(),
                    operation: operation.clone(),
                },
            )
            // Undeclared, the extension never vetoes. Declared and silent, it refuses.
            .unwrap_or_else(|| {
                if self.link.declares(Hook::Authorize) {
                    Authorization::deny(self.unavailable())
                } else {
                    Authorization::Allow
                }
            })
    }

    fn on_create(&self, actor: &Actor, entity: &EntityRef) -> Attributes {
        self.on_create_with_data(actor, entity, None)
    }

    fn on_create_with_data(
        &self,
        actor: &Actor,
        entity: &EntityRef,
        data: Option<&serde_json::Value>,
    ) -> Attributes {
        self.link
            .ask(
                Hook::OnCreate,
                &CreateRequest {
                    actor: actor.clone(),
                    entity: entity.clone(),
                    data: data.cloned(),
                },
            )
            .unwrap_or_default()
    }

    fn validate_create(
        &self,
        actor: &Actor,
        kind: &ResourceKind,
        value: &serde_json::Value,
    ) -> Result<(), String> {
        let answer: Option<ValidateAnswer> = self.link.ask(
            Hook::ValidateCreate,
            &ValidateRequest {
                actor: actor.clone(),
                kind: kind.clone(),
                value: value.clone(),
            },
        );
        match answer {
            Some(answer) => answer.refused.map_or(Ok(()), Err),
            None if self.link.declares(Hook::ValidateCreate) => Err(self.unavailable()),
            None => Ok(()),
        }
    }

    fn on_event(&self, event: &serde_json::Value) {
        self.link.tell(
            Hook::OnEvent,
            &EventRequest {
                event: event.clone(),
            },
        );
    }

    fn node_env(&self, launch: &NodeLaunch) -> NodeEnv {
        self.link.ask(Hook::NodeEnv, launch).unwrap_or_default()
    }

    fn node_preamble(&self, launch: &NodeLaunch) -> Option<String> {
        self.link
            .ask::<_, TextAnswer>(Hook::NodePreamble, launch)
            .and_then(|answer| answer.text)
    }

    fn session_env(&self, launch: &SessionLaunch) -> NodeEnv {
        self.link.ask(Hook::SessionEnv, launch).unwrap_or_default()
    }

    fn session_preamble(&self, launch: &SessionLaunch) -> Option<String> {
        self.link
            .ask::<_, TextAnswer>(Hook::SessionPreamble, launch)
            .and_then(|answer| answer.text)
    }

    fn trigger_suspension(&self, trigger: &TriggerRef) -> Option<String> {
        self.link
            .ask::<_, TextAnswer>(Hook::TriggerSuspension, trigger)
            .and_then(|answer| answer.text)
    }

    fn git_env(&self, operation: &GitOperation) -> GitEnv {
        self.link.ask(Hook::GitEnv, operation).unwrap_or_default()
    }

    fn bug_report_destinations(&self, actor: &Actor) -> Vec<BugReportDestination> {
        self.link
            .ask(
                Hook::BugReportDestinations,
                &ActorRequest {
                    actor: actor.clone(),
                },
            )
            .unwrap_or_default()
    }

    fn receive_bug_report(
        &self,
        actor: &Actor,
        report: &BugReport,
    ) -> Result<BugReportSent, String> {
        self.link
            .ask::<_, Result<BugReportSent, String>>(
                Hook::ReceiveBugReport,
                &BugReportRequest {
                    actor: actor.clone(),
                    report: report.clone(),
                },
            )
            .unwrap_or_else(|| Err(self.unavailable()))
    }

    fn guard_ended(&self, end: &GuardEnd) {
        self.link.tell(Hook::GuardEnded, end);
    }
}

/// The registered face of an installed extension, against a stand-in for its
/// process: a socket that records what each hook sends and answers what the
/// test says. Every hook that crosses the channel is asked once and its answer
/// read; a process that is down, silent, failing or nonsensical gives the
/// neutral answer.
#[cfg(test)]
mod tests {

    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use pdo_extension_api::channel::*;
    use pdo_extension_api::*;
    use serde_json::{json, Value};

    use super::RemoteExtension;
    use crate::installed::link::Link;
    use crate::installed::supervisor::Target;

    /// What a stand-in process saw.
    type Seen = Arc<Mutex<Vec<(String, Value)>>>;

    /// A process that answers every hook `reply(path, body)` gives (status, JSON
    /// text), and records the requests.
    struct Stand {
        link: Arc<Link>,
        seen: Seen,
        _dir: tempfile::TempDir,
    }

    fn stand_in(
        declared: Option<Vec<Hook>>,
        reply: impl Fn(&str, &Value) -> (u16, String) + Send + 'static,
    ) -> (RemoteExtension, Stand) {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("p.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let seen: Seen = Seen::default();
        let record = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut bytes = Vec::new();
                let mut chunk = [0u8; 4096];
                let (path, body) = loop {
                    let n = stream.read(&mut chunk).unwrap_or(0);
                    bytes.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if body.len() >= length {
                            let path = head.split_whitespace().nth(1).unwrap().to_string();
                            break (path, serde_json::from_str(body).unwrap_or(Value::Null));
                        }
                    }
                    if n == 0 {
                        return;
                    }
                };
                let (status, answer) = reply(&path, &body);
                record.lock().unwrap().push((path, body));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        let handshake = Handshake {
            channel: CHANNEL_VERSION,
            manifest: Manifest::new("stand", "Stand", "0.1.0"),
            ui: None,
            cli: None,
            routes: false,
            skills: Vec::new(),
            hooks: declared.clone(),
            contract: Some(pdo_extension_api::CONTRACT_VERSION),
        };
        let link = Arc::new(Link::new("stand"));
        link.up(
            Target {
                socket,
                secret: "s3cret".into(),
            },
            declared.map(HookSet::of),
        );
        (
            RemoteExtension::new(&handshake, link.clone()),
            Stand {
                link,
                seen,
                _dir: dir,
            },
        )
    }

    fn alice() -> Actor {
        Actor::Identified {
            namespace: "test".into(),
            id: "alice".into(),
        }
    }

    fn answers(path: &str) -> (u16, String) {
        let body = match path.trim_start_matches(HOOK_PREFIX) {
            "identify" => json!({ "kind": "identified", "namespace": "test", "id": "alice" }),
            "admit" => json!({ "admission": "refuse", "reason": "sign in" }),
            "display_name" => json!({ "display": { "name": "Alice" } }),
            "authorize" => json!({ "decision": "deny", "reason": "no", "sentence": "Not today." }),
            "on_create" => json!({ "started_by": "alice" }),
            "validate_create" => json!({ "refused": "nope" }),
            "node_env" | "session_env" => json!({ "HELLO": "monde" }),
            "node_preamble" | "session_preamble" | "trigger_suspension" => {
                json!({ "text": "words" })
            }
            "git_env" => json!({ "env": { "GIT_X": "1" }, "label": "token", "hint": null }),
            "bug_report_destinations" => {
                json!([{ "id": "inbox", "label": "Inbox", "accepts_prompts": false, "icon": null }])
            }
            "receive_bug_report" => json!({ "Ok": { "reference": "BUG-1", "link": "/b/1" } }),
            _ => return (204, String::new()),
        };
        (200, body.to_string())
    }

    fn launch() -> NodeLaunch {
        NodeLaunch::new("r1", "n1", 1, NodeKind::Agent, "/repo")
    }

    fn session() -> SessionLaunch {
        SessionLaunch::new(SessionRef::new("s1", SessionKind::Manager)).started_by(alice())
    }

    fn parts() -> RequestParts {
        axum::http::Request::builder()
            .uri("/runs")
            .header("x-who", "alice")
            .body(())
            .unwrap()
            .into_parts()
            .0
    }

    #[test]
    fn every_hook_crosses_the_channel_and_its_answer_is_read() {
        let (remote, stand) = stand_in(None, |path, _| answers(path));
        let op = Operation::new(ResourceKind::Run, Verb::Create);
        let entity = EntityRef::new(ResourceKind::Run, "r1");
        let trigger = TriggerRef::new("t1", "Nightly", None);
        let git = GitOperation::new(alice(), "https://h/a.git", GitOperationKind::Clone);
        let end = GuardEnd::of(
            &GitOperation::guard(alice(), "/repo", GuardRun::new("g1", None)),
            GuardOutcome::Passed,
        )
        .unwrap();
        let report = BugReport::new("inbox", "t", "x", BugReportFields::default());

        assert_eq!(remote.identify(&parts()), Some(alice()));
        assert_eq!(remote.admit(&parts()), Admission::refuse("sign in"));
        assert_eq!(
            remote.display_name(&alice()),
            Some(ActorDisplay::new("Alice"))
        );
        assert_eq!(
            remote.authorize(&alice(), &op),
            Authorization::deny("no").saying("Not today.")
        );
        assert_eq!(
            remote.on_create_with_data(&alice(), &entity, Some(&json!(1))),
            Attributes::from([("started_by".to_string(), "alice".to_string())])
        );
        assert_eq!(
            remote.validate_create(&alice(), &ResourceKind::Run, &json!("x")),
            Err("nope".to_string())
        );
        remote.on_event(&json!({ "kind": "RunCreated" }));
        assert_eq!(remote.node_env(&launch())["HELLO"], "monde");
        assert_eq!(remote.node_preamble(&launch()).as_deref(), Some("words"));
        assert_eq!(remote.session_env(&session())["HELLO"], "monde");
        assert_eq!(
            remote.session_preamble(&session()).as_deref(),
            Some("words")
        );
        assert_eq!(
            remote.trigger_suspension(&trigger).as_deref(),
            Some("words")
        );
        let env = remote.git_env(&git);
        assert_eq!(
            (env.env["GIT_X"].as_str(), env.label.as_deref()),
            ("1", Some("token"))
        );
        assert_eq!(remote.bug_report_destinations(&alice())[0].id, "inbox");
        assert_eq!(
            remote.receive_bug_report(&alice(), &report),
            Ok(BugReportSent::new("BUG-1", "/b/1"))
        );
        remote.guard_ended(&end);

        let seen = stand.seen.lock().unwrap();
        let paths: Vec<&str> = seen.iter().map(|(p, _)| p.as_str()).collect();
        let expected: Vec<String> = [
            Hook::Identify,
            Hook::Admit,
            Hook::DisplayName,
            Hook::Authorize,
            Hook::OnCreate,
            Hook::ValidateCreate,
            Hook::OnEvent,
            Hook::NodeEnv,
            Hook::NodePreamble,
            Hook::SessionEnv,
            Hook::SessionPreamble,
            Hook::TriggerSuspension,
            Hook::GitEnv,
            Hook::BugReportDestinations,
            Hook::ReceiveBugReport,
            Hook::GuardEnded,
        ]
        .iter()
        .map(|h| h.path())
        .collect();
        assert_eq!(paths, expected, "each hook, once, on its own path");
        // What the extension is sent is what the types serialise to.
        assert_eq!(seen[3].1["operation"]["resource"], "run");
        assert_eq!(seen[1].1["headers"], json!([["x-who", "alice"]]));
        assert_eq!(seen[4].1["data"], json!(1));
    }

    #[test]
    fn a_hook_the_extension_did_not_declare_is_never_sent() {
        let (remote, stand) = stand_in(Some(vec![Hook::OnEvent]), |path, _| answers(path));
        let op = Operation::new(ResourceKind::Run, Verb::Create);

        // Undeclared, the extension never vetoes nor refuses: the neutral answer,
        // not the « unavailable » one a silent declared hook gets.
        assert_eq!(remote.authorize(&alice(), &op), Authorization::Allow);
        assert_eq!(
            remote.validate_create(&alice(), &ResourceKind::Run, &json!(1)),
            Ok(())
        );
        assert_eq!(remote.identify(&parts()), None);
        assert!(remote.node_env(&launch()).is_empty());
        remote.on_event(&json!({}));

        let seen = stand.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, Hook::OnEvent.path());
    }

    #[test]
    fn a_process_that_is_down_refuses_authorize_and_validate_and_the_rest_is_neutral() {
        let (remote, stand) = stand_in(None, |path, _| answers(path));
        stand.link.down();
        let op = Operation::new(ResourceKind::Run, Verb::Create);

        let Authorization::Deny { reason, .. } = remote.authorize(&alice(), &op) else {
            panic!("a down extension refuses");
        };
        assert!(reason.contains("`stand` is unavailable"), "{reason}");
        assert!(remote
            .validate_create(&alice(), &ResourceKind::Run, &json!(1))
            .unwrap_err()
            .contains("unavailable"));
        assert!(remote
            .receive_bug_report(
                &alice(),
                &BugReport::new("d", "t", "x", BugReportFields::default())
            )
            .is_err());
        assert_eq!(remote.identify(&parts()), None);
        assert_eq!(remote.admit(&parts()), Admission::Admit);
        assert_eq!(remote.display_name(&alice()), None);
        assert!(remote
            .on_create(&alice(), &EntityRef::new(ResourceKind::Run, "r"))
            .is_empty());
        assert!(remote.node_env(&launch()).is_empty());
        assert_eq!(remote.node_preamble(&launch()), None);
        assert!(remote.session_env(&session()).is_empty());
        assert_eq!(remote.session_preamble(&session()), None);
        assert_eq!(
            remote.trigger_suspension(&TriggerRef::new("t", "T", None)),
            None
        );
        assert!(remote
            .git_env(&GitOperation::new(alice(), "u", GitOperationKind::Fetch))
            .is_empty());
        assert!(remote.bug_report_destinations(&alice()).is_empty());
        assert!(
            stand.seen.lock().unwrap().is_empty(),
            "nothing is sent to a process that is not there"
        );
    }

    #[test]
    fn a_down_extension_does_not_lock_out_its_own_repair() {
        let (remote, stand) = stand_in(None, |path, _| answers(path));
        let on =
            |verb: Verb, id: &str| Operation::new(ResourceKind::InstalledExtension, verb).on(id);

        // Up, it decides (here it refuses everything).
        assert!(!remote
            .authorize(&alice(), &on(Verb::Delete, "stand"))
            .is_allowed());

        stand.link.down();
        // Down, the gestures that bring it back go through: restart and remove it.
        assert!(remote
            .authorize(&alice(), &on(Verb::Action("restart".into()), "stand"))
            .is_allowed());
        assert!(remote
            .authorize(&alice(), &on(Verb::Delete, "stand"))
            .is_allowed());
        // Nothing else: not another extension's repair, not installing, not a Run.
        assert!(!remote
            .authorize(&alice(), &on(Verb::Delete, "other"))
            .is_allowed());
        assert!(!remote
            .authorize(
                &alice(),
                &Operation::new(ResourceKind::InstalledExtension, Verb::Create)
            )
            .is_allowed());
        assert!(!remote
            .authorize(
                &alice(),
                &Operation::new(ResourceKind::Run, Verb::Delete).on("stand")
            )
            .is_allowed());
    }

    #[test]
    fn an_error_status_and_nonsense_give_the_neutral_answer() {
        let (remote, _stand) =
            stand_in(None, |path, _| match path.trim_start_matches(HOOK_PREFIX) {
                "authorize" => (500, "the hook panicked".into()),
                "node_env" => (200, "not json".into()),
                _ => answers(path),
            });
        let op = Operation::new(ResourceKind::Run, Verb::Create);
        assert!(
            !remote.authorize(&alice(), &op).is_allowed(),
            "a panic in authorize refuses"
        );
        assert!(remote.node_env(&launch()).is_empty());
        assert_eq!(
            remote.node_preamble(&launch()).as_deref(),
            Some("words"),
            "the next hook is asked as usual"
        );
    }

    #[test]
    fn a_hook_past_its_deadline_gives_the_neutral_answer_and_the_next_waits_no_more() {
        let (remote, stand) = stand_in(None, |path, _| {
            if path.ends_with("authorize") {
                std::thread::sleep(Duration::from_millis(1800));
            }
            answers(path)
        });
        let op = Operation::new(ResourceKind::Run, Verb::Create);

        let started = Instant::now();
        assert!(
            !remote.authorize(&alice(), &op).is_allowed(),
            "silent: refused"
        );
        let first = started.elapsed();
        assert!(
            first >= Duration::from_millis(900) && first < Duration::from_millis(1700),
            "{first:?}"
        );

        // The extension is not asked again while it is tripped.
        let started = Instant::now();
        for _ in 0..20 {
            assert!(!remote.authorize(&alice(), &op).is_allowed());
        }
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(
            stand.seen.lock().unwrap().len(),
            0,
            "the slow request never completed"
        );
    }

    #[test]
    fn a_process_that_cuts_the_connection_is_down_for_a_moment() {
        let (remote, stand) = stand_in(None, |path, _| answers(path));
        // Point the link at a socket nobody listens on.
        stand.link.up(
            Target {
                socket: "/nonexistent/p.sock".into(),
                secret: "x".into(),
            },
            None,
        );
        assert_eq!(remote.node_preamble(&launch()), None);
        assert!(!remote
            .authorize(&alice(), &Operation::new(ResourceKind::Run, Verb::Create))
            .is_allowed());
    }
}
