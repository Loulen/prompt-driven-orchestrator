//! The wait of a node whose agent requested a **Secret confié** (`pdo secret
//! request`, CONTEXT.md): cause [`CAUSE_SECRET_REQUESTED`], lifted once the
//! secret is given or refused, or by any other answer of a person.

use super::declared_wait::{answer_liftable, plan_declaration, DeclareOutcome, NodeWaitFacts};
use super::proposed_answers::ProposedAnswers;

/// The agent requested a Secret confié.
pub const CAUSE_SECRET_REQUESTED: &str = "secret_requested";

/// Iteration `iter` waits for a secret its agent requested.
pub fn awaits_secret(node: &NodeWaitFacts, iter: i64) -> bool {
    node.waits_for(iter, &[CAUSE_SECRET_REQUESTED])
}

/// The `NodeAwaitingUser` payload of the request of the secret `name`. Its
/// message is what the Run says it waits for.
pub fn request_payload(name: &str) -> serde_json::Value {
    serde_json::json!({
        "cause": CAUSE_SECRET_REQUESTED,
        "message": request_message(name),
        "secret": name,
    })
}

fn request_message(name: &str) -> String {
    format!("secret {name}")
}

/// What the request of the secret `name` by iteration `iter` writes, over
/// whatever wait it shows; nothing when it already waits for that one.
pub fn plan_secret_request(
    node: &NodeWaitFacts,
    iter: i64,
    name: &str,
) -> Option<(serde_json::Value, DeclareOutcome)> {
    let (_, outcome) = plan_declaration(
        node,
        iter,
        CAUSE_SECRET_REQUESTED,
        Some(&request_message(name)),
        &ProposedAnswers::default(),
    )?;
    Some((request_payload(name), outcome))
}

/// Whether a native question on screen in `(node, iter)` may be answered from
/// PDO: its hook's own wait holds it, or the secret requested before it, which
/// that hook left in place and the answer does not lift.
pub fn question_held(node: &NodeWaitFacts, iter: i64) -> bool {
    answer_liftable(node, iter) || awaits_secret(node, iter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::declared_wait::{AwaitingMarker, CAUSE_DECLARED, CAUSE_TURN_ENDED};

    fn node(wait: Option<(&str, &str)>) -> NodeWaitFacts {
        NodeWaitFacts {
            iter: 1,
            awaiting: wait.is_some(),
            marker: wait.map(|(cause, message)| AwaitingMarker {
                cause: cause.into(),
                message: Some(message.into()),
                proposed: ProposedAnswers::default(),
            }),
            iterations: Vec::new(),
        }
    }

    #[test]
    fn a_request_names_the_secret_once_over_any_other_wait() {
        let (payload, outcome) = plan_secret_request(&node(None), 1, "DEMO").unwrap();
        let named = serde_json::json!({
            "cause": "secret_requested", "message": "secret DEMO", "secret": "DEMO"
        });
        assert_eq!((payload, outcome), (named, DeclareOutcome::Declared));

        let after_a_turn = node(Some((CAUSE_TURN_ENDED, "")));
        let (_, outcome) = plan_secret_request(&after_a_turn, 1, "DEMO").unwrap();
        assert_eq!(outcome, DeclareOutcome::Refreshed);

        let asked = node(Some((CAUSE_SECRET_REQUESTED, "secret DEMO")));
        assert_eq!(plan_secret_request(&asked, 1, "DEMO"), None);
    }

    #[test]
    fn a_question_leaves_the_request_in_place_and_can_still_be_answered() {
        let asked = node(Some((CAUSE_SECRET_REQUESTED, "secret DEMO")));
        let none = ProposedAnswers::default();
        let question = plan_declaration(&asked, 1, CAUSE_DECLARED, Some("Which DB?"), &none);
        assert_eq!(question, None);
        assert!(question_held(&asked, 1));
        assert!(!question_held(&asked, 2));
        assert!(!answer_liftable(&asked, 1));
        assert!(question_held(&node(Some((CAUSE_DECLARED, "q"))), 1));
        assert!(!question_held(&node(None), 1));
    }
}
