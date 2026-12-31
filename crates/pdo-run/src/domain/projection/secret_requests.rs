//! The secrets the nodes of a Run request ([`crate::domain::state::RunSecrets`]):
//! opened by the wait their agent declares, closed by the secret given
//! (`RunSecretGiven`), by a refusal, or by anything else that ends that wait.

use crate::domain::event::{Event, EventKind};
use crate::domain::state::{
    NodeStatus, RunState, SecretRequestState, AWAITING_CAUSE_SECRET_REQUESTED,
};

/// The `source` of the event a secret given, or refused, resumes a node with.
pub const SOURCE_SECRET_GIVEN: &str = "secret_given";
pub const SOURCE_SECRET_REFUSED: &str = "secret_refused";

/// What the `source` of an event that ends a wait says of the secret.
fn outcome(event: &Event) -> SecretRequestState {
    let payload = event.payload.as_ref();
    match payload.and_then(|p| p["source"].as_str()) {
        Some(SOURCE_SECRET_GIVEN) => SecretRequestState::Given,
        Some(SOURCE_SECRET_REFUSED) => SecretRequestState::Refused,
        _ => SecretRequestState::Unanswered,
    }
}

/// After a node's `event` was applied: its request opens, or closes with the
/// wait it opened.
pub(super) fn follow_node(state: &mut RunState, event: &Event) {
    let Some(node_id) = event.node_id.as_deref() else {
        return;
    };
    let Some(node) = state.nodes.get(node_id) else {
        return;
    };
    // The event of an item of a collection says nothing of its siblings.
    let of_event = match event.kind {
        EventKind::NodeInvalidated => event.payload.as_ref().and_then(|p| p["lap"].as_i64()),
        _ => event.iter,
    };
    let item = of_event.filter(|iter| state.is_open_item(node_id, *iter));
    let current = item.unwrap_or(node.iter);
    // The secret it waits for now, if any.
    let wait = match item {
        Some(item) => {
            let mut rows = node.iterations.iter();
            let row = rows.find(|row| row.iter == item);
            row.filter(|row| row.status == NodeStatus::AwaitingUser)
                .and_then(|row| row.awaiting.as_ref())
        }
        None => node
            .awaiting
            .as_ref()
            .filter(|_| node.status == NodeStatus::AwaitingUser),
    };
    let waits_for = wait
        .filter(|wait| wait.cause == AWAITING_CAUSE_SECRET_REQUESTED)
        .and_then(|wait| wait.secret.clone());
    // Its agent comes back to the same turn: resumed after a Mise de côté, or
    // on a Runner that was lost, which may come back with its session.
    let comes_back = match event.kind {
        EventKind::NodeStarted | EventKind::NodeWaiting => {
            let back = event.payload.as_ref().map(|p| p["back"] == true);
            back == Some(true) || state.affectation.set_aside.is_some()
        }
        EventKind::NodeInterrupted => true,
        _ => false,
    };
    state.secrets.settle(event, outcome(event), |request| {
        let waits_on = comes_back || waits_for.as_deref() == Some(request.name.as_str());
        match request.iter == current {
            true => request.node_id == node_id && !waits_on,
            false => request.node_id == node_id && item.is_none(),
        }
    });
    if event.kind != EventKind::NodeAwaitingUser {
        return;
    }
    if let Some(name) = waits_for {
        state.secrets.request(&name, node_id, current, event);
    }
}

