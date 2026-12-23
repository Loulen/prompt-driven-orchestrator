//! What happens to a Run on its machine while nobody asks anything: the gestures of a play that are
//! not the operator's nor an agent's.
//!
//! - `> sweep` is one look of the daemon at every live session, `> restart` its start while they go
//!   on, `> reboot` its start after they all died;
//! - `> session build dies` ends the session of the running lap of a node, `> runner says build
//!   attempt 1 died` is the Runner of the Run telling it, and is followed by what comes of it;
//! - `> screen build trust` is a question its harness asks before it takes its prompt, on screen when
//!   the daemon looks at it, `> screen build clear` a screen without it;
//! - `> build prints half done` is what its terminal shows, `> lint prints done and leaves` what a script
//!   shows as it says that it is done, its session gone right after; `> terminals` are those that can
//!   still be read once their session is over;
//! - `> transcript build turn_state/turn_ended` makes it say what this file of
//!   `crates/pdo-harness/tests/fixtures` says, and `> build writes {…}` leaves its outputs;
//! - `> minutes 3` is time that passes;
//! - `> autocomplete on` ends the nodes whose agent ended its turn;
//! - `> account build alice` gives a node its own Claude account, `> log fails` refuses the next event.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use chrono::DateTime;
use pdo_harness::domain::claude_transcript::encode_working_dir;
use pdo_run::application::boot_recovery::run_boot_recovery;
use pdo_run::application::harness_dialog::watch_dialogs;
use pdo_run::application::stale::runner_death::end_dead_session;
use pdo_run::application::stale::sweep::run_stale_detection_supervised;
use pdo_run::domain::event::{Event, EventKind};
use pdo_runner::AttemptKey;
use pdo_session::domain::names::node_session_name;

use crate::fakes::*;
use crate::play::Play;

impl Play {
    /// Whether these words are a gesture of the machine. Some are followed by what they answer.
    pub async fn on_the_machine(&self, words: &[&str]) -> Option<String> {
        let mut told = String::new();
        match words {
            ["sweep"] => {
                run_stale_detection_supervised(&self.w.runs).await;
                for (_, node, iter) in self.w.waits.1.lock().unwrap().drain(..) {
                    told += &format!("  {node}#{iter} is said to wait for its user\n");
                }
            }
            ["restart"] => {
                // A session it does not find is one it no longer watches.
                let live = std::mem::take(&mut *self.w.tmux.live.lock().unwrap());
                watch_dialogs(&self.w.runs).await;
                *self.w.tmux.live.lock().unwrap() = live;
                run_boot_recovery(&self.w.runs).await;
            }
            ["reboot"] => {
                self.w.tmux.live.lock().unwrap().clear();
                run_boot_recovery(&self.w.runs).await;
                self.children_looked_at().await;
            }
            ["session", node, "dies"] => {
                let session = node_session_name("r1", node, self.lap(node));
                assert!(self.w.tmux.live.lock().unwrap().remove(&session));
                let mut closed = self.w.tmux.closed.lock().unwrap();
                closed.insert(session, SystemTime::now());
            }
            ["runner", "says", node, "attempt", attempt, "died"] => {
                let key = AttemptKey::new("r1", node, self.lap(node), attempt.parse().unwrap());
                let end = end_dead_session(&self.w.runs, &key, "exit code 3", None).await;
                told = format!("  {end:?}\n");
            }
            ["screen", node, screen] => {
                let shown = match *screen {
                    "trust" => "Quick safety check\n 1. Yes, I trust this folder\n 2. No, exit\n",
                    "clear" => "> \n",
                    _ => panic!("no such screen: {screen}"),
                };
                let session = node_session_name("r1", node, self.lap(node));
                let screens = &self.w.tmux.panes;
                screens.lock().unwrap().insert(session, shown.into());
                watch_dialogs(&self.w.runs).await;
            }
            [node, "prints", shown @ .., "and", "leaves"] => {
                let session = self.prints(node, shown);
                self.w.tmux.leaving.lock().unwrap().insert(session);
            }
            [node, "prints", shown @ ..] => {
                self.prints(node, shown);
            }
            ["terminals"] => told = self.terminals(),
            ["transcript", node, name] => self.transcript(node, name),
            ["minutes", minutes] => self.time_passes(60 * minutes.parse::<u64>().unwrap()),
            ["account", node, name] => {
                let folder = self.w.repo.path().join("home").join(name);
                let mut events = self.w.store.events.lock().unwrap();
                let launch = events.iter_mut().rfind(|event| starts(event, node));
                let launch = launch.unwrap().payload.as_mut().unwrap();
                launch["claude_config_dir"] = serde_json::json!(folder);
            }
            ["log", "fails"] => *self.w.store.failing_summary.lock().unwrap() = true,
            ["autocomplete", "on"] => self.defaults(|d| d.autocomplete_turn_end = Some(1)),
            _ => return None,
        }
        Some(told)
    }

