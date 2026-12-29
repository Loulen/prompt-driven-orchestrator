//! `pdo secret request` and `refuse`: a node asks a person for a Secret confié
//! (CONTEXT.md), and what `pdo secret exec` says of one the Run lacks.

use std::process::ExitCode;

use anyhow::Result;
use pdo_platform::adapters::cli::daemon::{refusal_sentence, segment, session_env_claim, Daemon};
use serde_json::{json, Value};

use super::secret::{erased, run_of, secrets_of};
use super::{cli_node_iter, EXIT_REFUSED_RECOVERABLE};

/// `pdo secret request <NAME>`: exit `0` the node waits for it, or the Run has
/// it; `3` refused, nothing changed; `1` daemon unreachable, or no node
/// session.
pub(super) fn request(name: &str) -> ExitCode {
    let Some((run_id, node_id)) = session_env_claim() else {
        eprintln!("Error: no node: run this from the session of a node");
        return ExitCode::FAILURE;
    };
    let path = format!(
        "/runs/{}/nodes/{}/secret-requests",
        segment(&run_id),
        segment(&node_id)
    );
    let body = json!({ "name": name, "iter": cli_node_iter() });
    let answer = match Daemon::from_env().post(&path, Some(&body)) {
        Ok(answer) => answer,
        Err(e) => {
            eprintln!("Error: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    if !answer.status.is_success() {
        let why = refusal_sentence(&answer.text());
        eprintln!(
            "pdo secret request REFUSED: {why}.\n\
             Nothing changed; it is still your turn. Do NOT run `pdo fail`."
        );
        return ExitCode::from(EXIT_REFUSED_RECOVERABLE);
    }
    let given = answer.json().is_ok_and(|answer| answer["given"] == true);
    println!("{}", requested_sentence(name, given));
    ExitCode::SUCCESS
}

fn requested_sentence(name: &str, given: bool) -> String {
    if given {
        return format!(
            "This Run has the secret {name} already. Use it: pdo secret exec {name} -- <command>"
        );
    }
    format!(
        "{name} requested: a person sees a masked field for it in this node's panel. Say in the \
         conversation what it is for, then end your turn: PDO writes to you once it is given or \
         refused. Do not poll for it."
    )
}

/// `pdo secret refuse <NAME> --node <id>`.
pub(super) fn refuse(name: &str, node: &str, run: Option<String>) -> Result<()> {
    let run_id = run_of(run)?;
    let (r, n, s) = (segment(&run_id), segment(node), segment(name));
    Daemon::from_env()
        .post(
            &format!("/runs/{r}/nodes/{n}/secret-requests/{s}/refuse"),
            None,
        )?
        .ok()?;
    println!("{name} refused: node {node} of Run {run_id} goes on without it");
    Ok(())
}

/// Why the Run has no secret `name`, and what the agent does next. The daemon
/// says what became of it; unreachable, the answer stands without it.
pub(super) fn missing(name: &str) -> String {
    let (run_id, node_id) = session_env_claim().unwrap_or_default();
    let answer = secrets_of(&run_id).unwrap_or_default();
    missing_sentence(name, last_request(&answer, &node_id, name), &answer)
}

/// The state of what the node `node_id` requested last under `name`.
fn last_request<'a>(answer: &'a Value, node_id: &str, name: &str) -> Option<&'a str> {
    let requests = answer["requests"].as_array()?;
    requests
        .iter()
        .rfind(|request| request["name"] == name && request["node_id"] == node_id)?["state"]
        .as_str()
}

fn missing_sentence(name: &str, request: Option<&str>, answer: &Value) -> String {
    let again = format!("pdo secret request {name}");
    match request {
        Some("open") => format!(
            "the secret {name} is requested and nobody gave it yet. End your turn: PDO writes to \
             you once it is given or refused"
        ),
        Some("refused") => {
            format!("the secret {name} was refused: this Run does not get it. Continue without it")
        }
        Some("unanswered") => format!(
            "nobody gave the secret {name} you requested. Continue without it, or ask again: \
             {again}"
        ),
        _ if erased(answer).contains(&name) => format!(
            "the secret {name} was erased when this Run ended, before it was reopened. Ask for \
             it: {again}"
        ),
        _ => format!("no secret of this name in this Run: {name}. Ask for it: {again}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_missing_says_what_became_of_it_and_what_to_do() {
        let request = |name: &str, node: &str, state: &str| json!({ "name": name, "node_id": node, "state": state });
        let answer = json!({
            "erased": ["OLD"],
            "requests": [
                request("DEMO", "a", "unanswered"),
                request("DEMO", "a", "refused"),
                request("DEMO", "b", "open"),
                request("OTHER", "a", "unanswered"),
            ],
        });
        let said = |name: &str, node: &str| {
            missing_sentence(name, last_request(&answer, node, name), &answer)
        };
        assert!(said("DEMO", "a").ends_with("Continue without it"));
        assert!(said("DEMO", "b").contains("nobody gave it yet"));
        assert!(said("DEMO", "c").starts_with("no secret of this name"));
        assert!(said("OTHER", "a").ends_with("ask again: pdo secret request OTHER"));
        assert!(said("OLD", "a").contains("erased when this Run ended"));
        // The daemon could not say.
        let alone = missing_sentence("DEMO", None, &Value::Null);
        assert!(alone.ends_with("pdo secret request DEMO"), "{alone}");
    }
}
