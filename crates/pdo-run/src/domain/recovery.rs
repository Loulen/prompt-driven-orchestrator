//! Choosing how to recover an `Interrupted` node (#599, ADR-0049 §3).
//!
//! "La session est morte, pas le travail." An infra incident parks a node
//! `Interrupted` (ADR-0049); a human then recovers it by one of two mechanisms:
//!
//! - **Re-attach** the SAME agent session in the existing sub-worktree, on the
//!   harness's resume tail (`claude --continue`) — the optimal path, because the
//!   agent's whole conversation survives. It is **conditioned on a declared
//!   harness capability** (ADR-0045): only a harness whose descriptor carries a
//!   resume tail (`HarnessDescriptor::can_resume()`) can be continued.
//! - **Restart with the partial artifacts fed back in as input** — a FRESH agent,
//!   handed the interrupted node's partial output as context, never writing over
//!   it. Harness-agnostic, so it is the **default** and the **automatic fallback**
//!   when the harness cannot resume.
//!
//! This module is the pure decision — no I/O, no clock — so the fallback rule
//! (ADR-0049 §3: "repli automatique sur restart-avec-artefacts si le harnais ne
//! sait pas reprendre") is a one-line function a unit test pins, rather than a
//! branch buried in the command dispatcher. The dispatcher (`POST /runs/{id}/commands`)
//! reads `can_resume()` off the frozen harness descriptor and asks this module
//! which mechanism to run. It also writes what a resumed agent reads first, by
//! what its node was doing when its session died ([`Standing`]).
//!
//! One case needs neither mechanism: an agent whose outputs were refused, and
//! whose session lives on. It is handed the reason there (CORE-763).

use crate::domain::declared_wait::wait_to_restore;
use crate::domain::event::{Event, EventKind};
use crate::domain::last_session::last_session;
use crate::domain::refused_work::RefusedWork;
use crate::domain::secret_request::given_message;
use crate::domain::state::{AwaitingInfo, RunState};

/// How a `recover_node` command will recover an `Interrupted` node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryMechanism {
    /// Re-attach the existing session in place (`claude --continue`). The optimal
    /// path — chosen only when the harness declares a resume tail (ADR-0045).
    Reattach,
    /// Spawn a fresh agent with the partial artifacts fed back as input. The
    /// default, and the automatic fallback when the harness cannot resume.
    RestartWithArtifacts,
    /// Tell the agent, whose session still lives, why its work was refused:
    /// nothing is resumed nor started (CORE-763).
    LiveSession,
}

impl RecoveryMechanism {
    /// The stable wire token a `recover_node` response reports, so a client can
    /// tell which mechanism actually ran (and, in particular, observe the
    /// automatic fallback).
    pub fn as_str(self) -> &'static str {
        match self {
            RecoveryMechanism::Reattach => "reattach",
            RecoveryMechanism::RestartWithArtifacts => "restart_with_artifacts",
            RecoveryMechanism::LiveSession => "live_session",
        }
    }
}

/// What PDO can tell about the conversation a re-attach would resume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conversation {
    /// The harness's transcript of this iteration is on disk: the daemon's,
    /// or that of the provided Runner the session ran on, still connected
    /// (CORE-401).
    OnDisk,
    /// The harness writes a transcript PDO can find, and there is none for this
    /// iteration: the session died before the agent wrote its first turn, or its
    /// store is gone. `claude --resume` answers « No conversation found » and
    /// exits, so a re-attach would only kill the session again.
    Missing,
    /// PDO reads no transcript for this harness: it cannot tell.
    Unknown,
    /// The session ran on a Runner its Run left (declared lost, CORE-388, or
    /// the Run set aside then resumed elsewhere, CORE-737), and the daemon's Miroir des transcripts holds no conversation of it (its
    /// agent never wrote one, or it never reached the daemon): nothing can
    /// resume it, on any Runner (CORE-528).
    AbsentFromDaemon,
    /// The mirror holds its conversation, and it could not be put where the
    /// Runner the Run is on now reads it (that Runner keeps no Point de
    /// reprise, or the transfer failed).
    NotSent,
    /// The session ran on a Runner its Run left, and PDO reads no
    /// conversation of it (a script, a harness without a transcript reader):
    /// there is none it can move, and the node restarts without a sentence of
    /// its own.
    Unmovable,
    /// The Run left the Runner the session ran on, or that Runner no longer
    /// had its conversation, and the daemon's mirror held it: it was put where
    /// the Runner the Run is on now reads it, a provided Runner or the
    /// embedded one, which resumes it there (ADR-0133, CORE-528).
    SentFromMirror,
    /// The session ran on a provided Runner still assigned that could not say
    /// where its conversation is (unreachable, or a build that does not know
    /// the question): a re-attach there would fail too.
    UntoldByRunner,
}

