//! CORE-696: a reply or a decision quicker than the record of its comment.

use std::sync::Arc;
use std::time::Duration;

use pdo_kernel::Actor;
use pdo_review::application::failure::Failure;
use pdo_review::application::ports::*;
use pdo_review::application::reply::ReplyCommand;
use pdo_review::application::send_comments::DraftComment;
use pdo_review::domain::comments::decision::Decision;
use pdo_review::domain::comments::MANAGER_NODE_ID;
use pdo_review::{Review, ReviewPorts};
use pdo_run::domain::event::{Event, EventKind};
use pdo_run::domain::state::RunState;
use tokio::sync::Notify;

use crate::fakes::{Runs, World};

/// The `Runs` fake, whose manager start is held between « its session is up »
/// and « the start returned », as `ensure_run_manager` is.
struct HeldStart {
    inner: Arc<Runs>,
    up: Notify,
    returns: Notify,
}

impl ReviewRuns for HeldStart {
    fn load<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<Option<ReviewedRun>, String>> {
        self.inner.load(run_id)
    }
    fn append<'a>(&'a self, event: &'a Event) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            // A write takes a while: a reply woken too early reads before it.
            tokio::task::yield_now().await;
            self.inner.append(event).await
        })
    }
    fn ensure_manager<'a>(
        &'a self,
        run_id: &'a str,
        run: &'a RunState,
        actor: &'a Actor,
        first_message: &'a str,
    ) -> BoxFuture<'a, Result<bool, (u16, serde_json::Value)>> {
        Box::pin(async move {
            let started = self
                .inner
                .ensure_manager(run_id, run, actor, first_message)
                .await;
            self.up.notify_one();
            self.returns.notified().await;
            started
        })
    }
    fn manager_screen(&self, run_id: &str) -> Option<String> {
        self.inner.manager_screen(run_id)
    }
    fn paste_to_manager(&self, run_id: &str, message: &str) {
        self.inner.paste_to_manager(run_id, message)
    }
    fn projects_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Vec<String>> {
        self.inner.projects_of_run(run_id)
    }
}

async fn held() -> (World, Arc<HeldStart>, Arc<Review>) {
    let w = World::new();
    w.completed_run("r1").await;
    let runs = Arc::new(HeldStart {
        inner: w.runs.clone(),
        up: Notify::new(),
        returns: Notify::new(),
    });
    let review = Review::new(ReviewPorts {
        runs: runs.clone(),
        git: w.git.clone(),
        settings: w.settings.clone(),
        extensions: w.host.clone(),
    });
    (w, runs, review)
}

type Answer = tokio::task::JoinHandle<Result<serde_json::Value, Failure>>;

/// The operator sends a batch of `n` comments, on a request of its own.
fn send(review: &Arc<Review>, n: i64) -> Answer {
    let review = review.clone();
    tokio::spawn(async move {
        let draft = |line| DraftComment {
            path: "src/a.rs".into(),
            side: "new".into(),
            line,
            text: "why?".into(),
            ..DraftComment::default()
        };
        review
            .send_comments(&Actor::LocalOperator, "r1", (1..=n).map(draft).collect())
            .await
    })
}

fn manager() -> Actor {
    Actor::Agent {
        run_id: "r1".into(),
        node_id: MANAGER_NODE_ID.into(),
    }
}

/// The manager's `pdo review reply <id>`, on a request of its own.
fn reply(review: &Arc<Review>, id: &'static str) -> Answer {
    let review = review.clone();
    tokio::spawn(async move {
        let command = ReplyCommand {
            text: "Done.".into(),
            ..ReplyCommand::default()
        };
        review.reply(&manager(), "r1", id, command).await
    })
}

/// The manager's `pdo review resolve <id>` or `reopen <id>`, on a request of
/// its own.
fn decide(review: &Arc<Review>, id: &'static str, decision: Decision) -> Answer {
    let review = review.clone();
    tokio::spawn(async move {
        review
            .decide(&manager(), "r1", id, decision, None, None)
            .await
    })
}

