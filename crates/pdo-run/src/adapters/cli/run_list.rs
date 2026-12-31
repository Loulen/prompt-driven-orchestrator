//! `pdo run list`: the Runs the daemon knows, archived ones included, over
//! `GET /runs?archived=include`. The sessions outside pipelines are left out
//! unless asked for (`--sessions`).

use anyhow::{Context, Result};
use clap::ValueEnum;
use serde_json::Value;

use super::{cli_daemon_url, http_client};

/// What `--sessions` adds to the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ListedSessions {
    /// The sessions, with the Runs.
    Shown,
    /// The sessions alone.
    Only,
}

impl ListedSessions {
    /// Its value of the query `sessions`; left out, the daemon hides them.
    fn asked(sessions: Option<Self>) -> &'static str {
        match sessions {
            None => "hidden",
            Some(Self::Shown) => "shown",
            Some(Self::Only) => "only",
        }
    }
}

pub fn run_run_list(json: bool, sessions: Option<ListedSessions>) -> Result<()> {
    let asked = ListedSessions::asked(sessions);
    let (status, body) = daemon_get(&format!("/runs?archived=include&sessions={asked}"))?;
    if !status.is_success() {
        anyhow::bail!("daemon returned {status}: {}", refusal_message(&body));
    }
    if json {
        println!("{body}");
        return Ok(());
    }
    let runs: Vec<Value> = serde_json::from_str(&body).context("the daemon's runs list")?;
    print!("{}", table(&runs));
    Ok(())
}

/// `GET <daemon><path>` as the CLI, with the headers every command sends
/// (`PDO_TOKEN`): the status and the body of the answer.
pub(super) fn daemon_get(path: &str) -> Result<(reqwest::StatusCode, String)> {
    let resp = http_client()
        .get(format!("{}{path}", cli_daemon_url()))
        .header("X-PDO-Actor", "cli")
        .send()
        .context("failed to reach daemon")?;
    let status = resp.status();
    Ok((status, resp.text().unwrap_or_default()))
}

/// The daemon's sentence for a refusal (`message`, else `error`), else the
/// body as is.
pub(super) fn refusal_message(body: &str) -> String {
    daemon_sentence(body).unwrap_or_else(|| body.to_string())
}

/// The sentence of a daemon's JSON refusal: its `message` (an admission
/// refusal's readable one, ADR-0081), else its `error`. `None` for a body that
/// is not the daemon's JSON.
pub(super) fn daemon_sentence(body: &str) -> Option<String> {
    serde_json::from_str::<Value>(body).ok().and_then(|v| {
        if let Some(denied) = pdo_kernel::authorization::Denied::from_body(&v) {
            return Some(denied.for_an_agent());
        }
        v["message"]
            .as_str()
            .or_else(|| v["error"].as_str())
            .map(str::to_string)
    })
}

/// What opened a session: `kind · name`, as the Runs list writes it.
fn opened_from(session: &Value) -> Option<String> {
    let kind = session["kind"].as_str()?;
    Some(match session["name"].as_str() {
        Some(name) => format!("{kind} · {name}"),
        None => kind.to_string(),
    })
}

/// One line per Run: `run_id  status  pipeline  name`, tab-separated; a
/// session outside pipelines names what opened it in place of its Pipeline.
fn table(runs: &[Value]) -> String {
    let field = |run: &Value, key: &str| run[key].as_str().unwrap_or("").to_string();
    runs.iter()
        .map(|run| {
            format!(
                "{}\t{}\t{}\t{}\n",
                field(run, "run_id"),
                field(run, "status"),
                opened_from(&run["session"]).unwrap_or_else(|| field(run, "pipeline_name")),
                field(run, "name"),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_one_tab_separated_line() {
        let runs = vec![serde_json::json!({
            "run_id": "r1", "status": "running", "pipeline_name": "p", "name": "Nightly"
        })];
        assert_eq!(table(&runs), "r1\trunning\tp\tNightly\n");
        assert_eq!(table(&[]), "");
    }

    #[test]
    fn a_session_names_what_opened_it() {
        let session = |opener: Value| {
            serde_json::json!({
                "run_id": "s1", "status": "running", "pipeline_name": "session",
                "name": "Help", "session": opener
            })
        };
        let runs = [
            session(serde_json::json!({ "kind": "Board", "name": "Sprint" })),
            session(serde_json::json!({ "kind": "Desk" })),
        ];
        assert_eq!(
            table(&runs),
            "s1\trunning\tBoard · Sprint\tHelp\ns1\trunning\tDesk\tHelp\n"
        );
    }

    #[test]
    fn the_sessions_are_asked_for() {
        assert_eq!(ListedSessions::asked(None), "hidden");
        assert_eq!(ListedSessions::asked(Some(ListedSessions::Shown)), "shown");
        assert_eq!(ListedSessions::asked(Some(ListedSessions::Only)), "only");
    }

    #[test]
    fn a_refusal_reads_the_daemon_s_message() {
        assert_eq!(
            refusal_message(
                r#"{"error":"unauthenticated","message":"authentication required: x"}"#
            ),
            "authentication required: x"
        );
        assert_eq!(refusal_message("oops"), "oops");
    }
}