    pub fn lap(&self, node: &str) -> i64 {
        state(&self.w, "r1").nodes[node].iter
    }

    fn prints(&self, node: &str, shown: &[&str]) -> String {
        let session = node_session_name("r1", node, self.lap(node));
        let screens = &self.w.tmux.panes;
        screens
            .lock()
            .unwrap()
            .insert(session.clone(), shown.join(" "));
        session
    }

    fn terminals(&self) -> String {
        let nodes = self.w.repo.path().join(".pdo/runs/r1/nodes");
        let mut told = Vec::new();
        for node in std::fs::read_dir(nodes).into_iter().flatten() {
            let node = node.unwrap();
            for file in std::fs::read_dir(node.path()).unwrap() {
                let file = file.unwrap();
                let name = file.file_name().into_string().unwrap();
                let lap = name.strip_prefix("pane-iter-");
                if let Some(lap) = lap.and_then(|lap| lap.strip_suffix(".snapshot")) {
                    let node = node.file_name().into_string().unwrap();
                    let shown = std::fs::read_to_string(file.path()).unwrap();
                    told.push(format!("  {node}#{lap}: {shown}\n"));
                }
            }
        }
        told.sort();
        told.concat()
    }

    fn transcript(&self, node: &str, name: &str) {
        let events = self.w.store.events.lock().unwrap();
        let launch = events.iter().rfind(|event| starts(event, node));
        let launch = launch.unwrap().payload.as_ref().unwrap();
        let session = launch["session_id"].as_str().unwrap();
        let home = self.w.repo.path().join("home");
        let file = if launch["harness"] == "copilot" {
            home.join(".copilot/session-state")
                .join(session)
                .join("events.jsonl")
        } else {
            let folder = encode_working_dir(&worktree(&self.w, "r1"));
            let account = launch["claude_config_dir"].as_str();
            let account = account.map_or(home.join(".claude"), PathBuf::from);
            account
                .join("projects")
                .join(folder)
                .join(format!("{session}.jsonl"))
        };
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../pdo-harness/tests/fixtures");
        let said = std::fs::read(format!("{fixtures}/{name}.jsonl")).expect(name);
        std::fs::write(&file, said).unwrap();
        self.transcripts.lock().unwrap().push(file);
    }

    /// Everything that is dated gets older.
    fn time_passes(&self, seconds: u64) {
        let past = Duration::from_secs(seconds);
        for event in self.w.store.events.lock().unwrap().iter_mut() {
            let at = DateTime::parse_from_rfc3339(&event.ts).unwrap() - past;
            event.ts = at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        }
        for file in self.transcripts.lock().unwrap().iter() {
            let file = std::fs::File::options().append(true).open(file).unwrap();
            let written: SystemTime = file.metadata().unwrap().modified().unwrap();
            file.set_modified(written - past).unwrap();
        }
        for closed in self.w.tmux.closed.lock().unwrap().values_mut() {
            *closed -= past;
        }
    }
}

fn starts(event: &Event, node: &str) -> bool {
    event.kind == EventKind::NodeStarted && event.node_id.as_deref() == Some(node)
}
