use crate::{
    Actor, ActorDisplay, Attributes, Authorization, EntityRef, ExtensionCalling, ExtensionEvent,
    HarnessesQuery, HarnessesUnread, HostedConfig, HostedGesture, HostedRefusal, HostedSession,
    LiveArtifact, NewRun, NodeNotWritten, NodeWrite, NodeWriting, OpenSession, OperationApplied,
    PipelineHarnessesRead, Presence, PublicUrlRead, Resource, RunCostRead, RunCreation,
    RunEventsRead, RunMergeStateRead, RunNames, RunNotCreated, RunPeriod, RunSteeringRead,
    RunWorktree, RunsRead, DEFAULT_PUBLIC_URL,
};

/// What the core offers an extension for its **own** mutations (ADR-0081, amendment #34), so
/// that two extensions installed together interoperate without naming each other. Handed over
/// in [`ExtensionContext::host`](crate::ExtensionContext::host) when the daemon starts.
///
/// A mutation of the extension, on an entity it owns ([`ResourceKind::Extension`](crate::ResourceKind::Extension)),
/// goes like a mutation of the core: 1. [`Host::authorize`] the Operation; on a refusal, change
/// nothing and answer the [`Denied`](crate::Denied) of [`Authorization::into_result`]; 2. run
/// it; for a creation, store and return the attributes [`Host::on_create`] gives; 3. once it
/// succeeded, [`Host::publish`] what happened, if anything, then [`Host::applied`].
///
/// The actor of a request is the one the core identified: a route of the extension reads it
/// with axum's `Extension<Actor>` extractor.
///
/// `publish` and `applied` never wait for an extension (each one receives its events on its
/// own thread). `authorize` and `on_create` call every other extension's hook on the caller's
/// thread, as the core does for its own mutations: they are as quick as those hooks, which
/// must be quick. Call them from a route, a thread or a task alike, never from the extension's
/// own `authorize` or `on_create`: the Host calls those back, without end.
pub trait Host: Send + Sync {
    /// Whether `actor` may run `operation`: the Autorisation d'opération of
    /// **every** extension, the calling one included, the first refusal
    /// winning with its reason. An extension that panics refuses.
    fn authorize(&self, actor: &Actor, operation: &crate::Operation) -> Authorization;

    /// Broadcast `event` on `/ws` and to the other extensions' `on_event`, wrapped in the envelope
    /// of [`ExtensionEvent::to_event`]. Never waits for an extension. An event
    /// [guarded](ExtensionEvent::guarded_by) by a read reaches only the `/ws` connections whose
    /// Actor may run that read (API 0.11), and never carries its guard.
    fn publish(&self, event: ExtensionEvent);

    /// Tell the core that an authorized mutation succeeded: `applied` is broadcast as the other
    /// mutations' `OperationApplied` (on `/ws` and to every extension's `on_event`). Never waits
    /// for an extension.
    fn applied(&self, applied: OperationApplied);

    /// The attributes the **other** extensions stamp on `entity`, which `actor` just created, each
    /// key prefixed with its extension's id (`<id>/<key>`). The extension stores them and returns
    /// them with the entity; the core keeps none of them. A panicking extension stamps nothing.
    fn on_create(&self, actor: &Actor, entity: &EntityRef) -> Attributes;

    /// How `actor` shows to a person: the first
    /// [`Extension::display_name`](crate::Extension::display_name) that knows it, the calling
    /// extension's included. `None` when none does (and by default): show the Actor as you would
    /// without. Never call it from your own `display_name`: the Host calls it back, without end.
    fn display_name(&self, _actor: &Actor) -> Option<ActorDisplay> {
        None
    }

    /// The Ressources of the core, then those each registered extension declares in its
    /// [`Manifest`](crate::Manifest), in registration order. By default, the core's alone.
    fn catalogue(&self) -> Vec<Resource> {
        crate::core_resources()
    }

    /// Create a Run on behalf of `actor` (API 0.9), as `POST /runs` does: the same
    /// Autorisation d'opération (`run` × `create`, in the Projet it names, ADR-0087), the same
    /// checks of the extension data ([`Extension::validate_create`](crate::Extension::validate_create),
    /// the calling extension's included), the same attributes stamped before its first Node.
    /// Answers the new Run's id, or the refusal `POST /runs` would have answered.
    ///
    /// The Run is a root Run (no node session), created by `actor` (`created_by`). Never call it
    /// from a hook of the creation it starts (`authorize`, `validate_create`, `on_create*`): those
    /// are asked again, without end. By default (and with the [`NeutralHost`]), `503`.
    fn create_run(&self, _actor: &Actor, _run: NewRun) -> RunCreation {
        Box::pin(std::future::ready(Err(RunNotCreated::unavailable(
            "this host cannot create a Run",
        ))))
    }

