//! A Session hébergée as the core records it (ADR-0092): what the extensions
//! read of it ([`HostedSession`], its Zoom du terminal included), plus what
//! only the core keeps (the conversation to resume, its journal), and the
//! transitions of its state. Pure: the clock is a parameter.

use std::path::{Path, PathBuf};

use pdo_extension_api::{
    Actor, EndReason, HostedConfig, HostedSession, HostedSetAside, HostedState, OpenSession,
    WaitReason, MAX_TERMINAL_ZOOM, MIN_TERMINAL_ZOOM,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use super::hosted_relaunch::{relaunch_of, Relaunch, RelaunchHarness};
use super::hosted_target::HostedTarget;

/// The action of the `session` Operation that forgets a Session hébergée.
pub const FORGET: &str = "forget";

/// How many entries of its journal a record keeps: the oldest go first.
pub const JOURNAL_LENGTH: usize = 50;

/// What happened to a Session hébergée, as its detail lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HostedSessionEventKind {
    /// Someone opened it.
    Opened,
    /// Its process came up.
    Running,
    /// Its agent waits for a person: it said so (`pdo wait-user`), or ended
    /// its turn.
    AwaitingUser,
    /// It runs again: a person answered, or resumed it once set aside.
    Resumed,
    /// Its place was given back while it waited for a person.
    SetAside,
    /// Someone terminated it.
    Terminated,
    /// Its process exited, or was gone when the daemon started.
    Exited,
    /// Someone relaunched it.
    Relaunched,
    /// Someone changed its configuration, for its next relaunch.
    Configured,
}

/// One entry of the journal of a Session hébergée: a change of it, when, and by
/// whom when a person or an agent made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HostedSessionEvent {
    /// RFC 3339.
    pub at: String,
    pub kind: HostedSessionEventKind,
    /// Who made it; `None` for what the session did by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub by: Option<Actor>,
    /// What its agent said it waits for, or why it ended when its Run says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
}

/// One Session hébergée, as it is stored and survives a restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostedRecord {
    #[serde(flatten)]
    pub session: HostedSession,
    /// The conversation pinned at launch, for a harness that pins one.
    #[serde(default)]
    pub conversation_id: Option<String>,
    /// The harness that conversation runs on: a relaunch on another one
    /// starts a new conversation.
    #[serde(default)]
    pub harness: Option<String>,
    /// Its journal, oldest first, the last [`JOURNAL_LENGTH`].
    #[serde(default)]
    pub journal: Vec<HostedSessionEvent>,
    /// The Run that executes it, whose log it is read from; `None` for a
    /// session a daemon before the Runs de session recorded.
    #[serde(skip)]
    pub run: Option<HostedRun>,
}

/// The Run that executes a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostedRun {
    pub run_id: String,
    /// The `PDO_LIVE_DIR` of its agent, on the daemon's side.
    pub live_dir: PathBuf,
}

impl HostedRecord {
    /// The record of the session `id` the extension `extension` asks for
    /// with `open`, working in `cwd`: starting, opened `now`.
    pub fn opening(id: &str, extension: &str, open: &OpenSession, cwd: &Path, now: &str) -> Self {
        let mut session =
            HostedSession::new(id, extension, &open.key, open.kind, cwd.to_string_lossy());
        session.config = open.config.clone();
        session.folder = open.folder.clone();
        session.project = open.project.clone();
        session.pilot_guard = open.pilot_guard.clone();
        session.created_at = now.to_string();
        session.updated_at = now.to_string();
        Self {
            session,
            conversation_id: None,
            harness: None,
            journal: Vec::new(),
            run: None,
        }
    }

    /// The same record, executed by the Run `run_id`, whose agent publishes
    /// its Artefacts live in `live_dir`.
    pub fn executed_by(mut self, run_id: &str, live_dir: PathBuf) -> Self {
        self.session.run_id = Some(run_id.to_string());
        self.run = Some(HostedRun {
            run_id: run_id.to_string(),
            live_dir,
        });
        self
    }

    /// It waits, before its process starts, for `reason`; `None` once it no
    /// longer does.
    pub fn wait_for(&mut self, reason: Option<WaitReason>) {
        self.session.waiting = reason;
    }