/// Why a harness that can resume was restarted instead — said in the
/// `recover_node` response, so the fallback is never silent.
pub const NO_CONVERSATION_TO_RESUME: &str =
    "no conversation to resume: no session ran, or it died before its agent wrote one, so the \
     node starts fresh with its partial artifacts";

/// Why a node whose Run left the Runner it ran on is restarted rather than
/// re-attached: the daemon holds none of its conversation (CORE-528). True
/// whatever made it leave, a loss or a Mise de côté, and of a lost Runner the
/// Run was given again.
pub const CONVERSATION_ABSENT_FROM_DAEMON: &str =
    "conversation absent from the daemon: the workspace the node ran in is no longer the Run's, \
     and the transcript mirror holds none of its conversation, so the node starts again from its \
     Point de reprise, with its partial artifacts";

/// Why a node is restarted although the daemon holds its conversation.
pub const CONVERSATION_NOT_SENT: &str =
    "the conversation the daemon holds could not be put on the Runner the Run is on: the node \
     starts again with its partial artifacts";

/// Why a node whose Runner could not say where its conversation is is
/// restarted rather than re-attached.
pub const CONVERSATION_UNTOLD_BY_RUNNER: &str =
    "the Runner the node ran on could not say where its conversation is: the node starts fresh \
     with its partial artifacts";

/// Why a node whose harness cannot resume is restarted (CORE-763).
pub const HARNESS_CANNOT_RESUME: &str =
    "this harness cannot resume a conversation: its descriptor declares no resume command, so the \
     node starts fresh with its partial artifacts";

/// Why a node whose frozen harness no longer resolves is restarted (CORE-763):
/// on the harness its pipeline names now, never on `claude` in its place.
pub const HARNESS_NO_LONGER_KNOWN: &str =
    "the harness this node ran on is no longer known: its conversation cannot be resumed, so the \
     node starts fresh with its partial artifacts, on the harness its pipeline names";

/// What the files of a node resumed on another Runner were restored from
/// (ADR-0133).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoredFrom<'a> {
    /// Its Point de reprise, this commit.
    ResumePoint(&'a str),
    /// The last commit pushed on the Run's branch: no Point de reprise was
    /// newer.
    LastPush,
    /// Whatever an earlier relaunch of the Run restored, for another node:
    /// the newest Point de reprise of its worktree, or its last push.
    EarlierRelaunch,
    /// Nothing, for a Run sans dépôt: its folder, `kept` when its Runner came
    /// back with it, empty anywhere else.
    Folder { kept: bool },
}

/// What a node was doing when its session died: what it does once resumed.
#[derive(Debug, Clone, PartialEq)]
pub enum Standing {
    /// At work: it carries on.
    AtWork,
    /// It waited for a person, who has not answered: it still does.
    Waiting(Box<AwaitingInfo>),
    /// It waited for this secret, which the Run was given since: it carries on
    /// with it.
    SecretGiven(String),
    /// It had completed, and PDO refused its work: it fixes it (CORE-763).
    Refused(RefusedWork),
}