/// A node set aside is answered by the ask of its Reprise (`RunResumeAsked`):
/// the secret refused, or the person's answer in place of it.
pub(super) fn follow_resume(state: &mut RunState, event: &Event) {
    if event.kind != EventKind::RunResumeAsked || state.affectation.set_aside.is_none() {
        return;
    }
    let Some(payload) = event.payload.as_ref() else {
        return;
    };
    let answered = ["answer", "secret"].into_iter().find_map(|key| {
        Some((
            payload[key]["node_id"].as_str()?,
            payload[key]["iter"].as_i64()?,
        ))
    });
    if let Some((node_id, iter)) = answered {
        state.secrets.settle(event, outcome(event), |request| {
            request.node_id == node_id && request.iter == iter
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;
    use crate::domain::projection::project;

    fn on(kind: EventKind, node: Option<&str>, payload: Value) -> Event {
        Event {
            id: None,
            run_id: "r1".into(),
            ts: "2026-12-24T10:00:00Z".into(),
            kind,
            node_id: node.map(String::from),
            iter: node.map(|_| 1),
            payload: Some(payload),
        }
    }

    fn run(events: Vec<Event>) -> RunState {
        let mut all = vec![on(
            EventKind::RunStarted,
            None,
            json!({ "pipeline_name": "p" }),
        )];
        all.extend(events);
        project(&all).unwrap()
    }

    fn started(node: &str) -> Event {
        on(EventKind::NodeStarted, Some(node), json!({}))
    }

    fn requests(node: &str, name: &str) -> Event {
        let payload = pdo_session::domain::secret_request::request_payload(name);
        on(EventKind::NodeAwaitingUser, Some(node), payload)
    }

    fn resumed(source: &str) -> Event {
        on(
            EventKind::NodeResumed,
            Some("a"),
            json!({ "source": source }),
        )
    }

    fn given(name: &str) -> Event {
        on(EventKind::RunSecretGiven, None, json!({ "name": name }))
    }

    fn set_aside() -> Event {
        let nodes = json!([{ "node_id": "a", "iter": 1 }]);
        on(EventKind::RunSetAside, None, json!({ "nodes": nodes }))
    }

    fn states(run: &RunState) -> Vec<(&str, SecretRequestState)> {
        let requests = run.secrets.requests.iter();
        requests.map(|r| (r.name.as_str(), r.state)).collect()
    }

    use SecretRequestState::{Given, Open, Refused, Unanswered};

    #[test]
    fn a_request_is_what_the_run_waits_for() {
        let run = run(vec![started("a"), requests("a", "DEMO")]);
        assert_eq!(states(&run), [("DEMO", Open)]);
        assert_eq!(run.awaiting_reason.as_deref(), Some("secret DEMO"));
        let wait = run.nodes["a"].awaiting.as_ref().unwrap();
        assert_eq!(wait.secret.as_deref(), Some("DEMO"));
        assert!(run.secrets.never_given());
    }

    #[test]
    fn the_secret_given_closes_the_request_of_every_node_for_it() {
        let run = run(vec![
            started("a"),
            started("b"),
            started("c"),
            requests("a", "DEMO"),
            requests("b", "DEMO"),
            requests("c", "OTHER"),
            given("DEMO"),
            resumed(SOURCE_SECRET_GIVEN),
        ]);
        assert_eq!(
            states(&run),
            [("DEMO", Given), ("DEMO", Given), ("OTHER", Open)]
        );
        assert_eq!(run.nodes["a"].status, NodeStatus::Running);
    }

    #[test]
    fn a_refusal_another_answer_and_the_end_of_the_node_close_it() {
        let after = |event: Event| {
            let run = run(vec![started("a"), requests("a", "DEMO"), event]);
            run.secrets.requests[0].state
        };
        assert_eq!(after(resumed(SOURCE_SECRET_REFUSED)), Refused);
        assert_eq!(after(resumed("reply")), Unanswered);
        assert_eq!(after(started("a")), Unanswered);
        assert_eq!(after(requests("a", "OTHER")), Unanswered);
        for kind in [
            EventKind::NodeCompleted,
            EventKind::NodeStopped,
            EventKind::NodeFailed,
        ] {
            assert_eq!(after(on(kind, Some("a"), json!({}))), Unanswered);
        }
        assert_eq!(after(on(EventKind::RunFailed, None, json!({}))), Unanswered);
        assert_eq!(
            after(on(EventKind::NodeStarted, Some("b"), json!({}))),
            Open
        );
    }

    /// CORE-676: the items of a collection each request their own.
    #[test]
    fn the_requests_of_the_items_of_a_collection_are_their_own() {
        let region = json!({ "region_id": "c", "total_items": 3, "entry": "a", "members": ["a"] });
        let item = |iter: i64, event: Event| Event {
            iter: Some(iter),
            ..event
        };
        let mut events = vec![on(EventKind::CollectionStarted, None, region)];
        events.extend((1..=3).map(|iter| item(iter, started("a"))));
        events.push(item(1, requests("a", "ONE")));
        events.push(item(2, requests("a", "TWO")));
        events.push(item(3, on(EventKind::NodeCompleted, Some("a"), json!({}))));
        assert_eq!(states(&run(events.clone())), [("ONE", Open), ("TWO", Open)]);
        let run = |event: Event| run([events.clone(), vec![event]].concat());
        let refused = run(item(2, resumed(SOURCE_SECRET_REFUSED)));
        assert_eq!(states(&refused), [("ONE", Open), ("TWO", Refused)]);
        let mut reset = on(EventKind::NodeInvalidated, Some("a"), json!({ "lap": 1 }));
        reset.iter = None;
        assert_eq!(states(&run(reset)), [("ONE", Unanswered), ("TWO", Open)]);
    }

    #[test]
    fn a_request_survives_the_run_set_aside_and_its_resume() {
        let mut events = vec![started("a"), requests("a", "DEMO"), set_aside()];
        assert_eq!(states(&run(events.clone())), [("DEMO", Open)]);
        events.push(on(
            EventKind::RunResumeAsked,
            None,
            json!({ "source": "resume" }),
        ));
        events.push(on(EventKind::RunResuming, None, json!({ "runner": "r" })));
        events.push(started("a"));
        events.push(requests("a", "DEMO"));
        events.push(on(
            EventKind::RunResumeDone,
            None,
            json!({ "nodes": ["a"] }),
        ));
        assert_eq!(states(&run(events)), [("DEMO", Open)]);
    }

    #[test]
    fn a_node_set_aside_is_answered_by_the_ask_of_its_resume() {
        let asked = |payload: Value| {
            let run = run(vec![
                started("a"),
                requests("a", "DEMO"),
                set_aside(),
                on(EventKind::RunResumeAsked, None, payload),
            ]);
            assert!(run.nodes["a"].set_aside);
            run.secrets.requests[0].state
        };
        let secret = json!({ "node_id": "a", "iter": 1, "name": "DEMO" });
        let refused = json!({ "source": SOURCE_SECRET_REFUSED, "secret": secret });
        assert_eq!(asked(refused), Refused);
        let answer = json!({ "node_id": "a", "iter": 1, "text": "later" });
        assert_eq!(
            asked(json!({ "source": "reply", "answer": answer })),
            Unanswered
        );
        let elsewhere = json!({ "node_id": "b", "iter": 1, "text": "later" });
        assert_eq!(
            asked(json!({ "source": "reply", "answer": elsewhere })),
            Open
        );
    }

    #[test]
    fn a_request_survives_a_runner_lost_that_comes_back() {
        let lost = on(EventKind::NodeInterrupted, Some("a"), json!({}));
        let mut events = vec![started("a"), requests("a", "DEMO"), lost];
        assert_eq!(states(&run(events.clone())), [("DEMO", Open)]);
        let mut again = events.clone();
        again.push(started("a"));
        assert_eq!(states(&run(again)), [("DEMO", Unanswered)]);
        events.push(on(
            EventKind::NodeStarted,
            Some("a"),
            json!({ "back": true }),
        ));
        assert_eq!(states(&run(events)), [("DEMO", Open)]);
    }
}