    /// `actor` opened it, `now`: its starter, and the first entry of
    /// its journal.
    pub fn opened_by(&mut self, actor: &Actor, now: &str) {
        self.session.started_by = Some(actor.clone());
        self.note(HostedSessionEventKind::Opened, Some(actor), None, now);
    }

    /// Add `kind` to its journal, keeping the last
    /// [`JOURNAL_LENGTH`].
    fn note(
        &mut self,
        kind: HostedSessionEventKind,
        by: Option<&Actor>,
        message: Option<String>,
        now: &str,
    ) {
        self.journal.push(HostedSessionEvent {
            at: now.to_string(),
            kind,
            by: by.cloned(),
            message,
        });
        let over = self.journal.len().saturating_sub(JOURNAL_LENGTH);
        self.journal.drain(..over);
    }

    /// The session's name (its tmux session).
    pub fn id(&self) -> &str {
        &self.session.id
    }

    /// Whether it is not over: it holds a process, waits for one, or is set
    /// aside.
    pub fn is_live(&self) -> bool {
        self.session.state.is_live()
    }

    /// What its Operations are asked on.
    pub fn target(&self) -> HostedTarget {
        let session = &self.session;
        HostedTarget::new(
            &session.id,
            &session.extension,
            &session.key,
            session.project.as_deref(),
        )
    }

    /// Its process came up: `starting` becomes `running`. Whether it changed:
    /// a session terminated while it was being launched stays ended.
    pub fn run(&mut self, now: &str) -> bool {
        if self.session.state != HostedState::Starting {
            return false;
        }
        self.set(HostedState::Running, None, now);
        self.note(HostedSessionEventKind::Running, None, None, now);
        true
    }

    /// Its Runner, thought lost, is back with its process: an ended session
    /// runs again. Whether it changed.
    pub fn back(&mut self, now: &str) -> bool {
        if self.is_live() {
            return false;
        }
        self.set(HostedState::Running, None, now);
        self.note(HostedSessionEventKind::Running, None, None, now);
        true
    }

    /// It ended, for `reason`. Whether it changed: an ended session keeps
    /// the reason it ended for.
    pub fn end(&mut self, reason: EndReason, now: &str) -> bool {
        self.end_by(reason, None, now)
    }

    /// It ended, for `reason`, by the gesture of `by` when someone made it.
    /// Whether it changed, as [`Self::end`].
    pub fn end_by(&mut self, reason: EndReason, by: Option<&Actor>, now: &str) -> bool {
        self.end_because(reason, by, None, now)
    }

    /// [`Self::end_by`], its journal saying why (`cause`) when it is known.
    pub fn end_because(
        &mut self,
        reason: EndReason,
        by: Option<&Actor>,
        cause: Option<String>,
        now: &str,
    ) -> bool {
        if !self.is_live() {
            return false;
        }
        self.set(HostedState::Ended, Some(reason), now);
        let kind = match reason {
            EndReason::Terminated => HostedSessionEventKind::Terminated,
            _ => HostedSessionEventKind::Exited,
        };
        self.note(kind, by, cause, now);
        true
    }

    /// `actor` relaunches it: an ended session is `starting` again, started
    /// by `actor`. Whether it changed: only an ended session relaunches.
    pub fn relaunch(&mut self, actor: &Actor, now: &str) -> bool {
        if self.is_live() {
            return false;
        }
        self.session.started_by = Some(actor.clone());
        self.set(HostedState::Starting, None, now);
        self.note(HostedSessionEventKind::Relaunched, Some(actor), None, now);
        true
    }

    /// Its agent declared it waits for a person, saying `message`: a running
    /// session is `awaiting_user`. `None` when nothing changed (not running,
    /// or already waiting on the same message).
    pub fn await_user(&mut self, message: Option<String>, now: &str) -> Option<WaitDeclared> {
        let declared = match self.session.state {
            HostedState::Running => WaitDeclared::Declared,
            HostedState::AwaitingUser if self.session.wait_message != message => {
                WaitDeclared::Refreshed
            }
            _ => return None,
        };
        self.set(HostedState::AwaitingUser, None, now);
        self.session.wait_message = message.clone();
        self.note(HostedSessionEventKind::AwaitingUser, None, message, now);
        Some(declared)
    }