    /// The name of the Projet `project_id` (API 0.11), as a person reads it (`P1`), or `None` for
    /// an id the core does not know (and by default): show the id then. Synchronous and quick, so
    /// an extension may call it from its own `authorize` to name the Projet in a refusal's reason.
    /// It follows a renaming as soon as the Projet's `project_changed` is announced.
    fn project_name(&self, _project_id: &str) -> Option<String> {
        None
    }

    /// The Projet the Run `run_id` was launched in (API 0.36, ADR-0087 of the core): the
    /// `project_id` `GET /runs/{id}` shows. `None` for a Run the core does not know (or forgot), a
    /// Run launched in no Projet, and by default. Synchronous and quick: an extension may call it
    /// from its own `authorize`, to place an Operation on a Run in the Run's Projet rather than in
    /// the one a client names.
    fn run_project(&self, _run_id: &str) -> Option<String> {
        None
    }

    /// Tell the core that the suspensions of the Triggers changed (API 0.11): what
    /// [`Extension::trigger_suspension`](crate::Extension::trigger_suspension) answers is no longer
    /// what it answered, for a cause outside any mutation of a Trigger (a cause the extension holds
    /// itself). The core announces a `trigger_updated` without `trigger_id` on `/ws`, and the list
    /// of the Triggers reads them all again. Never waits. Nothing by default.
    fn triggers_changed(&self) {}

    /// The Actors who have the Run `run_id` open in a browser right now (API 0.12), by order of
    /// arrival: one [`Presence`] per Actor. Empty for a Run nobody has open or the core does not
    /// know, and by default. Synchronous and quick. Arrivals and departures are announced too
    /// ([`PRESENCE_ARRIVED`](crate::PRESENCE_ARRIVED), [`PRESENCE_LEFT`](crate::PRESENCE_LEFT)).
    fn presences(&self, _run_id: &str) -> Vec<Presence> {
        Vec::new()
    }

    /// The cost of the Run `run_id` (API 0.12), the one its Info tab shows: its amount,
    /// whether it is a lower bound, and why it is unknown. `None` for a Run the core does not
    /// know, and by default. Await it from a route or a task, not from a hook.
    fn run_cost(&self, _run_id: &str) -> RunCostRead {
        Box::pin(std::future::ready(None))
    }

    /// The **État de fusion** of the Run `run_id`: for each repository where it has commits since
    /// its fork point, whether its source branch holds them (by ancestry, else by patch equivalence
    /// after a squash or a rebase) and their **Date de fusion**; « no deliverable » for a Run
    /// without commit (or without repository), « unreadable » (never « not merged ») where git
    /// cannot tell; and whether the Run is archived, its head then the last one its event log
    /// knows.
    ///
    /// Read in git at each call: costly, await it from a route or a task, never a hook. It asks no
    /// Actor: hiding a Run from who may not read it is the caller's job. `None` for a Run the core
    /// does not know, and by default.
    fn run_merge_state(&self, _run_id: &str) -> RunMergeStateRead {
        Box::pin(std::future::ready(None))
    }

    /// How people name the Run `run_id` and its Nodes (API 0.37): its display name (its `name`,
    /// else its Pipeline's name) and, by Node id, the name its pipeline gives each Node that has
    /// one, as `GET /runs/{id}` reads them. An archived Run is named too (since 0.48), though `GET
    /// /runs` no longer lists it. `None` only for a Run the core does not know, a forgotten Run,
    /// and by default: show the ids then. Synchronous and quick, from memory: a renaming is
    /// answered before its `run_renamed` is announced. It asks no Actor: hiding a Run's name from
    /// who may not read it (`run` × `read`) is the caller's job.
    fn run_names(&self, _run_id: &str) -> Option<RunNames> {
        None
    }

