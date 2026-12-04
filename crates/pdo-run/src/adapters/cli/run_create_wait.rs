//! `pdo run create --wait-prepared` (CORE-441): wait for the end of the
//! preparation of a Run on a Runner an extension provides.

use std::time::Duration;

use anyhow::{Context, Result};

use super::run_create::RunRefused;
use crate::application::run_queue::REFUSED_LEAD;

/// How often `--wait-prepared` reads the Run.
const PREPARATION_POLL: Duration = Duration::from_millis(500);

/// `--wait-prepared`: read the Run until it is no longer `preparing`. Its
/// first node started: `Ok`, and a line saying so. Failed: the cause of the
/// clone, a refused one as [`RunRefused`] (exit `5`).
pub(super) fn wait_for_preparation(url: &str, run_id: &str) -> Result<()> {
    let client = reqwest::blocking::Client::builder()
        .default_headers(pdo_kernel::env::cli_headers())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .context("failed to build the HTTP client")?;
    loop {
        let resp = client
            .get(format!("{url}/runs/{run_id}"))
            .send()
            .with_context(|| format!("failed to read run {run_id} from {url}"))?;
        let status = resp.status();
        let raw = resp.text().unwrap_or_default();
        if !status.is_success() {
            anyhow::bail!("failed to read run {run_id} ({status}): {raw}");
        }
        let run: serde_json::Value = serde_json::from_str(&raw)
            .with_context(|| format!("unreadable run {run_id} from daemon: {raw}"))?;
        match preparation_outcome(run_id, &run) {
            Some(outcome) => return outcome,
            None => std::thread::sleep(PREPARATION_POLL),
        }
    }
}

/// What the Run `run` says of its preparation: `None` while it lasts; `Ok`
/// once it ended and the Run went on; the cause once it failed.
fn preparation_outcome(run_id: &str, run: &serde_json::Value) -> Option<Result<()>> {
    match run["status"].as_str().unwrap_or_default() {
        "preparing" => None,
        "failed" => {
            let reason = run["failure_reason"]
                .as_str()
                .unwrap_or("its preparation failed")
                .to_string();
            Some(Err(match reason.strip_prefix(REFUSED_LEAD) {
                Some(refusal) => RunRefused {
                    reason: refusal.to_string(),
                    remedy: None,
                }
                .into(),
                None => anyhow::anyhow!("run {run_id} failed while it was prepared: {reason}"),
            }))
        }
        // Stopped (or ended without its nodes) while it was prepared.
        other @ ("halted" | "skipped" | "archived") => Some(Err(anyhow::anyhow!(
            "run {run_id} ended {other} while it was prepared: none of its nodes started"
        ))),
        other => {
            println!("Run {run_id} prepared: {other}.");
            Some(Ok(()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_for_a_preparation_ends_with_the_run_started_or_failed() {
        let run = |status: &str, reason: Option<&str>| serde_json::json!({"status": status, "failure_reason": reason});
        assert!(preparation_outcome("r", &run("preparing", None)).is_none());
        assert!(matches!(
            preparation_outcome("r", &run("running", None)),
            Some(Ok(()))
        ));
        let stopped = preparation_outcome("r", &run("halted", Some("cancelled")))
            .unwrap()
            .unwrap_err();
        assert!(format!("{stopped}").contains("ended halted"), "{stopped}");
        let failed = preparation_outcome(
            "r",
            &run(
                "failed",
                Some("the Runner `B` could not take the Run: no such repository"),
            ),
        )
        .unwrap()
        .unwrap_err();
        assert!(failed.downcast_ref::<RunRefused>().is_none());
        assert!(
            format!("{failed}").contains("no such repository"),
            "{failed}"
        );
        let refused = preparation_outcome(
            "r",
            &run(
                "failed",
                Some(
                    "The Run is refused: the daemon's git credentials were refused for h. Fix it.",
                ),
            ),
        )
        .unwrap()
        .unwrap_err();
        let refused = refused.downcast_ref::<RunRefused>().expect("a refusal");
        assert_eq!(
            refused.to_string(),
            "The Run is refused: the daemon's git credentials were refused for h. Fix it."
        );
    }
}
