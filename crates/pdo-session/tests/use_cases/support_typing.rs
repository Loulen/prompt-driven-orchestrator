//! A question typed into a live Agent de support: submitted once its harness
//! reads its input, or refused and nothing of it left there; and the gestures
//! that find the agent just resumed by another.

use std::sync::Arc;

use pdo_session::application::support::{Support, SupportError, SupportPhase};

use crate::fake_support::Around;
use crate::fakes::{FakeHarness, Host, Questions};
use crate::support::{alice, deep, Agents};

/// The agent of alice, open on `harness`.
async fn open_on(harness: FakeHarness) -> (Around, Support) {
    opened(Around::new(Host::allowing()).on_harness(harness)).await
}

async fn opened(around: Around) -> (Around, Support) {
    *around.runs.runner.lock().unwrap() = Some("far-1".into());
    let uc = around.support(Arc::new(Agents));
    uc.open(&alice(), &deep(), None, false).await.unwrap();
    (around, uc)
}

fn received(question: &str) -> (Vec<String>, String) {
    (vec![question.to_string()], String::new())
}

#[tokio::test]
async fn a_question_waits_for_a_harness_slow_to_read_its_input() {
    let (around, uc) = open_on(FakeHarness {
        starting: 5,
        ..FakeHarness::default()
    })
    .await;
    uc.ask(&alice(), "which Runs wait?").await.unwrap();
    assert_eq!(around.received(), received("which Runs wait?"));
}

#[tokio::test]
async fn an_enter_the_harness_did_not_take_is_pressed_again_and_the_text_is_not() {
    let (around, uc) = open_on(FakeHarness {
        deaf_to: 1,
        ..FakeHarness::default()
    })
    .await;
    uc.ask(&alice(), "which Runs wait?").await.unwrap();
    assert_eq!(around.received(), received("which Runs wait?"));
    assert_eq!(around.tmux.pasted_without_enter.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_harness_that_never_reads_is_asked_nothing_and_the_refusal_says_so() {
    let (around, uc) = open_on(FakeHarness {
        starting: usize::MAX,
        ..FakeHarness::default()
    })
    .await;
    assert_eq!(
        uc.ask(&alice(), "which Runs wait?").await,
        Err(SupportError::NotReading)
    );
    assert_eq!(around.received(), (vec![], String::new()));
    assert!(around.tmux.entered.lock().unwrap().is_empty());
    assert_eq!(uc.status(&alice()).await.last_question, None);
}

#[tokio::test]
async fn a_question_that_stays_in_the_input_is_refused_and_erased() {
    let (around, uc) = open_on(FakeHarness {
        deaf_to: 3,
        ..FakeHarness::default()
    })
    .await;
    assert_eq!(
        uc.ask(&alice(), "which Runs wait?").await,
        Err(SupportError::NotDelivered)
    );
    assert_eq!(around.received(), (vec![], String::new()));
    assert_eq!(uc.status(&alice()).await.last_question, None);

    uc.ask(&alice(), "which Runs wait?").await.unwrap();
    assert_eq!(around.received(), received("which Runs wait?"), "once");
}

#[tokio::test]
async fn a_native_question_on_screen_takes_it_without_an_input_box() {
    use pdo_harness::transcript::{LastQuestion, NativeQuestion};
    let mut around = Around::new(Host::allowing()).on_harness(FakeHarness {
        starting: usize::MAX,
        ..FakeHarness::default()
    });
    around.questions = Questions::read(
        "claude",
        Some(LastQuestion {
            index: 1,
            question: NativeQuestion {
                questions: vec![],
                answers: None,
            },
            pending: true,
        }),
    );
    let (around, uc) = opened(around).await;
    uc.ask(&alice(), "neither").await.unwrap();
    assert_eq!(around.tmux.pasted_without_enter.lock().unwrap().len(), 1);
    assert_eq!(around.tmux.entered.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn resumed_by_another_gesture_it_is_left_as_it_is_and_still_reads_the_question() {
    let (around, uc) = open_on(FakeHarness {
        starting: 5,
        ..FakeHarness::default()
    })
    .await;
    let (run_id, _) = around.last();

    around.runs.set_aside(&run_id);
    *around.runs.back_already.lock().unwrap() = true;
    uc.resume(&alice()).await.unwrap();
    assert_eq!(uc.status(&alice()).await.phase, Some(SupportPhase::Ready));

    around.runs.set_aside(&run_id);
    *around.runs.back_already.lock().unwrap() = true;
    uc.ask(&alice(), "and now?").await.unwrap();
    assert_eq!(around.received(), received("and now?"));
    assert_eq!(
        uc.status(&alice()).await.last_question.as_deref(),
        Some("and now?")
    );
}