    /// Its Run gave its place back: it holds no process until
    /// [`Self::come_back`], and waits for a person as before. Whether it
    /// changed.
    pub fn set_aside(&mut self, aside: HostedSetAside, now: &str) -> bool {
        if !self.is_live() || self.is_set_aside() {
            return false;
        }
        self.session.set_aside = Some(aside);
        self.session.updated_at = now.to_string();
        self.note(HostedSessionEventKind::SetAside, None, None, now);
        true
    }

    /// Whether it is set aside: it holds no process.
    pub fn is_set_aside(&self) -> bool {
        self.session.set_aside.is_some()
    }

    /// Set aside, it is back in its conversation on a Runner. Whether it
    /// changed.
    pub fn come_back(&mut self, now: &str) -> bool {
        if !self.is_set_aside() {
            return false;
        }
        self.set(HostedState::Running, None, now);
        self.note(HostedSessionEventKind::Resumed, None, None, now);
        true
    }

    /// A person answered (Enter on its terminal): an `awaiting_user` session
    /// runs again. Whether it changed.
    pub fn resume(&mut self, now: &str) -> bool {
        if self.session.state != HostedState::AwaitingUser || self.is_set_aside() {
            return false;
        }
        self.set(HostedState::Running, None, now);
        self.note(HostedSessionEventKind::Resumed, None, None, now);
        true
    }

    /// `by` made `config` its configuration, for its next launch. Whether it
    /// changed.
    pub fn configure(&mut self, config: HostedConfig, by: &Actor, now: &str) -> bool {
        if self.session.config == config {
            return false;
        }
        self.session.config = config;
        self.session.updated_at = now.to_string();
        self.note(HostedSessionEventKind::Configured, Some(by), None, now);
        true
    }

    /// Its Zoom du terminal is now `zoom` percent, for every Poste. Whether it
    /// changed; a zoom out of range is refused and changes nothing.
    pub fn zoom(&mut self, zoom: u16, now: &str) -> Result<bool, ZoomOutOfRange> {
        let zoom = terminal_zoom(zoom)?;
        if self.session.terminal_zoom == zoom {
            return Ok(false);
        }
        self.session.terminal_zoom = zoom;
        self.session.updated_at = now.to_string();
        Ok(true)
    }

    fn set(&mut self, state: HostedState, reason: Option<EndReason>, now: &str) {
        self.session.state = state;
        self.session.end_reason = reason;
        self.session.wait_message = None;
        self.session.waiting = None;
        self.session.set_aside = None;
        self.session.updated_at = now.to_string();
    }
}

/// A Zoom du terminal outside [`MIN_TERMINAL_ZOOM`]..=[`MAX_TERMINAL_ZOOM`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoomOutOfRange(pub u16);

impl std::fmt::Display for ZoomOutOfRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a terminal zoom is {MIN_TERMINAL_ZOOM} to {MAX_TERMINAL_ZOOM} %, not {}",
            self.0
        )
    }
}

/// `zoom` as a Zoom du terminal, or why it is none.
pub fn terminal_zoom(zoom: u16) -> Result<u16, ZoomOutOfRange> {
    if (MIN_TERMINAL_ZOOM..=MAX_TERMINAL_ZOOM).contains(&zoom) {
        Ok(zoom)
    } else {
        Err(ZoomOutOfRange(zoom))
    }
}

/// What a declared wait did to a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitDeclared {
    /// It was running: it now waits.
    Declared,
    /// It waited already: its message changed.
    Refreshed,
}

/// The `PDO_LIVE_DIR` of a session recorded before the Runs de session, in its
/// state folder.
pub fn live_dir(state_dir: &Path) -> PathBuf {
    state_dir.join("live")
}