#[tokio::test(start_paused = true)]
async fn a_reply_quicker_than_the_record_of_its_comment_is_accepted() {
    let (w, runs, review) = held().await;
    let sending = send(&review, 1);
    runs.up.notified().await;
    assert!(w.runs.launched_with.lock().unwrap()[0].contains("[rc-001]"));
    let answering = reply(&review, "rc-001");
    // Paused time: the reply goes as far as it can while the start is held.
    tokio::time::sleep(Duration::from_millis(50)).await;
    runs.returns.notify_one();
    let sent = sending.await.unwrap().unwrap();
    assert_eq!(sent["sent"][0]["id"], "rc-001");
    let answer = answering.await.unwrap();
    assert!(answer.is_ok(), "{answer:?}");
    let kinds = w.runs.kinds("r1");
    assert_eq!(
        kinds[kinds.len() - 2..],
        [
            EventKind::ReviewCommentSent,
            EventKind::ReviewCommentReplied
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn an_id_nobody_sends_is_refused_at_once_during_a_sending() {
    let (_w, runs, review) = held().await;
    let sending = send(&review, 1);
    runs.up.notified().await;
    let before = tokio::time::Instant::now();
    let refused = reply(&review, "rc-999").await.unwrap().unwrap_err();
    assert_eq!(refused.status(), 404);
    assert_eq!(before.elapsed(), Duration::ZERO);
    runs.returns.notify_one();
    sending.await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_refused_start_records_nothing_and_refuses_the_reply() {
    let (w, runs, review) = held().await;
    *w.runs.manager_refusal.lock().unwrap() =
        Some((409, serde_json::json!({ "error": "refused" })));
    let before = w.runs.kinds("r1");
    let sending = send(&review, 1);
    runs.up.notified().await;
    let answering = reply(&review, "rc-001");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!answering.is_finished(), "the reply waits");
    let refused = tokio::time::Instant::now();
    runs.returns.notify_one();
    assert_eq!(sending.await.unwrap().unwrap_err().status(), 409);
    assert_eq!(answering.await.unwrap().unwrap_err().status(), 404);
    assert_eq!(refused.elapsed(), Duration::ZERO);
    assert_eq!(w.runs.kinds("r1"), before);
}

#[tokio::test(start_paused = true)]
async fn a_quick_reply_to_the_last_of_a_batch_waits_for_the_whole_batch() {
    let (w, runs, review) = held().await;
    let sending = send(&review, 2);
    runs.up.notified().await;
    let answering = reply(&review, "rc-002");
    tokio::time::sleep(Duration::from_millis(50)).await;
    runs.returns.notify_one();
    sending.await.unwrap().unwrap();
    let answer = answering.await.unwrap().unwrap();
    assert_eq!(answer["comment"]["id"], "rc-002");
    let kinds = w.runs.kinds("r1");
    assert_eq!(
        kinds[kinds.len() - 3..],
        [
            EventKind::ReviewCommentSent,
            EventKind::ReviewCommentSent,
            EventKind::ReviewCommentReplied
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_reply_waits_five_seconds_at_most_and_the_sending_goes_on() {
    let (_w, runs, review) = held().await;
    let sending = send(&review, 1);
    runs.up.notified().await;
    let before = tokio::time::Instant::now();
    let refused = reply(&review, "rc-001").await.unwrap().unwrap_err();
    assert_eq!(refused.status(), 404);
    let waited = before.elapsed();
    assert!(
        (Duration::from_secs(5)..Duration::from_millis(5100)).contains(&waited),
        "{waited:?}"
    );
    runs.returns.notify_one();
    sending.await.unwrap().unwrap();
    reply(&review, "rc-001").await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_recorded_comment_is_answered_at_once_while_another_batch_is_sent() {
    let (_w, runs, review) = held().await;
    runs.returns.notify_one();
    send(&review, 1).await.unwrap().unwrap();
    runs.up.notified().await;
    let sending = send(&review, 1);
    runs.up.notified().await;
    let before = tokio::time::Instant::now();
    reply(&review, "rc-001").await.unwrap().unwrap();
    assert_eq!(before.elapsed(), Duration::ZERO);
    runs.returns.notify_one();
    let sent = sending.await.unwrap().unwrap();
    assert_eq!(sent["sent"][0]["id"], "rc-002");
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_sending_refuses_the_waiting_reply_at_once() {
    let (_w, runs, review) = held().await;
    let sending = send(&review, 1);
    runs.up.notified().await;
    let answering = reply(&review, "rc-001");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!answering.is_finished(), "the reply waits");
    let before = tokio::time::Instant::now();
    sending.abort();
    assert_eq!(answering.await.unwrap().unwrap_err().status(), 404);
    assert_eq!(before.elapsed(), Duration::ZERO);
    // The Run is not left announcing: its next sending goes through.
    runs.returns.notify_one();
    let sent = send(&review, 1).await.unwrap().unwrap();
    assert_eq!(sent["sent"][0]["id"], "rc-001");
    reply(&review, "rc-001").await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_resolve_quicker_than_the_record_of_its_comment_is_accepted() {
    let (w, runs, review) = held().await;
    let sending = send(&review, 1);
    runs.up.notified().await;
    let deciding = decide(&review, "rc-001", Decision::Resolve);
    tokio::time::sleep(Duration::from_millis(50)).await;
    runs.returns.notify_one();
    sending.await.unwrap().unwrap();
    let answer = deciding.await.unwrap().unwrap();
    assert_eq!(answer["changed"], true);
    let kinds = w.runs.kinds("r1");
    assert_eq!(
        kinds[kinds.len() - 2..],
        [
            EventKind::ReviewCommentSent,
            EventKind::ReviewCommentResolved
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_reopen_quicker_than_the_record_of_its_comment_is_accepted() {
    let (w, runs, review) = held().await;
    let sending = send(&review, 1);
    runs.up.notified().await;
    let deciding = decide(&review, "rc-001", Decision::Reopen);
    tokio::time::sleep(Duration::from_millis(50)).await;
    runs.returns.notify_one();
    sending.await.unwrap().unwrap();
    // The comment is just sent, already open: nothing to change.
    let answer = deciding.await.unwrap().unwrap();
    assert_eq!(answer["changed"], false);
    assert_eq!(
        w.runs.kinds("r1").last(),
        Some(&EventKind::ReviewCommentSent)
    );
}

#[tokio::test(start_paused = true)]
async fn a_decision_on_an_id_nobody_sends_is_refused_at_once_during_a_sending() {
    let (_w, runs, review) = held().await;
    let sending = send(&review, 1);
    runs.up.notified().await;
    let before = tokio::time::Instant::now();
    for decision in [Decision::Resolve, Decision::Reopen] {
        let refused = decide(&review, "rc-999", decision).await.unwrap();
        assert_eq!(refused.unwrap_err().status(), 404);
    }
    assert_eq!(before.elapsed(), Duration::ZERO);
    runs.returns.notify_one();
    sending.await.unwrap().unwrap();
}
