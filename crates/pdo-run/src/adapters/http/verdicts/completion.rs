//! The HTTP projection of a [`CompletionRefusal`]: its status and its body.

use axum::{http::StatusCode, response::IntoResponse, response::Response, Json};

use crate::domain::completion_refusal::*;

/// Statut HTTP, **jamais** `2xx`. Volontairement **sans joker** : ajouter une
/// variante ne compile plus tant qu'on n'a pas décidé de son statut.
fn status(r: &CompletionRefusal) -> StatusCode {
    match r {
        // ADR-0024 §3 : le tombstone garde son 410.
        CompletionRefusal::RunForgotten { .. } => StatusCode::GONE,
        CompletionRefusal::RunNotFound => StatusCode::NOT_FOUND,
        // Pannes, pas verdicts.
        CompletionRefusal::Internal { .. }
        | CompletionRefusal::DeliveryFailed { .. }
        | CompletionRefusal::AppendFailed { .. } => StatusCode::INTERNAL_SERVER_ERROR,
        CompletionRefusal::CompletionRejected { .. }
        | CompletionRefusal::CompletionNotReleased
        | CompletionRefusal::NodeWaiting { .. }
        | CompletionRefusal::BackgroundWorkOpen
        | CompletionRefusal::MergeConflict { .. }
        | CompletionRefusal::MissingOutputs { .. }
        | CompletionRefusal::ScriptValidationFailed { .. }
        | CompletionRefusal::FrontmatterRetryPending { .. }
        | CompletionRefusal::FrontmatterRetryExhausted { .. }
        | CompletionRefusal::SecondaryRepoDirtied { .. }
        | CompletionRefusal::ChildrenPending { .. } => StatusCode::CONFLICT,
    }
}

/// L'**unique** projection d'un refus vers HTTP : les deux appelants du chemin de
/// complétion passent par elle.
///
/// Prend une **référence** : le refus est aussi logué par son appelant, et
/// `Response` (128 octets) rendu par valeur dans un `Result::Err` déclencherait
/// `clippy::result_large_err`, que la CI traite en `-D warnings`. Toute la chaîne
/// en amont circule donc en `Option<CompletionRefusal>` (~40 octets pour la plus
/// grosse variante), jamais en `Result<_, Response>`.
pub fn refusal_response(r: &CompletionRefusal) -> Response {
    let mut body = serde_json::json!({
        "error": r.slug(),
        "recoverable": r.recoverable(),
    });
    if let (Some(obj), Some(extra)) = (body.as_object_mut(), r.detail().as_object()) {
        for (k, v) in extra {
            obj.insert(k.clone(), v.clone());
        }
    }
    (status(r), Json(body)).into_response()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_str_eq;

    use serde_json::json;

    use super::*;

    /// What a client reads of each refusal, then what the log says of it. A refusal is never a success,
    /// and `recoverable` tells an agent that it is still its turn.
    #[tokio::test]
    async fn what_each_refusal_answers() {
        use CompletionRefusal::*;
        let (run_id, node_id) = ("r1".to_string(), "impl".to_string());
        let (message, error) = ("why".to_string(), "disk full".to_string());
        let violations =
            vec![json!({"port": "review", "field": "verdict", "reason": "not in enum"})];
        let children = |active, failed| ChildrenPending {
            node_id: "impl".into(),
            active,
            failed,
        };
        let refusals = [
            RunForgotten { run_id },
            RunNotFound,
            Internal {
                error: error.clone(),
            },
            CompletionRejected {
                message: message.clone(),
            },
            CompletionNotReleased,
            NodeWaiting {
                message: message.clone(),
            },
            BackgroundWorkOpen,
            DeliveryFailed {
                node_id: node_id.clone(),
                error: error.clone(),
            },
            MergeConflict { node_id },
            MissingOutputs {
                missing: vec!["review".into(), "notes".into()],
            },
            ScriptValidationFailed {
                detail: json!({"kind": "missing_outputs", "missing": ["out"]}),
            },
            FrontmatterRetryPending {
                violations: violations.clone(),
            },
            FrontmatterRetryExhausted { violations },
            SecondaryRepoDirtied {
                alias: "lib".into(),
                message,
            },
            AppendFailed { error },
            children(2, 0),
            children(2, 1),
        ];
        let mut told = String::new();
        for refusal in refusals {
            let answer = refusal_response(&refusal);
            let status = answer.status().as_u16();
            let body = axum::body::to_bytes(answer.into_body(), usize::MAX);
            let body = body.await.unwrap();
            let body = String::from_utf8_lossy(&body);
            told += &format!("{status} {body}\n  {}\n", refusal.reason());
        }
        assert_str_eq!(
            told,
            r#"410 {"error":"run_forgotten","message":"run r1 has been forgotten","recoverable":false}
  run r1 has been forgotten
404 {"error":"run_not_found","message":"run not found","recoverable":false}
  run not found
500 {"error":"internal_error","message":"disk full","recoverable":false}
  disk full
409 {"error":"completion_rejected","message":"why","recoverable":false}
  why
409 {"error":"completion_not_released","message":"this interactive node has not been released; ask the user to choose \"Auto-approve when ready\" in the Approve menu (or to click \"Approve\"), then retry","recoverable":true}
  interactive node completion has not been released by the user
409 {"error":"node_waiting","message":"why","recoverable":false}
  why
409 {"error":"background_work_open","message":"background work the agent launched is still running; the node completes at a turn end once it has ended","recoverable":true}
  background work the agent launched is still running; the node completes at a turn end once it has ended
500 {"error":"delivery_failed","message":"failed to deliver impl's work: disk full","recoverable":false}
  failed to deliver impl's work: disk full
409 {"error":"merge_conflict","message":"merge conflict on impl","recoverable":false}
  merge conflict on impl
409 {"error":"missing_outputs","missing":["review","notes"],"recoverable":true}
  missing declared outputs: review, notes
409 {"detail":{"kind":"missing_outputs","missing":["out"]},"error":"script_validation_failed","recoverable":false}
  script node failed output validation — fail-fast
409 {"error":"frontmatter_retry_pending","recoverable":true,"violations":[{"field":"verdict","port":"review","reason":"not in enum"}]}
  output frontmatter mismatch — corrective message sent, awaiting retry
409 {"error":"frontmatter_retry_exhausted","recoverable":false,"violations":[{"field":"verdict","port":"review","reason":"not in enum"}]}
  output validation failed after retry
409 {"alias":"lib","error":"secondary_repo_dirtied","message":"why","recoverable":true}
  secondary repo 'lib' dirtied: why
500 {"error":"append_failed","message":"disk full","recoverable":false}
  failed to append the terminal event: disk full
409 {"active":2,"error":"children_pending","failed":0,"message":"node `impl` is held by its child runs: 2 active — wait for them with `pdo run wait --all`, then complete again","node_id":"impl","recoverable":true}
  node `impl` is held by its child runs: 2 active — wait for them with `pdo run wait --all`, then complete again
409 {"active":2,"error":"children_pending","failed":1,"message":"node `impl` is held by its child runs: 2 active, 1 failed — the node is awaiting the user: retry the failed child run or force-complete the node","node_id":"impl","recoverable":false}
  node `impl` is held by its child runs: 2 active, 1 failed — the node is awaiting the user: retry the failed child run or force-complete the node
"#
        );
    }
}
