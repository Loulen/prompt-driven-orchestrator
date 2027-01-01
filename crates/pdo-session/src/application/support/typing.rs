//! Type a question into the live Agent de support of an Actor: once its
//! harness reads its input, and until the question left it.
//!
//! A harness that starts is live before it reads: what is pasted then stays in
//! its input, never submitted. So the question waits for the input box of the
//! harness's Profil de saisie to show, goes as the person would paste it, then
//! Enter, and counts as asked once the box holds it no more. Its wait is
//! lifted before that Enter: the turn it starts may end at once, and its end
//! is what the agent waits on next.

use std::time::Duration;

use pdo_harness::registry::{InputOnScreen, InputProfile};
use pdo_kernel::Actor;
use tokio::time::Instant;
use tracing::warn;

use super::live::Live;
use super::{Support, SupportError};
use crate::application::agent_input::{press, TYPING_PACE};
use crate::application::ports::{QuestionLookup, Tmux};
use crate::domain::declared_wait::{CAUSE_DECLARED, CAUSE_TURN_ENDED};
use crate::domain::names::HOSTED_NODE;

/// How many times Enter is pressed on a question that stays in the input.
const ENTERS: usize = 3;

/// How long a question waits for the agent to take it.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// For its input box to show: its harness starts, or resumes.
    pub reads_within: Duration,
    /// For the box to follow a paste, or an Enter.
    pub follows_within: Duration,
    /// Between two looks at its screen.
    pub look_every: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            reads_within: Duration::from_secs(20),
            follows_within: Duration::from_secs(2),
            look_every: Duration::from_millis(100),
        }
    }
}

impl Support {
    /// Type `question` into the live agent of `session` and submit it: its
    /// agent no longer waits for its person, until its turn ends. `false`,
    /// nothing typed, while it reads no input yet, or when it was set aside or
    /// replaced meanwhile: look again. An `Err` left nothing of the question in
    /// its input.
    pub(super) async fn type_question(
        &self,
        actor: &Actor,
        session: &str,
        question: &str,
    ) -> Result<bool, SupportError> {
        let run_id = self.live(session).ok_or(SupportError::NotOpen)?.run_id;
        // No Mise de côté stops it between the look and the paste.
        let _turn = self.sessions.waits.hold_turn(&run_id).await;
        let live = self.live(session).ok_or(SupportError::NotOpen)?;
        if live.is_set_aside() || live.run_id != run_id {
            return Ok(false);
        }
        let _typing = self.sessions.typing.lock(&live.terminal).await;
        let inputs = &self.sessions.inputs;
        let submitted = match inputs.input_profile(&run_id, HOSTED_NODE).await {
            Some(profile) => match self.input_box(&live.terminal, &profile).await {
                Some(held) => self.submit(actor, &live, &profile, &held, question).await,
                // Its dialog takes the paste as one input.
                None if self.native_question_open(&run_id).await => {
                    self.submit_unread(actor, &live, question).await
                }
                None => return Ok(false),
            },
            // A harness that declares no input box cannot be read.
            None => {
                let terminal = live.terminal.clone();
                if !self.on_tmux(move |t| t.session_exists(&terminal)).await {
                    return Ok(false);
                }
                self.submit_unread(actor, &live, question).await
            }
        };
        if !submitted {
            return Err(SupportError::NotDelivered);
        }
        Ok(true)
    }

    /// Paste `question`, then Enter, in a terminal whose input cannot be read.
    async fn submit_unread(&self, actor: &Actor, live: &Live, question: &str) -> bool {
        if !self.paste(&live.terminal, question).await {
            return false;
        }
        let lifted = self.lift_wait(actor, live).await;
        let entered = self.enter(&live.terminal).await;
        if lifted && !entered {
            self.awaits_again(live).await;
        }
        entered
    }

    /// Paste `question` into the input box, which shows `before`, then press
    /// Enter until the box holds it no more. `false` when it stays: the box is
    /// then emptied, so that asking again does not send it twice.
    async fn submit(
        &self,
        actor: &Actor,
        live: &Live,
        profile: &InputProfile,
        before: &InputOnScreen,
        question: &str,
    ) -> bool {
        let terminal = live.terminal.as_str();
        if !self.paste(terminal, question).await {
            return false;
        }
        let pasted = self.once_not(terminal, profile, &before.text).await;
        if let Ok(pasted) = pasted {
            let lifted = self.lift_wait(actor, live).await;
            if self.entered(terminal, profile, pasted).await {
                return true;
            }
            if lifted {
                self.awaits_again(live).await;
            }
        }
        warn!("Support agent in {terminal}: the question stayed in its input, which is emptied");
        let held = self.input_box(terminal, profile).await;
        let lines = held.map_or(0, |held| held.lines);
        let keys = profile.clear_keys(lines.max(before.lines + question.lines().count()));
        press(self.sessions.tmux.as_ref(), terminal, &keys, TYPING_PACE).await;
        false
    }