/// The file the Artefact live `path` names under `live_dir`; `None` for a
/// path that would leave it (absolute, `..`, empty).
pub fn live_file(live_dir: &Path, path: &str) -> Option<PathBuf> {
    let mut file = live_dir.to_path_buf();
    let mut parts = 0;
    for part in path.split('/') {
        match part {
            "" | "." => continue,
            ".." => return None,
            part if part.contains('\\') => return None,
            part => {
                file.push(part);
                parts += 1;
            }
        }
    }
    (parts > 0 && !path.starts_with('/')).then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_api::{HostedConfig, HostedKind};

    #[test]
    fn a_record_opens_starting_then_runs_then_ends_with_its_reason() {
        let open = OpenSession::agent("k")
            .in_project("p1")
            .with_config(HostedConfig::default().with_model("opus"));
        let mut record =
            HostedRecord::opening("pdo-hosted-1", "test", &open, Path::new("/w"), "t0");
        assert_eq!(record.session.state, HostedState::Starting);
        assert_eq!(record.session.kind, HostedKind::Agent);
        assert_eq!(record.session.cwd, "/w");
        assert_eq!(record.session.config.model.as_deref(), Some("opus"));
        assert_eq!(
            record.target().operation(pdo_kernel::Verb::Read).projects,
            ["p1"]
        );
        assert!(record.is_live());
        assert!(record.run("t1"));
        assert_eq!(record.session.state, HostedState::Running);
        assert_eq!(record.session.updated_at, "t1");
        assert!(!record.run("t1b"), "only a starting session comes up");
        assert!(record.end(EndReason::Exited, "t2"));
        assert!(!record.is_live());
        assert_eq!(record.session.end_reason, Some(EndReason::Exited));
        assert_eq!(record.session.created_at, "t0");
        assert!(!record.end(EndReason::Terminated, "t3"), "ended once");
        assert!(!record.run("t4"), "an ended session never runs again");
        assert_eq!(record.session.end_reason, Some(EndReason::Exited));
        assert_eq!(record.session.updated_at, "t2");
    }

    fn alice() -> Actor {
        Actor::Identified {
            namespace: "test".into(),
            id: "alice".into(),
        }
    }

    #[test]
    fn a_record_keeps_the_pilot_guard_it_was_opened_with() {
        let guard = pdo_extension_api::Operation::new(
            pdo_extension_api::ResourceKind::Extension {
                extension: "test".into(),
                kind: "note".into(),
            },
            pdo_extension_api::Verb::Action("pilot".into()),
        )
        .in_projects(["p1"]);
        let open = OpenSession::shell("k").guarded_by(guard.clone());
        let record = HostedRecord::opening("pdo-hosted-1", "test", &open, Path::new("/w"), "t0");
        assert_eq!(record.session.pilot_guard, Some(guard.clone()));
        let stored = serde_json::to_value(&record).unwrap();
        assert_eq!(
            serde_json::from_value::<HostedRecord>(stored)
                .unwrap()
                .session
                .pilot_guard,
            Some(guard)
        );
        let unguarded = HostedRecord::opening(
            "pdo-hosted-2",
            "test",
            &OpenSession::shell("j"),
            Path::new("/w"),
            "t0",
        );
        assert_eq!(unguarded.session.pilot_guard, None);
    }

    #[test]
    fn an_ended_record_relaunches_starting_with_who_relaunched_it() {
        let mut record = HostedRecord::opening(
            "pdo-hosted-1",
            "test",
            &OpenSession::agent("k"),
            Path::new("/w"),
            "t0",
        );
        assert!(!record.relaunch(&alice(), "t1"), "a live session does not");
        record.run("t1");
        record.end(EndReason::Terminated, "t2");
        assert!(record.relaunch(&alice(), "t3"));
        assert_eq!(record.session.state, HostedState::Starting);
        assert_eq!(record.session.end_reason, None);
        assert_eq!(record.session.started_by, Some(alice()));
        assert_eq!(record.session.updated_at, "t3");
        assert!(record.run("t4"), "and comes up again");
    }

    #[test]
    fn a_running_record_waits_then_resumes_and_a_repeat_changes_nothing() {
        let mut record = HostedRecord::opening(
            "pdo-hosted-1",
            "test",
            &OpenSession::agent("k"),
            Path::new("/w"),
            "t0",
        );
        assert_eq!(record.await_user(None, "t1"), None, "not running yet");
        record.run("t1");
        assert_eq!(
            record.await_user(Some("Which DB?".into()), "t2"),
            Some(WaitDeclared::Declared)
        );
        assert_eq!(record.session.state, HostedState::AwaitingUser);
        assert_eq!(record.session.wait_message.as_deref(), Some("Which DB?"));
        assert_eq!(record.await_user(Some("Which DB?".into()), "t3"), None);
        assert_eq!(record.await_user(None, "t3"), Some(WaitDeclared::Refreshed));
        assert!(record.resume("t4"));
        assert_eq!(record.session.state, HostedState::Running);
        assert!(!record.resume("t5"), "it runs already");
        record.await_user(Some("again".into()), "t6");
        record.end(EndReason::Exited, "t7");
        assert_eq!(record.session.wait_message, None, "an end clears the wait");
    }

    #[test]
    fn a_record_set_aside_still_waits_and_only_comes_back_from_there() {
        let open = OpenSession::agent("k");
        let mut record =
            HostedRecord::opening("pdo-hosted-1", "test", &open, Path::new("/w"), "t0");
        record.run("t1");
        record.await_user(None, "t2");
        assert!(!record.come_back("t3"), "it left nowhere");
        assert!(record.set_aside(HostedSetAside::new("t3"), "t3"));
        assert!(!record.set_aside(HostedSetAside::new("t4"), "t4"), "once");
        assert_eq!(record.session.state, HostedState::AwaitingUser);
        assert!(record.is_live(), "it is not over");
        assert!(!record.resume("t4"), "an Enter reaches no terminal");
        assert!(record.come_back("t5"));
        assert_eq!(record.session.state, HostedState::Running);
        assert!(!record.is_set_aside());
        use HostedSessionEventKind::*;
        let kinds: Vec<_> = record.journal.iter().map(|e| e.kind).collect();
        assert_eq!(kinds[kinds.len() - 3..], [AwaitingUser, SetAside, Resumed]);

        record.set_aside(HostedSetAside::new("t6"), "t6");
        record.end(EndReason::Terminated, "t7");
        assert!(!record.is_set_aside(), "an end clears it");
        assert!(!record.set_aside(HostedSetAside::new("t8"), "t8"), "over");
    }

    #[test]
    fn a_configuration_changes_only_when_it_differs() {
        let mut record = HostedRecord::opening(
            "pdo-hosted-1",
            "test",
            &OpenSession::agent("k"),
            Path::new("/w"),
            "t0",
        );
        assert!(!record.configure(HostedConfig::default(), &alice(), "t1"));
        assert!(record.configure(HostedConfig::default().with_model("opus"), &alice(), "t2"));
        assert_eq!(record.session.config.model.as_deref(), Some("opus"));
        assert_eq!(record.session.updated_at, "t2");
        assert_eq!(
            record.session.state,
            HostedState::Starting,
            "its state is not touched"
        );
    }

    #[test]
    fn each_change_of_a_record_is_journaled_with_who_made_it() {
        use HostedSessionEventKind::*;
        let mut record = HostedRecord::opening(
            "pdo-hosted-1",
            "test",
            &OpenSession::agent("k"),
            Path::new("/w"),
            "t0",
        );
        record.opened_by(&alice(), "t0");
        assert_eq!(record.session.started_by, Some(alice()));
        record.run("t1");
        record.await_user(Some("Which DB?".into()), "t2");
        record.resume("t3");
        record.configure(HostedConfig::default().with_model("opus"), &alice(), "t4");
        record.zoom(150, "t5").unwrap();
        record.end_by(EndReason::Terminated, Some(&alice()), "t6");
        record.relaunch(&alice(), "t7");
        record.run("t8");
        record.end(EndReason::Exited, "t9");
        let kinds: Vec<_> = record.journal.iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [
                Opened,
                Running,
                AwaitingUser,
                Resumed,
                Configured,
                Terminated,
                Relaunched,
                Running,
                Exited
            ],
            "a zoom is not journaled"
        );
        assert_eq!(record.journal[0].by, Some(alice()));
        assert_eq!(record.journal[1].by, None, "it came up by itself");
        assert_eq!(record.journal[2].message.as_deref(), Some("Which DB?"));
        assert_eq!(record.journal[5].at, "t6");
        assert_eq!(record.journal[5].by, Some(alice()));

        for i in 0..JOURNAL_LENGTH {
            record.configure(
                HostedConfig::default().with_effort(i.to_string()),
                &alice(),
                "t",
            );
        }
        assert_eq!(record.journal.len(), JOURNAL_LENGTH, "the oldest go first");
        assert!(record.journal.iter().all(|e| e.kind == Configured));
        let json = serde_json::to_value(&record.journal[0]).unwrap();
        assert!(json.get("message").is_none());
        assert_eq!(json["kind"], "configured");
    }

    #[test]
    fn a_relaunch_resumes_the_conversation_of_the_same_harness_by_its_identity_only() {
        let mut record = HostedRecord::opening(
            "pdo-hosted-1",
            "test",
            &OpenSession::agent("k"),
            Path::new("/w"),
            "t0",
        );
        record.conversation_id = Some("c1".into());
        record.harness = Some("claude".into());
        let new = || "c2".to_string();
        let claude = RelaunchHarness::new("claude", true, true);
        let resumed = Relaunch::Resume {
            conversation_id: "c1".into(),
        };
        let fresh = Relaunch::Fresh {
            conversation_id: Some("c2".into()),
        };
        assert_eq!(relaunch_of(&record, claude, Some(true), new), resumed);
        assert_eq!(
            relaunch_of(&record, claude, None, new),
            resumed,
            "the core cannot tell: it tries"
        );
        assert_eq!(
            relaunch_of(&record, claude, Some(false), new),
            fresh,
            "a conversation never written: a new one"
        );
        assert_eq!(
            relaunch_of(
                &record,
                RelaunchHarness::new("other", true, true),
                None,
                new
            ),
            fresh,
            "another harness: a new conversation"
        );
        assert_eq!(
            relaunch_of(
                &record,
                RelaunchHarness::new("claude", false, false),
                None,
                new
            ),
            Relaunch::Fresh {
                conversation_id: None
            },
            "a harness that cannot re-enter by identity"
        );
        record.harness = None;
        assert_eq!(
            relaunch_of(&record, claude, None, new),
            resumed,
            "a record that does not name its harness was launched on it"
        );
        record.conversation_id = None;
        assert_eq!(
            relaunch_of(&record, claude, None, new),
            fresh,
            "nothing was pinned"
        );
    }

    #[test]
    fn an_artefact_live_never_leaves_its_folder() {
        let live = live_dir(Path::new("/s"));
        assert_eq!(live, PathBuf::from("/s/live"));
        assert_eq!(
            live_file(&live, "notes/plan.md"),
            Some(PathBuf::from("/s/live/notes/plan.md"))
        );
        assert_eq!(
            live_file(&live, "./a.md"),
            Some(PathBuf::from("/s/live/a.md"))
        );
        for bad in ["../x", "a/../../x", "/etc/passwd", "", "/", "a\\b"] {
            assert_eq!(live_file(&live, bad), None, "{bad}");
        }
    }

    #[test]
    fn a_record_reads_back_from_its_json_with_its_defaults() {
        let open = OpenSession::shell("s");
        let record = HostedRecord::opening("pdo-hosted-2", "test", &open, Path::new("/h"), "t0");
        let json = serde_json::to_value(&record).unwrap();
        assert_eq!(json["id"], "pdo-hosted-2");
        assert_eq!(json["terminal_zoom"], 100);
        let mut legacy = json.clone();
        legacy.as_object_mut().unwrap().remove("terminal_zoom");
        let back: HostedRecord = serde_json::from_value(legacy).unwrap();
        assert_eq!(back, record);
    }

    #[test]
    fn a_zoom_stays_within_its_range_and_says_whether_it_changed() {
        let open = OpenSession::shell("s");
        let mut record =
            HostedRecord::opening("pdo-hosted-3", "test", &open, Path::new("/h"), "t0");
        assert_eq!(record.zoom(150, "t1"), Ok(true));
        assert_eq!(record.session.terminal_zoom, 150);
        assert_eq!(record.session.updated_at, "t1");
        assert_eq!(record.zoom(150, "t2"), Ok(false));
        assert_eq!(record.session.updated_at, "t1");
        assert_eq!(record.zoom(49, "t3"), Err(ZoomOutOfRange(49)));
        assert_eq!(record.zoom(201, "t3"), Err(ZoomOutOfRange(201)));
        assert_eq!(record.zoom(50, "t4"), Ok(true));
        assert_eq!(record.zoom(200, "t5"), Ok(true));
        assert_eq!(record.session.terminal_zoom, 200);
    }
}