    /// The Runs started in `period` that `actor` may read (`run` × `read`, in the Projet recorded
    /// at their launch), oldest first: each with its Pipeline **absorptions applied** (ADR-0077 of
    /// the core), the version of the Pipeline it launched, its state and its parent Run. Child Runs
    /// are listed, each for its own Pipeline; archived Runs too, with the state they ended in.
    /// Derived at each read from the event log: the whole history, from before the extension was
    /// installed. An invalid period (not RFC 3339, `from` after `to`) is `400`. Await it from a
    /// route or a task. By default (and with the [`NeutralHost`]), `503`.
    fn runs(&self, _actor: &Actor, _period: RunPeriod) -> RunsRead {
        crate::run_history::no_history()
    }

    /// Every event of the Run `run_id`, in append order, in the frozen shape `/ws` carries
    /// ([`RunEvent`](crate::RunEvent)): its `kind` is the wire name, and the Actor of a gesture is
    /// in its `payload.actor` ([`RunEvent::actor`](crate::RunEvent::actor)). `404` for a Run the
    /// core does not know and for one `actor` may not read. By default, `503`.
    fn run_events(&self, _actor: &Actor, _run_id: &str) -> RunEventsRead {
        crate::run_history::no_history()
    }

    /// The Messages de pilotage of each attempt of an agent Node of the Run `run_id`, one
    /// [`NodeSteering`](crate::NodeSteering) per `NodeStarted`, in start order (a script Node has
    /// none, a re-attach that resumes the same session is one): read from the harness's transcript
    /// as Stats › Performance reads them. An attempt whose harness has no steering source, or whose
    /// transcript cannot be read, says so (`messages: None` and the reason), never `0`. `404` for a
    /// Run the core does not know and for one `actor` may not read. Reads the transcripts on disk:
    /// await it from a route or a task. By default, `503`.
    fn run_steering(&self, _actor: &Actor, _run_id: &str) -> RunSteeringRead {
        crate::run_history::no_history()
    }

    /// The harnesses the Run `query` describes would launch, before it exists (API 0.51),
    /// resolved for `actor` as its creation would be, refused where `actor` may not read
    /// ([`HarnessesQuery`]). By default (and with the [`NeutralHost`]), `503`.
    fn pipeline_harnesses(&self, _actor: &Actor, _query: HarnessesQuery) -> PipelineHarnessesRead {
        HarnessesUnread::unavailable("this host resolves no pipeline").into_read()
    }

    /// Where the files of the Run `run_id` are (API 0.38): the worktree of its primary repository
    /// (the one its Nodes write into), the Run's branch, and whether the worktree is on disk.
    /// `None` for a Run the core does not know, a forgotten Run, and by default. An archived Run
    /// answers its worktree **absent** (`present: false`): it was deleted. Secondary repositories
    /// are not part of it.
    ///
    /// Synchronous and quick, from memory and one look at the disk: an extension may call it from
    /// its own `authorize`, to refuse a gesture on an archived Run. It asks no Actor: whether the
    /// Actor may read the Run (`run` × `read`) is the caller's job.
    fn run_worktree(&self, _run_id: &str) -> Option<RunWorktree> {
        None
    }

    /// The instance's Public URL (API 0.40): the address at which people open this PDO, to write
    /// absolute links into the app (`format!("{url}/{}", run_link(id))`, see
    /// [`run_link`](crate::run_link)). An origin with its scheme, `http(s)://host[:port]`, without
    /// a trailing `/`.
    ///
    /// Resolved as everywhere else: the stored setting, else `PDO_PUBLIC_URL`, else the address
    /// where the daemon listens. Read again at each call, so do not keep it. Await it from a route
    /// or a task, not from a hook. While the daemon starts or stops the stored setting is not read:
    /// `PDO_PUBLIC_URL`, else [`DEFAULT_PUBLIC_URL`], which is also the default (and the
    /// [`NeutralHost`]'s).
    fn public_url(&self) -> PublicUrlRead {
        Box::pin(std::future::ready(DEFAULT_PUBLIC_URL.to_string()))
    }