impl Standing {
    /// That of `(node_id, iter)` in `run`, whose log is `events`.
    pub fn of(events: &[Event], run: &RunState, node_id: &str, iter: i64) -> Self {
        if let Some(work) = RefusedWork::of(events, node_id, iter) {
            return Self::Refused(work);
        }
        let Some(wait) = wait_to_restore(events, node_id, iter) else {
            return Self::AtWork;
        };
        match wait.secret.as_ref().filter(|name| run.secrets.has(name)) {
            Some(name) => Self::SecretGiven(name.clone()),
            None => Self::Waiting(Box::new(wait)),
        }
    }

    /// The wait to declare again, once its session is resumed.
    pub fn still_waits_for(&self) -> Option<&AwaitingInfo> {
        match self {
            Self::Waiting(wait) => Some(wait),
            Self::AtWork | Self::SecretGiven(_) | Self::Refused(_) => None,
        }
    }

    /// How what the resumed agent reads first ends: what it does now.
    fn what_now(&self) -> String {
        match self {
            Self::AtWork => "Then carry on where you were.".to_string(),
            Self::Waiting(_) => "You were waiting for a person's answer, and nobody answered yet: \
                                 keep waiting for it, and do not go on without it."
                .to_string(),
            Self::SecretGiven(name) => given_message(name),
            Self::Refused(work) => work.told(),
        }
    }
}

/// What a node resumed where it ran reads first (CORE-563): its session
/// ended, and whatever ran beside it may have too.
pub fn resumed_in_place(standing: &Standing) -> String {
    format!(
        "Your session ended, and PDO resumes it in place, in the same working directory. Your \
         conversation is intact. Your last command may have been cut before it finished, and \
         whatever this node had started may have stopped: background tasks, services (servers, \
         proxies, containers), files under `/tmp`. Check their state and start again what is \
         still needed. {}",
        standing.what_now()
    )
}

/// What a node resumed after the loss of its Runner `runner` reads first
/// (ADR-0133): its machine was lost, its files tracked by git after its
/// Point de reprise are gone, its outputs are back as its Runner last relayed
/// them, its last command may have been cut. `now_on` names the Runner it
/// resumes on: the same name (the provider gave the Run back to that Runner)
/// never says it moved.
pub fn resumed_after_lost_runner(
    runner: &str,
    now_on: Option<&str>,
    restored: RestoredFrom,
    standing: &Standing,
) -> String {
    let resumes_on = if now_on == Some(runner) {
        "that Runner again"
    } else {
        "another Runner"
    };
    let why = format!(
        "The machine this session ran on (Runner `{runner}`) was lost, and the session resumes \
         on {resumes_on}, {}.",
        place(restored)
    );
    carries_on(&why, restored, OUTPUTS_AS_LAST_RELAYED, standing)
}

/// What a node that ended on the Runner `runner` reads first when its Run was
/// set aside since and runs again on `now_on`: another one (CORE-737), or the
/// same when the Run ended set aside. Its machine was not lost, the Run left
/// it.
pub fn resumed_after_set_aside(
    runner: &str,
    now_on: Option<&str>,
    restored: RestoredFrom,
    standing: &Standing,
) -> String {
    if now_on == Some(runner) {
        let why = format!(
            "This session ended on Runner `{runner}` while its Run was set aside. The session \
             resumes on that Runner again."
        );
        return carries_on(&why, restored, OUTPUTS_RESTORED, standing);
    }
    let resumes_on = match now_on {
        Some(name) => format!("Runner `{name}`"),
        None => "another Runner".to_string(),
    };
    let why = format!(
        "This session ended on Runner `{runner}`, then its Run was set aside and left that \
         Runner. The session resumes on {resumes_on}, {}.",
        place(restored)
    );
    carries_on(&why, restored, OUTPUTS_RESTORED, standing)
}

/// What an isolated node reads first when the Runner `runner` it ran on, and
/// resumes on, no longer had its sub-worktree (CORE-737).
pub fn resumed_in_a_new_sub_worktree(
    runner: &str,
    restored: RestoredFrom,
    standing: &Standing,
) -> String {
    let why = format!(
        "The working directory of this session no longer existed on Runner `{runner}`: the \
         session resumes there, in a new one."
    );
    carries_on(&why, restored, OUTPUTS_RESTORED, standing)
}

