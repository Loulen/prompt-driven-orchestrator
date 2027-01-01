//! A question typed into a live Agent de support: submitted once its harness
//! reads its input, or refused and nothing of it left there; the wait it lifts;
//! and the gestures that find the agent just resumed by another.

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
async fn a_question_goes_to_pi_while_it_works() {
    let (around, uc) = open_on(FakeHarness {
        pi_at_work: true,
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

/// How many times the agent of `around` was told to work, then to wait.
fn waits(around: &Around) -> (usize, usize) {
    let resumed = around.waits.resumed.lock().unwrap().len();
    (resumed, around.waits.awaiting.lock().unwrap().len())
}

#[tokio::test]
async fn the_wait_is_lifted_before_the_turn_the_question_starts() {
    let around = Around::new(Host::allowing());
    let waits_then = around.waits.clone();
    let lifted = Arc::new(std::sync::Mutex::new(None));
    let seen = lifted.clone();
    let around = around.on_harness(FakeHarness {
        on_received: Some(Box::new(move || {
            *seen.lock().unwrap() = Some(waits_then.resumed.lock().unwrap().len());
        })),
        ..FakeHarness::default()
    });
    let (around, uc) = opened(around).await;
    around.runs.awaits(&around.last().0);
    uc.ask(&alice(), "which Runs wait?").await.unwrap();
    assert_eq!(
        *lifted.lock().unwrap(),
        Some(1),
        "a turn that ends at once is not lifted after its end"
    );
    assert_eq!(waits(&around), (1, 0));
}

#[tokio::test]
async fn a_question_that_stays_in_the_input_leaves_the_agent_waiting() {
    let (around, uc) = open_on(FakeHarness {
        deaf_to: 3,
        ..FakeHarness::default()
    })
    .await;
    around.runs.awaits(&around.last().0);
    // The Run follows each event, as its log would.
    let runs = around.runs.clone();
    let run_id = around.last().0;
    *around.waits.on_resumed.lock().unwrap() = Some(Box::new(move || runs.works(&run_id)));
    assert_eq!(
        uc.ask(&alice(), "which Runs wait?").await,
        Err(SupportError::NotDelivered)
    );
    assert_eq!(waits(&around), (1, 1));
    let again = around.waits.awaiting.lock().unwrap()[0].3.clone();
    assert_eq!(again, serde_json::json!({ "cause": "turn_ended" }));
}

/// The agent of alice, set aside, whose resume stays under way.
async fn slow_to_resume() -> (Around, Support, String) {
    let (around, uc) = open_on(FakeHarness::default()).await;
    let run_id = around.last().0;
    around.runs.set_aside(&run_id);
    *around.runs.resumes_slowly.lock().unwrap() = true;
    (around, uc, run_id)
}

fn resumes(around: &Around) -> Vec<String> {
    let gestures = around.runs.gestures();
    gestures
        .into_iter()
        .filter(|gesture| gesture.starts_with("resume "))
        .collect()
}

#[tokio::test]
async fn of_two_questions_asked_at_once_one_resumes_it_and_the_other_follows() {
    let (around, uc, run_id) = slow_to_resume().await;
    let asker = alice();
    let back = async {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        around.runs.back(&run_id);
    };
    let (first, second, ()) = tokio::join!(
        uc.ask(&asker, "which Runs wait?"),
        uc.ask(&asker, "since when?"),
        back
    );
    assert!(first.is_ok() && second.is_ok(), "{first:?} {second:?}");
    assert_eq!(
        resumes(&around),
        [format!("resume `which Runs wait?` {run_id}")]
    );
    assert_eq!(around.received(), received("since when?"));
}

#[tokio::test]
async fn behind_a_resume_that_lasts_or_is_refused_the_second_question_is_refused() {
    let (around, uc, run_id) = slow_to_resume().await;
    uc.ask(&alice(), "which Runs wait?").await.unwrap();
    assert_eq!(
        uc.ask(&alice(), "since when?").await,
        Err(SupportError::NotReading)
    );

    let asker = alice();
    let refused = async {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        around.runs.resume_refused(&run_id, "no Runner");
    };
    let (second, ()) = tokio::join!(uc.ask(&asker, "since when?"), refused);
    assert_eq!(second, Err(SupportError::NotResumed("no Runner".into())));
    assert_eq!(
        resumes(&around),
        [format!("resume `which Runs wait?` {run_id}")],
        "the first one is still kept"
    );
    assert_eq!(
        uc.status(&alice()).await.last_question.as_deref(),
        Some("which Runs wait?")
    );
}

#[tokio::test]
async fn a_question_goes_with_a_resume_asked_without_one() {
    let (around, uc, run_id) = slow_to_resume().await;
    uc.resume(&alice()).await.unwrap();
    uc.ask(&alice(), "which Runs wait?").await.unwrap();
    assert_eq!(
        resumes(&around),
        [
            format!("resume {run_id}"),
            format!("resume `which Runs wait?` {run_id}")
        ]
    );
}