    /// Have the core open the Session hébergée `open` on behalf of `actor` (API 0.19): an agent, run
    /// by a Run of its own, where [`HostedFolder`](crate::HostedFolder) says. The Operation
    /// `session` × `open` (in its Projet) is asked first. The Contribution au lancement of every
    /// extension is asked with `actor` as who starts it; the agent reads it, then the initial
    /// prompt, and nothing of the core. Its environment holds `PDO_SESSION_ID` and `PDO_DAEMON_URL`.
    ///
    /// Answers the session, `running`, or `starting` while it waits for a place or its Runner is
    /// prepared ([`HostedSession::waiting`] says why); `409` for a key already given, `400` for a
    /// shell, a folder that does not resolve or is not allowed, a harness the core does not know,
    /// `403` for a refused Operation. Each change of its state is published
    /// ([`HostedSessionChanged`](crate::HostedSessionChanged)). `503` by default.
    fn open_session(&self, _actor: &Actor, _open: OpenSession) -> HostedGesture {
        crate::hosted::no_hosted_session()
    }

    /// Why a session cannot be opened in a folder of the daemon's machine
    /// ([`HostedFolder::Path`](crate::HostedFolder::Path)) now, in a sentence a person reads;
    /// `None` when it can (contract 1.13), and by default. Synchronous and quick.
    fn hosted_path_refused(&self) -> Option<String> {
        None
    }

    /// The Session hébergée the calling extension opened under `key` (API 0.19), ended ones
    /// included; `None` for a key it never gave, and by default. Synchronous and quick.
    fn hosted_session(&self, _key: &str) -> Option<HostedSession> {
        None
    }

    /// Every one the calling extension opened, in order, ended ones included. Empty by default.
    fn hosted_sessions(&self) -> Vec<HostedSession> {
        Vec::new()
    }

    /// Terminate the Session hébergée `key` of the calling extension on behalf of `actor` (API
    /// 0.19): the Operation `session` × `terminate` (on the session, in its Projet) is asked first,
    /// then its process is killed and it ends (`terminated`). Its record stays. An ended session is
    /// answered as it is; `404` for a key it never gave. `503` by default.
    fn terminate_session(&self, _actor: &Actor, _key: &str) -> HostedGesture {
        crate::hosted::no_hosted_session()
    }

    /// Relaunch the ended Session hébergée `key` of the calling extension on behalf of `actor` (API
    /// 0.19), who becomes who started it: the Operation `session` × `relaunch` first, then the
    /// Contribution au lancement asked anew. Its agent resumes its conversation when its harness
    /// re-enters one by its identity and did not change; otherwise it starts a new one. It runs on
    /// its configuration as it now stands ([`Host::configure_session`]); its Artefacts live stay.
    /// Answers as [`Host::open_session`]; `409` for a session that is not `ended`, `404` for a key
    /// it never gave. `503` by default.
    fn relaunch_session(&self, _actor: &Actor, _key: &str) -> HostedGesture {
        crate::hosted::no_hosted_session()
    }

    /// Resume the Session hébergée `key` of the calling extension, set aside
    /// ([`HostedSession::set_aside`]), on behalf of `actor` (contract 1.17): the Operation `session`
    /// × `resume` first. Its agent reads `answer` first, kept while no Runner has a place. Answers
    /// the session as it stands; `409` when not set aside or refused, `404` for a key it never
    /// gave. `503` by default.
    fn resume_session(&self, _actor: &Actor, _key: &str, _answer: Option<&str>) -> HostedGesture {
        crate::hosted::no_hosted_session()
    }

    /// Change the configuration (harness, model, effort, initial prompt) of the agent session `key`
    /// of the calling extension on behalf of `actor` (API 0.19): the Operation `session` ×
    /// `configure` first. `config` replaces the whole configuration. A running agent keeps the one
    /// it was launched with: the new one applies at its next relaunch, its initial prompt only when
    /// that relaunch starts a new conversation. Answers the session with its new configuration;
    /// `400` for a shell or a harness the core does not know, `404` for a key it never gave. `503`
    /// by default.
    fn configure_session(
        &self,
        _actor: &Actor,
        _key: &str,
        _config: HostedConfig,
    ) -> HostedGesture {
        crate::hosted::no_hosted_session()
    }

    /// Set the Zoom du terminal of the Session hébergée `key` of the calling extension on behalf of
    /// `actor` (API 0.19): the Operation `session` × `zoom` first. `zoom` is in percent, from
    /// [`MIN_TERMINAL_ZOOM`](crate::MIN_TERMINAL_ZOOM) to
    /// [`MAX_TERMINAL_ZOOM`](crate::MAX_TERMINAL_ZOOM); it is recorded, published at once and
    /// applies to its terminal on every Poste, live or ended, agent or shell. Answers the session
    /// with its new zoom; `400` for a zoom out of that range, `404` for a key it never gave. `503`
    /// by default.
    fn zoom_session(&self, _actor: &Actor, _key: &str, _zoom: u16) -> HostedGesture {
        crate::hosted::no_hosted_session()
    }