/// Where a session resumed on the Runner its Run moved to works: a Run sans
/// dépôt has no clone.
fn place(restored: RestoredFrom) -> &'static str {
    match restored {
        RestoredFrom::Folder { .. } => "in the Run's folder there",
        _ => "in a new clone of the Run",
    }
}

/// `why` the session resumes, then what it finds: its conversation, its files
/// `restored`, its `outputs`, and what it does now, by its `standing`.
fn carries_on(why: &str, restored: RestoredFrom, outputs: &str, standing: &Standing) -> String {
    let restored = match restored {
        RestoredFrom::ResumePoint(commit) => format!(
            "Your files tracked by git were restored as they stood at your last turn end (Point \
             de reprise {}): whatever you did to them after it no longer exists.",
            short(commit)
        ),
        RestoredFrom::LastPush => "Your files tracked by git were restored from the last commit \
                                   pushed on the Run's branch: whatever was not pushed no longer \
                                   exists."
            .to_string(),
        RestoredFrom::EarlierRelaunch => "Your files tracked by git were restored when the Run \
                                          moved to this Runner, from its last turn end that was kept: \
                                          whatever you did after your last turn end may no \
                                          longer exist."
            .to_string(),
        RestoredFrom::Folder { kept: true } => {
            "Your working folder is as your session left it.".to_string()
        }
        RestoredFrom::Folder { kept: false } => super::set_aside::FOLDER_EMPTY.to_string(),
    };
    format!(
        "{why} Your conversation is intact. {restored} {outputs} Your last command may have been \
         cut before it finished. Check the working directory. {}",
        standing.what_now()
    )
}

/// What a node resumed after the loss of its Runner is told of its outputs,
/// whatever its files were restored from: the daemon's mirror held them as
/// the lost Runner last relayed them (CORE-505).
pub const OUTPUTS_AS_LAST_RELAYED: &str =
    "Your outputs (every output folder of your iteration, under `.pdo/artifacts/`) were restored \
     as last relayed by your Runner (a few seconds before it was lost): check them before \
     rewriting them.";

/// The same, when no Runner was lost.
pub const OUTPUTS_RESTORED: &str =
    "Your outputs (every output folder of your iteration, under `.pdo/artifacts/`) were restored \
     as last relayed by the Runner you ran on: check them before rewriting them.";

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

/// Pick the recovery mechanism for a node whose frozen harness `can_resume` (or
/// not) — ADR-0049 §3. The fallback is **automatic** — it is not a second human
/// decision — which is why it lives here and not in a UI.
///
/// A harness that can resume is only re-attached when there is something to
/// resume: a conversation PDO knows is missing falls back to the restart too.
pub fn choose_recovery(harness_can_resume: bool, conversation: Conversation) -> RecoveryMechanism {
    if harness_can_resume
        && matches!(
            conversation,
            Conversation::OnDisk | Conversation::Unknown | Conversation::SentFromMirror
        )
    {
        RecoveryMechanism::Reattach
    } else {
        RecoveryMechanism::RestartWithArtifacts
    }
}

/// Whether no session left a conversation that a resume of `(node_id, iter)`
/// would name: it never started, or every launch was given up. True even on a
/// harness whose conversations PDO does not read (CORE-763). A launch given up
/// since the last session hides it only when it took another identity.
pub fn no_session_ran(events: &[Event], node_id: &str, iter: i64) -> bool {
    let Some(last) = last_session(events, node_id, iter) else {
        return true;
    };
    let identity = |e: &Event| {
        e.payload
            .as_ref()
            .and_then(|p| p.get("session_id").cloned())
    };
    let launched = events.iter().rfind(|e| {
        e.kind == EventKind::NodeStarted
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.unwrap_or(1) == iter
    });
    launched.and_then(identity) != identity(&events[last.started])
}