    /// Press Enter until the box no longer holds what it shows, `pasted`;
    /// `false` when it stays.
    async fn entered(
        &self,
        terminal: &str,
        profile: &InputProfile,
        pasted: Option<InputOnScreen>,
    ) -> bool {
        // Taller than the screen, the box cannot be read: nothing to check.
        let Some(pasted) = pasted else {
            return self.enter(terminal).await;
        };
        for _ in 0..ENTERS {
            if !self.enter(terminal).await {
                return false;
            }
            if self.once_not(terminal, profile, &pasted.text).await.is_ok() {
                return true;
            }
        }
        false
    }

    /// What `terminal` shows once its input box no longer holds `text`
    /// (`None`: another screen took its place), the same at two looks in a
    /// row: neither a redraw nor half a paste. `Err` when the box still holds
    /// it after the Patience.
    async fn once_not(
        &self,
        terminal: &str,
        profile: &InputProfile,
        text: &str,
    ) -> Result<Option<InputOnScreen>, ()> {
        let deadline = Instant::now() + self.patience.follows_within;
        let mut seen = None;
        loop {
            let held = self.input_box(terminal, profile).await;
            let changed = held
                .as_ref()
                .is_none_or(|held| !same_text(&held.text, text));
            if changed && seen.as_ref() == Some(&held) {
                return Ok(held);
            }
            if !changed && Instant::now() >= deadline {
                return Err(());
            }
            // A box that keeps changing (a person types in it) is no longer `text`.
            if changed && Instant::now() >= deadline + self.patience.follows_within {
                return Ok(held);
            }
            seen = changed.then_some(held);
            tokio::time::sleep(self.patience.look_every).await;
        }
    }

    /// The input box `terminal` shows now.
    async fn input_box(&self, terminal: &str, profile: &InputProfile) -> Option<InputOnScreen> {
        let name = terminal.to_string();
        let screen = self.on_tmux(move |tmux| tmux.capture(&name)).await?;
        profile.read(&screen)
    }

    /// Whether the agent of `run_id` asks its person a native question, whose
    /// dialog takes the place of its input box.
    async fn native_question_open(&self, run_id: &str) -> bool {
        let questions = &self.sessions.questions;
        matches!(
            questions.last_question(run_id, HOSTED_NODE, 1).await,
            Ok(QuestionLookup::Read { last: Some(last), .. }) if last.pending
        )
    }

    async fn paste(&self, terminal: &str, text: &str) -> bool {
        let (name, text) = (terminal.to_string(), text.to_string());
        self.on_tmux(move |tmux| tmux.paste_without_enter(&name, &text))
            .await
    }

    async fn enter(&self, terminal: &str) -> bool {
        let name = terminal.to_string();
        self.on_tmux(move |tmux| tmux.press_enter(&name)).await
    }

    /// Ask tmux, which blocks, off the async threads.
    async fn on_tmux<T: Default + Send + 'static>(
        &self,
        ask: impl FnOnce(&dyn Tmux) -> T + Send + 'static,
    ) -> T {
        let tmux = self.sessions.tmux.clone();
        let asked = tokio::task::spawn_blocking(move || ask(tmux.as_ref()));
        asked.await.unwrap_or_default()
    }

    /// Its agent no longer waits for its person; whether it did, as read now:
    /// its turn may have ended since `live` was.
    async fn lift_wait(&self, actor: &Actor, live: &Live) -> bool {
        if !self.awaits_now(live) {
            return false;
        }
        let payload = serde_json::json!({ "source": "pty_enter", "actor": actor });
        let waits = &self.sessions.waits;
        let resumed = waits.record_resumed(&live.run_id, HOSTED_NODE, 1, payload);
        if let Err(e) = resumed.await {
            warn!("run {}: its wait was not lifted: {e}", live.run_id);
            return false;
        }
        true
    }

    /// The question did not leave: its agent waits as it did.
    async fn awaits_again(&self, live: &Live) {
        if self.awaits_now(live) {
            return;
        }
        let payload = match &live.record.session.wait_message {
            Some(said) => serde_json::json!({ "cause": CAUSE_DECLARED, "message": said }),
            None => serde_json::json!({ "cause": CAUSE_TURN_ENDED }),
        };
        let waits = &self.sessions.waits;
        let awaiting = waits.record_awaiting(&live.run_id, HOSTED_NODE, 1, payload);
        if let Err(e) = awaiting.await {
            warn!("run {}: it does not wait again: {e}", live.run_id);
        }
    }

    fn awaits_now(&self, live: &Live) -> bool {
        self.live(&live.record.session.key)
            .is_some_and(|now| now.run_id == live.run_id && now.awaits())
    }
}

/// Whether two looks at an input box read the same text: a terminal resized
/// meanwhile (its window opens) wraps it elsewhere.
fn same_text(one: &str, other: &str) -> bool {
    let letters = |text: &str| -> String { text.split_whitespace().collect() };
    letters(one) == letters(other)
}

#[cfg(test)]
mod tests {
    use super::same_text;

    #[test]
    fn a_text_wrapped_elsewhere_is_the_same_and_an_emptied_box_is_not() {
        assert!(same_text("which Runs wait?", "which Runs\nwait?"));
        assert!(same_text("a-very-long-word", "a-very-\nlong-word"));
        assert!(!same_text("which Runs wait?", ""));
    }
}