    /// Lay `text` in the input of the live Session hébergée `key` of the calling extension on
    /// behalf of `actor` (API 0.19), as a paste, **without** submitting it: it waits for a person to
    /// complete it and press Enter. The Operation `session` × `type` first. Answers the session;
    /// `400` for an empty text, `409` for a session not running or set aside, `404` for a key it
    /// never gave. `503` by default.
    fn type_in_session(&self, _actor: &Actor, _key: &str, _text: &str) -> HostedGesture {
        crate::hosted::no_hosted_session()
    }

    /// Forget the ended Session hébergée `key` of the calling extension on behalf of `actor` (API
    /// 0.19): the Operation `session` × `forget` first, then its record and its state folder (its
    /// Artefacts live included) are erased, and its key is free again. Answers the session as it
    /// was last recorded; `409` when not `ended`, `404` for a key it never gave. `503` by default.
    fn forget_session(&self, _actor: &Actor, _key: &str) -> HostedGesture {
        crate::hosted::no_hosted_session()
    }

    /// The Artefacts live of the Session hébergée `key` of the calling extension (API 0.19): the
    /// files its agent wrote in its `PDO_LIVE_DIR`, by path. `404` for a key it never gave. `503`
    /// by default. Synchronous and quick.
    fn live_artifacts(&self, _key: &str) -> Result<Vec<LiveArtifact>, HostedRefusal> {
        Err(HostedRefusal::unavailable(crate::hosted::NO_HOSTED_SESSION))
    }

    /// The content of the Artefact live `path` (as [`Host::live_artifacts`] names it) of the
    /// Session hébergée `key` (API 0.19). `404` for a key it never gave or a file that is not
    /// there, `400` for a path that leaves `PDO_LIVE_DIR`. `503` by default. Synchronous.
    fn live_artifact(&self, _key: &str, _path: &str) -> Result<Vec<u8>, HostedRefusal> {
        Err(HostedRefusal::unavailable(crate::hosted::NO_HOSTED_SESSION))
    }

    /// Write `write.text` into the session of a Node that waits for a person (API 0.23), on behalf
    /// of `actor`, as if `actor` had typed it and pressed Enter; the Node resumes. Asked, refused
    /// and announced as [`NodeWrite`] says. Await it from a route or a task, not from a hook. By
    /// default (and with the [`NeutralHost`]), `503`.
    fn write_to_node(&self, _actor: &Actor, _write: NodeWrite) -> NodeWriting {
        Box::pin(std::future::ready(Err(NodeNotWritten::unavailable(
            "this host writes into no Node session",
        ))))
    }

    /// Call the extension `callee` by name on behalf of `actor` (API 0.53, the
    /// Appel entre Extensions): its [`Extension::on_call`](crate::Extension::on_call)
    /// runs, compiled or installed, and learns who calls. Refusals are typed
    /// ([`CallRefused`]: `extension_absent`, `unknown_call`, `call_failed`,
    /// `unavailable`). Await it from a route or a task, never from a hook.
    fn call_extension(
        &self,
        _actor: &Actor,
        _callee: &str,
        _name: &str,
        _payload: serde_json::Value,
    ) -> ExtensionCalling {
        crate::call::no_relay()
    }

    /// The instance's effective session cap ([`crate::SessionCapRead`]); `None` by default.
    fn session_cap(&self) -> crate::SessionCapRead {
        Box::pin(std::future::ready(None))
    }

    /// The versions of the harnesses of the daemon's machine and of each provided Runner
    /// ([`crate::HarnessVersions`]); a Runner that declares none is absent. Await it from a route
    /// or a task. Empty by default.
    fn harness_versions(&self) -> crate::HarnessVersionsRead {
        Box::pin(std::future::ready(crate::HarnessVersions::default()))
    }

    /// Pose the least isolation of the Runs the embedded Runner takes, `None` lifts it
    /// ([`crate::SandboxFloor`]). Nothing by default.
    fn impose_sandbox(&self, _floor: Option<crate::SandboxFloor>) {}
    /// One of this extension's Runners is lost (API 0.41): every live node of its Runs is
    /// interrupted (`runner_lost`); a relaunch asks for a new Affectation. Nothing by default.
    fn runner_lost(&self, _runner: &crate::RunnerId, _detail: &str) {}