/// The sentence a fallback carries: `None` for a conversation PDO does not
/// read ([`Conversation::Unmovable`]), and for one that is resumed.
pub fn fallback_reason(
    harness_can_resume: bool,
    conversation: Conversation,
) -> Option<&'static str> {
    if !harness_can_resume {
        return Some(HARNESS_CANNOT_RESUME);
    }
    match conversation {
        Conversation::AbsentFromDaemon => Some(CONVERSATION_ABSENT_FROM_DAEMON),
        Conversation::NotSent => Some(CONVERSATION_NOT_SENT),
        Conversation::UntoldByRunner => Some(CONVERSATION_UNTOLD_BY_RUNNER),
        Conversation::Missing => Some(NO_CONVERSATION_TO_RESUME),
        Conversation::OnDisk
        | Conversation::Unknown
        | Conversation::Unmovable
        | Conversation::SentFromMirror => None,
    }
}

#[cfg(test)]
mod tests {
    use super::Standing::AtWork;
    use super::*;
    use crate::domain::projection::project;
    use crate::domain::refused_work::RefusedWork;
    use serde_json::json;

    /// The Standing of `w`, dead after `asked` (its wait) and `then`.
    fn dead_after(asked: Option<serde_json::Value>, then: Option<Event>) -> Standing {
        let on_node = |kind, payload| Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-31T10:00:00Z".into(),
            kind,
            node_id: Some("w".into()),
            iter: Some(1),
            payload: Some(payload),
        };
        let mut events = vec![
            on_run(EventKind::RunStarted, json!({ "pipeline_name": "p" })),
            on_node(EventKind::NodeStarted, json!({})),
        ];
        events.extend(asked.map(|asked| on_node(EventKind::NodeAwaitingUser, asked)));
        events.push(on_node(EventKind::NodeInterrupted, json!({})));
        events.extend(then);
        Standing::of(&events, &project(&events).unwrap(), "w", 1)
    }

    fn on_run(kind: EventKind, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-31T10:00:00Z".into(),
            kind,
            node_id: None,
            iter: None,
            payload: Some(payload),
        }
    }

    fn waiting() -> Standing {
        dead_after(
            Some(json!({ "cause": "declared", "message": "which one?" })),
            None,
        )
    }

    #[test]
    fn a_node_stands_as_its_session_left_it() {
        assert_eq!(dead_after(None, None), AtWork);
        let wait = waiting();
        let asked = wait.still_waits_for().unwrap();
        assert_eq!(asked.message.as_deref(), Some("which one?"));

        let request = || Some(pdo_session::domain::secret_request::request_payload("DEMO"));
        let given = |name: &str| Some(on_run(EventKind::RunSecretGiven, json!({ "name": name })));
        assert!(dead_after(request(), None).still_waits_for().is_some());
        assert!(dead_after(request(), given("OTHER"))
            .still_waits_for()
            .is_some());
        let given = dead_after(request(), given("DEMO"));
        assert_eq!(given, Standing::SecretGiven("DEMO".into()));
        assert_eq!(given.still_waits_for(), None);
    }

    /// Completed while its wait was still declared, then refused: it waited
    /// for nobody any more.
    #[test]
    fn a_node_whose_work_was_refused_stands_refused_even_if_it_waited() {
        use crate::domain::refused_work::tests::outputs_refused;
        let on_node = |kind, payload| Event {
            node_id: Some("w".into()),
            iter: Some(1),
            ..on_run(kind, payload)
        };
        let mut events = vec![
            on_run(EventKind::RunStarted, json!({ "pipeline_name": "p" })),
            on_node(EventKind::NodeStarted, json!({})),
            on_node(EventKind::NodeAwaitingUser, json!({ "cause": "declared" })),
            on_node(EventKind::NodeInterrupted, outputs_refused()),
        ];
        let standing = Standing::of(&events, &project(&events).unwrap(), "w", 1);
        assert!(matches!(standing, Standing::Refused(_)), "{standing:?}");
        assert_eq!(standing.still_waits_for(), None);
        // Nor once it started again: a dialog of its harness restores nothing.
        events.push(on_node(EventKind::NodeStarted, json!({})));
        let restored = crate::domain::declared_wait::wait_before_its_start(&events, "w", 1);
        assert_eq!(restored, None);
    }

    #[test]
    fn a_node_resumed_in_place_is_told_what_may_have_stopped() {
        for standing in [AtWork, waiting(), Standing::SecretGiven("DEMO".into())] {
            let told = resumed_in_place(&standing);
            for said in [
                "last command may have been cut",
                "background tasks",
                "services",
                "`/tmp`",
                "conversation is intact",
            ] {
                assert!(told.contains(said), "{said}: {told}");
            }
            assert!(!told.contains("another Runner"), "{told}");
            assert!(!told.contains("was lost"), "{told}");
        }
    }

    #[test]
    fn a_resumed_node_is_told_what_it_does_now() {
        let point = RestoredFrom::LastPush;
        let every_resume = |standing: &Standing| {
            [
                resumed_in_place(standing),
                resumed_in_a_new_sub_worktree("A", point, standing),
                resumed_after_lost_runner("A", Some("B"), point, standing),
                resumed_after_set_aside("A", Some("B"), point, standing),
            ]
        };
        for told in every_resume(&AtWork) {
            assert!(told.ends_with("Then carry on where you were."), "{told}");
            assert!(!told.contains("waiting"), "{told}");
        }
        for told in every_resume(&waiting()) {
            assert!(told.contains("nobody answered yet"), "{told}");
            assert!(told.contains("do not go on without it"), "{told}");
            assert!(!told.contains("carry on"), "{told}");
        }
        for told in every_resume(&Standing::SecretGiven("DEMO".into())) {
            assert!(told.ends_with(&given_message("DEMO")), "{told}");
            assert!(!told.contains("nobody answered"), "{told}");
        }
        for refused in [
            RefusedWork::Outputs(vec!["`out.verdict`: not allowed".into()]),
            RefusedWork::MergeConflict {
                run_branch: "pdo/run-r".into(),
                files: vec!["a.rs".into()],
            },
            RefusedWork::Delivery("push refused".into()),
        ] {
            for told in every_resume(&Standing::Refused(refused.clone())) {
                assert!(told.ends_with(&refused.told()), "{told}");
                assert!(told.ends_with("run `pdo complete` again."), "{told}");
                assert!(!told.contains("carry on"), "{told}");
            }
        }
    }

    #[test]
    fn a_resuming_harness_reattaches() {
        assert_eq!(
            choose_recovery(true, Conversation::OnDisk),
            RecoveryMechanism::Reattach
        );
        // A harness PDO reads no transcript for: nothing says the resume would fail.
        assert_eq!(
            choose_recovery(true, Conversation::Unknown),
            RecoveryMechanism::Reattach
        );
    }

    #[test]
    fn a_node_whose_conversation_was_sent_from_the_mirror_resumes_it() {
        assert_eq!(
            choose_recovery(true, Conversation::SentFromMirror),
            RecoveryMechanism::Reattach
        );
        assert_eq!(fallback_reason(true, Conversation::SentFromMirror), None);
        assert_eq!(
            choose_recovery(false, Conversation::SentFromMirror),
            RecoveryMechanism::RestartWithArtifacts
        );
    }

    #[test]
    fn a_node_resumed_elsewhere_is_told_its_machine_and_its_late_work_are_gone() {
        let restored = resumed_after_lost_runner(
            "A",
            Some("B"),
            RestoredFrom::ResumePoint("0123456789abcdef0123"),
            &AtWork,
        );
        assert!(restored.contains("Runner `A`) was lost"), "{restored}");
        assert!(
            restored.contains("Point de reprise 0123456789ab)"),
            "{restored}"
        );
        assert!(restored.contains("no longer exists"), "{restored}");
        assert!(
            restored.contains("last command may have been cut"),
            "{restored}"
        );
        assert!(
            restored.contains("files tracked by git were restored"),
            "{restored}"
        );
        let pushed = resumed_after_lost_runner("A", None, RestoredFrom::LastPush, &AtWork);
        assert!(pushed.contains("last commit pushed"), "{pushed}");
        let earlier =
            resumed_after_lost_runner("A", Some("B"), RestoredFrom::EarlierRelaunch, &AtWork);
        assert!(earlier.contains("when the Run moved"), "{earlier}");
        assert!(restored.contains("resumes on another Runner"), "{restored}");
        for message in [&restored, &pushed, &earlier] {
            assert!(message.contains(OUTPUTS_AS_LAST_RELAYED), "{message}");
            assert!(message.contains("as last relayed"), "{message}");
            assert!(
                !message.contains("`out/`"),
                "every output folder comes back, not only `out/`: {message}"
            );
        }
    }

    #[test]
    fn a_node_without_repository_is_told_what_became_of_its_folder() {
        let empty = resumed_after_lost_runner(
            "A",
            Some("B"),
            RestoredFrom::Folder { kept: false },
            &AtWork,
        );
        assert!(empty.contains("it is empty now"), "{empty}");
        assert!(empty.contains(OUTPUTS_AS_LAST_RELAYED), "{empty}");
        let kept =
            resumed_after_lost_runner("A", Some("A"), RestoredFrom::Folder { kept: true }, &AtWork);
        assert!(kept.contains("as your session left it"), "{kept}");
        let aside = resumed_after_set_aside(
            "A",
            Some("B"),
            RestoredFrom::Folder { kept: false },
            &AtWork,
        );
        assert!(aside.contains("it is empty now"), "{aside}");
        assert!(aside.contains(OUTPUTS_RESTORED), "{aside}");
        for message in [&empty, &kept, &aside] {
            assert!(!message.contains("clone"), "{message}");
            assert!(!message.contains("git"), "{message}");
        }
    }

    #[test]
    fn a_node_resumed_on_the_runner_it_lost_is_never_told_it_moved() {
        let back = resumed_after_lost_runner("A", Some("A"), RestoredFrom::LastPush, &AtWork);
        assert!(back.contains("Runner `A`) was lost"), "{back}");
        assert!(back.contains("resumes on that Runner again"), "{back}");
        assert!(!back.contains("another Runner"), "{back}");
    }

    #[test]
    fn a_node_resumed_after_a_mise_de_cote_is_never_told_a_machine_was_lost() {
        let point = RestoredFrom::ResumePoint("0123456789abcdef0123");
        for message in [
            resumed_after_set_aside("A", Some("B"), point, &AtWork),
            resumed_after_set_aside("A", None, RestoredFrom::LastPush, &AtWork),
            resumed_after_set_aside("A", Some("B"), RestoredFrom::EarlierRelaunch, &AtWork),
            resumed_in_a_new_sub_worktree("A", point, &AtWork),
        ] {
            assert!(!message.contains("was lost"), "{message}");
            assert!(message.contains("Runner `A`"), "{message}");
            assert!(message.contains("conversation is intact"), "{message}");
            assert!(message.contains("files tracked by git"), "{message}");
            assert!(message.contains(OUTPUTS_RESTORED), "{message}");
        }
        let moved = resumed_after_set_aside("A", Some("B"), point, &AtWork);
        assert!(moved.contains("was set aside"), "{moved}");
        assert!(moved.contains("resumes on Runner `B`"), "{moved}");
        assert!(moved.contains("Point de reprise 0123456789ab)"), "{moved}");
        let back = resumed_after_set_aside("A", Some("A"), point, &AtWork);
        assert!(back.contains("resumes on that Runner again"), "{back}");
        assert!(!back.contains("new clone"), "{back}");
    }

    #[test]
    fn a_node_whose_conversation_the_daemon_never_got_restarts_and_says_so() {
        assert_eq!(
            choose_recovery(true, Conversation::AbsentFromDaemon),
            RecoveryMechanism::RestartWithArtifacts
        );
        let reason = fallback_reason(true, Conversation::AbsentFromDaemon).unwrap();
        assert!(
            reason.starts_with("conversation absent from the daemon"),
            "{reason}"
        );
        assert_ne!(reason, NO_CONVERSATION_TO_RESUME);
        assert!(reason.contains("transcript mirror"), "{reason}");
        assert!(!reason.contains("lost"), "{reason}");
    }

    #[test]
    fn a_node_whose_conversation_pdo_cannot_read_restarts_after_a_loss() {
        assert_eq!(
            choose_recovery(true, Conversation::Unmovable),
            RecoveryMechanism::RestartWithArtifacts
        );
        assert_eq!(fallback_reason(true, Conversation::Unmovable), None);
    }

    #[test]
    fn a_conversation_that_could_not_be_sent_restarts_and_says_so() {
        assert_eq!(
            choose_recovery(true, Conversation::NotSent),
            RecoveryMechanism::RestartWithArtifacts
        );
        assert_eq!(
            fallback_reason(true, Conversation::NotSent),
            Some(CONVERSATION_NOT_SENT)
        );
    }

    #[test]
    fn a_node_whose_runner_could_not_answer_restarts_and_says_why() {
        assert_eq!(
            choose_recovery(true, Conversation::UntoldByRunner),
            RecoveryMechanism::RestartWithArtifacts
        );
        assert_eq!(
            fallback_reason(true, Conversation::UntoldByRunner),
            Some(CONVERSATION_UNTOLD_BY_RUNNER)
        );
    }

    #[test]
    fn a_launch_never_made_or_given_up_ran_no_session() {
        let on_node = |kind, payload| Event {
            node_id: Some("w".into()),
            iter: Some(1),
            ..on_run(kind, payload)
        };
        let started = || on_node(EventKind::NodeStarted, json!({}));
        let died = |code: &str| on_node(EventKind::NodeInterrupted, json!({ "reason_code": code }));
        let ran_none = |events: &[Event]| no_session_ran(events, "w", 1);
        assert!(ran_none(&[]));
        assert!(ran_none(&[died("harness_unknown")]));
        assert!(ran_none(&[started(), died("spawn_aborted")]));
        assert!(!ran_none(&[started(), died("session_died")]));
        assert!(!ran_none(&[started(), died("spawn_aborted"), started()]));
        assert!(no_session_ran(&[started()], "w", 2));

        // A reopening given up hides no conversation, unless it was to open
        // another one.
        let named = |id: &str| on_node(EventKind::NodeStarted, json!({ "session_id": id }));
        let reopened_as = |id: &str| {
            let missing = died("harness_binary_missing");
            ran_none(&[named("a"), died("session_died"), named(id), missing])
        };
        assert!(!reopened_as("a"));
        assert!(reopened_as("b"));
    }

    #[test]
    fn a_non_resuming_harness_falls_back_to_restart_with_artifacts() {
        assert_eq!(
            choose_recovery(false, Conversation::OnDisk),
            RecoveryMechanism::RestartWithArtifacts
        );
    }

    /// Silent once: the person clicked « Reopen » and got a new agent without a
    /// word (CORE-763).
    #[test]
    fn a_harness_that_cannot_resume_restarts_and_says_so() {
        for conversation in [
            Conversation::OnDisk,
            Conversation::Missing,
            Conversation::Unknown,
            Conversation::AbsentFromDaemon,
            Conversation::NotSent,
            Conversation::Unmovable,
            Conversation::SentFromMirror,
            Conversation::UntoldByRunner,
        ] {
            assert_eq!(
                fallback_reason(false, conversation),
                Some(HARNESS_CANNOT_RESUME),
                "{conversation:?}"
            );
        }
    }

    #[test]
    fn a_resuming_harness_with_no_conversation_restarts_and_says_why() {
        assert_eq!(
            choose_recovery(true, Conversation::Missing),
            RecoveryMechanism::RestartWithArtifacts
        );
        assert_eq!(
            fallback_reason(true, Conversation::Missing),
            Some(NO_CONVERSATION_TO_RESUME)
        );
        assert_eq!(fallback_reason(true, Conversation::OnDisk), None);
    }

    #[test]
    fn wire_tokens_are_stable() {
        assert_eq!(RecoveryMechanism::Reattach.as_str(), "reattach");
        assert_eq!(
            RecoveryMechanism::RestartWithArtifacts.as_str(),
            "restart_with_artifacts"
        );
        assert_eq!(RecoveryMechanism::LiveSession.as_str(), "live_session");
    }
}