    /// A place on one of its Runners may have freed (API 0.46): the core asks again for the
    /// Affectation of the waiting Runs, oldest first, and reaches again the Runners declared lost
    /// (a Runner that links again: its live sessions run on). Cheap: call it whenever in doubt.
    fn runner_place_freed(&self) {}

    /// What [`RunnerProvider::capacity`](crate::RunnerProvider::capacity) answers changed: the core
    /// announces `runner_capacity_changed` on `/ws` and the status bar reads it again. Never waits.
    fn runner_capacity_changed(&self) {}

    /// Set a Run of one of its Runners aside (ADR-0133, [`crate::SetAsideRequest`]): its Point de
    /// reprise pushed, its sessions stopped, its Affectation given back (`forget`). An answer, a
    /// Resume or a message to its Manager resumes it. Await it from a task. Refused by default.
    fn set_aside_run(&self, _request: crate::SetAsideRequest) -> crate::SettingAside {
        crate::set_aside::not_set_aside()
    }

    /// Drain one of its Runners (ADR-0133, [`crate::DrainRequest`]): no new Run there, each Run
    /// set aside, a node at work cut after `turn_delay` and resumed elsewhere at once. Answers the
    /// [`crate::DrainReport`]; the Runner stays up. Await it from a task. Refused by default.
    fn drain_runner(&self, _request: crate::DrainRequest) -> crate::DrainingRunner {
        crate::drain::not_drained()
    }

    /// Relaunch a node lost with its Runner, for a loss the provider proved (ADR-0133,
    /// [`crate::NodeRelaunch`]): its conversation resumes elsewhere, else it restarts. The core
    /// never calls it itself (ADR-0049). Refused by default.
    fn relaunch_node(&self, _request: crate::NodeRelaunch) -> crate::NodeRelaunching {
        crate::drain::not_relaunched()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NeutralHost;
    use crate::{Operation, ResourceKind, Verb};

    #[test]
    fn the_neutral_host_allows_everything_and_stamps_nothing() {
        let host: &dyn Host = &NeutralHost;
        let kind = ResourceKind::extension("test", "note");
        let op = Operation::new(kind.clone(), Verb::Create);
        assert!(host.authorize(&Actor::LocalOperator, &op).is_allowed());
        assert!(host
            .on_create(
                &Actor::LocalOperator,
                &EntityRef::new(kind.clone(), "note-1")
            )
            .is_empty());
        assert_eq!(host.display_name(&Actor::LocalOperator), None);
        host.publish(ExtensionEvent::new("x", serde_json::Value::Null));
        host.applied(OperationApplied::new(Actor::LocalOperator, op, None));
        assert_eq!(host.catalogue(), crate::core_resources());
        assert_eq!(host.project_name("prj-1"), None);
        assert_eq!(host.run_project("r1"), None);
        assert_eq!(host.run_worktree("r1"), None);
        host.triggers_changed();
    }

    /// API 0.11 is additive: a host written against 0.10 compiles unchanged
    /// and answers no name.
    #[test]
    fn a_host_without_the_new_reads_names_no_projet() {
        struct Older;
        impl Host for Older {
            fn authorize(&self, _actor: &Actor, _operation: &crate::Operation) -> Authorization {
                Authorization::Allow
            }
            fn publish(&self, _event: ExtensionEvent) {}
            fn applied(&self, _applied: OperationApplied) {}
            fn on_create(&self, _actor: &Actor, _entity: &EntityRef) -> Attributes {
                Attributes::new()
            }
        }
        assert_eq!(Older.project_name("prj-1"), None);
        Older.triggers_changed();
        assert!(Older.presences("r1").is_empty());
        assert_eq!(Older.run_project("r1"), None);
        assert_eq!(Older.run_worktree("r1"), None);
    }

    /// API 0.40 is additive: a host written before it answers the documented
    /// default, as the [`NeutralHost`] does.
    #[tokio::test]
    async fn a_host_that_knows_no_public_url_answers_the_default() {
        struct Older;
        impl Host for Older {
            fn authorize(&self, _actor: &Actor, _operation: &crate::Operation) -> Authorization {
                Authorization::Allow
            }
            fn publish(&self, _event: ExtensionEvent) {}
            fn applied(&self, _applied: OperationApplied) {}
            fn on_create(&self, _actor: &Actor, _entity: &EntityRef) -> Attributes {
                Attributes::new()
            }
        }
        assert_eq!(Older.public_url().await, "http://localhost:5272");
        assert_eq!(NeutralHost.public_url().await, DEFAULT_PUBLIC_URL);
    }

    /// The read of the session cap is additive: a host written before it
    /// knows no cap, as the [`NeutralHost`] does.
    #[tokio::test]
    async fn a_host_that_knows_no_session_cap_answers_none() {
        struct Older;
        impl Host for Older {
            fn authorize(&self, _actor: &Actor, _operation: &crate::Operation) -> Authorization {
                Authorization::Allow
            }
            fn publish(&self, _event: ExtensionEvent) {}
            fn applied(&self, _applied: OperationApplied) {}
            fn on_create(&self, _actor: &Actor, _entity: &EntityRef) -> Attributes {
                Attributes::new()
            }
        }
        assert_eq!(Older.session_cap().await, None);
        assert_eq!(NeutralHost.session_cap().await, None);
    }

    #[tokio::test]
    async fn the_neutral_host_sees_nobody_and_no_cost() {
        assert!(NeutralHost.presences("r1").is_empty());
        assert_eq!(NeutralHost.run_cost("r1").await, None);
        assert_eq!(NeutralHost.run_names("r1"), None);
        assert_eq!(NeutralHost.run_merge_state("r1").await, None);
    }

    #[tokio::test]
    async fn the_neutral_host_holds_no_hosted_session() {
        let refused = NeutralHost
            .open_session(&Actor::LocalOperator, crate::OpenSession::shell("s"))
            .await
            .unwrap_err();
        assert_eq!(refused.status, 503);
        assert_eq!(NeutralHost.hosted_session("s"), None);
        assert!(NeutralHost.hosted_sessions().is_empty());
        let refused = NeutralHost
            .terminate_session(&Actor::LocalOperator, "s")
            .await
            .unwrap_err();
        assert_eq!(refused.status, 503);
        for gesture in [
            NeutralHost.relaunch_session(&Actor::LocalOperator, "s"),
            NeutralHost.resume_session(&Actor::LocalOperator, "s", Some("yes")),
            NeutralHost.configure_session(
                &Actor::LocalOperator,
                "s",
                crate::HostedConfig::default(),
            ),
            NeutralHost.type_in_session(&Actor::LocalOperator, "s", "hi"),
            NeutralHost.forget_session(&Actor::LocalOperator, "s"),
        ] {
            assert_eq!(gesture.await.unwrap_err().status, 503);
        }
        assert_eq!(NeutralHost.live_artifacts("s").unwrap_err().status, 503);
        let refused = NeutralHost
            .write_to_node(
                &Actor::LocalOperator,
                crate::NodeWrite::new("r1", "n1", "go"),
            )
            .await
            .unwrap_err();
        assert_eq!(
            (refused.status, refused.reason.as_str()),
            (503, "unavailable")
        );
        assert_eq!(
            NeutralHost.live_artifact("s", "a.md").unwrap_err().status,
            503
        );
    }

    #[tokio::test]
    async fn the_neutral_host_keeps_no_history() {
        let actor = Actor::LocalOperator;
        let period = RunPeriod::new("2026-11-01T00:00:00Z", "2026-12-01T00:00:00Z");
        assert_eq!(
            NeutralHost.runs(&actor, period).await.unwrap_err().status,
            503
        );
        assert_eq!(
            NeutralHost
                .run_events(&actor, "r1")
                .await
                .unwrap_err()
                .status,
            503
        );
        assert_eq!(
            NeutralHost
                .run_steering(&actor, "r1")
                .await
                .unwrap_err()
                .status,
            503
        );
    }

    #[tokio::test]
    async fn the_neutral_host_creates_no_run() {
        let refused = NeutralHost
            .create_run(&Actor::LocalOperator, NewRun::new("relay", "go"))
            .await
            .unwrap_err();
        assert_eq!(refused.status, 503);
        assert_eq!(refused.message, "this host cannot create a Run");
    }

    #[tokio::test]
    async fn the_neutral_host_resolves_no_pipeline() {
        let unread = NeutralHost
            .pipeline_harnesses(&Actor::LocalOperator, HarnessesQuery::new("review"))
            .await
            .unwrap_err();
        assert_eq!(unread.status, 503);
    }
}
